//! Read-only prose diagnostics.
//!
//! The audit records their findings in the job checkpoint under
//! `craft_skills.advisoryDiagnostics`; the prop-location and phrase checks
//! also feed the rewrite as leading findings, but none of them blocks a
//! chapter.  They exist so the next real run can measure how often a
//! deterministic rule catches the defects the sampled continuity review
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
    "存储盘",
    "密钥",
    "薄卡",
    "全家福",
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
        "放在", "搁在", "摆在", "塞进", "藏进", "放进", "丢进", "锁进", "插进", "夹进", "塞到",
        "放到", "藏在", "塞在", "塞入", "放入",
    ] {
        if let Some(relative) = sentence[object_at..].find(verb) {
            let start = object_at + relative + verb.len();
            let location = take_until_punct(&sentence[start..]);
            if !location.is_empty() && !is_directional_location(location) {
                return Some(clean_location(location));
            }
        }
    }
    // "把U盘往恒温箱的散热格栅的缝里塞"
    if let Some(into) = sentence.find('往') {
        if let Some(relative) = sentence[into..].find('塞') {
            let location = &sentence[into + '往'.len_utf8()..into + relative];
            if !location.is_empty() && !is_directional_location(location) {
                return Some(clean_location(location));
            }
        }
    }
    None
}

/// "插进去" points nowhere, so its trailing "去" is a direction, not a place.
fn is_directional_location(location: &str) -> bool {
    let location = location.trim();
    location.is_empty() || location.chars().all(|c| "去来进上出下回起开过".contains(c))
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

/// Explicit promises in the latest committed chapter that the next plan
/// does not mention; checked before writing so the planner can fulfil or
/// defer them instead of letting the appointment disappear.
pub(crate) fn promise_problems(prior_bodies: &[String], plan: &Value) -> Vec<String> {
    promise_findings(prior_bodies, plan)
        .into_iter()
        .filter_map(|finding| finding["detail"].as_str().map(str::to_owned))
        .collect()
}

/// The latest explicit clock in a body, if any. Accepts ASCII `HH:MM` and
/// Chinese numerals such as "九点四十七"; a time-of-day prefix moves the
/// hour past noon.
fn latest_clock(body: &str) -> Option<String> {
    let chars = body.chars().collect::<Vec<_>>();
    let mut latest = None;
    let mut index = 0;
    while index < chars.len() {
        if chars[index].is_ascii_digit() {
            let start = index;
            let mut cursor = index;
            while cursor < chars.len() && chars[cursor].is_ascii_digit() {
                cursor += 1;
            }
            if cursor - start <= 2
                && cursor < chars.len()
                && (chars[cursor] == ':' || chars[cursor] == '：')
            {
                let minute_start = cursor + 1;
                let mut end = minute_start;
                while end < chars.len() && chars[end].is_ascii_digit() {
                    end += 1;
                }
                if end - minute_start == 2 {
                    let hour = chars[start..cursor]
                        .iter()
                        .collect::<String>()
                        .parse::<u32>();
                    let minute = chars[minute_start..end]
                        .iter()
                        .collect::<String>()
                        .parse::<u32>();
                    if let (Ok(hour), Ok(minute)) = (hour, minute) {
                        if hour < 24 && minute < 60 {
                            latest = Some(format!("{hour:02}:{minute:02}"));
                        }
                    }
                    index = end;
                    continue;
                }
            }
        } else if is_number_char(chars[index]) {
            if let Some((clock, end)) = chinese_clock_at(&chars, index) {
                latest = Some(clock);
                index = end;
                continue;
            }
        }
        index += 1;
    }
    latest
}

const TIME_OF_DAY: [&str; 14] = [
    "凌晨", "清晨", "早晨", "早上", "上午", "中午", "下午", "傍晚", "晚上", "夜里", "深夜", "半夜",
    "午后", "夜晚",
];

/// Reads one Chinese clock such as "九点四十七" or "晚上十点整" and returns
/// the normalized time plus the index after it.
fn chinese_clock_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut cursor = start;
    while cursor < chars.len() && !chars[cursor].is_ascii_digit() && is_number_char(chars[cursor]) {
        cursor += 1;
    }
    if cursor == start || cursor >= chars.len() || chars[cursor] != '点' {
        return None;
    }
    let hour = parse_number(&chars[start..cursor].iter().collect::<String>())? as u32;
    if hour >= 24 {
        return None;
    }
    let period = if start >= 2 {
        let window = chars[start - 2..start].iter().collect::<String>();
        TIME_OF_DAY.iter().find(|word| **word == window).copied()
    } else {
        None
    };
    let minute_start = cursor + 1;
    let mut minute_end = minute_start;
    while minute_end < chars.len()
        && !chars[minute_end].is_ascii_digit()
        && is_number_char(chars[minute_end])
    {
        minute_end += 1;
    }
    let (minute, end) = if minute_end > minute_start {
        // "一点一点" repeats the hour instead of giving minutes.
        if minute_end < chars.len() && chars[minute_end] == '点' {
            return None;
        }
        let text = chars[minute_start..minute_end].iter().collect::<String>();
        (parse_number(&text)? as u32, minute_end)
    } else if chars.get(minute_start) == Some(&'半') {
        (30, minute_start + 1)
    } else if chars.get(minute_start) == Some(&'整') {
        (0, minute_start + 1)
    } else if period.is_some() {
        (0, minute_start)
    } else {
        // A bare "一点" is the adverb "a little", not a time.
        return None;
    };
    if minute >= 60 {
        return None;
    }
    let hour = match period {
        Some(period) if hour < 12 && is_afternoon(period) => hour + 12,
        _ => hour,
    };
    Some((format!("{hour:02}:{minute:02}"), end))
}

fn is_afternoon(period: &str) -> bool {
    [
        "中午", "下午", "傍晚", "晚上", "夜里", "深夜", "半夜", "午后", "夜晚",
    ]
    .contains(&period)
}

/// Objects still at their latest hiding place after the committed chapters.
fn open_objects(prior_bodies: &[String]) -> Vec<Value> {
    let mut ledger: Vec<(&'static str, String, String)> = Vec::new();
    for prior in prior_bodies.iter().rev() {
        for sentence in sentences(prior) {
            let Some(object) = object_in(sentence) else {
                continue;
            };
            if let Some(location) = placement(sentence, object) {
                ledger.retain(|(known, _, _)| *known != object);
                ledger.push((object, location, sentence.to_owned()));
            } else if let Some(location) = retrieval(sentence, object) {
                if let Some(index) = ledger.iter().position(|(known, placed, _)| {
                    *known == object && locations_match(placed, &location)
                }) {
                    ledger.remove(index);
                }
            }
        }
    }
    ledger
        .into_iter()
        .take(6)
        .map(|(object, location, quote)| {
            json!({
                "name": object,
                "location": location,
                "quote": quote.chars().take(160).collect::<String>()
            })
        })
        .collect()
}

/// A derived cross-chapter ledger for the planner: the latest clock in the
/// newest committed chapter and the objects still at their hiding place.
/// It is rebuilt from committed prose, not persisted as a second authority.
pub(crate) fn state_ledger(prior_bodies: &[String]) -> Value {
    json!({
        "version": 1,
        "clock": prior_bodies.first().and_then(|body| latest_clock(body)),
        "openObjects": open_objects(prior_bodies),
        "markers": prior_bodies.first().map(|body| state_markers(body)).unwrap_or_default(),
        "threads": [],
        "hint": "本章从 clock 之后继续；取出 openObjects 里的物件时写清从原处取回；markers 是最近的状态变化，threads 是未收束的伏笔，必须继续推进或明确保留。"
    })
}

const STATE_NOUNS: [&str; 5] = ["裂纹", "裂缝", "纹路", "印记", "刻度"];
const STATE_PROGRESSIONS: [&str; 8] = [
    "指节", "指根", "蔓延", "扩大", "加深", "退至", "停在", "永久",
];

/// The newest chapter's explicit state changes, such as where the crack has
/// reached.  The planner gets them so the next chapter continues the same
/// progression instead of resetting it.
fn state_markers(body: &str) -> Vec<Value> {
    let mut markers = Vec::new();
    for sentence in sentences(body) {
        if markers.len() >= 3 {
            break;
        }
        for clause in sentence.split(|c| "，,；;：:。！？!?—".contains(c)) {
            let clause = clause.trim();
            if clause.is_empty() {
                continue;
            }
            let Some(noun) = STATE_NOUNS.iter().find(|noun| clause.contains(**noun)) else {
                continue;
            };
            if !STATE_PROGRESSIONS
                .iter()
                .any(|token| clause.contains(*token))
            {
                continue;
            }
            markers.push(json!({
                "name": noun,
                "value": clause.chars().take(120).collect::<String>(),
                "quote": clause
            }));
            break;
        }
    }
    markers
}

/// Active continuity threads with their authority and first evidence quote,
/// so the planner sees abstract foreshadowing without a second ledger.
pub(crate) fn thread_summaries(threads: &[Value]) -> Vec<Value> {
    threads
        .iter()
        .filter(|thread| {
            matches!(thread["authorityLevel"].as_str(), Some("A" | "B"))
                && !matches!(
                    thread["status"].as_str(),
                    Some("RESOLVED" | "CLOSED" | "RETIRED" | "DISMISSED")
                )
        })
        .take(5)
        .map(|thread| {
            json!({
                "threadId": thread["threadId"],
                "class": thread["threadClass"],
                "authority": thread["authorityLevel"],
                "evidence": thread["evidenceRefs"]
                    .as_array()
                    .and_then(|items| items.first())
                    .cloned()
                    .unwrap_or(Value::Null)
            })
        })
        .collect()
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

/// The deterministic prop-location and phrase-repetition findings in the
/// rewrite review's rule-finding shape, so the writer fixes them in this
/// chapter instead of the audit only recording them.
pub(crate) fn rewrite_findings(prior_bodies: &[String], body: &str) -> Vec<Value> {
    prop_location_findings(prior_bodies, body)
        .into_iter()
        .chain(phrase_repetition_findings(prior_bodies, body))
        .map(|finding| {
            let prop =
                finding["code"].as_str() == Some("advisory_prop_location_conflict");
            json!({
                "code": if prop { "prop_location_conflict" } else { "cross_chapter_phrase_repetition" },
                "severity": "MEDIUM",
                "quote": finding["quote"],
                "problem": finding["detail"],
                "suggestion": if prop {
                    "把取出地点改成前文放置的地点，或补写从原处取回的动作；不要换一个地点直接取出。"
                } else {
                    "删掉这句重复的短语或改写；如果它是刻意母题，只保留一次，第二次用不同细节承接。"
                },
                "source": "rule"
            })
        })
        .collect()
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
    fn promise_problems_report_a_missing_appointment() {
        let prior = ["他说，明天三点五十，赶在周维钧刷卡前让打印机吐白纸。".to_owned()];
        let plan = json!({"chapterGoal": "食堂里，小满把青椒肉丝盖饭推过来。"});
        assert_eq!(promise_problems(&prior, &plan).len(), 1);
    }

    #[test]
    fn promise_problems_accept_a_plan_that_mentions_the_time() {
        let prior = ["他说，明天三点五十，赶在周维钧刷卡前让打印机吐白纸。".to_owned()];
        let plan = json!({"chapterGoal": "三点五十，他赶到设备间。"});
        assert!(promise_problems(&prior, &plan).is_empty());
    }

    #[test]
    fn phrase_repetition_reports_a_reused_sentence() {
        let prior = ["格栅里渗出一滴蓝灰色的冷凝液，比锈淡，比水稠。"];
        let body = "恒温箱的缝隙里渗出一滴蓝灰色的冷凝液，比锈淡，比水稠。";
        let report = evaluate_body(&json!({}), body, &prior);
        assert!(report["counts"]["phraseRepetition"].as_u64().unwrap_or(0) >= 1);
    }

    #[test]
    fn rewrite_findings_carry_a_prop_location_conflict() {
        let prior = ["他把U盘塞进恒温箱的散热格栅。".to_owned()];
        let body = "他把U盘从贴身口袋摸出来。";
        let findings = rewrite_findings(&prior, body);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0]["code"], "prop_location_conflict");
        assert!(findings[0]["problem"]
            .as_str()
            .unwrap_or_default()
            .contains("散热格栅"));
    }

    #[test]
    fn rewrite_findings_carry_a_repeated_phrase() {
        let prior = ["格栅里渗出一滴蓝灰色的冷凝液，比锈淡，比水稠。".to_owned()];
        let body = "恒温箱的缝隙里渗出一滴蓝灰色的冷凝液，比锈淡，比水稠。";
        let findings = rewrite_findings(&prior, body);
        assert!(findings
            .iter()
            .any(|finding| finding["code"] == "cross_chapter_phrase_repetition"));
    }

    #[test]
    fn state_ledger_reports_the_latest_clock_and_open_object() {
        let prior = ["15:40，他把U盘塞进恒温箱的散热格栅。16:02，他锁上门。".to_owned()];
        let ledger = state_ledger(&prior);
        assert_eq!(ledger["clock"], "16:02");
        assert_eq!(ledger["openObjects"][0]["name"], "U盘");
        assert_eq!(ledger["openObjects"][0]["location"], "恒温箱散热格栅");
    }

    #[test]
    fn state_ledger_reads_a_chinese_numeral_clock() {
        let prior = ["九点四十七，他到了。晚上十点整，灯灭了。".to_owned()];
        let ledger = state_ledger(&prior);
        assert_eq!(ledger["clock"], "22:00");
    }

    #[test]
    fn state_ledger_does_not_read_the_adverb_yi_dian_as_a_clock() {
        let prior = ["纸和塑料碰出一点轻响，红灯一点一点地闪。".to_owned()];
        let ledger = state_ledger(&prior);
        assert!(ledger["clock"].is_null());
    }

    #[test]
    fn state_ledger_tracks_objects_placed_with_put_down_verbs() {
        let prior = ["沈砚把工牌放在桌沿。他把存储盘搁在抽屉里。".to_owned()];
        let ledger = state_ledger(&prior);
        let names = ledger["openObjects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|object| object["name"].as_str())
            .collect::<Vec<_>>();
        assert!(names.contains(&"工牌"));
        assert!(names.contains(&"存储盘"));
    }

    #[test]
    fn state_ledger_ignores_a_directional_insertion() {
        let prior = ["他把密钥插进去，红框抖了抖。".to_owned()];
        let ledger = state_ledger(&prior);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_drops_a_retrieved_object() {
        let prior = [
            "他从散热格栅里取出U盘。".to_owned(),
            "他把U盘塞进恒温箱的散热格栅。".to_owned(),
        ];
        let ledger = state_ledger(&prior);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_reports_a_crack_marker() {
        let prior = ["左手小指指甲盖的灰白裂纹正缓慢蔓延至指节。".to_owned()];
        let ledger = state_ledger(&prior);
        assert_eq!(ledger["markers"][0]["name"], "裂纹");
    }

    #[test]
    fn state_markers_need_the_noun_and_change_in_one_clause() {
        let prior = [
            "动作很熟，闭着眼都能做，可今天他拖到第三遍时，指尖停在了半空——那批标注为“损坏”的旧记忆档案里，有一份的损坏纹路不对"
                .to_owned(),
        ];
        let ledger = state_ledger(&prior);
        assert!(ledger["markers"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn thread_summaries_skip_resolved_threads() {
        let threads = vec![
            json!({
                "threadId":"thread:1",
                "status":"OPEN",
                "threadClass":"FORESHADOW",
                "authorityLevel":"A",
                "evidenceRefs":[{"quote":"胶卷需要在恒温下展开"}]
            }),
            json!({
                "threadId":"thread:2",
                "status":"RESOLVED",
                "threadClass":"FORESHADOW",
                "authorityLevel":"A",
                "evidenceRefs":[]
            }),
        ];
        let summaries = thread_summaries(&threads);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0]["threadId"], "thread:1");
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
