//! LD-1: the output spec of each model step (`contracts/model-output/`).
//!
//! One spec per step tells the model the shape of its reply (it is appended
//! to the system prompt) and checks the reply; a reply off the spec is sent
//! back once with what was wrong.

use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/// Error prefix of a reply that does not match its step's spec.
pub const OFF_SPEC: &str = "P01_MODEL_OUTPUT_SPEC";

/// How many spec violations are reported back to the model.
const REPORTED_VIOLATIONS: usize = 5;

/// Each spec and the model steps it covers.
const SPECS: &[(&[&str], &str)] = &[
    (
        &["RENDER_CHAPTER_CRAFT", "RENDER_CHAPTER"],
        include_str!("../../contracts/model-output/chapter-body.schema.json"),
    ),
    (
        &["ADJUST_CHAPTER_LENGTH"],
        include_str!("../../contracts/model-output/chapter-length-adjustment.schema.json"),
    ),
    (
        &["CUT_CHAPTER"],
        include_str!("../../contracts/model-output/cut-chapter.schema.json"),
    ),
    (
        &["REWRITE_PASSAGES"],
        include_str!("../../contracts/model-output/rewrite-passages.schema.json"),
    ),
    (
        &["AUDIT_EXTRACT"],
        include_str!("../../contracts/model-output/audit-extract.schema.json"),
    ),
    (
        &["CHECK_CONTINUITY"],
        include_str!("../../contracts/model-output/check-continuity.schema.json"),
    ),
    (
        &["CONFIRM_NARRATIVE_CONTINUITY"],
        include_str!("../../contracts/model-output/confirm-narrative-continuity.schema.json"),
    ),
    (
        &["SELECT_MAIN_EVENT"],
        include_str!("../../contracts/model-output/main-event-selection.schema.json"),
    ),
    (
        &["VERIFY_STAGE_STEP"],
        include_str!("../../contracts/model-output/verify-stage-step.schema.json"),
    ),
    (
        &["CHECK_BOOK_CONTINUATION"],
        include_str!("../../contracts/model-output/check-book-continuation.schema.json"),
    ),
    (
        &["CONFIRM_BOOK_CONTINUATION"],
        include_str!("../../contracts/model-output/confirm-book-continuation.schema.json"),
    ),
    (
        &["REPAIR_BOOK_PRESSURE"],
        include_str!("../../contracts/model-output/repair-book-pressure.schema.json"),
    ),
    (
        &["GENERATE_STORY_BIBLE"],
        include_str!("../../contracts/model-output/story-bible.schema.json"),
    ),
    (
        &["GENERATE_STORY_DIRECTIONS"],
        include_str!("../../contracts/model-output/story-directions.schema.json"),
    ),
];

/// A spec and its compiled validator.
struct Spec {
    schema: Value,
    validator: jsonschema::Validator,
}

fn spec(capability: &str) -> Option<&'static Spec> {
    static COMPILED: OnceLock<Vec<Spec>> = OnceLock::new();
    let compiled = COMPILED.get_or_init(|| {
        SPECS
            .iter()
            .map(|(_, source)| {
                let schema: Value =
                    serde_json::from_str(source).expect("model output spec is JSON");
                let validator =
                    jsonschema::draft202012::new(&schema).expect("model output spec is a schema");
                Spec { schema, validator }
            })
            .collect()
    });
    SPECS
        .iter()
        .position(|(capabilities, _)| capabilities.contains(&capability))
        .map(|index| &compiled[index])
}

/// `Err(P01_MODEL_OUTPUT_SPEC:…)` listing where `payload` is off the spec.
pub fn check(capability: &str, payload: &Value) -> Result<(), String> {
    let Some(spec) = spec(capability) else {
        return Ok(());
    };
    let violations = spec
        .validator
        .iter_errors(payload)
        .take(REPORTED_VIOLATIONS)
        .map(|error| {
            let path = error.instance_path().to_string();
            format!("{} {error}", if path.is_empty() { "/" } else { &path })
        })
        .collect::<Vec<_>>();
    if violations.is_empty() {
        Ok(())
    } else {
        Err(format!("{OFF_SPEC}:{}", violations.join("; ")))
    }
}

/// The part of the step input that `normalize` needs to resolve a benign
/// omission (currently the numbered body sentences for a missing
/// `narrativeIssues[].sentence`). Kept small so the full input can move into
/// the transport.
pub fn normalization_context(capability: &str, input: &Value) -> Value {
    if matches!(capability, "CHECK_CONTINUITY" | "CONFIRM_NARRATIVE_CONTINUITY") {
        input.get("bodySentences").cloned().unwrap_or(Value::Null)
    } else {
        Value::Null
    }
}

/// WRITE-04 (2026-12-22): a reply can say the same thing as the spec while
/// writing one harmless shape differently — an explicitly null empty key, a
/// missing default-false flag, or a sentence number the quoted body text
/// already identifies. Those were rejected as off-spec and resent once,
/// spending a chapter's model-run quota for nothing. Normalize only the
/// equivalent forms below; anything that could change meaning still fails.
pub fn normalize(capability: &str, mut payload: Value, sentences: &Value) -> Value {
    let Some(object) = payload.as_object_mut() else {
        return payload;
    };
    match capability {
        "VERIFY_STAGE_STEP" => normalize_verify_stage_step(object),
        "CHECK_CONTINUITY" => normalize_continuity(object, sentences, true),
        "CONFIRM_NARRATIVE_CONTINUITY" => normalize_continuity(object, sentences, false),
        "AUDIT_EXTRACT" => normalize_audit_extract(object),
        _ => {}
    }
    payload
}

fn normalize_verify_stage_step(object: &mut Map<String, Value>) {
    // `{"stageStepCompletion": {…}, "stageStepProgress": null}` means the same
    // as omitting the null key; the schema's `oneOf` rejects the explicit null.
    if object.get("stageStepProgress").is_some_and(Value::is_null) {
        object.remove("stageStepProgress");
    }
    for key in ["stageStepCompletion", "stageStepProgress"] {
        let Some(selection) = object.get_mut(key).and_then(Value::as_object_mut) else {
            continue;
        };
        strip_null_source_chapter(selection);
        if let Some(parts) = selection
            .get_mut("evidenceParts")
            .and_then(Value::as_array_mut)
        {
            for part in parts {
                if let Some(part) = part.as_object_mut() {
                    strip_null_source_chapter(part);
                }
            }
        }
    }
}

/// `sourceChapter: null` means the current chapter, the same as omitting it;
/// the citation schema only accepts a positive integer when present.
fn strip_null_source_chapter(object: &mut Map<String, Value>) {
    if object.get("sourceChapter").is_some_and(Value::is_null) {
        object.remove("sourceChapter");
    }
}

fn normalize_continuity(object: &mut Map<String, Value>, sentences: &Value, check: bool) {
    if check {
        if let Some(contradictions) = object
            .get_mut("contradictions")
            .and_then(Value::as_array_mut)
        {
            for item in contradictions {
                let Some(item) = item.as_object_mut() else {
                    continue;
                };
                if item.get("impossibleTogether").map_or(true, Value::is_null) {
                    // The reader treats anything but `true` as not proven; the
                    // schema required the flag but the omission cannot mean true.
                    item.insert("impossibleTogether".into(), Value::Bool(false));
                }
            }
        }
    }
    if let Some(issues) = object
        .get_mut("narrativeIssues")
        .and_then(Value::as_array_mut)
    {
        for issue in issues {
            let Some(issue) = issue.as_object_mut() else {
                continue;
            };
            if issue.get("hardEvidence").is_some_and(Value::is_null) {
                issue.remove("hardEvidence");
            }
            if issue.get("sentence").map_or(true, Value::is_null) {
                if let Some(sentence) = sentence_for_quote(
                    issue.get("currentQuote").and_then(Value::as_str),
                    sentences,
                ) {
                    issue.insert("sentence".into(), json!(sentence));
                }
            }
        }
    }
}

/// Find the one sentence number whose text (or a short run of consecutive
/// sentences) contains `quote`. Ambiguous or missing text returns None so the
/// spec check still sends the reply back instead of guessing a sentence.
fn sentence_for_quote(quote: Option<&str>, sentences: &Value) -> Option<u64> {
    let quote = compact_text(quote?);
    if quote.is_empty() {
        return None;
    }
    let list = sentences
        .as_array()?
        .iter()
        .filter_map(|sentence| {
            Some((
                sentence.get("number")?.as_u64()?,
                compact_text(sentence.get("text")?.as_str()?),
            ))
        })
        .collect::<Vec<_>>();
    if list.is_empty() {
        return None;
    }
    let mut hits = Vec::new();
    for start in 0..list.len() {
        let mut joined = String::new();
        for end in start..(start + 3).min(list.len()) {
            joined.push_str(&list[end].1);
            if let Some(offset) = joined.find(&quote) {
                // The quote must start in this sentence; otherwise the same
                // quote would also match every earlier sentence's window.
                if start == end || offset < list[start].1.len() {
                    hits.push(list[start].0);
                }
                break;
            }
        }
    }
    (hits.len() == 1).then(|| hits[0])
}

fn compact_text(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn normalize_audit_extract(object: &mut Map<String, Value>) {
    // The prompt already requires empty arrays to be written; an omitted
    // empty list means no cited range, not a different audit.
    if object.get("evidenceRanges").map_or(true, Value::is_null) {
        object.insert("evidenceRanges".into(), json!([]));
    }
    if object.get("unresolvedHard").map_or(true, Value::is_null) {
        // Only a completeness value that rules out unresolved hard findings
        // can fill the flag; anything else stays missing and is resent.
        match object.get("auditCompleteness").and_then(Value::as_str) {
            Some("COMPLETE_NO_CHANGE" | "COMPLETE_WITH_DELTA") => {
                object.insert("unresolvedHard".into(), Value::Bool(false));
            }
            Some("UNRESOLVED_HARD") => {
                object.insert("unresolvedHard".into(), Value::Bool(true));
            }
            _ => {}
        }
    }
}

/// The part of the system prompt that states the spec, if the step has one.
pub fn prompt_section(capability: &str) -> Option<String> {
    spec(capability).map(|spec| {
        format!(
            "The reply must be valid against this JSON Schema: {}",
            spec.schema
        )
    })
}

#[cfg(test)]
mod tests {
    /// Model steps without an output spec, and why their replies cannot
    /// fail a run unnoticed.
    const UNSPECIFIED_STEPS: [(&str, &str); 16] = [
        (
            "PLAN_STRATEGY",
            "r1 plans: the plan contract sends a reply back to the planner",
        ),
        (
            "CHECK_PLAN_LANDING",
            "the judgment is recorded for real-run observation only; a malformed reply never stops the chapter",
        ),
        (
            "PLAN_CHAPTER_CRAFT",
            "the plan checks and contract send a reply back to the planner",
        ),
        (
            "PLAN_BOOK_DIRECTION",
            "the direction checks send a reply back; one that still fails keeps the template",
        ),
        (
            "PLAN_VOLUME_DIRECTION",
            "the stage checks send a reply back; one that still fails keeps the handoff's plan",
        ),
        (
            "REPAIR_CANDIDATE",
            "retired from production (owner decision 2026-10-24)",
        ),
        (
            "CLASSIFY_ASSISTANT_INTENT",
            "a failed reply falls back to keyword routing",
        ),
        (
            "PLAN_ASSISTANT_QUERY",
            "every step is checked against the planner menu and the directory; a failed reply keeps the fixed plan",
        ),
        (
            "COMPOSE_ASSISTANT_ANSWER",
            "every sentence must cite a returned record; a failed reply keeps the diagnostic finding",
        ),
        (
            "CHECK_ASSISTANT_ANSWER",
            "only positively reviewed sentences with returned records can be displayed",
        ),
        (
            "DRAFT_SETUP_CHANGE",
            "the story bible owner checks the draft; a failed reply falls back to a text-only proposal",
        ),
        (
            "DRAFT_PLAN_CHANGE",
            "the planning owner checks the draft; a failed reply falls back to a text-only proposal",
        ),
        (
            "CHECK_SETUP_CONFLICTS",
            "advisory: picks outside the candidates are ignored; a failed reply leaves the literal matches",
        ),
        (
            "OPENING_SIGNING_EVALUATION",
            "checked against the S35 skill's own outputSchema",
        ),
        (
            "REVIEW_CHAPTER",
            "advisory: a failed review is recorded, the chapter goes on",
        ),
        (
            "TEST_PROVIDER",
            "a connection test, never part of production",
        ),
    ];

    #[test]
    fn every_model_step_has_an_output_spec_or_a_reason_for_none() {
        // QC-1 (2026-10-30, sixth acceptance run): a step without a spec
        // failed a whole run on one missing field.
        let source = include_str!("provider.rs");
        let steps = source
            .lines()
            .filter_map(|line| {
                let rest = line.trim_start().strip_prefix('"')?;
                let (step, after) = rest.split_once('"')?;
                let prompt = after.trim_start().strip_prefix("=>")?.trim_start();
                (step.chars().all(|c| c.is_ascii_uppercase() || c == '_')
                    && (prompt.starts_with("\"Return JSON") || prompt.starts_with("concat!(")))
                .then_some(step)
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert!(steps.len() >= 15, "{steps:?}");
        for step in steps {
            assert!(
                spec(step).is_some() || UNSPECIFIED_STEPS.iter().any(|(name, _)| *name == step),
                "{step} has no output spec and no reason for none"
            );
        }
    }

    #[test]
    fn the_story_bible_spec_refuses_the_quote_marks_the_setup_refuses() {
        let pattern = spec("GENERATE_STORY_BIBLE").unwrap().schema["properties"]["bibles"]["items"]
            ["properties"]["protagonist"]["properties"]["innerVoiceStyle"]["pattern"]
            .as_str()
            .unwrap()
            .to_owned();
        for mark in crate::craft_setup::QUOTE_MARKS {
            assert!(pattern.contains(*mark), "{mark}");
        }
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn a_reply_without_a_required_field_names_the_field() {
        let error = check("RENDER_CHAPTER_CRAFT", &json!({"text":"正文"})).unwrap_err();
        assert!(
            error.starts_with(OFF_SPEC) && error.contains("body"),
            "{error}"
        );
        assert!(check("RENDER_CHAPTER_CRAFT", &json!({"body":"正文"})).is_ok());
    }

    #[test]
    fn a_step_without_a_spec_is_not_checked() {
        assert!(check("TEST_PROVIDER", &json!(1)).is_ok());
        assert!(prompt_section("TEST_PROVIDER").is_none());
    }

    #[test]
    fn every_spec_compiles() {
        for (capabilities, _) in SPECS {
            assert!(spec(capabilities[0]).is_some());
        }
    }

    #[test]
    fn explicit_null_stage_progress_keeps_a_valid_completion_without_a_resend() {
        let payload = json!({
            "stageStepCompletion": {
                "evidenceParts": [{
                    "condition": 1,
                    "firstSentence": 60,
                    "outcomeSentence": 64,
                    "actionQuote": "“这一格，今天下午随批销毁。”",
                    "outcomeQuote": "他把簿子合上，拍在台面上。",
                    "sourceChapter": null
                }]
            },
            "stageStepProgress": null
        });
        assert!(check("VERIFY_STAGE_STEP", &payload).is_err());
        let normalized = normalize("VERIFY_STAGE_STEP", payload, &Value::Null);
        assert!(
            check("VERIFY_STAGE_STEP", &normalized).is_ok(),
            "{normalized}"
        );
        assert!(normalized.get("stageStepProgress").is_none());
        assert!(normalized["stageStepCompletion"]["evidenceParts"][0]
            .get("sourceChapter")
            .is_none());
    }

    #[test]
    fn omitted_empty_audit_lists_are_filled_only_when_completeness_rules_out_hard_findings() {
        let mut payload = json!({
            "qualityFindings": [],
            "canonCandidates": [],
            "knowledgeCandidates": [],
            "continuityCandidates": [],
            "taskProgressCandidates": [],
            "revealedReservationRefs": [],
            "auditCompleteness": "COMPLETE_WITH_DELTA"
        });
        assert!(check("AUDIT_EXTRACT", &payload).is_err());
        let normalized = normalize("AUDIT_EXTRACT", payload.clone(), &Value::Null);
        assert!(check("AUDIT_EXTRACT", &normalized).is_ok(), "{normalized}");
        assert_eq!(normalized["evidenceRanges"], json!([]));
        assert_eq!(normalized["unresolvedHard"], json!(false));

        payload["auditCompleteness"] = json!("INCOMPLETE");
        let unfinished = normalize("AUDIT_EXTRACT", payload, &Value::Null);
        assert!(unfinished.get("unresolvedHard").is_none());
        assert!(check("AUDIT_EXTRACT", &unfinished).is_err());
    }

    #[test]
    fn continuity_quote_names_the_sentence_and_null_hard_evidence_is_dropped() {
        let sentences = json!([
            {"number": 6, "text": "他停下脚步，看着柜子。"},
            {"number": 7, "text": "从裤兜里摸出那张废标签纸，摊平在洗手台上。"},
            {"number": 8, "text": "水声哗哗地响。"}
        ]);
        let payload = json!({
            "contradictions": [{
                "sentence": 7,
                "fact": 1,
                "conflict": "照片的缺损更明显了。"
            }],
            "catchphrases": [],
            "narrativeIssues": [{
                "chapter": 5,
                "priorSentence": 100,
                "currentQuote": "从裤兜里摸出那张废标签纸，摊平在洗手台上",
                "priorQuote": "她转身走了两步，又回头。",
                "kind": "REPEATED_EVENT",
                "reason": "前章没有归还动作。",
                "hardEvidence": null
            }]
        });
        assert!(check("CHECK_CONTINUITY", &payload).is_err());
        let normalized = normalize("CHECK_CONTINUITY", payload, &sentences);
        assert!(
            check("CHECK_CONTINUITY", &normalized).is_ok(),
            "{normalized}"
        );
        assert_eq!(normalized["narrativeIssues"][0]["sentence"], json!(7));
        assert_eq!(normalized["contradictions"][0]["impossibleTogether"], json!(false));
        assert!(normalized["narrativeIssues"][0].get("hardEvidence").is_none());
    }

    #[test]
    fn ambiguous_or_missing_quotes_still_fail_the_spec() {
        let sentences = json!([
            {"number": 1, "text": "钥匙在兜里。"},
            {"number": 2, "text": "钥匙在兜里。"}
        ]);
        let ambiguous = json!({"narrativeIssues": [{
            "chapter": 1,
            "priorSentence": 3,
            "currentQuote": "钥匙在兜里。",
            "priorQuote": "钥匙在桌上。",
            "kind": "STATE_CONFLICT",
            "reason": "前后位置不一致。",
            "hardEvidence": {"relation": "INCOMPATIBLE_STATES", "priorOutcome": "钥匙在桌上。", "currentOutcome": "钥匙在兜里。"}
        }]});
        let normalized = normalize("CONFIRM_NARRATIVE_CONTINUITY", ambiguous, &sentences);
        assert!(normalized["narrativeIssues"][0].get("sentence").is_none());
        assert!(check("CONFIRM_NARRATIVE_CONTINUITY", &normalized).is_err());

        let malformed = json!({"catchphrases": [], "contradictions": [], "narrativeIssues": [{
            "sentence": 1, "chapter": 2, "priorSentence": 96
        }]});
        let normalized = normalize("CHECK_CONTINUITY", malformed, &sentences);
        assert!(check("CHECK_CONTINUITY", &normalized).is_err());
    }

    #[test]
    fn normalization_context_only_keeps_numbered_body_sentences() {
        let input = json!({"bodySentences": [{"number": 0, "text": "正文。"}], "body": "大段正文"});
        assert_eq!(
            normalization_context("CHECK_CONTINUITY", &input),
            json!([{"number": 0, "text": "正文。"}])
        );
        assert!(normalization_context("AUDIT_EXTRACT", &input).is_null());
    }

    #[test]
    fn write05_render_and_rewrite_prompts_keep_the_human_voice_requirements() {
        let source = include_str!("provider.rs");
        assert!(source.contains("Write like a person talking this story out loud"));
        assert!(source.contains("Keep the passage's human irregularity"));
        assert!(source.contains("keep the existing mix of fragments"));
        assert!(source.contains("confirmNarrativeIssues lists the candidates to check"));
        assert!(source.contains("no note about length"));
        // Zhuque calibration: the mandatory short-sentence rule and its
        // replacements must not come back, and skills must be enforced.
        assert!(source.contains("Let sentence and paragraph length rise and fall"));
        assert!(!source.contains("Write mostly short, jagged sentences"));
        assert!(source.contains("craftGuidance.skills are mandatory rules, not advice"));
        assert!(source.contains("using the methods in craftGuidance as mandatory rules"));
        assert!(source.contains("Treat craftGuidance and its enforcement checkpoints as mandatory"));
    }
}
