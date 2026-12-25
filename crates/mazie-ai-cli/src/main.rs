//! Command-line report.
//!
//! Place this file at:
//! crates/mazie-ai-cli/src/main.rs
//!
//! Run from the repository root:
//! cargo run -p mazie-ai-cli
//! cargo run -p mazie-ai-cli -- --all-cases
//! cargo run -p mazie-ai-cli -- --scan vendor/mazie-debug
//!
//! Optional external reviewer, only if you set MAZIE_AI_URL:
//! MAZIE_AI_URL=http://127.0.0.1:11434/v1/chat/completions cargo run -p mazie-ai-cli -- --external
//!
//! The external reply is advisory. It is stored as text and cannot change a
//! raw outcome or override the bounds guard.

use std::path::PathBuf;

fn main() {
    let mut scan: Option<PathBuf> = None;
    let mut external = false;
    let mut all_cases = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--scan" => {
                let Some(path) = args.next() else {
                    eprintln!("--scan needs a path");
                    std::process::exit(2);
                };
                scan = Some(PathBuf::from(path));
            }
            "--external" => external = true,
            "--all-cases" => all_cases = true,
            "--help" | "-h" => {
                println!("usage: mazie-ai-cli [--scan PATH] [--external] [--all-cases]");
                println!("  --all-cases  list every extensive observation, raw and after the bounds guard");
                return;
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }

    let report = mazie_ai_check::build_report(scan.as_deref(), external);
    print!("{}", mazie_ai_check::render_text(&report, all_cases));
}
