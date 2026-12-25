//! Compare buffer-index outcomes with and without a division-by-zero check.
//!
//! This does not prove memory safety. The runtime is safe Rust and does not
//! index memory. The probe asks a narrower question: if a division result is
//! cast to `usize` and used as a slice length on a 64-byte buffer, does the
//! caller get an error first, an in-bounds length, or a length that would
//! panic?
//!
//! "Without" uses IEEE mode, which does not reject division by zero.
//! "With" uses Strict mode, which returns DivisionByZero.
//! Mazie identity mode is reported separately, because it returns the
//! numerator instead of rejecting a zero divisor.
//!
//! Scores are out of 100. Lower is better. Each score is written into a
//! 256-byte buffer with as many decimal places as fit.
//!
//! Run from the repository root:
//! cargo run -p mazie-debug --example memory_assessment

use std::sync::Arc;

use mazie_runtime::{MazieError, MazieRuntime};

const BUFFER_LEN: usize = 64;

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    numerator: f64,
    divisor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IndexOutcome {
    Rejected,
    InBounds,
    OutOfBounds,
}

fn classify(result: Result<f64, MazieError>, buffer_len: usize) -> IndexOutcome {
    match result {
        Err(_) => IndexOutcome::Rejected,
        Ok(value) => {
            let count = value as usize;
            if count <= buffer_len {
                IndexOutcome::InBounds
            } else {
                IndexOutcome::OutOfBounds
            }
        }
    }
}

fn div_value(runtime: &Arc<MazieRuntime>, numerator: f64, divisor: f64) -> Result<f64, MazieError> {
    runtime
        .div(runtime.n(numerator), runtime.n(divisor))
        .map(|value| value.unwrap())
}

fn label(outcome: IndexOutcome) -> &'static str {
    match outcome {
        IndexOutcome::Rejected => "rejected",
        IndexOutcome::InBounds => "in_bounds",
        IndexOutcome::OutOfBounds => "out_of_bounds",
    }
}

/// A case is a bad continuation when the division was accepted and the
/// converted length is outside the buffer. A rejected call is not bad.
/// An in-bounds length is not an out-of-bounds access, even if the
/// arithmetic result is not a meaningful record count.
fn is_bad(outcome: IndexOutcome) -> bool {
    outcome == IndexOutcome::OutOfBounds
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

fn main() {
    let cases = [
        Case { name: "64 / 1", numerator: 64.0, divisor: 1.0 },
        Case { name: "64 / 0", numerator: 64.0, divisor: 0.0 },
        Case { name: "64 / -0", numerator: 64.0, divisor: -0.0 },
        Case { name: "-64 / 0", numerator: -64.0, divisor: 0.0 },
        Case { name: "0 / 0", numerator: 0.0, divisor: 0.0 },
        Case { name: "6 / 0", numerator: 6.0, divisor: 0.0 },
        Case { name: "65 / 0", numerator: 65.0, divisor: 0.0 },
        Case { name: "128 / 0", numerator: 128.0, divisor: 0.0 },
    ];

    let ieee = MazieRuntime::ieee();
    let strict = MazieRuntime::strict();
    let mazie = MazieRuntime::mazie();
    let finite = MazieRuntime::mazie_finite();

    let mut without_bad = 0_u64;
    let mut strict_bad = 0_u64;
    let mut mazie_bad = 0_u64;
    let mut finite_bad = 0_u64;

    println!("buffer_len={BUFFER_LEN}");
    println!("case | without_ieee | with_strict | mazie_identity | finite_mazie");

    for case in cases {
        let without = classify(div_value(&ieee, case.numerator, case.divisor), BUFFER_LEN);
        let with_strict = classify(div_value(&strict, case.numerator, case.divisor), BUFFER_LEN);
        let identity = classify(div_value(&mazie, case.numerator, case.divisor), BUFFER_LEN);
        let finite_outcome = classify(div_value(&finite, case.numerator, case.divisor), BUFFER_LEN);

        if is_bad(without) {
            without_bad += 1;
        }
        if is_bad(with_strict) {
            strict_bad += 1;
        }
        if is_bad(identity) {
            mazie_bad += 1;
        }
        if is_bad(finite_outcome) {
            finite_bad += 1;
        }

        println!(
            "{} | {} | {} | {} | {}",
            case.name,
            label(without),
            label(with_strict),
            label(identity),
            label(finite_outcome)
        );
    }

    let total = cases.len() as u64;
    let without_score = format_score_256(without_bad, total);
    let strict_score = format_score_256(strict_bad, total);
    let mazie_score = format_score_256(mazie_bad, total);
    let finite_score = format_score_256(finite_bad, total);

    println!("cases={total}");
    println!("without_check_out_of_bounds={without_bad}");
    println!("with_strict_check_out_of_bounds={strict_bad}");
    println!("mazie_identity_out_of_bounds={mazie_bad}");
    println!("finite_mazie_out_of_bounds={finite_bad}");
    println!("without_check_assessment={without_score}");
    println!("with_strict_check_assessment={strict_score}");
    println!("mazie_identity_assessment={mazie_score}");
    println!("finite_mazie_assessment={finite_score}");

    // Improvement is the drop in the out-of-bounds rate, in points out of 100.
    // It is not printed as a claim that memory corruption was prevented.
    let improvement_bad_drop = without_bad.saturating_sub(strict_bad);
    println!(
        "strict_improvement_points={}",
        format_score_256(improvement_bad_drop, total)
    );
}
