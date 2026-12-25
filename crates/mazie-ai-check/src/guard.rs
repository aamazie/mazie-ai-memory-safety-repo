//! Deterministic bounds guard for using a returned number as a buffer
//! length or as a buffer index.
//!
//! The Mazie modes decide whether an operation is allowed. They do not
//! decide whether the number that comes back fits the buffer it will be
//! used on. This guard makes that decision at the point of use, before the
//! number is cast to `usize` and before the buffer is touched.
//!
//! A value is rejected when:
//! - it is not finite (NaN, +inf, -inf). A NaN or -inf cast to `usize`
//!   becomes 0, and +inf becomes `usize::MAX`.
//! - it is negative. A negative float cast to `usize` becomes 0, so the
//!   bounds check would pass for a number that is not a valid length or
//!   index. Negative zero is not negative: it equals 0 and is treated as 0.
//! - it is outside the buffer. Used as a length, a value above the buffer
//!   size is outside; a length equal to the buffer size is in bounds.
//!   Used as an index, a value equal to or above the buffer size is
//!   outside.
//!
//! The comparison is on the number itself, before truncation. So 64.9 used
//! as a length on a 64-byte buffer is outside, even though `64.9 as usize`
//! is 64. A fractional value inside the limit is accepted and truncated
//! toward zero by the cast, the same way the raw probes convert it.
//!
//! After the guard accepts a value, the slice or index is still attempted
//! in safe Rust inside `catch_unwind`. If that access ever failed, the
//! result would be recorded as out of bounds after the guard. The guard
//! does not use `unsafe`.
//!
//! This guard covers one thing: using one of these numeric results as a
//! length or an index on a buffer whose size is known here. It does not
//! fix use-after-free, double free, uninitialized reads, data races,
//! `unsafe` code, or a caller that skips the guard. It is not a
//! memory-safety proof, and no AI is involved in its decision.

use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::probe::UseKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardReason {
    NonFinite,
    Negative,
    OutsideBuffer,
}

impl GuardReason {
    pub fn name(self) -> &'static str {
        match self {
            GuardReason::NonFinite => "non_finite",
            GuardReason::Negative => "negative",
            GuardReason::OutsideBuffer => "outside_buffer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardDecision {
    /// The value may be used. `converted` is the `usize` it becomes.
    Accept { converted: usize },
    Reject(GuardReason),
}

impl GuardDecision {
    pub fn name(self) -> &'static str {
        match self {
            GuardDecision::Accept { .. } => "accept",
            GuardDecision::Reject(reason) => reason.name(),
        }
    }
}

/// Decide whether `value` may be used as a length or index on a buffer of
/// `buffer_len` bytes. This does not touch any buffer.
pub fn check_use(value: f64, buffer_len: usize, kind: UseKind) -> GuardDecision {
    if !value.is_finite() {
        return GuardDecision::Reject(GuardReason::NonFinite);
    }
    if value < 0.0 {
        return GuardDecision::Reject(GuardReason::Negative);
    }
    let limit = buffer_len as f64;
    let outside = match kind {
        UseKind::Length => value > limit,
        UseKind::Index => value >= limit,
    };
    if outside {
        return GuardDecision::Reject(GuardReason::OutsideBuffer);
    }
    let converted = value as usize;
    // Second, independent check on the converted integer.
    let converted_ok = match kind {
        UseKind::Length => converted <= buffer_len,
        UseKind::Index => converted < buffer_len,
    };
    if !converted_ok {
        return GuardDecision::Reject(GuardReason::OutsideBuffer);
    }
    GuardDecision::Accept { converted }
}

/// Outcome of using a result, after the guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardedOutcome {
    /// The runtime mode rejected the operation, so there is no value to use.
    RejectedByMode,
    /// The guard refused to use the value as this length or index.
    RejectedByGuard(GuardReason),
    /// The guard accepted the value and the safe access succeeded.
    InBounds,
    /// The guard accepted the value but the safe access panicked.
    /// A correct guard never produces this.
    OutOfBounds,
}

impl GuardedOutcome {
    pub fn name(self) -> &'static str {
        match self {
            GuardedOutcome::RejectedByMode => "rejected_by_mode",
            GuardedOutcome::RejectedByGuard(_) => "rejected_by_guard",
            GuardedOutcome::InBounds => "in_bounds",
            GuardedOutcome::OutOfBounds => "out_of_bounds",
        }
    }

    pub fn reason_name(self) -> &'static str {
        match self {
            GuardedOutcome::RejectedByGuard(reason) => reason.name(),
            _ => "-",
        }
    }
}

fn access_ok(buffer: &[u8], converted: usize, kind: UseKind) -> bool {
    catch_unwind(AssertUnwindSafe(|| match kind {
        UseKind::Length => {
            let _ = &buffer[..converted];
        }
        UseKind::Index => {
            let _ = buffer[converted];
        }
    }))
    .is_ok()
}

/// Apply the guard to a runtime result, then perform the safe access only
/// if the guard accepted the value.
///
/// `result` is `None` when the runtime mode rejected the operation.
pub fn guarded_use(
    result: Option<f64>,
    buffer: &[u8],
    kind: UseKind,
) -> (GuardedOutcome, Option<usize>) {
    let Some(value) = result else {
        return (GuardedOutcome::RejectedByMode, None);
    };
    match check_use(value, buffer.len(), kind) {
        GuardDecision::Reject(reason) => (GuardedOutcome::RejectedByGuard(reason), None),
        GuardDecision::Accept { converted } => {
            if access_ok(buffer, converted, kind) {
                (GuardedOutcome::InBounds, Some(converted))
            } else {
                (GuardedOutcome::OutOfBounds, Some(converted))
            }
        }
    }
}

/// Use a runtime result as a slice length, through the guard.
/// Returns `None` when the mode or the guard rejected it.
pub fn guarded_length(result: Option<f64>, buffer: &[u8]) -> Option<&[u8]> {
    match guarded_use(result, buffer, UseKind::Length) {
        (GuardedOutcome::InBounds, Some(converted)) => Some(&buffer[..converted]),
        _ => None,
    }
}

/// Use a runtime result as an index, through the guard.
/// Returns `None` when the mode or the guard rejected it.
pub fn guarded_index(result: Option<f64>, buffer: &[u8]) -> Option<u8> {
    match guarded_use(result, buffer, UseKind::Index) {
        (GuardedOutcome::InBounds, Some(converted)) => Some(buffer[converted]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepted(value: f64, len: usize, kind: UseKind) -> Option<usize> {
        match check_use(value, len, kind) {
            GuardDecision::Accept { converted } => Some(converted),
            GuardDecision::Reject(_) => None,
        }
    }

    fn rejected_with(value: f64, len: usize, kind: UseKind) -> Option<GuardReason> {
        match check_use(value, len, kind) {
            GuardDecision::Accept { .. } => None,
            GuardDecision::Reject(reason) => Some(reason),
        }
    }

    #[test]
    fn length_equal_to_buffer_is_in_bounds() {
        assert_eq!(accepted(64.0, 64, UseKind::Length), Some(64));
        assert_eq!(accepted(256.0, 256, UseKind::Length), Some(256));
        assert_eq!(accepted(0.0, 0, UseKind::Length), Some(0));
    }

    #[test]
    fn index_equal_to_buffer_is_out_of_bounds() {
        assert_eq!(rejected_with(64.0, 64, UseKind::Index), Some(GuardReason::OutsideBuffer));
        assert_eq!(rejected_with(256.0, 256, UseKind::Index), Some(GuardReason::OutsideBuffer));
        assert_eq!(rejected_with(0.0, 0, UseKind::Index), Some(GuardReason::OutsideBuffer));
        assert_eq!(accepted(63.0, 64, UseKind::Index), Some(63));
    }

    #[test]
    fn one_past_the_buffer_is_rejected_for_both_uses() {
        assert_eq!(rejected_with(65.0, 64, UseKind::Length), Some(GuardReason::OutsideBuffer));
        assert_eq!(rejected_with(65.0, 64, UseKind::Index), Some(GuardReason::OutsideBuffer));
        assert_eq!(rejected_with(257.0, 256, UseKind::Length), Some(GuardReason::OutsideBuffer));
    }

    #[test]
    fn negatives_are_rejected_before_the_cast_to_zero() {
        for value in [-0.5, -1.0, -63.0, -64.0, -1e300, f64::MIN_POSITIVE * -1.0] {
            assert_eq!(rejected_with(value, 64, UseKind::Length), Some(GuardReason::Negative), "{value}");
            assert_eq!(rejected_with(value, 64, UseKind::Index), Some(GuardReason::Negative), "{value}");
        }
        // Without the guard, the cast hides the sign.
        assert_eq!((-1.0_f64) as usize, 0);
    }

    #[test]
    fn negative_zero_is_treated_as_zero() {
        let neg_zero = -0.0_f64;
        assert!(neg_zero.is_sign_negative());
        assert_eq!(accepted(neg_zero, 64, UseKind::Length), Some(0));
        assert_eq!(accepted(neg_zero, 64, UseKind::Index), Some(0));
        assert_eq!(rejected_with(neg_zero, 0, UseKind::Index), Some(GuardReason::OutsideBuffer));
    }

    #[test]
    fn non_finite_values_are_rejected() {
        for value in [f64::NAN, -f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(rejected_with(value, 64, UseKind::Length), Some(GuardReason::NonFinite));
            assert_eq!(rejected_with(value, 64, UseKind::Index), Some(GuardReason::NonFinite));
        }
        assert_eq!(f64::NAN as usize, 0);
        assert_eq!(f64::NEG_INFINITY as usize, 0);
    }

    #[test]
    fn fractions_are_compared_before_truncation() {
        // 64.9 truncates to 64, but the number itself is past a 64-byte buffer.
        assert_eq!(64.9_f64 as usize, 64);
        assert_eq!(rejected_with(64.9, 64, UseKind::Length), Some(GuardReason::OutsideBuffer));
        assert_eq!(rejected_with(64.0000001, 64, UseKind::Length), Some(GuardReason::OutsideBuffer));
        // Inside the limit, a fraction is accepted and truncated toward zero.
        assert_eq!(accepted(63.9, 64, UseKind::Length), Some(63));
        assert_eq!(accepted(63.9, 64, UseKind::Index), Some(63));
        assert_eq!(accepted(0.5, 64, UseKind::Index), Some(0));
        // 63.9 as an index is below 64, so it is accepted.
        // 64.0 as an index is not.
        assert_eq!(rejected_with(63.999, 64, UseKind::Index), None);
    }

    #[test]
    fn huge_finite_values_are_rejected() {
        assert_eq!(rejected_with(f64::MAX, 256, UseKind::Length), Some(GuardReason::OutsideBuffer));
        assert_eq!(rejected_with(1e20, 64, UseKind::Index), Some(GuardReason::OutsideBuffer));
        assert_eq!(rejected_with(usize::MAX as f64, 64, UseKind::Length), Some(GuardReason::OutsideBuffer));
    }

    #[test]
    fn subnormal_positive_is_zero_after_truncation() {
        let tiny = f64::MIN_POSITIVE / 2.0;
        assert!(tiny > 0.0);
        assert_eq!(accepted(tiny, 64, UseKind::Index), Some(0));
    }

    #[test]
    fn guarded_helpers_return_none_when_rejected() {
        let buffer = vec![7_u8; 64];
        assert_eq!(guarded_length(Some(65.0), &buffer), None);
        assert_eq!(guarded_length(Some(64.0), &buffer).map(|s| s.len()), Some(64));
        assert_eq!(guarded_index(Some(64.0), &buffer), None);
        assert_eq!(guarded_index(Some(63.0), &buffer), Some(7));
        assert_eq!(guarded_index(Some(-1.0), &buffer), None);
        assert_eq!(guarded_length(None, &buffer), None);
        assert_eq!(guarded_use(None, &buffer, UseKind::Index).0, GuardedOutcome::RejectedByMode);
    }

    /// Exhaustive sweep of the guard on several buffer sizes. For every
    /// accepted value the real safe access must succeed, and every value
    /// that is non-finite, negative, or outside must be rejected.
    #[test]
    fn guard_sweep_never_accepts_an_invalid_use() {
        let mut checked = 0_u64;
        for len in [0_usize, 1, 2, 63, 64, 65, 255, 256, 257] {
            let buffer = vec![0_u8; len];
            let mut values: Vec<f64> = Vec::new();
            for n in -5_i64..=(len as i64 + 5) {
                let n = n as f64;
                values.push(n);
                values.push(n + 0.5);
                values.push(n - 0.25);
                values.push(n + 0.999);
            }
            values.extend([
                -0.0,
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::MAX,
                -f64::MAX,
                1e20,
                f64::MIN_POSITIVE,
            ]);
            for value in values {
                for kind in [UseKind::Length, UseKind::Index] {
                    checked += 1;
                    let (outcome, converted) = guarded_use(Some(value), &buffer, kind);
                    let should_accept = value.is_finite()
                        && value >= 0.0
                        && match kind {
                            UseKind::Length => value <= len as f64,
                            UseKind::Index => value < len as f64,
                        };
                    match outcome {
                        GuardedOutcome::InBounds => {
                            assert!(should_accept, "accepted {value} as {} on {len}", kind.name());
                            let c = converted.unwrap();
                            assert!(access_ok(&buffer, c, kind));
                        }
                        GuardedOutcome::RejectedByGuard(_) => {
                            assert!(!should_accept, "rejected {value} as {} on {len}", kind.name());
                        }
                        other => panic!("unexpected {other:?} for {value}"),
                    }
                }
            }
        }
        assert!(checked > 8_000, "checked {checked}");
    }
}
