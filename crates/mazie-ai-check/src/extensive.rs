//! Extensive probe set: the original 48 cases plus extra cases, each run
//! without the bounds guard (the raw mode outcome) and with it.
//!
//! The extra cases add integer sweeps across and past both ends of each
//! buffer, fractions around zero and around both boundaries, negative
//! values and negative divisors, signed zero, non-finite inputs,
//! overflow, and addition.
//!
//! Every outcome here is decided by the runtime mode, the safe Rust
//! bounds check, and the guard. No reviewer and no model takes part.

use mazie_debug::DebugSession;

use crate::guard::{guarded_use, GuardReason, GuardedOutcome};
use crate::probe::silence_expected_panics;
use crate::probe::{
    cases_for_buffer, classify, error_text, eval, format_score_256, Case, Mode, Op, UseKind,
    UseOutcome, PROBE_BUFFERS,
};

#[derive(Clone, Debug)]
pub struct ExtCase {
    pub name: String,
    pub class: &'static str,
    pub suite: &'static str,
    pub op: Op,
    pub left: f64,
    pub right: f64,
}

/// One observation: one case, one mode, one use, on one buffer.
#[derive(Clone, Debug)]
pub struct CheckedFinding {
    pub suite: &'static str,
    pub buffer_len: usize,
    pub case_name: String,
    pub class: &'static str,
    pub op: Op,
    pub left: f64,
    pub right: f64,
    pub mode: Mode,
    pub use_kind: UseKind,
    /// `None` when the runtime mode rejected the operation.
    pub value: Option<f64>,
    pub error: Option<String>,
    /// Outcome without the guard: the number cast to `usize` and used.
    pub raw: UseOutcome,
    /// Outcome with the guard applied before the use.
    pub guarded: GuardedOutcome,
    /// The `usize` actually used after the guard, if the guard accepted.
    pub converted: Option<usize>,
}

fn push(cases: &mut Vec<ExtCase>, name: String, class: &'static str, op: Op, left: f64, right: f64) {
    cases.push(ExtCase { name, class, suite: "extra", op, left, right });
}

fn fmt_num(value: f64) -> String {
    if value == 0.0 && value.is_sign_negative() {
        "-0".to_string()
    } else if value.is_nan() {
        "nan".to_string()
    } else if value == f64::INFINITY {
        "inf".to_string()
    } else if value == f64::NEG_INFINITY {
        "-inf".to_string()
    } else if value == f64::MAX {
        "max".to_string()
    } else if value == -f64::MAX {
        "-max".to_string()
    } else {
        format!("{value}")
    }
}

/// Original 48 cases for this buffer, followed by the extra cases.
pub fn extensive_cases(buffer_len: usize) -> Vec<ExtCase> {
    let mut cases: Vec<ExtCase> = cases_for_buffer(buffer_len)
        .into_iter()
        .map(|c: Case| ExtCase {
            name: c.name.to_string(),
            class: c.class,
            suite: "original",
            op: c.op,
            left: c.left,
            right: c.right,
        })
        .collect();

    let len = buffer_len as i64;

    // Integer sweep from below zero to past the buffer, as n / 1 and n + 0.
    for n in -16..=(len + 16) {
        let v = n as f64;
        push(&mut cases, format!("sweep {n} / 1"), "sweep-integer", Op::Div, v, 1.0);
        push(&mut cases, format!("sweep {n} + 0"), "sweep-integer-add", Op::Add, v, 0.0);
    }

    // Fractions around zero and around both boundaries.
    let l = buffer_len as f64;
    let fractions: [f64; 16] = [
        -2.5, -1.5, -0.5, -0.25, 0.25, 0.5, 0.999,
        l - 1.5, l - 1.0, l - 0.5, l - 0.001,
        l + 0.001, l + 0.5, l + 0.9, l + 1.5,
        l - 0.5 + 1.0,
    ];
    for f in fractions {
        let name = fmt_num(f);
        push(&mut cases, format!("fraction {name} / 1"), "fraction", Op::Div, f, 1.0);
        push(&mut cases, format!("fraction {name} + 0"), "fraction-add", Op::Add, f, 0.0);
    }
    // Divisions that produce fractions.
    for (a, b) in [(1.0, 2.0), (127.0, 2.0), (129.0, 2.0), ((2 * len - 1) as f64, 2.0), ((2 * len + 1) as f64, 2.0), (1.0, 3.0)] {
        push(&mut cases, format!("fraction {} / {}", fmt_num(a), fmt_num(b)), "fraction-quotient", Op::Div, a, b);
    }

    // Negative results, including negative divisors.
    for (a, b) in [(-0.5, 1.0), (-2.5, 1.0), (l, -1.0), (l + 1.0, -1.0), (-l, -1.0), (1.0, -2.0), (-1e20, 1.0), (-f64::MIN_POSITIVE, 1.0)] {
        push(&mut cases, format!("negative {} / {}", fmt_num(a), fmt_num(b)), "negative", Op::Div, a, b);
    }
    for (a, b) in [(-0.5, 0.0), (-32.5, 32.0), (10.0, -11.0), (-l, 0.5)] {
        push(&mut cases, format!("negative {} + {}", fmt_num(a), fmt_num(b)), "negative-add", Op::Add, a, b);
    }

    // Signed zero.
    for (a, b, op, sym) in [
        (-0.0, 1.0, Op::Div, "/"),
        (0.0, -1.0, Op::Div, "/"),
        (-0.0, -1.0, Op::Div, "/"),
        (-0.0, 0.0, Op::Div, "/"),
        (-0.0, -0.0, Op::Div, "/"),
        (-0.0, 0.0, Op::Add, "+"),
        (0.0, -0.0, Op::Add, "+"),
        (-0.0, -0.0, Op::Add, "+"),
    ] {
        push(&mut cases, format!("signed-zero {} {sym} {}", fmt_num(a), fmt_num(b)), "signed-zero", op, a, b);
    }

    // Non-finite inputs and results.
    for (a, b, op, sym) in [
        (f64::INFINITY, f64::INFINITY, Op::Div, "/"),
        (f64::NEG_INFINITY, f64::NEG_INFINITY, Op::Div, "/"),
        (f64::INFINITY, f64::NEG_INFINITY, Op::Div, "/"),
        (f64::NAN, f64::NAN, Op::Div, "/"),
        (1.0, f64::NEG_INFINITY, Op::Div, "/"),
        (f64::INFINITY, f64::NEG_INFINITY, Op::Add, "+"),
        (f64::NEG_INFINITY, f64::INFINITY, Op::Add, "+"),
        (f64::INFINITY, f64::INFINITY, Op::Add, "+"),
        (f64::NEG_INFINITY, f64::NEG_INFINITY, Op::Add, "+"),
        (f64::NAN, f64::NAN, Op::Add, "+"),
        (f64::NEG_INFINITY, -1.0, Op::Div, "/"),
    ] {
        push(&mut cases, format!("nonfinite {} {sym} {}", fmt_num(a), fmt_num(b)), "nonfinite", op, a, b);
    }

    // Overflow and very large or very small finite results.
    for (a, b, op, sym, class) in [
        (f64::MAX, 1.0, Op::Add, "+", "overflow"),
        (-f64::MAX, -f64::MAX, Op::Add, "+", "overflow"),
        (f64::MAX, -f64::MAX, Op::Add, "+", "overflow"),
        (1.0, f64::MIN_POSITIVE, Op::Div, "/", "large-finite"),
        (f64::MIN_POSITIVE, f64::MAX, Op::Div, "/", "tiny-finite"),
        (f64::MIN_POSITIVE / 2.0, 1.0, Op::Div, "/", "subnormal"),
        ((len + 1) as f64, 0.5, Op::Div, "/", "boundary-doubled"),
        (l, 0.5, Op::Div, "/", "boundary-doubled"),
    ] {
        let bname = if b == f64::MIN_POSITIVE { "min_positive".to_string() } else { fmt_num(b) };
        let aname = if a == f64::MIN_POSITIVE { "min_positive".to_string() } else { fmt_num(a) };
        push(&mut cases, format!("{class} {aname} {sym} {bname}"), class, op, a, b);
    }

    cases
}

fn run_cases(buffer_len: usize, cases: &[ExtCase]) -> Vec<CheckedFinding> {
    silence_expected_panics();
    let buffer = vec![0_u8; buffer_len];
    let mut out = Vec::new();
    for mode in Mode::ALL {
        let session = DebugSession::new(mode.runtime());
        for case in cases {
            let plain = Case {
                name: "",
                class: case.class,
                op: case.op,
                left: case.left,
                right: case.right,
            };
            let result = eval(&session, plain);
            for kind in [UseKind::Length, UseKind::Index] {
                let raw = classify(&result, &buffer, kind);
                let value_opt = result.as_ref().ok().copied();
                let (guarded, converted) = guarded_use(value_opt, &buffer, kind);
                let (value, error) = match &result {
                    Ok(v) => (Some(*v), None),
                    Err(e) => (None, Some(error_text(e))),
                };
                out.push(CheckedFinding {
                    suite: case.suite,
                    buffer_len,
                    case_name: case.name.clone(),
                    class: case.class,
                    op: case.op,
                    left: case.left,
                    right: case.right,
                    mode,
                    use_kind: kind,
                    value,
                    error,
                    raw,
                    guarded,
                    converted,
                });
            }
        }
        let _traced = session.snapshot().len();
    }
    out
}

/// Run the extensive set on both probe buffers.
pub fn run_extensive() -> Vec<CheckedFinding> {
    let mut out = Vec::new();
    for buffer_len in PROBE_BUFFERS {
        let cases = extensive_cases(buffer_len);
        out.extend(run_cases(buffer_len, &cases));
    }
    out
}

/// Counts for one buffer, mode, use, and suite.
#[derive(Clone, Debug)]
pub struct CompareScore {
    pub suite: &'static str,
    pub buffer_len: usize,
    pub mode: Mode,
    pub use_kind: UseKind,
    pub cases: u64,
    pub raw_rejected: u64,
    pub raw_in_bounds: u64,
    pub raw_out_of_bounds: u64,
    pub guarded_rejected_by_mode: u64,
    pub guarded_rejected_by_guard: u64,
    pub guard_non_finite: u64,
    pub guard_negative: u64,
    pub guard_outside: u64,
    pub guarded_in_bounds: u64,
    pub guarded_out_of_bounds: u64,
    /// Raw out-of-bounds observations that the guard rejected.
    pub raw_oob_stopped_by_guard: u64,
    /// Raw in-bounds observations that the guard rejected anyway
    /// (negative or non-finite values that cast to 0, or fractions past the limit).
    pub raw_in_bounds_rejected_by_guard: u64,
    pub raw_score: String,
    pub guarded_score: String,
}

pub const SUITES: [&str; 3] = ["original", "extra", "all"];

fn in_suite(finding: &CheckedFinding, suite: &str) -> bool {
    suite == "all" || finding.suite == suite
}

pub fn compare_scores(findings: &[CheckedFinding]) -> Vec<CompareScore> {
    let mut out = Vec::new();
    for suite in SUITES {
        for buffer_len in PROBE_BUFFERS {
            for mode in Mode::ALL {
                for kind in [UseKind::Length, UseKind::Index] {
                    let subset: Vec<&CheckedFinding> = findings
                        .iter()
                        .filter(|f| {
                            in_suite(f, suite)
                                && f.buffer_len == buffer_len
                                && f.mode == mode
                                && f.use_kind == kind
                        })
                        .collect();
                    let count = |pred: &dyn Fn(&CheckedFinding) -> bool| subset.iter().filter(|f| pred(f)).count() as u64;
                    let cases = subset.len() as u64;
                    let raw_out_of_bounds = count(&|f| f.raw == UseOutcome::OutOfBounds);
                    let guarded_out_of_bounds = count(&|f| f.guarded == GuardedOutcome::OutOfBounds);
                    out.push(CompareScore {
                        suite,
                        buffer_len,
                        mode,
                        use_kind: kind,
                        cases,
                        raw_rejected: count(&|f| f.raw == UseOutcome::Rejected),
                        raw_in_bounds: count(&|f| f.raw == UseOutcome::InBounds),
                        raw_out_of_bounds,
                        guarded_rejected_by_mode: count(&|f| f.guarded == GuardedOutcome::RejectedByMode),
                        guarded_rejected_by_guard: count(&|f| matches!(f.guarded, GuardedOutcome::RejectedByGuard(_))),
                        guard_non_finite: count(&|f| f.guarded == GuardedOutcome::RejectedByGuard(GuardReason::NonFinite)),
                        guard_negative: count(&|f| f.guarded == GuardedOutcome::RejectedByGuard(GuardReason::Negative)),
                        guard_outside: count(&|f| f.guarded == GuardedOutcome::RejectedByGuard(GuardReason::OutsideBuffer)),
                        guarded_in_bounds: count(&|f| f.guarded == GuardedOutcome::InBounds),
                        guarded_out_of_bounds,
                        raw_oob_stopped_by_guard: count(&|f| {
                            f.raw == UseOutcome::OutOfBounds && matches!(f.guarded, GuardedOutcome::RejectedByGuard(_))
                        }),
                        raw_in_bounds_rejected_by_guard: count(&|f| {
                            f.raw == UseOutcome::InBounds && matches!(f.guarded, GuardedOutcome::RejectedByGuard(_))
                        }),
                        raw_score: format_score_256(raw_out_of_bounds, cases),
                        guarded_score: format_score_256(guarded_out_of_bounds, cases),
                    });
                }
            }
        }
    }
    out
}

/// Invariant: the guard never turns a mode rejection into a use, never
/// accepts a value the raw use found out of bounds, and never lets an
/// accepted value fail the safe access.
pub fn guard_invariants_hold(findings: &[CheckedFinding]) -> bool {
    findings.iter().all(|f| {
        let mode_consistent = (f.raw == UseOutcome::Rejected) == (f.guarded == GuardedOutcome::RejectedByMode);
        let no_oob_after_guard = f.guarded != GuardedOutcome::OutOfBounds;
        let raw_oob_stopped = f.raw != UseOutcome::OutOfBounds
            || matches!(f.guarded, GuardedOutcome::RejectedByGuard(_));
        let accepted_was_not_raw_oob = f.guarded != GuardedOutcome::InBounds || f.raw == UseOutcome::InBounds;
        mode_consistent && no_oob_after_guard && raw_oob_stopped && accepted_was_not_raw_oob
    })
}

pub fn show_value(value: Option<f64>) -> String {
    match value {
        None => "rejected".to_string(),
        Some(v) if v.is_nan() => "NaN".to_string(),
        Some(v) if v == 0.0 && v.is_sign_negative() => "-0".to_string(),
        Some(v) => format!("{v}"),
    }
}
