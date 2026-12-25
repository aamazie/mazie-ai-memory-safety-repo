//! Broader probe of whether a runtime result, used as a buffer length or
//! as a buffer index, stays inside a 64-byte buffer.
//!
//! This still does not prove memory safety. Mazie Math Runtime Mode is safe
//! Rust and does not index memory. The probe asks whether a caller that
//! converts the result to `usize` and then slices or indexes a buffer would
//! be rejected first, stay in bounds, or hit the bounds check and panic.
//!
//! A panic here is safe Rust refusing the access. It is not evidence that
//! memory was corrupted, and a rejected or in-bounds result is not a proof
//! that every later use of that number is safe.
//!
//! "Without" uses IEEE mode. "With" uses Strict mode.
//! Mazie identity and Finite Mazie are reported separately.
//!
//! Scores are out of 100. Lower is better. Each score is written into a
//! 256-byte buffer with as many decimal places as fit.
//!
//! Place this file at:
//! crates/mazie-debug/examples/memory_safety_cases.rs
//!
//! Run from the repository root:
//! cargo run -p mazie-debug --example memory_safety_cases

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use mazie_runtime::{MazieError, MazieRuntime};

const BUFFER_LEN: usize = 64;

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
            let value = *value;
            if length_ok(buffer, value as usize) {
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
            let value = *value;
            if index_ok(buffer, value as usize) {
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
    let mut buf = [0_u8; 256];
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

    while len < 256 {
        remainder *= 10;
        let digit = (remainder / denominator) as u8;
        buf[len] = b'0' + digit;
        len += 1;
        remainder %= denominator;
    }

    String::from_utf8(buf[..len].to_vec()).unwrap()
}

fn cases() -> Vec<Case> {
    vec![
        // Ordinary finite division, including the length and index boundaries.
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

        // Division by positive and negative zero.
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

        // Non-finite inputs.
        Case { name: "inf / 1", class: "nonfinite", op: Op::Div, left: f64::INFINITY, right: 1.0 },
        Case { name: "-inf / 1", class: "nonfinite", op: Op::Div, left: f64::NEG_INFINITY, right: 1.0 },
        Case { name: "nan / 1", class: "nonfinite", op: Op::Div, left: f64::NAN, right: 1.0 },
        Case { name: "1 / inf", class: "nonfinite", op: Op::Div, left: 1.0, right: f64::INFINITY },
        Case { name: "1 / nan", class: "nonfinite", op: Op::Div, left: 1.0, right: f64::NAN },
        Case { name: "inf / 0", class: "nonfinite", op: Op::Div, left: f64::INFINITY, right: 0.0 },
        Case { name: "nan / 0", class: "nonfinite", op: Op::Div, left: f64::NAN, right: 0.0 },

        // Finite inputs whose quotient overflows to infinity.
        Case { name: "max / 0.5", class: "overflow", op: Op::Div, left: f64::MAX, right: 0.5 },
        Case { name: "-max / 0.5", class: "overflow", op: Op::Div, left: -f64::MAX, right: 0.5 },
        Case { name: "max / min_positive", class: "overflow", op: Op::Div, left: f64::MAX, right: f64::MIN_POSITIVE },

        // Addition, including overflow and the same boundaries.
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
    // Keep the expected bounds-check panics from printing.
    std::panic::set_hook(Box::new(|_| {}));

    let buffer = [0_u8; BUFFER_LEN];
    let ieee = MazieRuntime::ieee();
    let strict = MazieRuntime::strict();
    let mazie = MazieRuntime::mazie();
    let finite = MazieRuntime::mazie_finite();
    let cases = cases();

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

    println!("buffer_len={BUFFER_LEN}");
    println!("This probe observes safe Rust bounds checks. It does not prove memory safety.");
    println!("case | class | length: ieee strict mazie finite | index: ieee strict mazie finite");

    for case in &cases {
        let ieee_r = eval(&ieee, *case);
        let strict_r = eval(&strict, *case);
        let mazie_r = eval(&mazie, *case);
        let finite_r = eval(&finite, *case);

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
    println!("cases={total}");
    println!("length_without_check_out_of_bounds={}", tally.ieee_len);
    println!("length_with_strict_check_out_of_bounds={}", tally.strict_len);
    println!("length_mazie_identity_out_of_bounds={}", tally.mazie_len);
    println!("length_finite_mazie_out_of_bounds={}", tally.finite_len);
    println!("index_without_check_out_of_bounds={}", tally.ieee_idx);
    println!("index_with_strict_check_out_of_bounds={}", tally.strict_idx);
    println!("index_mazie_identity_out_of_bounds={}", tally.mazie_idx);
    println!("index_finite_mazie_out_of_bounds={}", tally.finite_idx);

    println!("length_without_check_assessment={}", format_score_256(tally.ieee_len, total));
    println!("length_with_strict_check_assessment={}", format_score_256(tally.strict_len, total));
    println!("length_mazie_identity_assessment={}", format_score_256(tally.mazie_len, total));
    println!("length_finite_mazie_assessment={}", format_score_256(tally.finite_len, total));
    println!("index_without_check_assessment={}", format_score_256(tally.ieee_idx, total));
    println!("index_with_strict_check_assessment={}", format_score_256(tally.strict_idx, total));
    println!("index_mazie_identity_assessment={}", format_score_256(tally.mazie_idx, total));
    println!("index_finite_mazie_assessment={}", format_score_256(tally.finite_idx, total));

    let length_drop = tally.ieee_len.saturating_sub(tally.strict_len);
    let index_drop = tally.ieee_idx.saturating_sub(tally.strict_idx);
    println!("length_strict_improvement_points={}", format_score_256(length_drop, total));
    println!("index_strict_improvement_points={}", format_score_256(index_drop, total));
}
