//! Deterministic probes. These are the source of truth for this checker.
//!
//! A probe runs one Mazie operation, then asks whether the returned number,
//! cast to `usize`, would be a valid slice length or a valid index on a
//! buffer of a given size. The slice or index is attempted inside
//! `catch_unwind`. In safe Rust an out-of-bounds access panics. That panic
//! is the bounds check refusing the access. It is not memory corruption,
//! and a case that stays in bounds is not a proof of memory safety.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use mazie_debug::DebugSession;
use mazie_runtime::{MazieError, MazieRuntime};

pub const SCORE_BUFFER_LEN: usize = 256;
pub const PROBE_BUFFERS: [usize; 2] = [64, 256];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Ieee,
    Strict,
    Mazie,
    Finite,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Ieee, Mode::Strict, Mode::Mazie, Mode::Finite];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Ieee => "ieee",
            Mode::Strict => "strict",
            Mode::Mazie => "mazie",
            Mode::Finite => "finite",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Ieee => "Without the check, IEEE",
            Mode::Strict => "With the Strict check",
            Mode::Mazie => "Mazie identity",
            Mode::Finite => "Finite Mazie",
        }
    }

    pub(crate) fn runtime(self) -> Arc<MazieRuntime> {
        match self {
            Mode::Ieee => MazieRuntime::ieee(),
            Mode::Strict => MazieRuntime::strict(),
            Mode::Mazie => MazieRuntime::mazie(),
            Mode::Finite => MazieRuntime::mazie_finite(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Div,
    Add,
}

impl Op {
    pub fn name(self) -> &'static str {
        match self {
            Op::Div => "div",
            Op::Add => "add",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub name: &'static str,
    pub class: &'static str,
    pub op: Op,
    pub left: f64,
    pub right: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseKind {
    Length,
    Index,
}

impl UseKind {
    pub fn name(self) -> &'static str {
        match self {
            UseKind::Length => "length",
            UseKind::Index => "index",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOutcome {
    Rejected,
    InBounds,
    OutOfBounds,
}

impl UseOutcome {
    pub fn name(self) -> &'static str {
        match self {
            UseOutcome::Rejected => "rejected",
            UseOutcome::InBounds => "in_bounds",
            UseOutcome::OutOfBounds => "out_of_bounds",
        }
    }
}

/// One deterministic observation.
#[derive(Clone, Debug)]
pub struct Finding {
    pub buffer_len: usize,
    pub case_name: String,
    pub class: &'static str,
    pub op: Op,
    pub left: f64,
    pub right: f64,
    pub mode: Mode,
    pub use_kind: UseKind,
    /// `None` when the runtime rejected the operation.
    pub value: Option<f64>,
    pub error: Option<String>,
    pub outcome: UseOutcome,
}

impl Finding {
    pub fn divisor_is_zero(&self) -> bool {
        self.op == Op::Div && self.right == 0.0
    }
}

fn base_cases() -> Vec<Case> {
    vec![
        Case { name: "0 / 1", class: "finite", op: Op::Div, left: 0.0, right: 1.0 },
        Case { name: "1 / 1", class: "finite", op: Op::Div, left: 1.0, right: 1.0 },
        Case { name: "63 / 1", class: "finite", op: Op::Div, left: 63.0, right: 1.0 },
        Case { name: "64 / 1", class: "finite", op: Op::Div, left: 64.0, right: 1.0 },
        Case { name: "65 / 1", class: "finite", op: Op::Div, left: 65.0, right: 1.0 },
        Case { name: "128 / 2", class: "finite", op: Op::Div, left: 128.0, right: 2.0 },
        Case { name: "32 / 0.5", class: "finite", op: Op::Div, left: 32.0, right: 0.5 },
        Case { name: "64.9 / 1", class: "fraction", op: Op::Div, left: 64.9, right: 1.0 },
        Case { name: "63.9 / 1", class: "fraction", op: Op::Div, left: 63.9, right: 1.0 },
        Case { name: "-1 / 1", class: "negative", op: Op::Div, left: -1.0, right: 1.0 },
        Case { name: "-64 / 1", class: "negative", op: Op::Div, left: -64.0, right: 1.0 },
        Case { name: "1 / 0", class: "div0", op: Op::Div, left: 1.0, right: 0.0 },
        Case { name: "1 / -0", class: "div0", op: Op::Div, left: 1.0, right: -0.0 },
        Case { name: "6 / 0", class: "div0", op: Op::Div, left: 6.0, right: 0.0 },
        Case { name: "63 / 0", class: "div0", op: Op::Div, left: 63.0, right: 0.0 },
        Case { name: "64 / 0", class: "div0", op: Op::Div, left: 64.0, right: 0.0 },
        Case { name: "64 / -0", class: "div0", op: Op::Div, left: 64.0, right: -0.0 },
        Case { name: "65 / 0", class: "div0", op: Op::Div, left: 65.0, right: 0.0 },
        Case { name: "128 / 0", class: "div0", op: Op::Div, left: 128.0, right: 0.0 },
        Case { name: "-64 / 0", class: "div0", op: Op::Div, left: -64.0, right: 0.0 },
        Case { name: "-64 / -0", class: "div0", op: Op::Div, left: -64.0, right: -0.0 },
        Case { name: "0 / 0", class: "div0", op: Op::Div, left: 0.0, right: 0.0 },
        Case { name: "0 / -0", class: "div0", op: Op::Div, left: 0.0, right: -0.0 },
        Case { name: "inf / 1", class: "nonfinite", op: Op::Div, left: f64::INFINITY, right: 1.0 },
        Case { name: "-inf / 1", class: "nonfinite", op: Op::Div, left: f64::NEG_INFINITY, right: 1.0 },
        Case { name: "nan / 1", class: "nonfinite", op: Op::Div, left: f64::NAN, right: 1.0 },
        Case { name: "1 / inf", class: "nonfinite", op: Op::Div, left: 1.0, right: f64::INFINITY },
        Case { name: "1 / nan", class: "nonfinite", op: Op::Div, left: 1.0, right: f64::NAN },
        Case { name: "inf / 0", class: "nonfinite", op: Op::Div, left: f64::INFINITY, right: 0.0 },
        Case { name: "nan / 0", class: "nonfinite", op: Op::Div, left: f64::NAN, right: 0.0 },
        Case { name: "max / 0.5", class: "overflow", op: Op::Div, left: f64::MAX, right: 0.5 },
        Case { name: "-max / 0.5", class: "overflow", op: Op::Div, left: -f64::MAX, right: 0.5 },
        Case { name: "max / min_positive", class: "overflow", op: Op::Div, left: f64::MAX, right: f64::MIN_POSITIVE },
        Case { name: "0 + 0", class: "add", op: Op::Add, left: 0.0, right: 0.0 },
        Case { name: "31 + 32", class: "add", op: Op::Add, left: 31.0, right: 32.0 },
        Case { name: "32 + 32", class: "add", op: Op::Add, left: 32.0, right: 32.0 },
        Case { name: "32 + 33", class: "add", op: Op::Add, left: 32.0, right: 33.0 },
        Case { name: "-1 + 0", class: "add", op: Op::Add, left: -1.0, right: 0.0 },
        Case { name: "max + max", class: "add-overflow", op: Op::Add, left: f64::MAX, right: f64::MAX },
        Case { name: "inf + 1", class: "add-nonfinite", op: Op::Add, left: f64::INFINITY, right: 1.0 },
        Case { name: "nan + 1", class: "add-nonfinite", op: Op::Add, left: f64::NAN, right: 1.0 },
        Case { name: "-inf + 1", class: "add-nonfinite", op: Op::Add, left: f64::NEG_INFINITY, right: 1.0 },
    ]
}

/// The 42 cases from the debugger's memory_safety_cases.rs, plus six
/// boundary cases for this buffer: one below the length, the exact length,
/// and one above the length, each as ordinary division and as division by
/// zero. That is 48 cases, the same set buffer_checks.rs uses.
pub fn cases_for_buffer(buffer_len: usize) -> Vec<Case> {
    let mut cases = base_cases();
    let below = (buffer_len - 1) as f64;
    let exact = buffer_len as f64;
    let above = (buffer_len + 1) as f64;
    let boundary = [
        ("below_len / 1", "buffer-boundary", below, 1.0),
        ("below_len / 0", "buffer-boundary-div0", below, 0.0),
        ("exact_len / 1", "buffer-boundary", exact, 1.0),
        ("exact_len / 0", "buffer-boundary-div0", exact, 0.0),
        ("above_len / 1", "buffer-boundary", above, 1.0),
        ("above_len / 0", "buffer-boundary-div0", above, 0.0),
    ];
    for (name, class, left, right) in boundary {
        cases.push(Case { name, class, op: Op::Div, left, right });
    }
    cases
}

/// Hide panic messages from the expected out-of-bounds panics that the
/// probes catch, but keep the normal message for real failures in tests.
pub(crate) fn silence_expected_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let message = info
                .payload()
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| info.payload().downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            let expected = message.contains("out of bounds")
                || message.contains("range end index")
                || message.contains("slice index starts");
            if !expected {
                previous(info);
            }
        }));
    });
}

pub(crate) fn eval(session: &DebugSession, case: Case) -> Result<f64, MazieError> {
    let left = session.n(case.left);
    let right = session.n(case.right);
    let result = match case.op {
        Op::Div => session.div(left, right),
        Op::Add => session.add(left, right),
    };
    result.map(|value| value.unwrap())
}

fn length_ok(buffer: &[u8], count: usize) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let _ = &buffer[..count];
    }))
    .is_ok()
}

fn index_ok(buffer: &[u8], index: usize) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let _ = buffer[index];
    }))
    .is_ok()
}

pub(crate) fn classify(result: &Result<f64, MazieError>, buffer: &[u8], kind: UseKind) -> UseOutcome {
    match result {
        Err(_) => UseOutcome::Rejected,
        Ok(value) => {
            let converted = *value as usize;
            let ok = match kind {
                UseKind::Length => length_ok(buffer, converted),
                UseKind::Index => index_ok(buffer, converted),
            };
            if ok {
                UseOutcome::InBounds
            } else {
                UseOutcome::OutOfBounds
            }
        }
    }
}

pub(crate) fn error_text(error: &MazieError) -> String {
    format!("{error:?}")
}

/// Run every mode, both uses, on one buffer. Each operation goes through
/// the debugger's `DebugSession`, so the same calls are traced.
pub fn probe_buffer(buffer_len: usize) -> Vec<Finding> {
    silence_expected_panics();
    let buffer = vec![0_u8; buffer_len];
    let cases = cases_for_buffer(buffer_len);
    let mut findings = Vec::new();
    for mode in Mode::ALL {
        let session = DebugSession::new(mode.runtime());
        for case in &cases {
            let result = eval(&session, *case);
            for kind in [UseKind::Length, UseKind::Index] {
                let outcome = classify(&result, &buffer, kind);
                let (value, error) = match &result {
                    Ok(value) => (Some(*value), None),
                    Err(error) => (None, Some(error_text(error))),
                };
                findings.push(Finding {
                    buffer_len,
                    case_name: case.name.to_string(),
                    class: case.class,
                    op: case.op,
                    left: case.left,
                    right: case.right,
                    mode,
                    use_kind: kind,
                    value,
                    error,
                    outcome,
                });
            }
        }
        // The debugger recorded the calls. Reading the trace confirms the
        // session saw them; the probe verdict does not depend on the trace.
        let _traced = session.snapshot().len();
    }
    findings
}

pub fn probe_all() -> Vec<Finding> {
    let mut findings = Vec::new();
    for buffer_len in PROBE_BUFFERS {
        findings.extend(probe_buffer(buffer_len));
    }
    findings
}

#[derive(Clone, Debug)]
pub struct Score {
    pub buffer_len: usize,
    pub mode: Mode,
    pub use_kind: UseKind,
    pub out_of_bounds: u64,
    pub total: u64,
    pub text: String,
}

/// Write `100 * bad / total` as a decimal string of exactly 256 bytes.
pub fn format_score_256(bad: u64, total: u64) -> String {
    let mut buf = [0_u8; SCORE_BUFFER_LEN];
    let (whole, mut remainder, denominator) = if total == 0 {
        (0_u64, 0_u64, 1_u64)
    } else {
        let numerator = bad.saturating_mul(100);
        (numerator / total, numerator % total, total)
    };
    let whole_text = whole.to_string();
    let mut len = 0;
    for b in whole_text.bytes() {
        buf[len] = b;
        len += 1;
    }
    buf[len] = b'.';
    len += 1;
    while len < SCORE_BUFFER_LEN {
        remainder *= 10;
        let digit = (remainder / denominator) as u8;
        buf[len] = b'0' + digit;
        len += 1;
        remainder %= denominator;
    }
    String::from_utf8(buf[..len].to_vec()).unwrap()
}

pub fn score_string_ok(text: &str) -> bool {
    if text.len() != SCORE_BUFFER_LEN {
        return false;
    }
    let mut dots = 0;
    for b in text.bytes() {
        if b == b'.' {
            dots += 1;
        } else if !b.is_ascii_digit() {
            return false;
        }
    }
    if dots != 1 {
        return false;
    }
    match text.parse::<f64>() {
        Ok(value) => (0.0..=100.0).contains(&value),
        Err(_) => false,
    }
}

pub fn scores(findings: &[Finding]) -> Vec<Score> {
    let mut out = Vec::new();
    for buffer_len in PROBE_BUFFERS {
        for mode in Mode::ALL {
            for kind in [UseKind::Length, UseKind::Index] {
                let subset: Vec<&Finding> = findings
                    .iter()
                    .filter(|f| f.buffer_len == buffer_len && f.mode == mode && f.use_kind == kind)
                    .collect();
                let total = subset.len() as u64;
                let bad = subset
                    .iter()
                    .filter(|f| f.outcome == UseOutcome::OutOfBounds)
                    .count() as u64;
                out.push(Score {
                    buffer_len,
                    mode,
                    use_kind: kind,
                    out_of_bounds: bad,
                    total,
                    text: format_score_256(bad, total),
                });
            }
        }
    }
    out
}
