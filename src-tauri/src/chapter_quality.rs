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

/// S0-C (owner decision 2026-12-27): the project-level quality policy stored
/// in `project_settings`. `strict` is the default; an unknown or missing
/// value falls back to it so a new gate cannot be skipped by accident.
pub const DEFAULT_QUALITY_POLICY: &str = "strict";

pub fn normalized_quality_policy(value: Option<&str>) -> &'static str {
    match value.map(|policy| policy.trim().to_ascii_lowercase()).as_deref() {
        Some("balanced") => "balanced",
        _ => DEFAULT_QUALITY_POLICY,
    }
}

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
    pub evaluate_pacing: bool,
    pub range_min: i64,
    pub range_max: i64,
    /// Planned scene events, the planned outcome or the spine change that the
    /// prose never shows.
    pub unfulfilled: Option<&'a [Value]>,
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
    /// `strict` or `balanced`; empty or unknown reads as strict.
    pub quality_policy: &'a str,
    /// Readable findings the final prose still carries (code, quote, problem),
    /// recorded beside the scores so a repeated action or phrase is visible.
    pub remaining_findings: &'a [Value],
}

pub struct Dimension {
    pub name: &'static str,
    pub score: i64,
    pub weight: i64,
    pub evidence: String,
}

pub const OBSERVATION_SCORE_VERSION: &str = "chapter-quality.r2";

pub struct QualityReport {
    pub rule_version: &'static str,
    pub plan_fulfillment_measured: bool,
    pub overall: i64,
    pub verdict: &'static str,
    pub quality_policy: &'static str,
    /// Readable reasons behind the verdict, each with the policy action.
    pub verdict_reasons: Vec<Value>,
    pub dimensions: Vec<Dimension>,
    /// The hard facts and confirmed continuity blockers the verdict was built
    /// from, kept as counts so acceptance can read them without parsing prose.
    pub hard_facts: i64,
    pub continuity_blockers: i64,
    /// Advisory human-tone reading (humanity.r1). It is recorded beside the
    /// scored dimensions and never changes `overall` or `verdict`.
    pub humanity: crate::humanity::HumanityReport,
    /// Advisory craft readings: ending-hook strength, in-chapter time
    /// progression and (when supplied) plan-landing judgment. Under balanced
    /// they are recorded only; under strict the deterministic ones (timeline
    /// backstep and weak ending hook) also hold the chapter.
    pub observations: Value,
    /// Readable final findings carried into the report evidence.
    pub remaining_findings: Vec<Value>,
}

const HOOK_ACTION_CUES: &[&str] = &[
    "就在这时",
    "忽然",
    "突然",
    "刚要",
    "正要",
    "还没",
    "话音未落",
    "门外",
    "电话",
    "脚步",
    "响",
    "推开",
    "冲进",
    "转身",
    "抬眼",
];
const HOOK_SUMMARY_CUES: &[&str] = &["终于", "从此", "明白", "懂了", "原来", "注定", "一切", "以后"];

/// Deterministic ending-hook reading. It reads only the last paragraph:
/// a question, a clipped line, dialogue or an unfinished action keeps the
/// hook open; a reflective summary sentence closes it.
fn ending_hook_signal(body: &str) -> Value {
    let paragraphs = body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();
    let Some(last) = paragraphs.last().copied() else {
        return json!({"status":"unmeasured","score":0,"advisory":true,"evidence":"正文为空"});
    };
    let last_sentence = crate::chapter_craft::sentence_spans(last)
        .last()
        .map(|&(start, end)| last[start..end].trim().to_owned())
        .unwrap_or_else(|| last.to_owned());
    let sentence_chars = last_sentence.chars().count();
    let question = last.contains('？') || last.contains('?');
    let trimmed_end = last.trim_end_matches(|character| matches!(character, '”' | '"' | '」' | '』'));
    let clipped = trimmed_end.ends_with('…')
        || trimmed_end.ends_with('—')
        || trimmed_end.ends_with("……")
        || sentence_chars <= 14;
    let dialogue = last.contains('“') || last.contains('「') || last.contains('"');
    let action = HOOK_ACTION_CUES.iter().any(|cue| last.contains(cue));
    let summary = !question
        && HOOK_SUMMARY_CUES.iter().any(|cue| last.contains(cue))
        && last.trim_end_matches(|character| matches!(character, '”' | '"' | '」'))
            .ends_with('。');

    let mut score = 40i64;
    if question {
        score += 25;
    }
    if clipped {
        score += 20;
    }
    if dialogue {
        score += 15;
    }
    if action {
        score += 20;
    }
    if summary {
        score -= 25;
    }
    if last.chars().count() > 140 && !dialogue {
        score -= 10;
    }
    let score = score.clamp(0, 100);
    let status = if score >= 75 {
        "strong"
    } else if score >= 50 {
        "moderate"
    } else {
        "weak"
    };
    let evidence = last_sentence.chars().take(80).collect::<String>();
    json!({
        "status": status,
        "score": score,
        "advisory": true,
        "signals": {
            "question": question,
            "clippedEnding": clipped,
            "dialogue": dialogue,
            "unfinishedAction": action,
            "reflectiveSummary": summary,
        },
        "evidence": evidence,
    })
}

const TIME_TRANSITION_CUES: &[&str] = &[
    "第二天",
    "次日",
    "隔天",
    "翌日",
    "第三天",
    "几天后",
    "三天后",
    "回到家",
    "回到",
    "后来",
    "多年后",
    "那年",
    "从前",
    "小时候",
    "昨天",
    "前天",
    "一个月前",
];
const TIME_OF_DAY: &[(&[&str], i64)] = &[
    (&["凌晨", "寅时"], 0),
    (&["早上", "早晨", "清晨", "天亮", "卯时"], 1),
    (&["上午", "辰时", "巳时"], 2),
    (&["中午", "正午", "午时"], 3),
    (&["下午", "未时", "申时"], 4),
    (&["傍晚", "黄昏", "日落", "酉时"], 5),
    (&["晚上", "夜里", "夜晚", "入夜", "戌时", "亥时"], 6),
    (&["深夜", "午夜", "半夜", "子时", "丑时"], 7),
];

fn time_rank(paragraph: &str) -> Option<(i64, &'static str)> {
    let mut best: Option<(usize, i64, &'static str)> = None;
    for (words, rank) in TIME_OF_DAY {
        for word in *words {
            if let Some(index) = paragraph.find(word) {
                if best.is_none_or(|(best_index, _, _)| index < best_index) {
                    best = Some((index, *rank, word));
                }
            }
        }
    }
    best.map(|(_, rank, word)| (rank, word))
}

/// Deterministic in-chapter time reading: a later paragraph that names an
/// earlier time of day (夜晚 → 上午, 深夜 → 中午) without a transition cue
/// such as 第二天 is recorded as a possible timeline contradiction. It is
/// advisory because a deliberate flashback can do the same thing.
fn timeline_signal(body: &str) -> Value {
    let mut conflicts = Vec::new();
    let mut last: Option<(i64, &'static str)> = None;
    for (index, paragraph) in body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .enumerate()
    {
        if TIME_TRANSITION_CUES
            .iter()
            .any(|cue| paragraph.contains(cue))
        {
            last = None;
            continue;
        }
        let Some((rank, word)) = time_rank(paragraph) else {
            continue;
        };
        if let Some((previous_rank, previous_word)) = last {
            if rank + 2 <= previous_rank {
                conflicts.push(json!({
                    "paragraph": index + 1,
                    "from": previous_word,
                    "to": word,
                    "excerpt": paragraph.chars().take(60).collect::<String>(),
                }));
            }
        }
        last = Some((rank, word));
    }
    json!({
        "status": if conflicts.is_empty() { "ok" } else { "attention" },
        "conflicts": conflicts,
        "advisory": true,
    })
}

fn plan_landing_signal(judgment: Option<&Value>) -> Value {
    let Some(judgment) = judgment else {
        return json!({
            "status":"unmeasured",
            "advisory":true,
            "summary":"本次写作通道未调用计划落地判定，只保留观察。",
        });
    };
    let scenes = judgment.get("scenes").and_then(Value::as_array);
    match scenes {
        Some(scenes) if !scenes.is_empty() => {
            let total = scenes.len() as i64;
            let landed = scenes
                .iter()
                .filter(|scene| scene.get("landed").and_then(Value::as_bool) == Some(true))
                .count() as i64;
            let missed = scenes
                .iter()
                .filter_map(|scene| {
                    (scene.get("landed").and_then(Value::as_bool) != Some(true)).then(|| {
                        json!({
                            "scene":scene.get("scene").cloned().unwrap_or(Value::Null),
                            "problem":scene.get("problem").cloned().unwrap_or(Value::Null),
                        })
                    })
                })
                .collect::<Vec<_>>();
            let status = if landed == total {
                "landed"
            } else if landed == 0 {
                "missed"
            } else {
                "partial"
            };
            json!({
                "status":status,
                "landed":landed,
                "total":total,
                "missed":missed,
                "summary":judgment.get("summary").cloned().unwrap_or(Value::Null),
                "advisory":true,
            })
        }
        _ => json!({
            "status":"unmeasured",
            "advisory":true,
            "summary":"计划落地判定没有返回可读的场景结果，只保留观察。",
        }),
    }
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

fn finding_code_label(code: &str) -> &'static str {
    match code {
        "repeated_event" => "重复动作或事件",
        "copied_sentence" | "copied_span" => "照抄前文",
        "word_repetition" => "词句重复",
        "catchphrase" => "口头禅",
        "ending_repetition" | "template_ending" => "结尾雷同",
        "overused_phrase" => "高频短语",
        "detail_repetition" => "物件反复出现",
        _ if is_repetition_code(code) => "重复问题",
        _ => "写作问题",
    }
}

fn timeline_reason(conflict: &Value) -> String {
    format!(
        "第{}段出现「{}」后接「{}」，中间没有交代时间变化：{}",
        conflict["paragraph"],
        conflict["from"].as_str().unwrap_or(""),
        conflict["to"].as_str().unwrap_or(""),
        conflict["excerpt"].as_str().unwrap_or("")
    )
}

pub fn evaluate(inputs: &QualityInputs<'_>) -> QualityReport {
    let rules = rules();
    let policy = normalized_quality_policy(Some(inputs.quality_policy));
    let strict = policy == "strict";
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

    let ending_hook = ending_hook_signal(inputs.body);
    let timeline = timeline_signal(inputs.body);

    let continuity_score = clamp(
        100 - hard * continuity_rule.penalty_per_item
            - blockers * continuity_rule.penalty_per_blocker,
    );
    let repetition_score = clamp(100 - repeats * repetition_rule.penalty_per_item);
    let style_score = clamp(100 - rhythm * style_rule.penalty_per_item);
    let (pacing_score, pacing_evidence) = if inputs.evaluate_pacing {
        (
            100 - length_penalty(inputs.characters, inputs.range_min, inputs.range_max),
            format!(
                "{} 字，区间 {}-{}",
                inputs.characters, inputs.range_min, inputs.range_max
            ),
        )
    } else {
        (100, "当前写作通道未启用字数评分".to_owned())
    };

    let mut dimensions = Vec::with_capacity(5);
    if let Some(items) = inputs.unfulfilled {
        let unfulfilled = items.len() as i64;
        dimensions.push(Dimension {
            name: "plan_fulfilled",
            score: clamp(100 - unfulfilled * plan_rule.penalty_per_item),
            weight: plan_rule.weight,
            evidence: format!("未落地的计划项 {unfulfilled} 处"),
        });
    }
    dimensions.extend([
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
            evidence: if inputs.remaining_findings.is_empty() {
                format!("改写后仍在的高危重复问题 {repeats} 处（风格类提醒不计入评分）")
            } else {
                format!(
                    "改写后仍在的高危重复问题 {repeats} 处：{}",
                    inputs
                        .remaining_findings
                        .iter()
                        .filter_map(|finding| finding["code"].as_str())
                        .map(finding_code_label)
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join("、")
                )
            },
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
            evidence: pacing_evidence,
        },
    ]);

    let overall = dimensions
        .iter()
        .map(|dimension| dimension.score * dimension.weight)
        .sum::<i64>()
        / dimensions
            .iter()
            .map(|dimension| dimension.weight)
            .sum::<i64>();

    let mut verdict_reasons = Vec::new();
    if hard > 0 {
        verdict_reasons.push(json!({
            "code":"HARD_FACTS",
            "blocking":true,
            "policy":policy,
            "action":"HOLD",
            "evidence":format!("可证伪硬伤 {hard} 处，必须先处理"),
        }));
    }
    if blockers > 0 {
        verdict_reasons.push(json!({
            "code":"CONTINUITY_BLOCKERS",
            "blocking":true,
            "policy":policy,
            "action":"HOLD",
            "evidence":format!("已确认连续性问题 {blockers} 处，必须先处理"),
        }));
    }
    if overall < rules.pass_score {
        verdict_reasons.push(json!({
            "code":"OVERALL_BELOW_PASS",
            "blocking":true,
            "policy":policy,
            "action":"HOLD",
            "evidence":format!("总分 {overall} 低于通过线 {}", rules.pass_score),
        }));
    }
    for dimension in &dimensions {
        if dimension.score < rules.dimension_floor {
            verdict_reasons.push(json!({
                "code":format!("DIMENSION_{}", dimension.name.to_ascii_uppercase()),
                "blocking":true,
                "policy":policy,
                "action":"HOLD",
                "evidence":format!("{}：{}", dimension.name, dimension.evidence),
            }));
        }
    }
    // S0-C (owner decision 2026-12-27): strict blocks only the deterministic
    // soft readings (an unexplained timeline backstep, a weak ending hook).
    // Humanity and plan landing stay advisory under both policies.
    if strict {
        if timeline["status"] == "attention" {
            for conflict in timeline["conflicts"].as_array().into_iter().flatten() {
                verdict_reasons.push(json!({
                    "code":"SOFT_TIMELINE_REGRESSION",
                    "blocking":true,
                    "policy":policy,
                    "action":"HOLD",
                    "evidence":timeline_reason(conflict),
                }));
            }
        }
        if ending_hook["status"] == "weak" {
            verdict_reasons.push(json!({
                "code":"SOFT_WEAK_ENDING_HOOK",
                "blocking":true,
                "policy":policy,
                "action":"HOLD",
                "evidence":format!(
                    "结尾钩子偏弱（{} 分）：{}",
                    ending_hook["score"],
                    ending_hook["evidence"].as_str().unwrap_or("")
                ),
            }));
        }
    }

    let soft_blocking = verdict_reasons
        .iter()
        .any(|reason| reason["action"] == "HOLD" && reason["code"].as_str().is_some_and(|code| code.starts_with("SOFT_")));
    let verdict = if hard > 0 || blockers > 0 {
        "BLOCK"
    } else if overall < rules.pass_score
        || dimensions
            .iter()
            .any(|dimension| dimension.score < rules.dimension_floor)
        || soft_blocking
    {
        "REVIEW"
    } else {
        "PASS"
    };

    let humanity = crate::humanity::evaluate(inputs.body);
    QualityReport {
        rule_version: if inputs.unfulfilled.is_some() { rules.rule_version.as_str() } else { OBSERVATION_SCORE_VERSION },
        plan_fulfillment_measured: inputs.unfulfilled.is_some(),
        overall,
        verdict,
        quality_policy: policy,
        verdict_reasons,
        dimensions,
        hard_facts: hard,
        continuity_blockers: blockers,
        humanity,
        observations: json!({
            "endingHook":ending_hook,
            "timeline":timeline,
            "planLanding":plan_landing_signal(None),
        }),
        remaining_findings: inputs.remaining_findings.to_vec(),
    }
}

impl QualityReport {
    /// Attaches the model's plan-landing judgment as an advisory reading.
    /// Whether scenes landed never changes the scored overall or verdict.
    pub fn with_plan_judgment(mut self, judgment: Option<&Value>) -> Self {
        if let Some(observations) = self.observations.as_object_mut() {
            observations.insert("planLanding".into(), plan_landing_signal(judgment));
        }
        self
    }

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
        let strict = self.quality_policy == "strict";
        let mut findings = self
            .dimensions
            .iter()
            .filter(|dimension| dimension.score < 100)
            .map(|dimension| {
                let blocking = dimension.score < rules.dimension_floor
                    || (dimension.name == "continuity"
                        && (self.hard_facts > 0 || self.continuity_blockers > 0));
                json!({
                    "findingId":format!("quality:{}",dimension.name),
                    "dimension":dimension.name,
                    "severity":severity(dimension.score),
                    "evidence":[dimension.evidence],
                    "repairable":true,
                    "blocking":blocking,
                    "policyAction":if blocking {"HOLD"} else {"RECORD_ONLY"},
                })
            })
            .collect::<Vec<_>>();
        for (index, finding) in self.remaining_findings.iter().enumerate().take(8) {
            let code = finding["code"].as_str().unwrap_or("writing_issue");
            let label = finding_code_label(code);
            let mut evidence = finding["problem"]
                .as_str()
                .filter(|problem| !problem.trim().is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| label.to_owned());
            if let Some(quote) = finding["quote"].as_str().filter(|quote| !quote.is_empty()) {
                if !evidence.contains(quote) {
                    evidence.push_str(&format!("（原文：{quote}）"));
                }
            }
            findings.push(json!({
                "findingId":format!("quality:finding:{index}:{code}"),
                "dimension":if is_repetition_code(code) {"repetition"} else {"style"},
                "severity":if finding["severity"].as_str() == Some("HIGH") {"risk"} else {"attention"},
                "evidence":[format!("{label}：{evidence}")],
                "quote":finding["quote"].clone(),
                "repairable":true,
                "advisory":true,
                "blocking":false,
                "policyAction":"RECORD_ONLY",
            }));
        }
        // Human-tone findings are advisory: recorded for the author and the
        // next rewrite round, never counted into the scored verdict.
        if matches!(self.humanity.status, "attention" | "risk") {
            let evidence = if self.humanity.notes.is_empty() {
                vec![format!("机器味风险评分 {}", self.humanity.score)]
            } else {
                self.humanity.notes.clone()
            };
            findings.push(json!({
                "findingId":"quality:humanity",
                "dimension":"humanity",
                "severity":if self.humanity.status == "risk" { "risk" } else { "attention" },
                "evidence":evidence,
                "repairable":true,
                "advisory":true,
                "blocking":false,
                "policyAction":"RECORD_ONLY",
                "score":self.humanity.score,
            }));
        }
        // Ending hook, in-chapter timeline and plan landing are recorded as
        // advisory observations: they surface blind spots to the author and
        // the repair hints, and never change the scored verdict.
        if let Some(hook) = self.observations.get("endingHook") {
            if hook["status"] == "weak" {
                let blocking = strict;
                findings.push(json!({
                    "findingId":"quality:ending_hook",
                    "dimension":"endingHook",
                    "severity":if blocking {"risk"} else {"attention"},
                    "evidence":[format!("结尾停在：{}", hook["evidence"].as_str().unwrap_or(""))],
                    "repairable":true,
                    "advisory":!blocking,
                    "blocking":blocking,
                    "policyAction":if blocking {"HOLD"} else {"RECORD_ONLY"},
                    "score":hook["score"],
                }));
            }
        }
        if let Some(timeline) = self.observations.get("timeline") {
            if timeline["status"] != "ok" {
                let evidence = timeline["conflicts"]
                    .as_array()
                    .map(|conflicts| {
                        conflicts.iter().map(timeline_reason).collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let blocking = strict;
                findings.push(json!({
                    "findingId":"quality:timeline",
                    "dimension":"timeline",
                    "severity":if blocking {"risk"} else {"attention"},
                    "evidence":evidence,
                    "repairable":true,
                    "advisory":!blocking,
                    "blocking":blocking,
                    "policyAction":if blocking {"HOLD"} else {"RECORD_ONLY"},
                }));
            }
        }
        if let Some(plan_landing) = self.observations.get("planLanding") {
            if matches!(plan_landing["status"].as_str(), Some("missed" | "partial")) {
                let evidence = plan_landing["missed"]
                    .as_array()
                    .map(|missed| {
                        missed
                            .iter()
                            .map(|scene| {
                                format!(
                                    "第{}场：{}",
                                    scene["scene"],
                                    scene["problem"].as_str().unwrap_or("未落地")
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                findings.push(json!({
                    "findingId":"quality:plan_landing",
                    "dimension":"planLanding",
                    "severity":if plan_landing["status"] == "missed" { "risk" } else { "attention" },
                    "evidence":evidence,
                    "repairable":true,
                    "advisory":true,
                    "blocking":false,
                    "policyAction":"RECORD_ONLY",
                    "status":plan_landing["status"],
                }));
            }
        }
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
            "ruleVersion":self.rule_version,
            "planFulfillmentStatus":if self.plan_fulfillment_measured { "MEASURED" } else { "OBSERVATION_ONLY" },
            "chapterId":chapter_id,
            "bodyDigest":body_digest,
            "characters":characters,
            "overallScore":self.overall,
            "verdict":self.verdict,
            "qualityPolicy":self.quality_policy,
            "policy":{
                "name":self.quality_policy,
                "softGate":if strict {"HOLD"} else {"RECORD_ONLY"},
                "hardGate":"HOLD",
            },
            "verdictReasons":self.verdict_reasons,
            "hardFacts":self.hard_facts,
            "continuityBlockers":self.continuity_blockers,
            "softOnly":false,
            "evaluatorKind":"DETERMINISTIC_RULES",
            "passScore":rules.pass_score,
            "dimensionFloor":rules.dimension_floor,
            "dimensions":dimensions,
            "advisoryDimensions":["humanity","endingHook","timeline","planLanding"],
            "humanity":self.humanity.payload(),
            "advisorySignals":self.observations,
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
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: Some(&[]),
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
            quality_policy: "balanced",
            remaining_findings: &[],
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
    fn an_observational_plan_has_no_score_or_weight() {
        let report = evaluate(&QualityInputs {
            chapter_id: "chap:1",
            body: "",
            body_digest: "digest",
            characters: 2100,
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: None,
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &codes(&["repetition"]),
            rhythm_misses: 0,
            quality_policy: "balanced",
            remaining_findings: &[],
        });
        assert_eq!(report.overall, 95);
        assert_eq!(report.dimensions.iter().map(|dimension| dimension.weight).sum::<i64>(), 65);
        let payload = report.payload("chap:1", "digest", 2100);
        assert_eq!(payload["ruleVersion"], OBSERVATION_SCORE_VERSION);
        assert_eq!(payload["planFulfillmentStatus"], "OBSERVATION_ONLY");
        assert!(payload["dimensions"].get("plan_fulfilled").is_none());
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
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: Some(&[]),
            hard_facts: &hard,
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
            quality_policy: "balanced",
            remaining_findings: &[],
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
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: Some(&missing),
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
            quality_policy: "balanced",
            remaining_findings: &[],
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
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: Some(&[]),
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &remaining,
            rhythm_misses: 1,
            quality_policy: "balanced",
            remaining_findings: &[],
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
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: Some(&[]),
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
            quality_policy: "balanced",
            remaining_findings: &[],
        });
        let pacing = report
            .dimensions
            .iter()
            .find(|item| item.name == "pacing")
            .unwrap();
        assert_eq!(pacing.score, 0);
        assert_eq!(report.verdict, "REVIEW");
    }

    #[test]
    fn humanity_report_is_advisory_and_never_changes_the_scored_verdict() {
        let body = [
            "沈砚走进铺子，看到柜台后面站着一个穿灰衣的老人，他心里想这件事不会简单。",
            "沈砚打开木匣，发现里面放着一张发黄的纸条，他意识到这是父亲留下的线索。",
            "沈砚抬头看向窗外，看到街上的雨已经停了，他感到一阵说不出的疲惫。",
            "沈砚拿起桌上的铜钥匙，看到钥匙上面刻着一个字，他知道这把钥匙很重要。",
            "沈砚转身关上门，看到墙角堆着三只木箱，他心里明白今晚必须查清楚。",
            "沈砚坐到灯下，看到纸条上写着：三月十七夜，钟楼，带钥匙。",
            "沈砚把纸条折好，看到窗外的月光像一层霜，他知道时间不多了。",
            "沈砚站起身往外走，看到巷口有两个人影，他意识到自己被人盯上了。",
            "沈砚走过三条街，看到钟楼的影子仿佛在诉说一个秘密，他不由得加快了脚步。",
            "沈砚停在钟楼下面，看到门虚掩着，他深吸一口气，推门走了进去。",
        ]
        .join("\n\n");
        let report = evaluate(&QualityInputs {
            chapter_id: "chap:1",
            body: &body,
            body_digest: "digest",
            characters: 2100,
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: None,
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
            quality_policy: "balanced",
            remaining_findings: &[],
        });
        assert_eq!(report.verdict, "PASS");
        assert_eq!(report.overall, 100);
        assert!(matches!(report.humanity.status, "attention" | "risk"));
        let payload = report.payload("chap:1", "digest", 2100);
        assert_eq!(payload["humanity"]["advisory"], true);
        assert!(payload["humanity"]["score"].as_i64().unwrap() < 82);
        assert_eq!(
            payload["advisoryDimensions"],
            json!(["humanity", "endingHook", "timeline", "planLanding"])
        );
        assert!(payload["advisorySignals"]["endingHook"]["status"].is_string());
        assert!(payload["advisorySignals"]["timeline"]["status"].is_string());
        assert_eq!(payload["advisorySignals"]["planLanding"]["status"], "unmeasured");
        assert!(payload["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["findingId"] == "quality:humanity" && finding["advisory"] == true));
        // The scored dimensions stay exactly the four weighted ones.
        assert!(!payload["dimensions"].as_object().unwrap().contains_key("humanity"));
    }

    #[test]
    fn ending_hook_parser_keeps_weak_and_strong_readings_apart() {
        let weak = ending_hook_signal("雨停了。\n他终于明白，这一切都是注定。");
        assert_eq!(weak["status"], "weak");
        assert_eq!(weak["signals"]["reflectiveSummary"], true);
        let strong = ending_hook_signal("雨停了。\n“那扇门后头，到底藏着谁？”");
        assert_eq!(strong["status"], "strong");
        assert_eq!(strong["signals"]["question"], true);
        let clipped = ending_hook_signal("雨停了。\n门忽然开了。\n他没回头。");
        assert!(clipped["score"].as_i64().unwrap() >= 50);
    }

    #[test]
    fn timeline_observation_flags_an_unexplained_backstep_only_as_advisory() {
        let conflict = timeline_signal("晚上，铺子早关了门。\n上午的雨还在窗台上滴。");
        assert_eq!(conflict["status"], "attention");
        assert_eq!(conflict["conflicts"].as_array().unwrap().len(), 1);
        let explained = timeline_signal("晚上，铺子早关了门。\n第二天上午，雨还在窗台上滴。");
        assert_eq!(explained["status"], "ok");
        let forward = timeline_signal("傍晚，他出了门。\n夜里，钟楼敲了三下。");
        assert_eq!(forward["status"], "ok");
        // S0-C: traditional hour names are read the same way, so a real
        // chapter that goes from 戌时 back to 巳时 is caught.
        let traditional = timeline_signal("戌时，钟楼上的灯灭了。\n巳时，他却又站在钟楼下面。");
        assert_eq!(traditional["status"], "attention");
        assert_eq!(traditional["conflicts"][0]["from"], "戌时");
        assert_eq!(traditional["conflicts"][0]["to"], "巳时");
        let traditional_forward = timeline_signal("巳时，他出了门。\n戌时，钟楼敲了三下。");
        assert_eq!(traditional_forward["status"], "ok");
    }

    fn policy_inputs<'a>(body: &'a str, policy: &'a str) -> QualityInputs<'a> {
        QualityInputs {
            chapter_id: "chap:1",
            body,
            body_digest: "digest",
            characters: 2100,
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: None,
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
            quality_policy: policy,
            remaining_findings: &[],
        }
    }

    #[test]
    fn owner_20261227_strict_holds_only_the_deterministic_soft_readings() {
        let backstep = "晚上，铺子早关了门。\n上午的雨还在窗台上滴。";
        let strict = evaluate(&policy_inputs(backstep, "strict"));
        assert_eq!(strict.verdict, "REVIEW");
        assert_eq!(strict.quality_policy, "strict");
        let payload = strict.payload("chap:1", "digest", 2100);
        assert_eq!(payload["qualityPolicy"], "strict");
        assert_eq!(payload["policy"]["softGate"], "HOLD");
        assert!(payload["verdictReasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "SOFT_TIMELINE_REGRESSION"
                && reason["blocking"] == true
                && reason["evidence"].as_str().unwrap().contains("晚上")
                && reason["evidence"].as_str().unwrap().contains("上午")));
        assert!(payload["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["findingId"] == "quality:timeline"
                && finding["blocking"] == true
                && finding["policyAction"] == "HOLD"));
        let balanced = evaluate(&policy_inputs(backstep, "balanced"));
        assert_eq!(balanced.verdict, "PASS");
        let balanced_payload = balanced.payload("chap:1", "digest", 2100);
        assert_eq!(balanced_payload["policy"]["softGate"], "RECORD_ONLY");
        assert!(balanced_payload["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["findingId"] == "quality:timeline"
                && finding["advisory"] == true
                && finding["blocking"] == false));

        // A calm reflective ending is weak; strict holds it, balanced records it.
        let weak = "他推门走进铺子。\n雨停了。他终于明白，这一切都是注定。";
        let strict_hook = evaluate(&policy_inputs(weak, "strict"));
        assert_eq!(strict_hook.verdict, "REVIEW");
        assert!(strict_hook.verdict_reasons.iter().any(|reason| {
            reason["code"] == "SOFT_WEAK_ENDING_HOOK" && reason["blocking"] == true
        }));
        let balanced_hook = evaluate(&policy_inputs(weak, "balanced"));
        assert_eq!(balanced_hook.verdict, "PASS");

        // Humanity and plan landing never change the verdict, strict included.
        let strong = "他推门走进铺子，把灯放在柜台上。\n“那扇门后头，到底藏着谁？”";
        let with_landing = evaluate(&policy_inputs(strong, "strict"))
            .with_plan_judgment(Some(&json!({
                "scenes":[{"scene":1,"landed":true,"problem":""},{"scene":2,"landed":false,"problem":"没有写出找到铜钥匙"}],
                "summary":"第二场没有落地。"
            })));
        assert_eq!(with_landing.verdict, "PASS");
        assert_eq!(
            with_landing.observations["planLanding"]["status"],
            "partial"
        );
    }

    #[test]
    fn owner_20261227_every_gate_is_covered_under_both_policies() {
        let clean = "他推门走进铺子，把灯放在柜台上。\n“那扇门后头，到底藏着谁？”";
        let cases = [
            ("hard facts", json!({"hard":true}), "BLOCK", "BLOCK"),
            ("continuity blocker", json!({"blockers":1}), "BLOCK", "BLOCK"),
            ("length out of range", json!({"characters":3200}), "REVIEW", "REVIEW"),
            (
                "repetition",
                json!({"codes":["word_repetition","word_repetition","word_repetition"]}),
                "REVIEW",
                "REVIEW",
            ),
            ("style rhythm", json!({"rhythm":3}), "REVIEW", "REVIEW"),
            ("weak ending hook", json!({"body":"他推门走进铺子。\n雨停了。他终于明白，这一切都是注定。"}), "REVIEW", "PASS"),
            ("timeline backstep", json!({"body":"晚上，铺子早关了门。\n上午的雨还在窗台上滴。"}), "REVIEW", "PASS"),
        ];
        for (name, overrides, strict_verdict, balanced_verdict) in cases {
            let body = overrides["body"].as_str().unwrap_or(clean);
            let codes = overrides["codes"]
                .as_array()
                .map(|codes| {
                    codes
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let hard = [json!({"findingId":"hard:1"})];
            let facts: &[Value] = if overrides["hard"].as_bool() == Some(true) {
                &hard
            } else {
                &[]
            };
            for (policy, expected) in [("strict", strict_verdict), ("balanced", balanced_verdict)] {
                let inputs = QualityInputs {
                    chapter_id: "chap:1",
                    body,
                    body_digest: "digest",
                    characters: overrides["characters"].as_i64().unwrap_or(2100),
                    evaluate_pacing: true,
                    range_min: 1800,
                    range_max: 2420,
                    unfulfilled: None,
                    hard_facts: facts,
                    continuity_blockers: overrides["blockers"].as_u64().unwrap_or(0) as usize,
                    remaining_codes: &codes,
                    rhythm_misses: overrides["rhythm"].as_u64().unwrap_or(0) as usize,
                    quality_policy: policy,
                    remaining_findings: &[],
                };
                assert_eq!(
                    evaluate(&inputs).verdict,
                    expected,
                    "case={name} policy={policy}"
                );
            }
        }
    }

    #[test]
    fn owner_20261227_remaining_findings_are_named_in_the_report() {
        let findings = [json!({
            "code":"repeated_event",
            "severity":"MEDIUM",
            "quote":"他的拇指不停搓着食指。",
            "problem":"这个动作在本章已经是第三次出现。",
            "suggestion":"换一个动作或删掉重复。"
        })];
        let mut inputs = policy_inputs("他推门走进铺子。\n“那扇门后头，到底藏着谁？”", "strict");
        inputs.remaining_findings = &findings;
        let payload = evaluate(&inputs).payload("chap:1", "digest", 2100);
        assert!(payload["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["findingId"].as_str().unwrap().contains("repeated_event")
                && finding["evidence"][0]
                    .as_str()
                    .unwrap()
                    .contains("重复动作或事件")
                && finding["evidence"][0]
                    .as_str()
                    .unwrap()
                    .contains("拇指不停搓着食指")));
        assert!(payload["dimensions"]["repetition"]["evidence"][0]
            .as_str()
            .unwrap()
            .contains("重复动作或事件"));
    }

    #[test]
    fn plan_landing_judgment_is_attached_as_advisory_and_never_changes_verdict() {
        let body = "雨停了。\n“那扇门后头，到底藏着谁？”";
        let base = evaluate(&QualityInputs {
            chapter_id: "chap:1",
            body,
            body_digest: "digest",
            characters: 2100,
            evaluate_pacing: true,
            range_min: 1800,
            range_max: 2420,
            unfulfilled: None,
            hard_facts: &[],
            continuity_blockers: 0,
            remaining_codes: &[],
            rhythm_misses: 0,
            quality_policy: "balanced",
            remaining_findings: &[],
        });
        let judgment = json!({
            "scenes":[
                {"scene":1,"landed":true,"problem":""},
                {"scene":2,"landed":false,"problem":"没有写出找到铜钥匙"}
            ],
            "summary":"第二场没有落地。"
        });
        let overall = base.overall;
        let verdict = base.verdict;
        let with_judgment = base.with_plan_judgment(Some(&judgment));
        assert_eq!(with_judgment.overall, overall);
        assert_eq!(with_judgment.verdict, verdict);
        let payload = with_judgment.payload("chap:1", "digest", 2100);
        assert_eq!(payload["advisorySignals"]["planLanding"]["status"], "partial");
        assert_eq!(payload["advisorySignals"]["planLanding"]["landed"], 1);
        assert_eq!(payload["advisorySignals"]["planLanding"]["total"], 2);
        assert!(payload["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["findingId"] == "quality:plan_landing"
                && finding["advisory"] == true));
    }
}
