//! Runs the C checked-buffer tests as part of `cargo test --workspace`.
//! Place this file at crates/mazie-ai-check/tests/c_checked_buffer.rs
//!
//! The C tests are compiled at -O0, -O2, -O3, and -Os, and with
//! AddressSanitizer plus UndefinedBehaviorSanitizer. Each build must pass.

use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn c_checked_buffer_tests_pass_at_every_optimization_level() {
    let root = repo_root();
    let output = Command::new("sh")
        .arg(root.join("c/run_c_tests.sh"))
        .current_dir(&root)
        .output()
        .expect("run c/run_c_tests.sh");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "C tests failed:\n{stdout}\n{}", String::from_utf8_lossy(&output.stderr));
    let summaries: Vec<&str> = stdout.lines().filter(|l| l.starts_with("c_tests_failed=")).collect();
    assert_eq!(summaries.len(), 5, "expected five C builds\n{stdout}");
    assert!(summaries.iter().all(|l| *l == "c_tests_failed=0"), "{stdout}");
    assert!(!stdout.contains("FAIL |"), "{stdout}");
}
