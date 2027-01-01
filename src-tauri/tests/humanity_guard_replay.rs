//! LIVE-CH01-06: offline replay of real 2026-12-30/31 directed human-tone
//! replies against the non-degradation guard.
//!
//! The bodies are the chapters at the moment of the humanity review; the
//! replies are the model's real `REWRITE_PASSAGES` answers. The old strict
//! guard (`improves_with_rough_edges`) rejected every valid edit because one
//! sentence rarely moves the whole-chapter score. These tests pin the new
//! rule: an edit is kept when the score does not drop, no new finding code
//! appears and spoken roughness does not regress, while length and fact-token
//! guards still reject harmful edits.

use ai_novel_production_system_core::chapter_length::{character_count, ChapterLengthRange};
use ai_novel_production_system_core::humanity::{self, HumanityReport};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

const RELAXED_RANGE: ChapterLengthRange = ChapterLengthRange {
    min: 1_800,
    max: 2_200,
};

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/humanity_guard")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("fixture {name}: {error}"))
}

fn names() -> Vec<String> {
    serde_json::from_str(&fixture("names.json")).unwrap()
}

fn reply(name: &str) -> Vec<Value> {
    let value: Value = serde_json::from_str(&fixture(name)).unwrap();
    value["edits"].as_array().cloned().unwrap_or_default()
}

fn candidate(body: &str, edit: &Value) -> String {
    let quote = edit["quote"].as_str().unwrap();
    let replacement = edit["replacement"].as_str().unwrap();
    assert_eq!(
        body.matches(quote).count(),
        1,
        "quote must be unique in the review body: {quote}"
    );
    body.replacen(quote, replacement, 1)
}

fn codes(report: &HumanityReport) -> BTreeSet<String> {
    report
        .findings
        .iter()
        .filter_map(|finding| finding["code"].as_str().map(ToOwned::to_owned))
        .collect()
}

fn assert_keeps_edit(label: &str, body: &str, edit: &Value, protected: &[String]) -> String {
    let before = humanity::evaluate(body);
    let text = candidate(body, edit);
    let after = humanity::evaluate(&text);
    assert!(
        HumanityReport::does_not_worsen_with_rough_edges(&before, &after),
        "{label}: score/findings/roughness regressed ({} -> {})",
        before.score,
        after.score
    );
    assert!(
        codes(&after).is_subset(&codes(&before)),
        "{label}: edit introduced a new finding: {:?} -> {:?}",
        codes(&before),
        codes(&after)
    );
    assert!(
        RELAXED_RANGE.accepts(character_count(&text)),
        "{label}: edit left the chapter length range ({} chars)",
        character_count(&text)
    );
    let tokens = humanity::protected_fact_tokens(body, protected);
    assert!(
        humanity::preserves_fact_tokens(&tokens, &text),
        "{label}: edit dropped a protected name/number"
    );
    text
}

#[test]
fn v4_dialogue_edit_is_now_kept_while_the_fact_token_edit_is_still_rejected() {
    let body = fixture("v4-body.txt");
    let edits = reply("v4-reply.json");
    let protected = names();
    let before = humanity::evaluate(&body);
    assert_eq!(before.score, 52);
    assert_eq!(protected_fact_count(&body, &protected), 14);

    // e0 rewrites the count "两层" away; the fact guard still rejects it.
    let e0 = candidate(&body, &edits[0]);
    let tokens = humanity::protected_fact_tokens(&body, &protected);
    assert!(!humanity::preserves_fact_tokens(&tokens, &e0));
    let after_e0 = humanity::evaluate(&e0);
    assert!(HumanityReport::does_not_worsen_with_rough_edges(&before, &after_e0));

    // e1 is the valid spoken-line rewrite. It raises spoken roughness without
    // moving the whole-chapter score, so the old strict guard dropped it.
    let e1 = candidate(&body, &edits[1]);
    let after_e1 = humanity::evaluate(&e1);
    assert_eq!(after_e1.score, before.score, "score stays level");
    assert!(
        after_e1.metrics.oral_marker_hits > before.metrics.oral_marker_hits
            && after_e1.metrics.dialogue_particles > before.metrics.dialogue_particles
    );
    assert!(!HumanityReport::improves_with_rough_edges(&before, &after_e1));
    assert_keeps_edit("v4 e1", &body, &edits[1], &protected);
}

fn protected_fact_count(body: &str, protected: &[String]) -> usize {
    humanity::protected_fact_tokens(body, protected).len()
}

#[test]
fn v5_same_score_dialogue_edit_is_kept_and_the_count_loss_is_kept_out() {
    let body = fixture("v5-body.txt");
    let edits = reply("v5-reply.json");
    let protected = names();
    let before = humanity::evaluate(&body);
    assert_eq!(before.score, 52);
    assert_eq!(protected_fact_count(&body, &protected), 15);

    // e0 drops "两层": still rejected by FACT_TOKENS.
    let e0 = candidate(&body, &edits[0]);
    let tokens = humanity::protected_fact_tokens(&body, &protected);
    assert!(!humanity::preserves_fact_tokens(&tokens, &e0));
    let after_e0 = humanity::evaluate(&e0);
    assert!(HumanityReport::does_not_worsen_with_rough_edges(&before, &after_e0));

    // e1 already improved the whole score under the old rule; e2 did not.
    let e1 = candidate(&body, &edits[1]);
    assert!(HumanityReport::improves_with_rough_edges(
        &before,
        &humanity::evaluate(&e1)
    ));
    assert_keeps_edit("v5 e1", &body, &edits[1], &protected);
    let e2 = candidate(&body, &edits[2]);
    assert!(!HumanityReport::improves_with_rough_edges(
        &before,
        &humanity::evaluate(&e2)
    ));
    assert_keeps_edit("v5 e2", &body, &edits[2], &protected);
}

#[test]
fn base_arm_single_scoped_edit_is_no_longer_swallowed() {
    let body = fixture("base-body.txt");
    let edits = reply("base-reply.json");
    let protected = names();
    let before = humanity::evaluate(&body);
    assert_eq!(before.score, 48);
    assert_eq!(edits.len(), 27);
    assert_eq!(protected_fact_count(&body, &protected), 16);

    let text = candidate(&body, &edits[0]);
    let after = humanity::evaluate(&text);
    assert_eq!(after.score, before.score);
    assert!(!HumanityReport::improves_with_rough_edges(&before, &after));
    assert_keeps_edit("BASE e0", &body, &edits[0], &protected);
}

#[test]
fn a_arm_all_three_voice_edits_are_kept_and_the_batch_does_not_degrade() {
    let body = fixture("a-body.txt");
    let edits = reply("a-reply.json");
    let protected = names();
    let before = humanity::evaluate(&body);
    assert_eq!(before.score, 33);
    assert_eq!(edits.len(), 3);
    assert_eq!(protected_fact_count(&body, &protected), 17);

    let mut batch = body.clone();
    for (index, edit) in edits.iter().enumerate() {
        let text = candidate(&body, edit);
        let after = humanity::evaluate(&text);
        assert_eq!(after.score, before.score, "A e{index} keeps the score level");
        assert!(!HumanityReport::improves_with_rough_edges(&before, &after));
        assert_keeps_edit(&format!("A e{index}"), &body, edit, &protected);
        let quote = edit["quote"].as_str().unwrap();
        assert_eq!(batch.matches(quote).count(), 1);
        batch = batch.replacen(quote, edit["replacement"].as_str().unwrap(), 1);
    }
    let after_batch = humanity::evaluate(&batch);
    assert!(HumanityReport::does_not_worsen_with_rough_edges(
        &before,
        &after_batch
    ));
    assert!(RELAXED_RANGE.accepts(character_count(&batch)));
    let tokens = humanity::protected_fact_tokens(&body, &protected);
    assert!(humanity::preserves_fact_tokens(&tokens, &batch));
}

#[test]
fn c_arm_spoken_edit_is_kept_while_length_and_count_loss_stay_rejected() {
    let body = fixture("c-body.txt");
    let edits = reply("c-reply.json");
    let protected = names();
    let before = humanity::evaluate(&body);
    assert_eq!(before.score, 28);
    assert_eq!(edits.len(), 3);
    assert_eq!(protected_fact_count(&body, &protected), 15);
    assert!(RELAXED_RANGE.accepts(character_count(&body)));

    // e0 trims the chapter below the minimum length.
    let e0 = candidate(&body, &edits[0]);
    assert!(
        !RELAXED_RANGE.accepts(character_count(&e0)),
        "C e0 must still fail FITS_LENGTH: {} chars",
        character_count(&e0)
    );

    // e1 loses the "两层" count.
    let e1 = candidate(&body, &edits[1]);
    let tokens = humanity::protected_fact_tokens(&body, &protected);
    assert!(!humanity::preserves_fact_tokens(&tokens, &e1));

    // e2 is the spoken-line edit the old strict score guard swallowed.
    let e2 = candidate(&body, &edits[2]);
    let after_e2 = humanity::evaluate(&e2);
    assert_eq!(after_e2.score, before.score);
    assert!(!HumanityReport::improves_with_rough_edges(
        &before,
        &after_e2
    ));
    assert_keeps_edit("C e2", &body, &edits[2], &protected);
}

#[test]
fn harmful_rewrites_that_change_a_number_or_flatten_rough_speech_are_still_rejected() {
    let body = fixture("v4-body.txt");
    let protected = names();
    let before = humanity::evaluate(&body);
    let tokens = humanity::protected_fact_tokens(&body, &protected);

    assert!(body.contains("三年前"));
    let changed_number = body.replacen("三年前", "五年前", 1);
    assert!(
        !humanity::preserves_fact_tokens(&tokens, &changed_number),
        "changing a protected number must still fail FACT_TOKENS"
    );

    let rough = "沈砚赶紧扭头看了一圈，那监控红点正慢吞吞地朝这儿挪呢。";
    let flat = "沈砚赶紧扭头看了一圈，那监控红点正缓慢地向这个方向移动。";
    assert!(body.contains(rough));
    let flattened = body.replacen(rough, flat, 1);
    let after_flat = humanity::evaluate(&flattened);
    assert!(
        !HumanityReport::does_not_worsen_with_rough_edges(&before, &after_flat),
        "flattening spoken roughness (oral {} -> {}, particles {} -> {}, score {} -> {}) must be rejected",
        before.metrics.oral_marker_hits,
        after_flat.metrics.oral_marker_hits,
        before.metrics.dialogue_particles,
        after_flat.metrics.dialogue_particles,
        before.score,
        after_flat.score
    );
}
