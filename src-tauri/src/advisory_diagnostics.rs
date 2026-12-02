//! Read-only prose diagnostics.
//!
//! These checks record what a chapter got wrong without changing the chapter:
//! the findings are stored in the job checkpoint under
//! `craft_skills.advisoryDiagnostics` and are never read by the rewrite loop
//! or the commit gate.  They exist so the next real run can measure how often
//! a deterministic rule catches the defects the sampled continuity review
//! missed, before any of the rules is allowed to block a chapter.
//!
//! The four checks are deliberately conservative:
//! - a switch/layout position is only judged when the text states both the
//!   per-row count and the position;
//! - an object move is only judged when both the placement and the retrieval
//!   name the object and a location;
//! - a promise is only judged when the previous ending states a concrete
//!   near-future clock and the next plan never mentions it;
//! - phrase repetition only reports windows of at least eight normalized
//!   characters with six Han characters, so a recurring name or a common
//!   sentence frame is not reported.

use serde_json::{json, Value};

pub const ADVISORY_DIAGNOSTICS_VERSION: u64 = 1;

const PHRASE_WINDOW: usize = 12;
const MAX_PHRASE_FINDINGS: usize = 3;
const MAX_PROMISE_FINDINGS: usize = 3;

const OBJECTS: &[&str] = &[
    "U盘",
    "优盘",
    "钥匙",
    "书签",
    "照片",
    "磁带",
    "胶卷",
    "记录本",
    "工牌",
    "登记卡",
    "否认书",
    "铁片",
];

const MAIN_NAMES: &[&str] = &["沈砚", "沈玥", "林薇", "周维钧", "陈伯", "小满", "老张"];

const COMMON_PHRASES: &[&str] = &[
    "没有说话",
    "不知道",
    "看着她",
    "看着他",
    "像是",
    "然后",
    "已经",
    "自己",
    "一个",
];

/// Evaluates the read-only diagnostics for one finished chapter.
///
/// `prior_bodies` is newest first, matching `ChapterHistory::bodies`.
pub fn evaluate(
    chapter_number: Option<u32>,
    plan: &Value,
    body: &str,
    prior_bodies: &[String],
) -> Value {
    let mut findings = Vec::new();
    findings.extend(layout_findings(plan, body));
    findings.extend(prop_location_findings(prior_bodies, body));
    findings.extend(promise_findings(prior_bodies, plan));
    findings.extend(phrase_repetition_findings(prior_bodies, body));
    let counts = json!({
        "layout": count_code(&findings, "advisory_layout_position_out_of_range"),
        "propLocation": count_code(&findings, "advisory_prop_location_conflict"),
        "promise": count_code(&findings, "advisory_unfulfilled_promise"),
        "phraseRepetition": count_code(&findings, "advisory_cross_chapter_phrase_repetition"),
    });
    json!({
        "version": ADVISORY_DIAGNOSTICS_VERSION,
        "readOnly": true,
        "chapterNumber": chapter_number,
        "counts": counts,
        "findings": findings,
    })
}

fn finding(code: &str, detail: String, quote: &str) -> Value {
    json!({
        "code": code,
        "severity": "review",
        "detail": detail,
        "quote": quote.chars().take(160).collect::<String>(),
    })
}

fn count_code(findings: &[Value], code: &str) -> usize {
    findings
        .iter()
        .filter(|finding| finding["code"].as_str() == Some(code))
        .count()
}

fn sentences(text: &str) -> Vec<&str> {
    text.split(['。', '！', '？', '\n', '；', ';'])
        .map(str::trim)
        .filter(|sentence| !sentence.is_empty())
        .collect()
}

fn is_number_char(c: char) -> bool {
    c.is_ascii_digit() || "零一二三四五六七八九十两".contains(c)
}

fn parse_number(text: &str) -> Option<usize> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(number) = text.parse::<usize>() {
        return Some(number);
    }
    let mut total = 0usize;
    let mut current = 0usize;
    let mut seen = false;
    for c in text.chars() {
        if c == '十' {
            if !seen {
                current = 1;
            }
            total += current.saturating_mul(10);
            current = 0;
            seen = true;
        } else {
            let digit = match c {
                '零' => Some(0),
                '一' => Some(1),
                '二' | '两' => Some(2),
                '三' => Some(3),
                '四' => Some(4),
                '五' => Some(5),
                '六' => Some(6),
                '七' => Some(7),
                '八' => Some(8),
                '九' => Some(9),
                _ => None,
            }?;
            current = digit;
            seen = true;
        }
    }
    seen.then_some(total + current)
}

fn number_after(text: &str, marker: &str) -> Option<usize> {
    let start = text.find(marker)? + marker.len();
    let rest = &text[start..];
    let digits = rest
        .chars()
        .take_while(|c| is_number_char(*c))
        .collect::<String>();
    parse_number(&digits)
}

/// The number written immediately before a row marker such as `三排`.
/// `第三排` is a position, not a row count, so it is skipped.
fn number_before_row(text: &str) -> Option<usize> {
    for (index, _) in text.match_indices('排') {
        if text[..index].ends_with('第') {
            continue;
        }
        let before = &text[..index];
        let digits = before
            .chars()
            .rev()
            .take_while(|c| is_number_char(*c))
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        if let Some(number) = parse_number(&digits) {
            return Some(number);
        }
    }
    None
}

fn layout_findings(plan: &Value, body: &str) -> Vec<Value> {
    let mut findings = Vec::new();
    if let Some(finding) = layout_finding_in(&plan.to_string(), "plan") {
        findings.push(finding);
    }
    if let Some(finding) = layout_finding_in(body, "prose") {
        findings.push(finding);
    }
    findings
}

fn layout_finding_in(text: &str, source: &str) -> Option<Value> {
    let (row, position, quote) = sentences(text).into_iter().find_map(|sentence| {
        let marker = sentence.find("排第")?;
        let before = &sentence[..marker];
        let start = before.rfind('第')?;
        let row = parse_number(&before[start + '第'.len_utf8()..])?;
        let after = &sentence[marker + "排第".len()..];
        let end = after.find('位')?;
        let position = parse_number(&after[..end])?;
        Some((
            row,
            position,
            sentence.chars().take(160).collect::<String>(),
        ))
    })?;
    let per_row = number_after(text, "每排").or_else(|| {
        let rows = number_before_row(text)?;
        let total = number_after(text, "一共").or_else(|| number_after(text, "共"))?;
        (rows > 0 && total % rows == 0).then_some(total / rows)
    })?;
    if per_row >= 2 && position > per_row {
        return Some(finding(
            "advisory_layout_position_out_of_range",
            format!("{source}写每排{per_row}位，却出现第{row}排第{position}位"),
            &quote,
        ));
    }
    None
}

/// Explicit layout numbers in a plan that contradict each other; checked
/// before writing so the planner can correct them instead of the writer
/// inventing a fourth switch in a three-wide row.
pub(crate) fn plan_layout_problems(plan: &Value) -> Vec<String> {
    layout_finding_in(&plan.to_string(), "plan")
        .and_then(|finding| finding["detail"].as_str().map(str::to_owned))
        .into_iter()
        .collect()
}

fn object_in(sentence: &str) -> Option<&'static str> {
    OBJECTS
        .iter()
        .find(|object| sentence.contains(*object))
        .copied()
}

fn take_until_punct(text: &str) -> &str {
    text.split(['，', '。', '；', '！', '？', '、'])
        .next()
        .unwrap_or_default()
        .trim()
}

fn clean_location(text: &str) -> String {
    let mut cleaned = text.trim().to_owned();
    for word in [
        "的", "里", "中", "内", "里面", "内部", "贴身", "那个", "这个", "缝",
    ] {
        cleaned = cleaned.replace(word, "");
    }
    cleaned.trim().to_owned()
}

fn placement(sentence: &str, object: &str) -> Option<String> {
    let object_at = sentence.find(object)?;
    for verb in [
        "塞进", "藏进", "放进", "丢进", "锁进", "插进", "夹进", "塞到", "放到", "藏在", "塞在",
        "塞入", "放入",
    ] {
        if let Some(relative) = sentence[object_at..].find(verb) {
            let start = object_at + relative + verb.len();
            let location = take_until_punct(&sentence[start..]);
            if !location.is_empty() {
                return Some(clean_location(location));
            }
        }
    }
    // "把U盘往恒温箱的散热格栅的缝里塞"
    if let Some(into) = sentence.find('往') {
        if let Some(relative) = sentence[into..].find('塞') {
            let location = &sentence[into + '往'.len_utf8()..into + relative];
            if !location.is_empty() {
                return Some(clean_location(location));
            }
        }
    }
    None
}

fn retrieval(sentence: &str, object: &str) -> Option<String> {
    for verb in ["摸出", "取出", "拿出", "掏出", "抽出", "找出"] {
        if let Some(index) = sentence.find(verb) {
            let before = &sentence[..index];
            let after = &sentence[index + verb.len()..];
            let target_after = after.chars().take(12).collect::<String>().contains(object);
            let target_before = before.contains(object);
            if !target_after && !target_before {
                continue;
            }
            // "把工牌收进兜里，从背包侧袋抽出一根回形针" retrieves the
            // paper clip, not the badge: a measure word after the verb starts
            // another object's noun phrase.
            if !target_after && starts_with_measure_word(after) {
                continue;
            }
            if let Some(from) = before.rfind('从') {
                let location = &before[from + '从'.len_utf8()..];
                if !location.is_empty() {
                    return Some(clean_location(location));
                }
            }
        }
    }
    None
}

fn starts_with_measure_word(text: &str) -> bool {
    let trimmed = text.trim_start_matches(['，', '。', '”', '“', ' ']);
    [
        "一根", "一张", "一个", "一枚", "一把", "一块", "一支", "一份", "一条", "一封", "一串",
        "一片", "一本", "一卷",
    ]
    .iter()
    .any(|measure| trimmed.starts_with(measure))
}

fn locations_match(placed: &str, retrieved: &str) -> bool {
    let placed = clean_location(placed);
    let retrieved = clean_location(retrieved);
    placed.is_empty()
        || retrieved.is_empty()
        || placed.contains(retrieved.as_str())
        || retrieved.contains(placed.as_str())
}

fn prop_location_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    // obj -> (location, quote); prior_bodies is newest first, so walk it
    // oldest first and keep the latest placement of each object.
    let mut ledger: Vec<(&'static str, String, String)> = Vec::new();
    for prior in prior_bodies.iter().rev() {
        for sentence in sentences(prior) {
            let Some(object) = object_in(sentence) else {
                continue;
            };
            if let Some(location) = placement(sentence, object) {
                ledger.retain(|(known, _, _)| *known != object);
                ledger.push((object, location, sentence.to_owned()));
            }
        }
    }
    let mut findings = Vec::new();
    let mut reported = Vec::new();
    for sentence in sentences(body) {
        let Some(object) = object_in(sentence) else {
            continue;
        };
        if let Some(location) = placement(sentence, object) {
            ledger.retain(|(known, _, _)| *known != object);
            ledger.push((object, location, sentence.to_owned()));
            continue;
        }
        let Some(location) = retrieval(sentence, object) else {
            continue;
        };
        let Some((_, placed, placed_quote)) = ledger.iter().find(|(known, _, _)| *known == object)
        else {
            continue;
        };
        if locations_match(placed, &location) {
            continue;
        }
        if reported.contains(&object) {
            continue;
        }
        reported.push(object);
        findings.push(finding(
            "advisory_prop_location_conflict",
            format!(
                "前文把「{object}」放在「{placed}」（{placed_quote}），本章却从「{location}」取出",
            ),
            sentence,
        ));
    }
    findings
}

fn time_token(sentence: &str) -> Option<(String, String)> {
    let chars = sentence.chars().collect::<Vec<_>>();
    for dot in 0..chars.len() {
        if chars[dot] != '点' {
            continue;
        }
        let mut start = dot;
        while start > 0 && is_number_char(chars[start - 1]) {
            start -= 1;
        }
        // "几点" is a question, not a clock.
        if start == dot {
            continue;
        }
        let mut end = dot + 1;
        while end < chars.len()
            && (is_number_char(chars[end]) || matches!(chars[end], '半' | '钟' | '整'))
        {
            end += 1;
        }
        let time_text = chars[start..end].iter().collect::<String>();
        let before = chars[..start].iter().collect::<String>();
        let prefix = ["明天", "明早", "次日", "今晚", "凌晨"]
            .iter()
            .find(|prefix| before.contains(**prefix))
            .copied()
            .unwrap_or("");
        return Some((format!("{prefix}{time_text}"), time_text));
    }
    None
}

fn time_variants(token: &str, time_text: &str) -> Vec<String> {
    let mut variants = vec![token.to_owned(), time_text.to_owned()];
    let chars = time_text.chars().collect::<Vec<_>>();
    if let Some(dot) = chars.iter().position(|c| *c == '点') {
        let hour = chars[..dot].iter().collect::<String>();
        let minute = chars[dot + 1..].iter().collect::<String>();
        if let (Some(hour), Some(minute)) = (parse_number(&hour), parse_number(&minute)) {
            variants.push(format!("{hour}:{minute:02}"));
            variants.push(format!("{hour:02}:{minute:02}"));
        }
    }
    variants
}

fn promise_findings(prior_bodies: &[String], plan: &Value) -> Vec<Value> {
    let Some(prior) = prior_bodies.first() else {
        return Vec::new();
    };
    let start = prior
        .char_indices()
        .rev()
        .nth(899)
        .map(|(index, _)| index)
        .unwrap_or(0);
    let plan_text = plan.to_string();
    let tail_sentences = sentences(&prior[start..]);
    let mut findings = Vec::new();
    for (index, sentence) in tail_sentences.iter().enumerate() {
        if !["明天", "明早", "次日", "今晚"]
            .iter()
            .any(|word| sentence.contains(word))
        {
            continue;
        }
        // A plan is often stated over two lines: “明天几点？”“三点五十。”
        let mut combined = (*sentence).to_owned();
        for next in tail_sentences.iter().skip(index + 1).take(2) {
            combined.push(' ');
            combined.push_str(next);
        }
        if !["说", "约定", "定", "赶在", "之前", "要", "会", "几点"]
            .iter()
            .any(|word| combined.contains(word))
        {
            continue;
        }
        let Some((token, time_text)) = time_token(&combined) else {
            continue;
        };
        if time_variants(&token, &time_text)
            .iter()
            .any(|variant| plan_text.contains(variant))
        {
            continue;
        }
        findings.push(finding(
            "advisory_unfulfilled_promise",
            format!("上一章结尾约定「{token}」相关行动，本章计划没有出现该时间"),
            &combined,
        ));
        if findings.len() >= MAX_PROMISE_FINDINGS {
            break;
        }
    }
    findings
}

fn is_han(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| is_han(*c) || c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn quote_for_window(body: &str, window: &str) -> String {
    let first = window.chars().take(2).collect::<String>();
    sentences(body)
        .into_iter()
        .find(|sentence| sentence.contains(&first))
        .map(|sentence| sentence.chars().take(160).collect())
        .unwrap_or_else(|| window.to_owned())
}

fn phrase_repetition_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    let prior = prior_bodies
        .iter()
        .map(|text| normalize(text))
        .collect::<Vec<_>>();
    let normalized = normalize(body).chars().collect::<Vec<_>>();
    let mut findings = Vec::new();
    let mut quotes = Vec::new();
    let mut index = 0;
    while index + PHRASE_WINDOW <= normalized.len() && findings.len() < MAX_PHRASE_FINDINGS {
        let window = normalized[index..index + PHRASE_WINDOW]
            .iter()
            .collect::<String>();
        let han = window.chars().filter(|c| is_han(*c)).count();
        let common = MAIN_NAMES
            .iter()
            .chain(COMMON_PHRASES.iter())
            .any(|phrase| window.contains(*phrase));
        if han >= 8 && !common && prior.iter().any(|chapter| chapter.contains(&window)) {
            let quote = quote_for_window(body, &window);
            if !quotes.contains(&quote) {
                quotes.push(quote.clone());
                findings.push(finding(
                    "advisory_cross_chapter_phrase_repetition",
                    "与已提交章节出现相同短语".into(),
                    &quote,
                ));
            }
            index += PHRASE_WINDOW;
        } else {
            index += 1;
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evaluate_body(plan: &Value, body: &str, prior: &[&str]) -> Value {
        let prior = prior
            .iter()
            .map(|text| (*text).to_owned())
            .collect::<Vec<_>>();
        evaluate(Some(7), plan, body, &prior)
    }

    #[test]
    fn layout_reports_position_beyond_the_per_row_count() {
        let body = "他蹲下，底板上分三排，每排四枚，一共十二枚。他找到第三排第六位。";
        let report = evaluate_body(&json!({}), body, &[]);
        assert_eq!(report["counts"]["layout"], 1);
        assert_eq!(report["readOnly"].as_bool(), Some(true));
    }

    #[test]
    fn layout_accepts_a_position_inside_the_row() {
        let body = "底板上分三排，每排六枚，一共十八枚。他找到第三排第六位。";
        let report = evaluate_body(&json!({}), body, &[]);
        assert_eq!(report["counts"]["layout"], 0);
    }

    #[test]
    fn layout_reports_a_plan_without_a_per_row_count() {
        let plan = json!({"chapterGoal": "三排共十二位，找到第三排第六位"});
        let report = evaluate_body(&plan, "", &[]);
        assert_eq!(report["counts"]["layout"], 1);
    }

    #[test]
    fn plan_layout_reports_an_impossible_switch_position() {
        let plan = json!({
            "chapterGoal": "一共十二枚开关，分三排。",
            "sceneExecution": [{"event": "他拨到第三排第六位。"}]
        });
        let problems = plan_layout_problems(&plan);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("第3排第6位"), "{problems:?}");
    }

    #[test]
    fn plan_layout_accepts_a_reachable_switch_position() {
        let plan = json!({
            "chapterGoal": "一共十二枚开关，分三排。",
            "sceneExecution": [{"event": "他拨到第三排第四位。"}]
        });
        assert!(plan_layout_problems(&plan).is_empty());
    }

    #[test]
    fn prop_location_reports_a_pocket_retrieval_after_hiding_in_the_grille() {
        let prior = ["他把U盘往恒温箱的散热格栅的缝里塞。"];
        let body = "他把U盘从贴身口袋摸出来。";
        let report = evaluate_body(&json!({}), body, &prior);
        assert_eq!(report["counts"]["propLocation"], 1);
    }

    #[test]
    fn prop_location_accepts_retrieving_from_the_hiding_place() {
        let prior = ["他把U盘塞进恒温箱的散热格栅。"];
        let body = "他从散热格栅里取出U盘。";
        let report = evaluate_body(&json!({}), body, &prior);
        assert_eq!(report["counts"]["propLocation"], 0);
    }

    #[test]
    fn promise_reports_a_three_fifty_appointment_missing_from_the_plan() {
        let prior = ["他说，明天三点五十，赶在周维钧刷卡前让打印机吐白纸。"];
        let plan = json!({"chapterGoal": "食堂里，小满把青椒肉丝盖饭推过来。"});
        let report = evaluate_body(&plan, "", &prior);
        assert_eq!(report["counts"]["promise"], 1);
    }

    #[test]
    fn promise_accepts_a_plan_that_mentions_the_time() {
        let prior = ["他说，明天三点五十，赶在周维钧刷卡前让打印机吐白纸。"];
        let plan = json!({"horizonPreview": [{"objective": "三点五十让打印机吐白纸"}]});
        let report = evaluate_body(&plan, "", &prior);
        assert_eq!(report["counts"]["promise"], 0);
    }

    #[test]
    fn phrase_repetition_reports_a_reused_sentence() {
        let prior = ["格栅里渗出一滴蓝灰色的冷凝液，比锈淡，比水稠。"];
        let body = "恒温箱的缝隙里渗出一滴蓝灰色的冷凝液，比锈淡，比水稠。";
        let report = evaluate_body(&json!({}), body, &prior);
        assert!(report["counts"]["phraseRepetition"].as_u64().unwrap_or(0) >= 1);
    }

    #[test]
    fn phrase_repetition_ignores_a_recurring_name() {
        let prior = ["沈砚看着她。"];
        let body = "沈砚看着她。";
        let report = evaluate_body(&json!({}), body, &prior);
        assert_eq!(report["counts"]["phraseRepetition"], 0);
    }

    #[test]
    fn promise_reads_a_time_split_over_two_lines() {
        let prior = ["“明天几点？”“三点五十。”"];
        let plan = json!({"chapterGoal": "食堂里，小满把青椒肉丝盖饭推过来。"});
        let report = evaluate_body(&plan, "", &prior);
        assert_eq!(report["counts"]["promise"], 1);
    }

    #[test]
    fn prop_location_ignores_another_object_after_the_verb() {
        let prior = ["沈砚把工牌塞进口袋。"];
        let body = "她把工牌收进兜里，从背包侧袋抽出一根回形针。";
        let report = evaluate_body(&json!({}), body, &prior);
        assert_eq!(report["counts"]["propLocation"], 0);
    }

    #[test]
    fn promise_ignores_a_present_tense_midnight_action() {
        let prior = ["凌晨一点，他把神经接口的贴片按在太阳穴上。系统弹出红色预警：非授权深层接入，十秒后锁定。"];
        let report = evaluate_body(&json!({}), "", &prior);
        assert_eq!(report["counts"]["promise"], 0);
    }
}
