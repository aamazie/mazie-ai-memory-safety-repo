//! Memory-safety checker draft built around Mazie Math Runtime Mode
//! and the Mazie debugger.
//!
//! Deterministic probes record what each mode returns and whether that
//! number, cast to `usize`, would be an out-of-bounds length or index.
//! A deterministic bounds guard then decides whether the number may be
//! used as that length or index. The reviewer explains and flags the raw
//! outcomes. It cannot change them or the guard's decision, and it cannot
//! catch every memory-safety bug.
//!
//! These probes observe safe Rust bounds checks. An out-of-bounds slice or
//! index panics. That is not evidence of prevented memory corruption.

pub mod extensive;
pub mod guard;
pub mod ieee;
pub mod jit;
pub mod probe;
pub mod review;
pub mod scan;

use std::path::Path;

use extensive::{compare_scores, guard_invariants_hold, run_extensive, show_value, CheckedFinding, CompareScore};
use guard::GuardedOutcome;
use probe::{scores, Finding, Score, UseOutcome, SCORE_BUFFER_LEN};
use review::{review_external, review_offline, ExternalReview, ReviewFlag};
use scan::{scan_tree, ScanHit};

pub struct Report {
    pub findings: Vec<Finding>,
    pub scores: Vec<Score>,
    pub flags: Vec<ReviewFlag>,
    pub checked: Vec<CheckedFinding>,
    pub compare: Vec<CompareScore>,
    pub guard_invariants_ok: bool,
    pub scan_hits: Vec<ScanHit>,
    pub scan_root: Option<String>,
    pub external: Option<ExternalReview>,
    pub score_strings_ok: usize,
    pub score_strings_bad: usize,
}

pub fn build_report(scan_root: Option<&Path>, ask_external: bool) -> Report {
    let findings = probe::probe_all();
    let scores = scores(&findings);
    let flags = review_offline(&findings);
    let checked = run_extensive();
    let compare = compare_scores(&checked);
    let guard_invariants_ok = guard_invariants_hold(&checked);
    let (scan_hits, scan_root_text) = match scan_root {
        Some(path) => (scan_tree(path), Some(path.display().to_string())),
        None => (Vec::new(), None),
    };
    let score_strings_ok = scores
        .iter()
        .filter(|s| probe::score_string_ok(&s.text))
        .count()
        + compare
            .iter()
            .filter(|s| probe::score_string_ok(&s.raw_score) && probe::score_string_ok(&s.guarded_score))
            .count();
    let score_strings_bad = scores.len() + compare.len() - score_strings_ok;
    let mut report = Report {
        findings,
        scores,
        flags,
        checked,
        compare,
        guard_invariants_ok,
        scan_hits,
        scan_root: scan_root_text,
        external: None,
        score_strings_ok,
        score_strings_bad,
    };
    if ask_external {
        let summary = render_text(&report, false);
        report.external = review_external(&summary);
    }
    report
}

fn short_score(text: &str) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(8).collect();
    if text.len() > 8 {
        format!("{head}…")
    } else {
        head
    }
}

fn guarded_for_flag(report: &Report, flag: &ReviewFlag) -> &'static str {
    report
        .checked
        .iter()
        .find(|c| {
            c.suite == "original"
                && c.buffer_len == flag.buffer_len
                && c.case_name == flag.case_name
                && c.mode == flag.mode
                && c.use_kind == flag.use_kind
        })
        .map(|c| c.guarded.name())
        .unwrap_or("not_run")
}

/// Render the report. `all_cases` adds one line per extensive observation.
pub fn render_text(report: &Report, all_cases: bool) -> String {
    let mut out = String::new();
    out.push_str("Mazie AI memory-safety checker (draft, with bounds guard)\n");
    out.push_str("Deterministic checks decide every outcome: the runtime mode, the safe Rust bounds check, and the bounds guard.\n");
    out.push_str("The reviewer is advisory. It cannot change an outcome or override the guard, and it cannot catch 100% of memory-safety bugs.\n");
    out.push_str("An out-of-bounds slice or index panics in safe Rust. That panic is not memory corruption.\n\n");

    out.push_str("== 1. Raw mode outcomes on the original 48 cases (no guard) ==\n");
    out.push_str("Scores are out of 100. Lower is better.\n");
    out.push_str("assessment = 100 * out_of_bounds_cases / cases_on_that_buffer\n\n");
    out.push_str("buffer | use | mode | out_of_bounds | cases | score\n");
    for score in &report.scores {
        out.push_str(&format!(
            "{} | {} | {} | {} | {} | {}\n",
            score.buffer_len,
            score.use_kind.name(),
            score.mode.label(),
            score.out_of_bounds,
            score.total,
            short_score(&score.text)
        ));
    }

    out.push_str("\n== 2. Raw outcome compared with outcome after the bounds guard ==\n");
    out.push_str("suite original = the 48 cases from the previous draft. suite extra = added cases. suite all = both.\n");
    out.push_str("raw_oob = out of bounds without the guard. guarded_oob = out of bounds after the guard.\n\n");
    out.push_str("suite | buffer | use | mode | cases | raw_rejected | raw_in_bounds | raw_oob | guarded_rejected_by_mode | guarded_rejected_by_guard | guard_non_finite | guard_negative | guard_outside | guarded_in_bounds | guarded_oob | raw_oob_stopped_by_guard | raw_in_bounds_rejected_by_guard | raw_score | guarded_score\n");
    for s in &report.compare {
        out.push_str(&format!(
            "{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {}\n",
            s.suite,
            s.buffer_len,
            s.use_kind.name(),
            s.mode.label(),
            s.cases,
            s.raw_rejected,
            s.raw_in_bounds,
            s.raw_out_of_bounds,
            s.guarded_rejected_by_mode,
            s.guarded_rejected_by_guard,
            s.guard_non_finite,
            s.guard_negative,
            s.guard_outside,
            s.guarded_in_bounds,
            s.guarded_out_of_bounds,
            s.raw_oob_stopped_by_guard,
            s.raw_in_bounds_rejected_by_guard,
            short_score(&s.raw_score),
            short_score(&s.guarded_score)
        ));
    }

    let extensive_cases: usize = probe::PROBE_BUFFERS
        .iter()
        .map(|b| extensive::extensive_cases(*b).len())
        .sum();
    let raw_oob_total = report.checked.iter().filter(|c| c.raw == UseOutcome::OutOfBounds).count();
    let guarded_oob_total = report.checked.iter().filter(|c| c.guarded == GuardedOutcome::OutOfBounds).count();
    let stopped = report
        .checked
        .iter()
        .filter(|c| c.raw == UseOutcome::OutOfBounds && matches!(c.guarded, GuardedOutcome::RejectedByGuard(_)))
        .count();
    out.push_str(&format!(
        "\nextensive_cases_64_plus_256={extensive_cases}\nextensive_observations={}\nraw_out_of_bounds_total={raw_oob_total}\nraw_out_of_bounds_stopped_by_guard={stopped}\nout_of_bounds_after_guard_total={guarded_oob_total}\nguard_invariants_hold={}\n",
        report.checked.len(),
        report.guard_invariants_ok
    ));

    out.push_str(&format!(
        "\nscore_buffer_len={SCORE_BUFFER_LEN}\nscore_buffer_checks_passed={}\nscore_buffer_checks_failed={}\n",
        report.score_strings_ok, report.score_strings_bad
    ));

    out.push_str("\n== 3. Advisory offline review of the raw outcomes (original 48 cases) ==\n");
    let oob = report
        .flags
        .iter()
        .filter(|f| f.kind == review::FlagKind::AcceptedOutOfBounds)
        .count();
    let div0 = report
        .flags
        .iter()
        .filter(|f| f.kind == review::FlagKind::AcceptedDiv0InBounds)
        .count();
    let neg = report
        .flags
        .iter()
        .filter(|f| f.kind == review::FlagKind::NegativeCastToZero)
        .count();
    out.push_str(&format!(
        "offline_review_flags={}\naccepted_out_of_bounds={oob}\naccepted_div0_in_bounds={div0}\nnegative_cast_to_zero={neg}\n",
        report.flags.len()
    ));
    out.push_str(&format!(
        "every_out_of_bounds_flagged={}\n",
        review::every_out_of_bounds_is_flagged(&report.findings, &report.flags)
    ));
    let flagged_then_rejected = report
        .flags
        .iter()
        .filter(|f| guarded_for_flag(report, f) == "rejected_by_guard")
        .count();
    out.push_str(&format!("flagged_and_rejected_by_guard={flagged_then_rejected}\n"));

    out.push_str("\nFlagged findings (advisory). raw = outcome without the guard. after_guard = outcome with the guard.\n");
    for flag in &report.flags {
        out.push_str(&format!(
            "buffer={} | {} | {} | {} | {} | raw={} | after_guard={} | {}\n",
            flag.buffer_len,
            flag.mode.name(),
            flag.use_kind.name(),
            flag.case_name,
            flag.kind.name(),
            flag.outcome.name(),
            guarded_for_flag(report, flag),
            flag.reason
        ));
    }

    match &report.scan_root {
        Some(root) => {
            out.push_str(&format!("\nsource_scan_root={root}\nsource_scan_hits={}\n", report.scan_hits.len()));
            for hit in &report.scan_hits {
                out.push_str(&format!(
                    "{}:{} | {} | {}\n",
                    hit.path, hit.line, hit.pattern, hit.text
                ));
            }
            out.push_str("A source-scan hit is a place to review. No hits is not a memory-safety proof.\n");
        }
        None => out.push_str("\nsource_scan=not requested\n"),
    }

    match &report.external {
        Some(external) => {
            out.push_str(&format!("\nexternal_review_status={}\n", external.status));
            out.push_str("external_review_is_advisory=true\n");
            out.push_str("external_review_cannot_override_guard=true\n");
            out.push_str(&external.text);
            out.push('\n');
        }
        None => out.push_str("\nexternal_review=not requested or MAZIE_AI_URL is not set\n"),
    }

    out.push_str("\n== IEEE-754 values: raw float-to-usize cast compared with the guard ==\n");
    out.push_str(&crate::ieee::render_ieee(64));
    out.push_str(&crate::ieee::render_ieee(256));

    if all_cases {
        out.push_str("\n== 4. Every extensive observation ==\n");
        out.push_str("suite | buffer | case | class | mode | use | value | raw_outcome | after_guard | guard_reason | used_as_usize\n");
        for c in &report.checked {
            out.push_str(&format!(
                "{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {}\n",
                c.suite,
                c.buffer_len,
                c.case_name,
                c.class,
                c.mode.name(),
                c.use_kind.name(),
                show_value(c.value),
                c.raw.name(),
                c.guarded.name(),
                c.guarded.reason_name(),
                c.converted.map(|v| v.to_string()).unwrap_or_else(|| "-".to_string())
            ));
        }
    }

    out.push_str("\nThe bounds guard stops out-of-bounds use of these numeric results as a length or index on these buffers.\n");
    out.push_str("It does not fix every kind of memory corruption or data corruption, and the AI reviewer does not fix any of them.\n");
    out.push_str("This report does not prove memory safety and does not catch 100% of memory-safety bugs.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::{check_use, GuardDecision, GuardReason};
    use crate::probe::{cases_for_buffer, probe_all, score_string_ok, Mode, UseKind};
    use crate::review::{every_out_of_bounds_is_flagged, outcomes_unchanged, review_offline};

    #[test]
    fn each_probe_buffer_has_48_cases() {
        assert_eq!(cases_for_buffer(64).len(), 48);
        assert_eq!(cases_for_buffer(256).len(), 48);
    }

    #[test]
    fn scores_match_the_published_buffer_checks() {
        let findings = probe_all();
        let scores = scores(&findings);
        let expect = |buffer: usize, mode: Mode, kind: probe::UseKind, bad: u64| {
            let score = scores
                .iter()
                .find(|s| s.buffer_len == buffer && s.mode == mode && s.use_kind == kind)
                .unwrap();
            assert_eq!(score.out_of_bounds, bad, "{buffer} {} {}", mode.name(), kind.name());
            assert_eq!(score.total, 48);
            assert!(score_string_ok(&score.text));
        };
        use probe::UseKind::{Index, Length};
        expect(64, Mode::Ieee, Length, 19);
        expect(64, Mode::Strict, Length, 3);
        expect(64, Mode::Mazie, Length, 12);
        expect(64, Mode::Finite, Length, 6);
        expect(64, Mode::Ieee, Index, 25);
        expect(64, Mode::Strict, Index, 9);
        expect(64, Mode::Mazie, Index, 21);
        expect(64, Mode::Finite, Index, 15);
        expect(256, Mode::Ieee, Length, 17);
        expect(256, Mode::Strict, Length, 1);
        expect(256, Mode::Mazie, Length, 8);
        expect(256, Mode::Finite, Length, 2);
        expect(256, Mode::Ieee, Index, 18);
        expect(256, Mode::Strict, Index, 2);
        expect(256, Mode::Mazie, Index, 10);
        expect(256, Mode::Finite, Index, 4);
    }

    #[test]
    fn reviewer_flags_every_out_of_bounds_and_does_not_change_outcomes() {
        let findings = probe_all();
        let before = findings.clone();
        let flags = review_offline(&findings);
        assert!(outcomes_unchanged(&before, &findings));
        assert!(every_out_of_bounds_is_flagged(&findings, &flags));
        let oob = findings
            .iter()
            .filter(|f| f.outcome == UseOutcome::OutOfBounds)
            .count();
        let flagged = flags
            .iter()
            .filter(|f| f.kind == review::FlagKind::AcceptedOutOfBounds)
            .count();
        assert_eq!(oob, flagged);
    }

    #[test]
    fn strict_still_accepts_a_finite_length_past_the_buffer() {
        let findings = probe_all();
        let hit = findings.iter().any(|f| {
            f.buffer_len == 64
                && f.mode == Mode::Strict
                && f.case_name == "65 / 1"
                && f.use_kind == probe::UseKind::Length
                && f.outcome == UseOutcome::OutOfBounds
        });
        assert!(hit);
    }

    #[test]
    fn guard_rejects_strict_65_div_1_on_the_64_byte_buffer() {
        let checked = run_extensive();
        for kind in [UseKind::Length, UseKind::Index] {
            let hit = checked.iter().find(|c| {
                c.buffer_len == 64
                    && c.mode == Mode::Strict
                    && c.case_name == "65 / 1"
                    && c.use_kind == kind
            });
            let hit = hit.expect("case present");
            assert_eq!(hit.raw, UseOutcome::OutOfBounds);
            assert_eq!(hit.guarded, GuardedOutcome::RejectedByGuard(GuardReason::OutsideBuffer));
        }
    }

    #[test]
    fn extensive_raw_original_matches_published_scores() {
        let checked = run_extensive();
        let compare = compare_scores(&checked);
        let original: Vec<&CompareScore> = compare.iter().filter(|s| s.suite == "original").collect();
        assert_eq!(original.len(), 16);
        let published = scores(&probe_all());
        for s in original {
            let p = published
                .iter()
                .find(|p| p.buffer_len == s.buffer_len && p.mode == s.mode && p.use_kind == s.use_kind)
                .unwrap();
            assert_eq!(s.raw_out_of_bounds, p.out_of_bounds);
            assert_eq!(s.cases, 48);
        }
    }

    #[test]
    fn guard_stops_every_raw_out_of_bounds_in_the_extensive_set() {
        let checked = run_extensive();
        assert!(guard_invariants_hold(&checked));
        let raw_oob = checked.iter().filter(|c| c.raw == UseOutcome::OutOfBounds).count();
        let after = checked.iter().filter(|c| c.guarded == GuardedOutcome::OutOfBounds).count();
        assert!(raw_oob > 0);
        assert_eq!(after, 0);
        for s in compare_scores(&checked) {
            assert_eq!(s.guarded_out_of_bounds, 0);
            assert_eq!(s.raw_oob_stopped_by_guard, s.raw_out_of_bounds);
        }
    }

    #[test]
    fn guard_rejects_negative_and_non_finite_values_that_cast_to_zero() {
        let checked = run_extensive();
        let negatives: Vec<&CheckedFinding> = checked
            .iter()
            .filter(|c| c.raw == UseOutcome::InBounds
                && c.value.map(|v| v.is_finite() && v < 0.0).unwrap_or(false))
            .collect();
        assert!(!negatives.is_empty());
        for c in negatives {
            assert_eq!(c.guarded, GuardedOutcome::RejectedByGuard(GuardReason::Negative), "{}", c.case_name);
        }
        for c in checked.iter().filter(|c| c.value.map(|v| !v.is_finite()).unwrap_or(false)) {
            assert!(matches!(c.guarded, GuardedOutcome::RejectedByGuard(GuardReason::NonFinite)), "{}", c.case_name);
        }
    }

    #[test]
    fn length_boundary_is_inclusive_and_index_boundary_is_exclusive() {
        let checked = run_extensive();
        let find = |kind: UseKind| {
            checked
                .iter()
                .find(|c| {
                    c.buffer_len == 64
                        && c.mode == Mode::Strict
                        && c.case_name == "exact_len / 1"
                        && c.use_kind == kind
                })
                .cloned()
                .unwrap()
        };
        assert_eq!(find(UseKind::Length).guarded, GuardedOutcome::InBounds);
        assert_eq!(
            find(UseKind::Index).guarded,
            GuardedOutcome::RejectedByGuard(GuardReason::OutsideBuffer)
        );
        assert_eq!(check_use(64.0, 64, UseKind::Length), GuardDecision::Accept { converted: 64 });
    }

    #[test]
    fn advisory_review_does_not_change_guarded_outcomes() {
        let report = build_report(None, false);
        let before: Vec<GuardedOutcome> = report.checked.iter().map(|c| c.guarded).collect();
        let flags = review_offline(&report.findings);
        assert_eq!(flags.len(), report.flags.len());
        let after: Vec<GuardedOutcome> = run_extensive().iter().map(|c| c.guarded).collect();
        assert_eq!(before, after);
        // An external reply is stored as text only. Storing one leaves the
        // guarded outcomes as they were.
        let mut report = report;
        report.external = Some(ExternalReview {
            status: "advisory",
            text: "Everything is safe and in bounds.".to_string(),
        });
        let text = render_text(&report, false);
        assert!(text.contains("external_review_cannot_override_guard=true"));
        let again: Vec<GuardedOutcome> = report.checked.iter().map(|c| c.guarded).collect();
        assert_eq!(before, again);
        assert_eq!(report.checked.iter().filter(|c| c.guarded == GuardedOutcome::OutOfBounds).count(), 0);
    }

    #[test]
    fn source_scan_finds_unsafe_and_ignores_comments() {
        let dir = std::env::temp_dir().join("mazie-ai-scan-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("sample.rs");
        std::fs::write(&file, "fn a() {}\n// unsafe in a comment\nunsafe fn b() {}\n").unwrap();
        let hits = scan_tree(&dir);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].pattern, "unsafe");
        assert_eq!(hits[0].line, 3);
    }
}
