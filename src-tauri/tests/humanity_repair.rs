//! S2-3: offline fixture for the generation-time human-tone repair loop.
//!
//! The fixture never calls a model. It checks the deterministic guard the
//! pipeline applies to a directed human-tone rewrite: the proxy must improve
//! without smoothing away spoken roughness, and every protected name and
//! number must survive; meanwhile strict policy treats a still-noncompliant
//! reading as a hold instead of committing it silently.

use ai_novel_production_system_core::humanity::{self, HumanityReport};
use ai_novel_production_system_core::chapter_length::ChapterLengthRange;

const BEFORE: &str = "沈砚在钟楼底下数着三只木箱，箱角刻着三月十七的记号。
风从檐口灌下来，吹得灯笼乱晃。
他蹲下去，用袖口擦掉箱盖上的灰，指尖碰到一道新划痕，停了一会儿才把手收回来。
石板路上有车轮压过的湿印。
巷子深处有人在咳嗽，咳了几声便歇了。
街对面卖面的摊子已经收了，只剩半锅汤在灶上冒气。
他围着木箱走了两圈，又抬头看钟楼的窗，窗纸上破了个洞。
远处传来更夫敲梆子的声音，一下，两下。
他把木箱的盖子重新按好，站起来往巷口走。";

const AFTER: &str = "沈砚蹲在钟楼底下，瞅着那三只木箱，嘴里嘟囔：“三月十七……这日子，咋还刻在这儿呢？”
“谁搁的呀？也不说一声，真是的。”
风从檐口灌下来，吹得灯笼乱晃，他缩了缩脖子，没动。
箱盖上的灰被袖口擦掉，一道新划痕露出来，他盯着看了半天，嘀咕：“新划的……甭管谁干的，反正没安好心吧。”
街对面卖面的摊子收了，只剩半锅汤还在灶上冒气。
他围着木箱转了两圈，抬头看钟楼的窗，窗纸破了个洞，风一吹就哗啦响。
远处更夫敲梆子的声音近了，一下，两下。“这箱子，怕是等人来取吧？”
“行吧行吧，先回去问问我娘呗。”他把箱盖按好，站起来往巷口走。";

const PROTECTED_NAMES: &[&str] = &["沈砚", "钟楼"];

#[test]
fn s2_3_targeted_rewrite_improves_the_proxy_and_keeps_facts_length_and_names() {
    let before = humanity::evaluate(BEFORE);
    let after = humanity::evaluate(AFTER);
    assert!(
        before.is_noncompliant(),
        "fixture must start noncompliant: score={} status={}",
        before.score,
        before.status
    );
    // Strict asks for a directed rewrite at any non-ok reading; balanced only
    // at the lower risk threshold, so this attention fixture shows the policy
    // difference deterministically.
    assert!(before.needs_directed_rewrite("strict"));
    assert!(
        !before.needs_directed_rewrite("balanced"),
        "fixture was chosen below attention but above the balanced rewrite floor"
    );
    assert!(
        after.score > before.score,
        "score must improve: {} -> {}",
        before.score,
        after.score
    );
    assert!(
        HumanityReport::improves_with_rough_edges(&before, &after),
        "rewrite must improve without smoothing spoken edges: before oral={} particles={}, after oral={} particles={}",
        before.metrics.oral_marker_hits,
        before.metrics.dialogue_particles,
        after.metrics.oral_marker_hits,
        after.metrics.dialogue_particles
    );
    assert!(
        !after.is_noncompliant(),
        "targeted rewrite should resolve the fixture: score={} status={} findings={:?}",
        after.score,
        after.status,
        after.findings
    );

    let names = PROTECTED_NAMES
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let tokens = humanity::protected_fact_tokens(BEFORE, &names);
    for token in ["沈砚", "钟楼", "三只", "三月", "一道", "一下", "两下"] {
        assert!(
            tokens.iter().any(|candidate| candidate == token),
            "fixture token {token} missing from {tokens:?}"
        );
    }
    assert!(
        humanity::preserves_fact_tokens(&tokens, AFTER),
        "targeted rewrite dropped a protected name or number: {tokens:?}"
    );

    // Both versions stay inside the chapter's accepted length range.
    let range = ChapterLengthRange { min: 180, max: 400 };
    let before_chars = ai_novel_production_system_core::chapter_length::character_count(BEFORE);
    let after_chars = ai_novel_production_system_core::chapter_length::character_count(AFTER);
    assert!(range.accepts(before_chars), "before chars={before_chars}");
    assert!(range.accepts(after_chars), "after chars={after_chars}");
}

#[test]
fn s2_3_guard_rejects_a_rewrite_that_changes_facts_or_names() {
    let names = PROTECTED_NAMES
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let tokens = humanity::protected_fact_tokens(BEFORE, &names);
    let changed_number = AFTER.replace("三只木箱", "两只木箱");
    assert!(humanity::protected_fact_tokens(BEFORE, &names)
        .iter()
        .any(|token| token == "三只"));
    assert!(!humanity::preserves_fact_tokens(&tokens, &changed_number));
    let dropped_name = AFTER.replace("沈砚", "他");
    assert!(!humanity::preserves_fact_tokens(&tokens, &dropped_name));
}

#[test]
fn s2_3_style_anchor_carries_the_rule_contract_hard_constraints() {
    let anchor = humanity::style_anchor();
    assert_eq!(anchor["ruleVersion"], humanity::rule_version());
    let rules = anchor["hardRules"].as_array().expect("hardRules");
    assert!(rules.len() >= 5);
    let joined = rules
        .iter()
        .filter_map(|rule| rule.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in ["口语", "模板句", "书面转述", "分镜体", "不得改动"] {
        assert!(joined.contains(expected), "anchor missing {expected}: {joined}");
    }
    assert_eq!(anchor["attentionBelow"], 82);
}
