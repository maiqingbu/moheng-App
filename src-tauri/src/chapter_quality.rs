//! Batch 44: the chapter's quality is measured, not assumed.
//!
//! The production path used to pass `qualityReportRef: null` to the audit and
//! the receipt, so nothing downstream could tell a chapter that reached its
//! plan from one that did not. This module turns the signals the pipeline
//! already computes (plan fulfilment, hard facts, confirmed continuity
//! blockers, repetition findings, style targets, length and pacing) into one
//! deterministic report: a score per dimension, an overall score and a
//! verdict. It reads only what the chapter and its plan say, so it works for
//! any story and never names a work.

use crate::chapter_length::ChapterLengthRange;
use serde_json::{json, Value};
use std::sync::OnceLock;

/// The payload schema written into the `NarrativeQualityReport` artifact.
pub const QUALITY_REPORT_SCHEMA: &str = "chapter-quality-r1";

/// PRODUCTION_RULES §1: the weights and thresholds live in a versioned rule
/// contract, not in this module. The code only reads them, so a change of
/// policy is a change of the contract and its version.
const QUALITY_RULES: &str = include_str!("../../contracts/rules/chapter-quality-r1.json");

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DimensionRule {
    name: String,
    weight: i64,
    #[serde(default)]
    penalty_per_item: i64,
    #[serde(default)]
    penalty_per_blocker: i64,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct QualityRules {
    rule_version: String,
    pass_score: i64,
    dimension_floor: i64,
    dimensions: Vec<DimensionRule>,
}

impl QualityRules {
    fn dimension(&self, name: &str) -> &DimensionRule {
        self.dimensions
            .iter()
            .find(|dimension| dimension.name == name)
            .unwrap_or_else(|| panic!("chapter quality rule contract names {name}"))
    }
}

fn rules() -> &'static QualityRules {
    static RULES: OnceLock<QualityRules> = OnceLock::new();
    RULES.get_or_init(|| {
        serde_json::from_str(QUALITY_RULES).expect("chapter quality rule contract is valid JSON")
    })
}

/// What the pipeline already knows when the chapter's body is final.
pub struct QualityInputs<'a> {
    pub chapter_id: &'a str,
    pub body: &'a str,
    pub body_digest: &'a str,
    /// Characters counted the same way the length range counts them.
    pub characters: i64,
    pub range_min: i64,
    pub range_max: i64,
    /// Planned scene events, the planned outcome or the spine change that the
    /// prose never shows.
    pub unfulfilled: &'a [Value],
    /// Provable contradictions found in the body (a grid's cell count, an old
    /// thing with fresh damage).
    pub hard_facts: &'a [Value],
    /// Continuity blockers the confirmation step kept.
    pub continuity_blockers: usize,
    /// Finding codes still present after the rewrite: repetition, weak prose.
    pub remaining_codes: &'a [String],
    /// Style-card targets the body still misses (paragraph length, similes,
    /// dialogue share and the like).
    pub rhythm_misses: usize,
}

pub struct Dimension {
    pub name: &'static str,
    pub score: i64,
    pub weight: i64,
    pub evidence: String,
}

pub struct QualityReport {
    pub overall: i64,
    pub verdict: &'static str,
    pub dimensions: Vec<Dimension>,
    /// The hard facts and confirmed continuity blockers the verdict was built
    /// from, kept as counts so acceptance can read them without parsing prose.
    pub hard_facts: i64,
    pub continuity_blockers: i64,
}

/// The finding codes that measure repetition rather than prose quality; a
/// chapter that keeps reusing earlier wording or beats loses points here.
fn is_repetition_code(code: &str) -> bool {
    [
        "repetition",
        "word_repetition",
        "clause_reuse",
        "copied_sentence",
        "catchphrase",
        "repeated_experiment",
        "ending_repetition",
        "replayed_gesture",
        "template_ending",
        "overused_phrase",
    ]
    .iter()
    .any(|needle| code.contains(needle))
}

fn clamp(score: i64) -> i64 {
    score.clamp(0, 100)
}

/// How far outside the range the chapter is, as a share of the range width.
fn length_penalty(characters: i64, min: i64, max: i64) -> i64 {
    let width = (max - min).max(1);
    let distance = if characters < min {
        min - characters
    } else if characters > max {
        characters - max
    } else {
        0
    };
    clamp(distance * 100 / width)
}

pub fn evaluate(inputs: &QualityInputs<'_>) -> QualityReport {
    let rules = rules();
    let unfulfilled = inputs.unfulfilled.len() as i64;
    let hard = inputs.hard_facts.len() as i64;
    let blockers = inputs.continuity_blockers as i64;
    let repeats = inputs
        .remaining_codes
        .iter()
        .filter(|code| is_repetition_code(code))
        .count() as i64;
    let rhythm = inputs.rhythm_misses as i64;

    let plan_rule = rules.dimension("plan_fulfilled");
    let continuity_rule = rules.dimension("continuity");
    let repetition_rule = rules.dimension("repetition");
    let style_rule = rules.dimension("style");
    let pacing_rule = rules.dimension("pacing");

    let plan_score = clamp(100 - unfulfilled * plan_rule.penalty_per_item);
    let continuity_score = clamp(
        100 - hard * continuity_rule.penalty_per_item
            - blockers * continuity_rule.penalty_per_blocker,
    );
    let repetition_score = clamp(100 - repeats * repetition_rule.penalty_per_item);
    let style_score = clamp(100 - rhythm * style_rule.penalty_per_item);
    let pacing_score =
        clamp(100 - length_penalty(inputs.characters, inputs.range_min, inputs.range_max));

    let dimensions = vec![
        Dimension {
            name: "plan_fulfilled",
            score: plan_score,
            weight: plan_rule.weight,
            evidence: format!("未落地的计划项 {unfulfilled} 处（场景事件/结局/永久改变）"),
        },
        Dimension {
            name: "continuity",
            score: continuity_score,
            weight: continuity_rule.weight,
            evidence: format!("可证伪硬伤 {hard} 处，已确认连续性问题 {blockers} 处"),
        },
        Dimension {
            name: "repetition",
            score: repetition_score,
            weight: repetition_rule.weight,
            evidence: format!("改写后仍在的重复类问题 {repeats} 处"),
        },
        Dimension {
            name: "style",
            score: style_score,
            weight: style_rule.weight,
            evidence: format!("风格卡目标未达成 {rhythm} 项"),
        },
        Dimension {
            name: "pacing",
            score: pacing_score,
            weight: pacing_rule.weight,
            evidence: format!(
                "{} 字，区间 {}-{}",
                inputs.characters, inputs.range_min, inputs.range_max
            ),
        },
    ];

    let overall = dimensions
        .iter()
        .map(|dimension| dimension.score * dimension.weight)
        .sum::<i64>()
        / dimensions
            .iter()
            .map(|dimension| dimension.weight)
            .sum::<i64>();

    let verdict = if hard > 0 || blockers > 0 {
        "BLOCK"
    } else if overall < rules.pass_score
        || dimensions
            .iter()
            .any(|dimension| dimension.score < rules.dimension_floor)
    {
        "REVIEW"
    } else {
        "PASS"
    };

    QualityReport {
        overall,
        verdict,
        dimensions,
        hard_facts: hard,
        continuity_blockers: blockers,
    }
}

impl QualityReport {
    /// The artifact payload. Kept plain JSON so the report is readable in the
    /// database without this module. The dimension and finding shapes match
    /// the production-centre projection, so the same fields feed the UI.
    pub fn payload(&self, chapter_id: &str, body_digest: &str, characters: i64) -> Value {
        let rules = rules();
        let severity = |score: i64| {
            if score < 50 {
                "risk"
            } else if score < rules.dimension_floor {
                "attention"
            } else {
                "info"
            }
        };
        let findings = self
            .dimensions
            .iter()
            .filter(|dimension| dimension.score < 100)
            .map(|dimension| {
                json!({
                    "findingId":format!("quality:{}",dimension.name),
                    "dimension":dimension.name,
                    "severity":severity(dimension.score),
                    "evidence":[dimension.evidence],
                    "repairable":true
                })
            })
            .collect::<Vec<_>>();
        let dimensions = self
            .dimensions
            .iter()
            .map(|dimension| {
                (
                    dimension.name.to_string(),
                    json!({
                        "score":dimension.score,
                        "severity":severity(dimension.score),
                        "weight":dimension.weight,
                        "evidence":[dimension.evidence]
                    }),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        json!({
            "payloadSchema":QUALITY_REPORT_SCHEMA,
            "ruleVersion":rules.rule_version,
            "chapterId":chapter_id,
            "bodyDigest":body_digest,
            "characters":characters,
            "overallScore":self.overall,
            "verdict":self.verdict,
            "hardFacts":self.hard_facts,
            "continuityBlockers":self.continuity_blockers,
            "softOnly":false,
            "evaluatorKind":"DETERMINISTIC_RULES",
            "passScore":rules.pass_score,
            "dimensionFloor":rules.dimension_floor,
            "dimensions":dimensions,
            "findings":findings,
            "repairableDimensions":self.dimensions.iter()
                .filter(|dimension| dimension.score < 100)
                .map(|dimension| dimension.name)
                .collect::<Vec<_>>(),
            "softAssessment":{"qualityScore":self.overall},
            "measuredBy":"B08::ChapterProductionRuntime"
        })
    }
}

/// The owner's four passing conditions (2026-12-08), reduced to the facts the
/// acceptance step can check deterministically. A chapter is measured against
/// its own data; no condition names a work or a genre.
pub struct ChapterPassInputs {
    pub chapter_no: u32,
    pub committed: bool,
    /// Provable contradictions found in the body.
    pub hard_facts: usize,
    /// Continuity blockers the confirmation step kept.
    pub continuity_blockers: usize,
    /// Characters counted the same way the length range counts them.
    pub characters: i64,
    pub range: ChapterLengthRange,
    /// The final chapter, its receipt, its audit and its plan all resolve and
    /// agree.
    pub artifacts_bound: bool,
    /// The chapter's facts can be read back from the project.
    pub facts_readable: bool,
    /// The chapter's memory can be read back from its receipt.
    pub memory_readable: bool,
}

pub struct ChapterPass {
    pub chapter_no: u32,
    pub passed: bool,
    pub failures: Vec<&'static str>,
}

impl ChapterPass {
    pub fn to_json(&self) -> Value {
        json!({
            "chapterNo":self.chapter_no,
            "passed":self.passed,
            "failures":self.failures
        })
    }
}

/// PRODUCTION_RULES: one chapter passes when it committed, has no hard fact or
/// confirmed continuity blocker, sits inside its length range (the 10% ceiling
/// included), and its final chapter, receipt, audit, plan, facts and memory can
/// all be read back and agree.
pub fn chapter_passes(inputs: &ChapterPassInputs) -> ChapterPass {
    let mut failures = Vec::new();
    if !inputs.committed {
        failures.push("CHAPTER_NOT_COMMITTED");
    }
    if inputs.hard_facts > 0 {
        failures.push("HARD_FACT");
    }
    if inputs.continuity_blockers > 0 {
        failures.push("CONTINUITY_BLOCKER");
    }
    if !inputs.range.accepts(inputs.characters) {
        failures.push("LENGTH_OUT_OF_RANGE");
    }
    if !inputs.artifacts_bound {
        failures.push("ARTIFACTS_NOT_BOUND");
    }
    if !inputs.facts_readable {
        failures.push("FACTS_UNREADABLE");
    }
    if !inputs.memory_readable {
        failures.push("MEMORY_UNREADABLE");
    }
    ChapterPass {
        chapter_no: inputs.chapter_no,
        passed: failures.is_empty(),
        failures,
    }
}

/// The ten-chapter acceptance result: every chapter of `expected_chapters`
/// present and passing, and the work's signing evaluation passed with the
/// platform confirmation recorded. The model review and the quality score stay
/// reference only, as the owner defined.
pub fn work_acceptance(
    signing_confirmed: bool,
    expected_chapters: u32,
    chapters: &[ChapterPass],
) -> Value {
    let passed_chapters = chapters
        .iter()
        .filter(|chapter| chapter.passed)
        .map(|chapter| chapter.chapter_no)
        .collect::<Vec<_>>();
    let failed_chapters = chapters
        .iter()
        .filter(|chapter| !chapter.passed)
        .map(|chapter| chapter.chapter_no)
        .collect::<Vec<_>>();
    let present = chapters
        .iter()
        .map(|chapter| chapter.chapter_no)
        .collect::<std::collections::BTreeSet<_>>();
    let missing_chapters = (1..=expected_chapters)
        .filter(|number| !present.contains(number))
        .collect::<Vec<_>>();
    let mut failures = Vec::new();
    if !signing_confirmed {
        failures.push("SIGNING_NOT_CONFIRMED");
    }
    if !failed_chapters.is_empty() {
        failures.push("CHAPTERS_FAILED");
    }
    if !missing_chapters.is_empty() {
        failures.push("CHAPTERS_MISSING");
    }
    json!({
        "overallStatus":if failures.is_empty() { "PASS" } else { "FAIL" },
        "signingConfirmed":signing_confirmed,
        "expectedChapters":expected_chapters,
        "passedChapters":passed_chapters,
        "failedChapters":failed_chapters,
        "missingChapters":missing_chapters,
        "failures":failures,
        "chapters":chapters.iter().map(ChapterPass::to_json).collect::<Vec<_>>()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn evaluate_clean() -> QualityReport {
        evaluate(&QualityInputs {
            chapter_id: "chap:1",
            body: "",
            body_digest: "digest",
            characters: 2100,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: &[],
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
        })
    }

    #[test]
    fn batch46_the_weights_and_thresholds_come_from_the_rule_contract() {
        let rules = rules();
        assert_eq!(rules.rule_version, "chapter-quality.r1");
        assert_eq!(rules.pass_score, 75);
        assert_eq!(rules.dimension_floor, 70);
        assert_eq!(
            rules
                .dimensions
                .iter()
                .map(|dimension| dimension.weight)
                .sum::<i64>(),
            100
        );
        assert_eq!(
            rules
                .dimensions
                .iter()
                .map(|dimension| dimension.name.as_str())
                .collect::<Vec<_>>(),
            [
                "plan_fulfilled",
                "continuity",
                "repetition",
                "style",
                "pacing"
            ]
        );
    }

    #[test]
    fn batch44_a_chapter_that_reaches_its_plan_passes() {
        let report = evaluate_clean();
        assert_eq!(report.overall, 100);
        assert_eq!(report.verdict, "PASS");
        assert!(report.dimensions.iter().all(|item| item.score == 100));
    }

    #[test]
    fn batch44_a_provable_hard_fact_blocks_the_chapter() {
        let hard = vec![json!({"code":"grid_count_mismatch"})];
        let report = evaluate(&QualityInputs {
            chapter_id: "chap:1",
            body: "",
            body_digest: "digest",
            characters: 2100,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: &[],
            hard_facts: &hard,
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
        });
        assert_eq!(report.verdict, "BLOCK");
        assert!(report.overall < 100);
    }

    #[test]
    fn batch44_a_plan_that_does_not_land_sends_the_chapter_to_review() {
        let missing = vec![json!({"code":"plan_scene_unfulfilled"})];
        let report = evaluate(&QualityInputs {
            chapter_id: "chap:1",
            body: "",
            body_digest: "digest",
            characters: 2100,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: &missing,
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
        });
        assert_eq!(report.verdict, "REVIEW");
    }

    #[test]
    fn batch44_repetition_and_style_are_measured_separately() {
        let remaining = codes(&["copied_sentence", "catchphrase", "rhythm_paragraph"]);
        let report = evaluate(&QualityInputs {
            chapter_id: "chap:1",
            body: "",
            body_digest: "digest",
            characters: 2100,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: &[],
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &remaining,
            rhythm_misses: 1,
        });
        let repetition = report
            .dimensions
            .iter()
            .find(|item| item.name == "repetition")
            .unwrap();
        let style = report
            .dimensions
            .iter()
            .find(|item| item.name == "style")
            .unwrap();
        assert_eq!(repetition.score, 60);
        assert_eq!(style.score, 75);
        assert_eq!(report.verdict, "REVIEW");
    }

    fn clean_chapter(chapter_no: u32) -> ChapterPass {
        chapter_passes(&ChapterPassInputs {
            chapter_no,
            committed: true,
            hard_facts: 0,
            continuity_blockers: 0,
            characters: 2100,
            range: ChapterLengthRange {
                min: 1800,
                max: 2200,
            },
            artifacts_bound: true,
            facts_readable: true,
            memory_readable: true,
        })
    }

    #[test]
    fn batch48_ten_clean_chapters_with_a_confirmed_signing_pass() {
        let chapters = (1..=10).map(clean_chapter).collect::<Vec<_>>();
        let acceptance = work_acceptance(true, 10, &chapters);
        assert_eq!(acceptance["overallStatus"], "PASS");
        assert_eq!(acceptance["passedChapters"].as_array().unwrap().len(), 10);
        assert!(acceptance["failures"].as_array().unwrap().is_empty());
    }

    #[test]
    #[allow(clippy::type_complexity)]
    fn batch48_each_passing_condition_is_measured_on_its_own() {
        let cases: [(&dyn Fn(&mut ChapterPassInputs), &str); 7] = [
            (
                &|inputs: &mut ChapterPassInputs| inputs.committed = false,
                "CHAPTER_NOT_COMMITTED",
            ),
            (
                &|inputs: &mut ChapterPassInputs| inputs.hard_facts = 1,
                "HARD_FACT",
            ),
            (
                &|inputs: &mut ChapterPassInputs| inputs.continuity_blockers = 1,
                "CONTINUITY_BLOCKER",
            ),
            (
                &|inputs: &mut ChapterPassInputs| inputs.characters = 1799,
                "LENGTH_OUT_OF_RANGE",
            ),
            (
                &|inputs: &mut ChapterPassInputs| inputs.artifacts_bound = false,
                "ARTIFACTS_NOT_BOUND",
            ),
            (
                &|inputs: &mut ChapterPassInputs| inputs.facts_readable = false,
                "FACTS_UNREADABLE",
            ),
            (
                &|inputs: &mut ChapterPassInputs| inputs.memory_readable = false,
                "MEMORY_UNREADABLE",
            ),
        ];
        for (change, code) in cases {
            let mut inputs = ChapterPassInputs {
                chapter_no: 1,
                committed: true,
                hard_facts: 0,
                continuity_blockers: 0,
                characters: 2100,
                range: ChapterLengthRange {
                    min: 1800,
                    max: 2200,
                },
                artifacts_bound: true,
                facts_readable: true,
                memory_readable: true,
            };
            change(&mut inputs);
            let chapter = chapter_passes(&inputs);
            assert!(!chapter.passed, "{code}");
            assert_eq!(chapter.failures, [code], "{code}");
        }
    }

    #[test]
    fn batch48_the_length_ceiling_allows_ten_percent_over_the_maximum() {
        let mut inputs = ChapterPassInputs {
            chapter_no: 1,
            committed: true,
            hard_facts: 0,
            continuity_blockers: 0,
            characters: 2420,
            range: ChapterLengthRange {
                min: 1800,
                max: 2200,
            },
            artifacts_bound: true,
            facts_readable: true,
            memory_readable: true,
        };
        assert!(chapter_passes(&inputs).passed);
        inputs.characters = 2421;
        assert_eq!(chapter_passes(&inputs).failures, ["LENGTH_OUT_OF_RANGE"]);
    }

    #[test]
    fn batch48_one_failing_chapter_or_a_missing_chapter_fails_the_work() {
        let mut chapters = (1..=10).map(clean_chapter).collect::<Vec<_>>();
        chapters[2] = chapter_passes(&ChapterPassInputs {
            chapter_no: 3,
            committed: true,
            hard_facts: 1,
            continuity_blockers: 0,
            characters: 2100,
            range: ChapterLengthRange {
                min: 1800,
                max: 2200,
            },
            artifacts_bound: true,
            facts_readable: true,
            memory_readable: true,
        });
        let acceptance = work_acceptance(true, 10, &chapters);
        assert_eq!(acceptance["overallStatus"], "FAIL");
        assert_eq!(acceptance["failedChapters"], json!([3]));
        assert!(acceptance["failures"]
            .as_array()
            .unwrap()
            .contains(&json!("CHAPTERS_FAILED")));

        let nine = work_acceptance(true, 10, &chapters[..9]);
        assert_eq!(nine["overallStatus"], "FAIL");
        assert_eq!(nine["missingChapters"], json!([10]));
    }

    #[test]
    fn batch48_without_a_confirmed_signing_the_work_does_not_pass() {
        let chapters = (1..=10).map(clean_chapter).collect::<Vec<_>>();
        let acceptance = work_acceptance(false, 10, &chapters);
        assert_eq!(acceptance["overallStatus"], "FAIL");
        assert_eq!(acceptance["failures"], json!(["SIGNING_NOT_CONFIRMED"]));
    }

    #[test]
    fn batch44_a_chapter_far_outside_the_range_loses_pacing_points() {
        let report = evaluate(&QualityInputs {
            chapter_id: "chap:1",
            body: "",
            body_digest: "digest",
            characters: 3200,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: &[],
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
        });
        let pacing = report
            .dimensions
            .iter()
            .find(|item| item.name == "pacing")
            .unwrap();
        assert_eq!(pacing.score, 0);
        assert_eq!(report.verdict, "REVIEW");
    }
}
