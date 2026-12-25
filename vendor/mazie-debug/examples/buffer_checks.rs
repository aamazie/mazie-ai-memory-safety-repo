//! Check slice-length and index bounds on each probe buffer, and check
//! that every assessment string fills the 256-byte score buffer.
//!
//! This still does not prove memory safety. Mazie Math Runtime Mode is safe
//! Rust and does not index memory. A panic from an out-of-bounds slice or
//! index is safe Rust refusing the access. It is not memory corruption.
//!
//! The probe buffers are 64 bytes and 256 bytes.
//! The score buffer is the 256-byte decimal string used for each assessment.
//!
//! Place this file at:
//! crates/mazie-debug/examples/buffer_checks.rs
//!
//! Run from the repository root:
//! cargo run -p mazie-debug --example buffer_checks

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use mazie_runtime::{MazieError, MazieRuntime};

const SCORE_BUFFER_LEN: usize = 256;
const PROBE_BUFFERS: [usize; 2] = [64, 256];

#[derive(Clone, Copy)]
enum Op {
    Div,
    Add,
}

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    class: &'static str,
    op: Op,
    left: f64,
    right: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UseOutcome {
    Rejected,
    InBounds,
    OutOfBounds,
}

fn div_value(runtime: &Arc<MazieRuntime>, left: f64, right: f64) -> Result<f64, MazieError> {
    runtime
        .div(runtime.n(left), runtime.n(right))
        .map(|value| value.unwrap())
}

fn add_value(runtime: &Arc<MazieRuntime>, left: f64, right: f64) -> Result<f64, MazieError> {
    runtime
        .add(runtime.n(left), runtime.n(right))
        .map(|value| value.unwrap())
}

fn eval(runtime: &Arc<MazieRuntime>, case: Case) -> Result<f64, MazieError> {
    match case.op {
        Op::Div => div_value(runtime, case.left, case.right),
        Op::Add => add_value(runtime, case.left, case.right),
    }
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

fn classify_length(result: &Result<f64, MazieError>, buffer: &[u8]) -> UseOutcome {
    match result {
        Err(_) => UseOutcome::Rejected,
        Ok(value) => {
            if length_ok(buffer, *value as usize) {
                UseOutcome::InBounds
            } else {
                UseOutcome::OutOfBounds
            }
        }
    }
}

fn classify_index(result: &Result<f64, MazieError>, buffer: &[u8]) -> UseOutcome {
    match result {
        Err(_) => UseOutcome::Rejected,
        Ok(value) => {
            if index_ok(buffer, *value as usize) {
                UseOutcome::InBounds
            } else {
                UseOutcome::OutOfBounds
            }
        }
    }
}

fn label(outcome: UseOutcome) -> &'static str {
    match outcome {
        UseOutcome::Rejected => "rejected",
        UseOutcome::InBounds => "in_bounds",
        UseOutcome::OutOfBounds => "out_of_bounds",
    }
}

fn is_bad(outcome: UseOutcome) -> bool {
    outcome == UseOutcome::OutOfBounds
}

fn format_score_256(bad: u64, total: u64) -> String {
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

fn score_buffer_ok(score: &str) -> bool {
    if score.len() != SCORE_BUFFER_LEN {
        return false;
    }
    let mut dots = 0;
    for b in score.bytes() {
        if b == b'.' {
            dots += 1;
        } else if !b.is_ascii_digit() {
            return false;
        }
    }
    if dots != 1 {
        return false;
    }
    let Some((whole, frac)) = score.split_once('.') else {
        return false;
    };
    if whole.is_empty() || frac.is_empty() {
        return false;
    }
    let Ok(whole_value) = whole.parse::<u64>() else {
        return false;
    };
    whole_value < 100 || (whole_value == 100 && frac.bytes().all(|b| b == b'0'))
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

struct NamedCase {
    name: String,
    class: &'static str,
    op: Op,
    left: f64,
    right: f64,
}

fn cases_for(buffer_len: usize) -> Vec<NamedCase> {
    let mut cases: Vec<NamedCase> = base_cases()
        .into_iter()
        .map(|case| NamedCase {
            name: case.name.to_string(),
            class: case.class,
            op: case.op,
            left: case.left,
            right: case.right,
        })
        .collect();

    let below = (buffer_len - 1) as f64;
    let exact = buffer_len as f64;
    let above = (buffer_len + 1) as f64;
    for (label, value) in [("below", below), ("exact", exact), ("above", above)] {
        cases.push(NamedCase {
            name: format!("{label}_len / 1"),
            class: "buffer-boundary",
            op: Op::Div,
            left: value,
            right: 1.0,
        });
        cases.push(NamedCase {
            name: format!("{label}_len / 0"),
            class: "buffer-boundary-div0",
            op: Op::Div,
            left: value,
            right: 0.0,
        });
    }
    cases
}

struct Tally {
    ieee_len: u64,
    strict_len: u64,
    mazie_len: u64,
    finite_len: u64,
    ieee_idx: u64,
    strict_idx: u64,
    mazie_idx: u64,
    finite_idx: u64,
}

fn main() {
    std::panic::set_hook(Box::new(|_| {}));

    let ieee = MazieRuntime::ieee();
    let strict = MazieRuntime::strict();
    let mazie = MazieRuntime::mazie();
    let finite = MazieRuntime::mazie_finite();

    println!("This probe observes safe Rust bounds checks. It does not prove memory safety.");

    let mut score_checks_passed = 0_u64;
    let mut score_checks_failed = 0_u64;

    for buffer_len in PROBE_BUFFERS {
        let buffer = vec![0_u8; buffer_len];
        let cases = cases_for(buffer_len);
        let mut tally = Tally {
            ieee_len: 0,
            strict_len: 0,
            mazie_len: 0,
            finite_len: 0,
            ieee_idx: 0,
            strict_idx: 0,
            mazie_idx: 0,
            finite_idx: 0,
        };

        println!();
        println!("probe_buffer_len={buffer_len}");
        println!("case | class | length: ieee strict mazie finite | index: ieee strict mazie finite");

        for case in &cases {
            let as_case = Case {
                name: "",
                class: case.class,
                op: case.op,
                left: case.left,
                right: case.right,
            };
            let ieee_r = eval(&ieee, as_case);
            let strict_r = eval(&strict, as_case);
            let mazie_r = eval(&mazie, as_case);
            let finite_r = eval(&finite, as_case);

            let ieee_len = classify_length(&ieee_r, &buffer);
            let strict_len = classify_length(&strict_r, &buffer);
            let mazie_len = classify_length(&mazie_r, &buffer);
            let finite_len = classify_length(&finite_r, &buffer);

            let ieee_idx = classify_index(&ieee_r, &buffer);
            let strict_idx = classify_index(&strict_r, &buffer);
            let mazie_idx = classify_index(&mazie_r, &buffer);
            let finite_idx = classify_index(&finite_r, &buffer);

            if is_bad(ieee_len) { tally.ieee_len += 1; }
            if is_bad(strict_len) { tally.strict_len += 1; }
            if is_bad(mazie_len) { tally.mazie_len += 1; }
            if is_bad(finite_len) { tally.finite_len += 1; }
            if is_bad(ieee_idx) { tally.ieee_idx += 1; }
            if is_bad(strict_idx) { tally.strict_idx += 1; }
            if is_bad(mazie_idx) { tally.mazie_idx += 1; }
            if is_bad(finite_idx) { tally.finite_idx += 1; }

            println!(
                "{} | {} | {} {} {} {} | {} {} {} {}",
                case.name,
                case.class,
                label(ieee_len),
                label(strict_len),
                label(mazie_len),
                label(finite_len),
                label(ieee_idx),
                label(strict_idx),
                label(mazie_idx),
                label(finite_idx),
            );
        }

        let total = cases.len() as u64;
        let scores = [
            ("length_without_check_assessment", format_score_256(tally.ieee_len, total)),
            ("length_with_strict_check_assessment", format_score_256(tally.strict_len, total)),
            ("length_mazie_identity_assessment", format_score_256(tally.mazie_len, total)),
            ("length_finite_mazie_assessment", format_score_256(tally.finite_len, total)),
            ("index_without_check_assessment", format_score_256(tally.ieee_idx, total)),
            ("index_with_strict_check_assessment", format_score_256(tally.strict_idx, total)),
            ("index_mazie_identity_assessment", format_score_256(tally.mazie_idx, total)),
            ("index_finite_mazie_assessment", format_score_256(tally.finite_idx, total)),
            (
                "length_strict_improvement_points",
                format_score_256(tally.ieee_len.saturating_sub(tally.strict_len), total),
            ),
            (
                "index_strict_improvement_points",
                format_score_256(tally.ieee_idx.saturating_sub(tally.strict_idx), total),
            ),
        ];

        println!("cases={total}");
        println!("length_without_check_out_of_bounds={}", tally.ieee_len);
        println!("length_with_strict_check_out_of_bounds={}", tally.strict_len);
        println!("length_mazie_identity_out_of_bounds={}", tally.mazie_len);
        println!("length_finite_mazie_out_of_bounds={}", tally.finite_len);
        println!("index_without_check_out_of_bounds={}", tally.ieee_idx);
        println!("index_with_strict_check_out_of_bounds={}", tally.strict_idx);
        println!("index_mazie_identity_out_of_bounds={}", tally.mazie_idx);
        println!("index_finite_mazie_out_of_bounds={}", tally.finite_idx);

        for (name, score) in scores {
            let ok = score_buffer_ok(&score);
            if ok {
                score_checks_passed += 1;
            } else {
                score_checks_failed += 1;
            }
            println!("{name}={score}");
            println!(
                "score_buffer_check name={name} bytes={} ok={ok}",
                score.len()
            );
        }
    }

    println!();
    println!("score_buffer_len={SCORE_BUFFER_LEN}");
    println!("score_buffer_checks_passed={score_checks_passed}");
    println!("score_buffer_checks_failed={score_checks_failed}");
}
