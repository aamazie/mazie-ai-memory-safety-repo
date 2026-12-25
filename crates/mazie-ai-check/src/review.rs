//! Advisory reviewer.
//!
//! The default reviewer runs offline. It is a fixed set of rules, not a
//! trained model. It reads the deterministic findings and writes a reason
//! for each one it flags. It cannot change a finding's outcome.
//!
//! An external model is optional. It is used only when `MAZIE_AI_URL` is
//! set to an OpenAI-compatible chat-completions endpoint. Its reply is
//! stored as advisory text. If the call fails, the offline review is kept.
//! Neither reviewer is a memory-safety proof, and neither can catch every
//! memory-safety bug.

use std::process::Command;

use crate::probe::{Finding, Mode, UseKind, UseOutcome};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagKind {
    /// The runtime accepted a result that is out of bounds for this use.
    AcceptedOutOfBounds,
    /// The runtime accepted a division by zero, and the converted value
    /// happened to stay in bounds. The number is the numerator, or a
    /// non-finite IEEE result that cast to 0, not a checked quotient.
    AcceptedDiv0InBounds,
    /// A negative result casts to 0, so the bounds check passes even
    /// though the number is not a meaningful length or index.
    NegativeCastToZero,
}

impl FlagKind {
    pub fn name(self) -> &'static str {
        match self {
            FlagKind::AcceptedOutOfBounds => "accepted_out_of_bounds",
            FlagKind::AcceptedDiv0InBounds => "accepted_div0_in_bounds",
            FlagKind::NegativeCastToZero => "negative_cast_to_zero",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ReviewFlag {
    pub kind: FlagKind,
    pub buffer_len: usize,
    pub case_name: String,
    pub mode: Mode,
    pub use_kind: UseKind,
    pub outcome: UseOutcome,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct ExternalReview {
    pub status: &'static str,
    pub text: String,
}

fn article(kind: UseKind) -> &'static str {
    match kind {
        UseKind::Length => "a",
        UseKind::Index => "an",
    }
}

fn reason_for(finding: &Finding, kind: FlagKind) -> String {
    let value = finding
        .value
        .map(|v| format!("{v}"))
        .unwrap_or_else(|| "rejected".to_string());
    match kind {
        FlagKind::AcceptedOutOfBounds => format!(
            "{} accepted {} and returned {value}. Used as {} {}, that is outside the {}-byte buffer. The mode did not reject it.",
            finding.mode.label(),
            finding.case_name,
            article(finding.use_kind),
            finding.use_kind.name(),
            finding.buffer_len
        ),
        FlagKind::AcceptedDiv0InBounds => format!(
            "{} accepted division by zero in {} and returned {value}. The {} stayed inside the {}-byte buffer, but the result was not produced by a rejected zero divisor.",
            finding.mode.label(),
            finding.case_name,
            finding.use_kind.name(),
            finding.buffer_len
        ),
        FlagKind::NegativeCastToZero => format!(
            "{} returned {value} for {}. Casting a negative float to usize gives 0, so the {} check passes. That does not make the number a valid length or index.",
            finding.mode.label(),
            finding.case_name,
            finding.use_kind.name()
        ),
    }
}

/// Offline reviewer. Flags are derived only from deterministic findings.
pub fn review_offline(findings: &[Finding]) -> Vec<ReviewFlag> {
    let mut flags = Vec::new();
    for finding in findings {
        let kind = if finding.outcome == UseOutcome::OutOfBounds {
            Some(FlagKind::AcceptedOutOfBounds)
        } else if finding.outcome == UseOutcome::InBounds && finding.divisor_is_zero() {
            Some(FlagKind::AcceptedDiv0InBounds)
        } else if finding.outcome == UseOutcome::InBounds
            && finding.value.map(|v| v < 0.0).unwrap_or(false)
        {
            Some(FlagKind::NegativeCastToZero)
        } else {
            None
        };
        if let Some(kind) = kind {
            flags.push(ReviewFlag {
                kind,
                buffer_len: finding.buffer_len,
                case_name: finding.case_name.clone(),
                mode: finding.mode,
                use_kind: finding.use_kind,
                outcome: finding.outcome,
                reason: reason_for(finding, kind),
            });
        }
    }
    flags
}

/// The reviewer may add notes. It may not rewrite outcomes.
/// This returns the findings unchanged, and reports whether every
/// out-of-bounds finding was flagged.
pub fn outcomes_unchanged(before: &[Finding], after: &[Finding]) -> bool {
    before.len() == after.len()
        && before
            .iter()
            .zip(after.iter())
            .all(|(a, b)| a.outcome == b.outcome && a.case_name == b.case_name && a.mode == b.mode)
}

pub fn every_out_of_bounds_is_flagged(findings: &[Finding], flags: &[ReviewFlag]) -> bool {
    findings
        .iter()
        .filter(|f| f.outcome == UseOutcome::OutOfBounds)
        .all(|finding| {
            flags.iter().any(|flag| {
                flag.kind == FlagKind::AcceptedOutOfBounds
                    && flag.buffer_len == finding.buffer_len
                    && flag.case_name == finding.case_name
                    && flag.mode == finding.mode
                    && flag.use_kind == finding.use_kind
            })
        })
}

fn json_escape(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Ask an optional external model to summarize the deterministic report.
/// Returns `None` when `MAZIE_AI_URL` is not set.
pub fn review_external(summary: &str) -> Option<ExternalReview> {
    let url = std::env::var("MAZIE_AI_URL").ok()?;
    if url.trim().is_empty() {
        return None;
    }
    let model = std::env::var("MAZIE_AI_MODEL").unwrap_or_else(|_| "local".to_string());
    let prompt = format!(
        "You are reviewing deterministic buffer-probe results. Do not claim that any tool catches 100% of memory-safety bugs. Do not change the recorded outcomes. Summarize the findings and name cases that look suspicious.\n\n{summary}"
    );
    let body = format!(
        "{{\"model\":\"{}\",\"messages\":[{{\"role\":\"user\",\"content\":\"{}\"}}]}}",
        json_escape(&model),
        json_escape(&prompt)
    );

    let mut command = Command::new("curl");
    command.args([
        "-sS",
        "--max-time",
        "30",
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
    ]);
    if let Ok(key) = std::env::var("MAZIE_AI_KEY") {
        if !key.is_empty() {
            command.args(["-H", &format!("Authorization: Bearer {key}")]);
        }
    }
    command.args(["--data", &body, &url]);

    match command.output() {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if text.is_empty() {
                Some(ExternalReview {
                    status: "empty_reply",
                    text: "The external reviewer returned an empty reply. The offline review is unchanged.".to_string(),
                })
            } else {
                Some(ExternalReview {
                    status: "advisory",
                    text,
                })
            }
        }
        Ok(output) => Some(ExternalReview {
            status: "failed",
            text: format!(
                "The external reviewer failed (curl exit {}). The offline review is unchanged. {}",
                output.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        }),
        Err(error) => Some(ExternalReview {
            status: "failed",
            text: format!("Could not start curl: {error}. The offline review is unchanged."),
        }),
    }
}
