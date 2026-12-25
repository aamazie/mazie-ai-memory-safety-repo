//! Bounds checks that stay in place when the optimizer or a JIT compiler
//! would otherwise be able to drop them.
//!
//! An optimizing compiler, including a JIT, may remove a bounds check only
//! when it can prove the check cannot fail, or when the program's behavior
//! does not depend on it. Two mistakes make a check removable or wrong:
//! - trusting a value the compiler can see is constant, then reusing it
//!   after it changed;
//! - computing the index first and checking later, or not at all.
//!
//! The functions here keep the check tied to the access:
//! - the input goes through `black_box`, so the optimizer must treat it
//!   as unknown and cannot prove the check away;
//! - the access uses the value returned by the guard, not the original;
//! - each call increments a counter, so a test can confirm the guard ran
//!   on every call, in debug and in release builds.
//!
//! This is ordinary compiled Rust. It is not a JIT, and it does not test
//! any particular JIT compiler. It shows the pattern a JIT-compiled or
//! optimized program needs: check at the point of use, on the value that
//! is actually used.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::guard::{check_use, GuardDecision, GuardReason};
use crate::probe::UseKind;

static GUARD_RUNS: AtomicU64 = AtomicU64::new(0);

pub fn guard_runs() -> u64 {
    GUARD_RUNS.load(Ordering::SeqCst)
}

/// Check `index`, given as a float, and read that byte if it is valid.
pub fn checked_read_f64(buffer: &[u8], index: f64) -> Result<u8, GuardReason> {
    let index = std::hint::black_box(index);
    GUARD_RUNS.fetch_add(1, Ordering::SeqCst);
    match std::hint::black_box(check_use(index, buffer.len(), UseKind::Index)) {
        GuardDecision::Accept { converted } => Ok(buffer[converted]),
        GuardDecision::Reject(reason) => Err(reason),
    }
}

/// Check `index`, given as a signed integer, and read that byte if valid.
/// A negative index is rejected instead of wrapping to a large unsigned one.
pub fn checked_read_i64(buffer: &[u8], index: i64) -> Result<u8, GuardReason> {
    let index = std::hint::black_box(index);
    GUARD_RUNS.fetch_add(1, Ordering::SeqCst);
    if index < 0 {
        return Err(GuardReason::Negative);
    }
    let index = index as u64;
    if index >= buffer.len() as u64 {
        return Err(GuardReason::OutsideBuffer);
    }
    Ok(buffer[index as usize])
}

/// Check a slice length given as a float and return that prefix if valid.
pub fn checked_prefix_f64(buffer: &[u8], len: f64) -> Result<&[u8], GuardReason> {
    let len = std::hint::black_box(len);
    GUARD_RUNS.fetch_add(1, Ordering::SeqCst);
    match std::hint::black_box(check_use(len, buffer.len(), UseKind::Length)) {
        GuardDecision::Accept { converted } => Ok(&buffer[..converted]),
        GuardDecision::Reject(reason) => Err(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_runs_once_for_every_call_including_rejected_ones() {
        let buffer: Vec<u8> = (0..64).collect();
        let before = guard_runs();
        let inputs = [0.0, 63.0, 64.0, -1.0, f64::NAN, f64::INFINITY, 1e19];
        for value in inputs {
            let _ = checked_read_f64(&buffer, value);
        }
        let _ = checked_read_i64(&buffer, -1);
        let _ = checked_prefix_f64(&buffer, 65.0);
        assert_eq!(guard_runs() - before, inputs.len() as u64 + 2);
    }

    #[test]
    fn repeated_calls_with_the_same_value_still_run_the_guard() {
        let buffer = vec![9_u8; 64];
        let before = guard_runs();
        for _ in 0..1000 {
            assert_eq!(checked_read_f64(&buffer, 64.0), Err(GuardReason::OutsideBuffer));
        }
        assert_eq!(guard_runs() - before, 1000);
    }

    #[test]
    fn checked_reads_accept_only_valid_indexes() {
        let buffer: Vec<u8> = (0..64).collect();
        assert_eq!(checked_read_f64(&buffer, 0.0), Ok(0));
        assert_eq!(checked_read_f64(&buffer, 63.9), Ok(63));
        assert_eq!(checked_read_f64(&buffer, 64.0), Err(GuardReason::OutsideBuffer));
        assert_eq!(checked_read_f64(&buffer, -0.5), Err(GuardReason::Negative));
        assert_eq!(checked_read_f64(&buffer, f64::NAN), Err(GuardReason::NonFinite));
        assert_eq!(checked_read_f64(&buffer, f64::NEG_INFINITY), Err(GuardReason::NonFinite));
        assert_eq!(checked_read_i64(&buffer, -1), Err(GuardReason::Negative));
        assert_eq!(checked_read_i64(&buffer, i64::MIN), Err(GuardReason::Negative));
        assert_eq!(checked_read_i64(&buffer, 64), Err(GuardReason::OutsideBuffer));
        assert_eq!(checked_read_i64(&buffer, 63), Ok(63));
        assert_eq!(checked_prefix_f64(&buffer, 64.0).map(|s| s.len()), Ok(64));
        assert_eq!(checked_prefix_f64(&buffer, 64.5), Err(GuardReason::OutsideBuffer));
    }

    #[test]
    fn a_changed_value_is_checked_again() {
        // The same variable is valid once and invalid after it changes.
        // The guard decides on the value at the point of use each time.
        let buffer = vec![1_u8; 64];
        let mut index = 10.0_f64;
        assert_eq!(checked_read_f64(&buffer, index), Ok(1));
        index += 60.0;
        assert_eq!(checked_read_f64(&buffer, index), Err(GuardReason::OutsideBuffer));
    }
}
