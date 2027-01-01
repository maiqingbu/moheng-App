use ai_novel_production_system_core::chapter_craft::{break_long_paragraphs, normalize_typography};
use ai_novel_production_system_core::humanity;
use std::path::PathBuf;

#[test]
fn rv08_ai_trace_adjacent_sentence_change_deducts_and_drives_rewrite() {
    let body = "他推开门向里看了一眼。".repeat(24);
    let report = humanity::evaluate(&body);
    assert!(report.metrics.adjacent_sentence_change < 1.0);
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding["code"] == "humanity_adjacent_sentence_change"),
        "findings={:?}",
        report.findings
    );
    assert!(report.needs_directed_rewrite("standard"));
}

#[test]
fn rv08_oral_quota_is_replaced_by_dialogue_distribution_detection() {
    let body = format!(
        "\u{201c}你来了。\u{201d}他说。\n\n\u{201c}东西带来了吗？\u{201d}她问。\n\n\u{201c}放桌上。\u{201d}他说。\n\n{}\n\n{}\n\n{}\n\n{}\n\n{}\n\n{}",
        "门外没有人应声，走廊尽头的灯忽明忽暗，他站在原地听了一会儿才回头看了一眼桌上的东西，又把手指在门框上轻轻敲了两下，随后退到墙边等着。",
        "她把包放在椅背上，拉开拉链，从里面取出一只旧信封，低头看了一眼封口，又抬眼望向门口的方向，像是在确认有没有人跟进来。",
        "雨声从窗缝里挤进来，桌上那只杯子里的水已经凉了，他伸手碰了一下杯沿，又收回来，站在原处没有动，只把呼吸放得很轻。",
        "走廊尽头的脚步声停了一下，又慢慢远去，他等到听不见任何声音，才转身把门推开一条缝，看了一眼楼道的台阶和墙角的阴影。",
        "她没有说话，把信封重新放回包里，手指在包带上停了几秒，然后走到窗边，把窗帘拉开一小截，让外面的光落在地板上。",
        "他点了点头，没有追问，把桌上的钥匙拿起来放进口袋，又看了一眼墙上的钟，站在原地等了一会儿才往门边走。"
    );
    let report = humanity::evaluate(&body);
    let finding = report
        .findings
        .iter()
        .find(|finding| finding["code"] == "humanity_oral_roughness_missing")
        .expect("dialogue without oral particles should be flagged");
    assert_eq!(finding["metric"]["oralDialogueParagraphShareMin"], 0.4);
    assert_eq!(finding["metric"]["oralDialogueParagraphs"], 0);

    let anchor = humanity::style_anchor().to_string();
    assert!(!anchor.contains("每个叙述句和动作句都要有主语"));
    assert!(!anchor.contains("每千字至少 8 个"));
    assert!(anchor.contains("承前省主语"));
    assert!(anchor.contains("不必硬凑"));
}

#[test]
fn rv08_punctuation_roughness_is_kept_and_long_paragraph_threshold_is_restored() {
    assert_eq!(
        normalize_typography("什么？？！！不行。。"),
        "什么？？！！不行。"
    );
    let natural = "他沿着走廊往前走了几步又停下来。".repeat(13);
    let broken = break_long_paragraphs(&natural);
    assert_eq!(broken.lines().count(), 1, "自然长段不应再被自动切开");
    let too_long = "他沿着走廊往前走了几步又停下来。".repeat(21);
    assert!(
        break_long_paragraphs(&too_long).lines().count() >= 2,
        "超长段仍应切分"
    );
}

#[test]
fn rv09_rewrite_quotes_widen_to_unique_paragraphs() {
    let body = "甲乙丙。丁。\n\n戊己庚。辛。";
    assert_eq!(humanity::expand_quote_to_paragraph(body, "丁。"), "甲乙丙。丁。");
    let repeated = "甲乙丙。丁。\n\n甲乙丙。丁。";
    assert_eq!(humanity::expand_quote_to_paragraph(repeated, "丁。"), "丁。");
}

#[test]
fn rv09_paragraph_level_guard_checks_only_changed_paragraphs() {
    let rich = "“你先把东西放下。”她把门带上，回头看了一眼桌上的信封，又压低声音补了一句，“别让人看见，这事儿咱慢慢来，急也没用。”他嗯了一声，没接话，手在口袋里攥紧了那串钥匙，站在门边听着外面的脚步声一阵近一阵远。";
    let flat = "他走进屋子看了一眼桌上的东西然后把门关上坐了下来等着天亮。".repeat(8);
    let tail = "走廊里的灯还亮着，窗外没有别的动静。";
    let rich_body = format!("{rich}\n\n{tail}");
    let flat_body = format!("{flat}\n\n{tail}");
    assert!(
        humanity::paragraph_edit_does_not_worsen(&flat_body, &rich_body),
        "段落级守卫接受改善"
    );
    assert!(
        !humanity::paragraph_edit_does_not_worsen(&rich_body, &flat_body),
        "段落级守卫拒绝退化"
    );
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/humanity_replay/real6-ch4.txt");
    let body = std::fs::read_to_string(fixture).unwrap();
    assert!(humanity::paragraph_edit_does_not_worsen(&body, &body));
}
