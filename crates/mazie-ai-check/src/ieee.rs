//! IEEE-754 behavior that can turn into a bad length or index.
//!
//! IEEE-754 arithmetic does not fail on its own. Division by zero gives
//! an infinity or a NaN, overflow gives an infinity, and NaN compares
//! false with everything, including itself. The trouble starts when such
//! a result is converted to an integer and used as a length or index.
//! In Rust, a float-to-integer cast saturates:
//! - a negative value becomes 0
//! - NaN becomes 0
//! - -inf becomes 0
//! - +inf becomes the largest integer of the target type
//! So a bad result can turn into 0, which passes a bounds check, or into
//! a huge number, which does not.
//!
//! This module records what the raw cast does for a set of IEEE-754
//! values, and what the bounds guard decides for the same value. The
//! guard rejects non-finite and negative values before any cast.
//!
//! This describes Rust's saturating cast. C leaves an out-of-range
//! float-to-integer conversion undefined instead; the C helpers in `c/`
//! check before converting for that reason.

use crate::guard::{check_use, GuardDecision};
use crate::probe::UseKind;

#[derive(Clone, Debug)]
pub struct IeeeCase {
    pub name: &'static str,
    pub value: f64,
    pub raw_cast: usize,
    pub length_guard: GuardDecision,
    pub index_guard: GuardDecision,
    /// What the safe Rust access did with the raw cast, as a length.
    pub raw_length_in_bounds: bool,
    /// What the safe Rust access did with the raw cast, as an index.
    pub raw_index_in_bounds: bool,
}

pub fn ieee_values() -> Vec<(&'static str, f64)> {
    vec![
        ("0.0", 0.0),
        ("-0.0", -0.0),
        ("1.0", 1.0),
        ("63.0", 63.0),
        ("63.9", 63.9),
        ("64.0", 64.0),
        ("64.9", 64.9),
        ("65.0", 65.0),
        ("-0.5", -0.5),
        ("-1.0", -1.0),
        ("1.0 / 0.0 = +inf", 1.0 / 0.0),
        ("-1.0 / 0.0 = -inf", -1.0 / 0.0),
        ("1.0 / -0.0 = -inf", 1.0 / -0.0),
        ("0.0 / 0.0 = NaN", 0.0 / 0.0),
        ("inf / inf = NaN", f64::INFINITY / f64::INFINITY),
        ("inf - inf = NaN", f64::INFINITY + f64::NEG_INFINITY),
        ("sqrt(-1) = NaN", (-1.0_f64).sqrt()),
        ("overflow: max * 2 = +inf", f64::MAX * 2.0),
        ("overflow: -max * 2 = -inf", -f64::MAX * 2.0),
        ("2^64", 18446744073709551616.0),
        ("max finite", f64::MAX),
        ("min positive subnormal", f64::from_bits(1)),
    ]
}

pub fn run_ieee(buffer_len: usize) -> Vec<IeeeCase> {
    crate::probe::silence_expected_panics();
    let buffer = vec![0_u8; buffer_len];
    ieee_values()
        .into_iter()
        .map(|(name, value)| {
            let raw_cast = value as usize;
            let raw_length_in_bounds = std::panic::catch_unwind(|| {
                let _ = &buffer[..raw_cast];
            })
            .is_ok();
            let raw_index_in_bounds = std::panic::catch_unwind(|| {
                let _ = buffer[raw_cast];
            })
            .is_ok();
            IeeeCase {
                name,
                value,
                raw_cast,
                length_guard: check_use(value, buffer_len, UseKind::Length),
                index_guard: check_use(value, buffer_len, UseKind::Index),
                raw_length_in_bounds,
                raw_index_in_bounds,
            }
        })
        .collect()
}

pub fn render_ieee(buffer_len: usize) -> String {
    let mut out = String::new();
    out.push_str(&format!("-- IEEE-754 values on a {buffer_len}-byte buffer --\n"));
    out.push_str("value | bits_sign | raw_cast_to_usize | raw_length | raw_index | guard_length | guard_index\n");
    for c in run_ieee(buffer_len) {
        let sign = if c.value.is_sign_negative() { "negative" } else { "positive" };
        let cast = if c.raw_cast == usize::MAX { "usize::MAX".to_string() } else { c.raw_cast.to_string() };
        out.push_str(&format!(
            "{} | {} | {} | {} | {} | {} | {}\n",
            c.name,
            sign,
            cast,
            if c.raw_length_in_bounds { "in_bounds" } else { "out_of_bounds" },
            if c.raw_index_in_bounds { "in_bounds" } else { "out_of_bounds" },
            c.length_guard.name(),
            c.index_guard.name()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::GuardReason;

    #[test]
    fn ieee_division_by_zero_and_overflow_produce_infinities_and_nan() {
        assert_eq!(1.0_f64 / 0.0, f64::INFINITY);
        assert_eq!(-1.0_f64 / 0.0, f64::NEG_INFINITY);
        assert_eq!(1.0_f64 / -0.0, f64::NEG_INFINITY);
        assert!((0.0_f64 / 0.0).is_nan());
        assert_eq!(f64::MAX * 2.0, f64::INFINITY);
    }

    #[test]
    fn nan_compares_false_with_everything_including_itself() {
        let nan = f64::NAN;
        assert!(nan != nan);
        assert!(!(nan < 0.0));
        assert!(!(nan > 0.0));
        assert!(!(nan == 0.0));
        assert!(!(nan >= 64.0));
        // A bounds test written as "if value >= len { reject }" does not
        // reject NaN, because every comparison with NaN is false.
        // The guard checks is_finite first, so it does reject NaN.
        assert_eq!(check_use(nan, 64, UseKind::Index), GuardDecision::Reject(GuardReason::NonFinite));
    }

    #[test]
    fn signed_zero_compares_equal_but_divides_to_opposite_infinities() {
        assert!(0.0_f64 == -0.0_f64);
        assert!((-0.0_f64).is_sign_negative());
        assert_eq!(1.0_f64 / 0.0_f64, f64::INFINITY);
        assert_eq!(1.0_f64 / -0.0_f64, f64::NEG_INFINITY);
        assert_eq!(check_use(-0.0, 64, UseKind::Index), GuardDecision::Accept { converted: 0 });
    }

    #[test]
    fn rust_float_to_usize_cast_saturates() {
        assert_eq!((-1.0_f64) as usize, 0);
        assert_eq!(f64::NAN as usize, 0);
        assert_eq!(f64::NEG_INFINITY as usize, 0);
        assert_eq!(f64::INFINITY as usize, usize::MAX);
    }

    #[test]
    fn raw_cast_lets_negative_nan_and_negative_infinity_pass_as_index_zero() {
        for c in run_ieee(64) {
            if ["-1.0", "0.0 / 0.0 = NaN", "-1.0 / 0.0 = -inf"].contains(&c.name) {
                assert_eq!(c.raw_cast, 0, "{}", c.name);
                assert!(c.raw_index_in_bounds, "{}", c.name);
                assert!(matches!(c.index_guard, GuardDecision::Reject(_)), "{}", c.name);
                assert!(matches!(c.length_guard, GuardDecision::Reject(_)), "{}", c.name);
            }
        }
    }

    #[test]
    fn guard_rejects_every_non_finite_and_negative_ieee_value() {
        for len in [64_usize, 256] {
            for c in run_ieee(len) {
                if !c.value.is_finite() {
                    assert_eq!(c.length_guard, GuardDecision::Reject(GuardReason::NonFinite), "{}", c.name);
                    assert_eq!(c.index_guard, GuardDecision::Reject(GuardReason::NonFinite), "{}", c.name);
                } else if c.value < 0.0 {
                    assert_eq!(c.length_guard, GuardDecision::Reject(GuardReason::Negative), "{}", c.name);
                    assert_eq!(c.index_guard, GuardDecision::Reject(GuardReason::Negative), "{}", c.name);
                }
            }
        }
    }
}
