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
/// `known_phrases` are this story's people, places and objects: a window
/// overlapping one is a story fact, not reused prose.
pub fn evaluate(
    chapter_number: Option<u32>,
    plan: &Value,
    body: &str,
    prior_bodies: &[String],
    known_phrases: &[String],
) -> Value {
    let mut findings = Vec::new();
    findings.extend(layout_findings(plan, body));
    findings.extend(prop_location_findings(prior_bodies, body));
    findings.extend(promise_findings(prior_bodies, plan));
    findings.extend(phrase_repetition_findings(
        prior_bodies,
        body,
        known_phrases,
    ));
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

pub(crate) fn parse_number(text: &str) -> Option<usize> {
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

/// One placement or retrieval found in prose. The object is whatever noun
/// phrase the sentence grammar marks as handled, so changing the work's
/// vocabulary does not change what can be tracked.
#[derive(Clone, Copy)]
enum ObjectEventKind {
    Placed,
    Retrieved,
}

#[derive(Clone)]
struct ObjectEvent {
    kind: ObjectEventKind,
    object: String,
    location: String,
    quote: String,
}

const PLACEMENT_VERBS: [&str; 24] = [
    "放在", "搁在", "摆在", "压在", "挂在", "藏在", "塞在", "插在", "贴在", "按在", "塞进", "藏进",
    "放进", "丢进", "锁进", "插进", "夹进", "塞到", "放到", "塞入", "放入", "收进", "揣进", "装进",
];

const RETRIEVAL_VERBS: [&str; 11] = [
    "摸出", "取出", "拿出", "掏出", "抽出", "找出", "拿回", "取回", "收回", "拔出", "拔下",
];

const MEASURE_CHARS: [char; 39] = [
    '个', '只', '张', '枚', '把', '块', '支', '份', '条', '封', '串', '片', '本', '卷', '包', '盒',
    '瓶', '杯', '袋', '根', '颗', '粒', '台', '辆', '架', '艘', '间', '扇', '面', '幅', '顶', '双',
    '对', '群', '批', '层', '排', '组', '盆',
];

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

/// "插进去" points nowhere, so its trailing "去" is a direction, not a place.
fn is_directional_location(location: &str) -> bool {
    let location = location.trim();
    location.is_empty() || location.chars().all(|c| "去来进上出下回起开过".contains(c))
}

fn clauses(sentence: &str) -> Vec<&str> {
    sentence
        .split(['，', ',', '；', ';', '：', ':'])
        .map(str::trim)
        .filter(|clause| !clause.is_empty())
        .collect()
}

fn earliest_verb(clause: &str, verbs: &[&'static str]) -> Option<(usize, &'static str)> {
    verbs
        .iter()
        .filter_map(|verb| clause.find(verb).map(|at| (at, *verb)))
        .min_by_key(|(at, _)| *at)
}

fn object_events(body: &str) -> Vec<ObjectEvent> {
    let mut events = Vec::new();
    for sentence in sentences(body) {
        // "把硬盘拔下来，塞进外套内袋" shares one object across clauses.
        let mut carried: Option<String> = None;
        // "把纸折好，收进内袋" prepares an object without placing it; the
        // next clause may place that same object without naming it again.
        let mut prepared: Option<String> = None;
        for clause in clauses(sentence) {
            let mut event = object_event(clause, carried.as_deref());
            if event.is_none() {
                if let Some(object) = prepared.as_deref() {
                    if earliest_verb(clause, &RETRIEVAL_VERBS).is_none() {
                        event = object_event(clause, Some(object))
                            .filter(|event| matches!(event.kind, ObjectEventKind::Placed));
                    }
                }
            }
            // A clause that already produced a placement or retrieval owns
            // its object; only a pure preparing clause seeds the next one.
            let next_prepared = if event.is_none() {
                prepared_ba_object(clause)
            } else {
                None
            };
            if let Some(event) = event {
                carried = Some(event.object.clone());
                events.push(event);
            }
            prepared = next_prepared;
        }
    }
    events
}

/// Characters that commonly start the handling verb after 把, used only to
/// find where the prepared object ends ("把纸折好" -> 纸).
const HANDLING_VERBS: [char; 34] = [
    '折', '叠', '卷', '揉', '撕', '捆', '绑', '包', '裹', '擦', '抹', '洗', '刷', '拧', '锁', '扣',
    '系', '解', '翻', '合', '摊', '铺', '剪', '切', '写', '抄', '按', '敲', '捏', '握', '攥', '抚',
    '拍', '抖',
];

/// A resultative complement after the handling verb marks a prepared object;
/// "把门推开" is an action on the door, not a prop to be stowed later.
const RESULTATIVE_COMPLEMENTS: [&str; 8] = ["好", "完", "妥", "齐", "平整", "整齐", "成", "紧"];

/// The object of a preparing `把` clause such as "把纸折好". Only the
/// immediately following clause can consume it, and only through a placement
/// frame, so a door pushed open cannot leak into a later placement.
fn prepared_ba_object(clause: &str) -> Option<String> {
    let ba = clause.find('把').or_else(|| clause.find('将'))?;
    let after = &clause[ba + '把'.len_utf8()..];
    let (verb_at, _) = after
        .char_indices()
        .find(|(_, c)| HANDLING_VERBS.contains(c))?;
    let tail = &after[verb_at..];
    if !RESULTATIVE_COMPLEMENTS
        .iter()
        .any(|word| tail.contains(*word))
    {
        return None;
    }
    let object = strip_measure(after[..verb_at].trim());
    object_is_trackable(&object).then_some(object)
}

/// Reads one clause through the common Chinese placement and retrieval frames:
/// `把/将 X V Y`, `X V Y`, `从 Y V X`, `把 X 从 Y V`. No object noun list is
/// consulted.
fn object_event(clause: &str, carried: Option<&str>) -> Option<ObjectEvent> {
    let quote = clause.to_owned();
    if let Some(ba) = clause.find('把').or_else(|| clause.find('将')) {
        let after_ba = &clause[ba + '把'.len_utf8()..];
        // "把U盘往恒温箱的散热格栅的缝里塞"
        if let Some(wang) = after_ba.find('往') {
            let after_wang = &after_ba[wang + '往'.len_utf8()..];
            if let Some(space) = after_wang.find(['塞', '放', '藏', '丢', '扔']) {
                let object = &after_ba[..wang];
                let location = &after_wang[..space];
                return placed_event(object, location, &quote);
            }
        }
        if let Some((verb_at, verb)) = earliest_verb(after_ba, &RETRIEVAL_VERBS) {
            let verb_end = verb_at + verb.len();
            let object_after = take_until_punct(&after_ba[verb_end..]);
            let (object, location) = if object_is_trackable(&strip_measure(object_after))
                && !is_directional_location(object_after)
            {
                let location = after_ba[..verb_at]
                    .rfind('从')
                    .map(|from| &after_ba[from + '从'.len_utf8()..verb_at])
                    .unwrap_or_default();
                (object_after, location)
            } else {
                let raw = &after_ba[..verb_at];
                let object = match raw.rfind('从') {
                    Some(from) => &raw[..from],
                    None if raw.trim().is_empty() => carried.unwrap_or_default(),
                    None => raw,
                };
                let location = after_ba[..verb_at]
                    .rfind('从')
                    .map(|from| &after_ba[from + '从'.len_utf8()..verb_at])
                    .unwrap_or_default();
                (object, location)
            };
            return retrieved_event(object, location, &quote);
        }
        if let Some((verb_at, verb)) = earliest_verb(after_ba, &PLACEMENT_VERBS) {
            let verb_end = verb_at + verb.len();
            let raw = &after_ba[..verb_at];
            let object = if raw.trim().is_empty() {
                carried.unwrap_or_default()
            } else {
                raw
            };
            let location = take_until_punct(&after_ba[verb_end..]);
            return placed_event(object, location, &quote);
        }
    }
    if let Some((verb_at, verb)) = earliest_verb(clause, &RETRIEVAL_VERBS) {
        let verb_end = verb_at + verb.len();
        let explicit = take_until_punct(&clause[verb_end..]);
        let object = if object_is_trackable(&strip_measure(explicit))
            && !is_directional_location(explicit)
        {
            explicit
        } else {
            carried.unwrap_or_default()
        };
        if !object.is_empty() {
            let location = clause[..verb_at]
                .rfind('从')
                .map(|from| &clause[from + '从'.len_utf8()..verb_at])
                .unwrap_or_default();
            return retrieved_event(object, location, &quote);
        }
    }
    if let Some((verb_at, verb)) = earliest_verb(clause, &PLACEMENT_VERBS) {
        let verb_end = verb_at + verb.len();
        let raw = &clause[..verb_at];
        let object = if raw.trim().is_empty() {
            carried.unwrap_or_default()
        } else {
            raw
        };
        if !subject_candidate_is_trackable(object) {
            return None;
        }
        let location = take_until_punct(&clause[verb_end..]);
        return placed_event(object, location, &quote);
    }
    None
}

fn placed_event(object: &str, location: &str, quote: &str) -> Option<ObjectEvent> {
    Some(ObjectEvent {
        kind: ObjectEventKind::Placed,
        object: normalize_object(object)?,
        location: normalize_location(location)?,
        quote: quote.to_owned(),
    })
}

fn retrieved_event(object: &str, location: &str, quote: &str) -> Option<ObjectEvent> {
    Some(ObjectEvent {
        kind: ObjectEventKind::Retrieved,
        object: normalize_object(object)?,
        location: normalize_location(location).unwrap_or_default(),
        quote: quote.to_owned(),
    })
}

fn normalize_object(text: &str) -> Option<String> {
    let text = text
        .trim()
        .trim_matches(['“', '”', '「', '」', ' ', '\n'])
        .to_owned();
    let object = strip_measure(&text);
    object_is_trackable(&object).then_some(object)
}

fn strip_measure(text: &str) -> String {
    let chars = text.chars().collect::<Vec<_>>();
    let Some(first) = chars.first() else {
        return String::new();
    };
    // Only a numeral or determiner marks a measure phrase. Without it,
    // "本子" and "封条" are nouns that happen to start with a measure char.
    if !"零一二两三四五六七八九十几半这那".contains(*first) {
        return text.to_owned();
    }
    let mut start = 1;
    if chars.get(start).is_some_and(|c| MEASURE_CHARS.contains(c)) {
        start += 1;
    }
    chars[start..].iter().collect()
}

const BODY_PARTS: [&str; 20] = [
    "手", "脚", "眼", "头", "脸", "嘴", "耳", "鼻", "肩", "背", "腰", "腿", "指", "掌", "腕", "臂",
    "膝", "脖", "眉", "牙",
];
const BODY_PART_PHRASES: [&str; 10] = [
    "手指", "手掌", "手腕", "手臂", "胳膊", "肩膀", "额头", "眼睛", "耳朵", "鼻子",
];
const NON_OBJECTS: [&str; 12] = [
    "目光", "视线", "心思", "声音", "语气", "注意", "力气", "呼吸", "心跳", "情绪", "念头", "回忆",
];
/// A bare phenomenon or simile marker is not a prop ("光压在纸上"、"像压在
/// 门缝里"). Matched whole, so "光盘" and "画像" stay trackable.
const BARE_PHENOMENA: [&str; 11] = [
    "光", "像", "似", "影子", "风", "雨", "雾", "烟", "气味", "味道", "回声",
];

/// Rejects pronouns, body parts and abstract nouns so the grammar frames do
/// not turn "他把目光放在…" into a tracked object. The rules describe
/// categories, not any particular work's props.
fn object_is_trackable(text: &str) -> bool {
    let count = text.chars().count();
    if count == 0 || count > 12 {
        return false;
    }
    if text.chars().any(|c| "，,。；;：:！？!?—、".contains(c)) {
        return false;
    }
    if text.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    if BODY_PARTS.contains(&text) {
        return false;
    }
    if BARE_PHENOMENA.contains(&text) {
        return false;
    }
    if BODY_PART_PHRASES.iter().any(|word| text.contains(word)) {
        return false;
    }
    if NON_OBJECTS.iter().any(|word| text.contains(word)) {
        return false;
    }
    if text
        .chars()
        .next()
        .is_some_and(|c| "他她它我你您咱谁哪".contains(c))
    {
        return false;
    }
    if text.contains('着') || text.contains('地') || text.contains('得') {
        return false;
    }
    // "照片和那张纸" is a conjunction, not one object.
    if text.contains('和') || text.starts_with(['与', '跟', '同']) {
        return false;
    }
    !text
        .chars()
        .last()
        .is_some_and(|c| "性感度法意心情事话声气力势态状象念题".contains(c))
}

/// A subject-initial frame ("芯片插进卡槽") has no 把 marker, so the candidate
/// must also look like a bare object rather than an adverb, a place or a verb
/// phrase ("折好塞进…", "主街斜着插进…").
fn subject_candidate_is_trackable(text: &str) -> bool {
    let object = strip_measure(text.trim());
    let count = object.chars().count();
    if count == 0 || count > 8 {
        return false;
    }
    // "硬塞进他手里" starts with an adverb, not an object.
    if count == 1
        && object.chars().next().is_some_and(|c| {
            "硬猛狠轻慢快急慌忙悄暗偷直横乱死生好难易真假老总只就才又再也都还却竟偏愣骤".contains(c)
        })
    {
        return false;
    }
    if object.contains('的')
        || object
            .chars()
            .any(|c| "还都也正刚才就又再却仍更最太很".contains(c))
    {
        return false;
    }
    if object
        .chars()
        .last()
        .is_some_and(|c| "好完住掉开起走跑滑翻转来去过上下里中内外前后边旁口角".contains(c))
    {
        return false;
    }
    object_is_trackable(&object)
}

fn normalize_location(text: &str) -> Option<String> {
    let mut text = text.trim().to_owned();
    // "塞进他手里" is a transfer, not a place the object stays.
    if text.starts_with(['他', '她', '它', '我', '你', '您']) {
        return None;
    }
    for prefix in ["了", "着"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest.to_owned();
        }
    }
    for suffix in ["之后", "以后", "的时候", "时", "一"] {
        if let Some(rest) = text.strip_suffix(suffix) {
            text = rest.to_owned();
            break;
        }
    }
    let text = text.trim();
    if text.is_empty() || is_directional_location(text) {
        return None;
    }
    let cleaned = clean_location(text);
    (!cleaned.is_empty()).then_some(cleaned)
}

fn same_object(left: &str, right: &str) -> bool {
    let left = left.trim();
    let right = right.trim();
    if left.is_empty() || right.is_empty() {
        return false;
    }
    left == right
        || (left.chars().count() >= 2
            && right.chars().count() >= 2
            && (left.contains(right) || right.contains(left)))
}

fn apply_object_event(ledger: &mut Vec<ObjectEvent>, event: ObjectEvent) {
    match event.kind {
        ObjectEventKind::Placed => {
            ledger.retain(|known| !same_object(&known.object, &event.object));
            ledger.push(event);
        }
        ObjectEventKind::Retrieved => {
            if let Some(index) = ledger.iter().position(|known| {
                same_object(&known.object, &event.object)
                    && locations_match(&known.location, &event.location)
            }) {
                ledger.remove(index);
            }
        }
    }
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
    // prior_bodies is newest first, so walk it oldest first and keep the
    // latest placement of each object.
    let mut ledger: Vec<ObjectEvent> = Vec::new();
    for prior in prior_bodies.iter().rev() {
        for event in object_events(prior) {
            apply_object_event(&mut ledger, event);
        }
    }
    let mut findings = Vec::new();
    let mut reported: Vec<String> = Vec::new();
    for event in object_events(body) {
        if let ObjectEventKind::Retrieved = event.kind {
            if let Some(placed) = ledger
                .iter()
                .find(|known| same_object(&known.object, &event.object))
            {
                if !locations_match(&placed.location, &event.location)
                    && !reported.contains(&placed.object)
                {
                    reported.push(placed.object.clone());
                    findings.push(finding(
                        "advisory_prop_location_conflict",
                        format!(
                            "前文把「{}」放在「{}」（{}），本章却从「{}」取出",
                            placed.object, placed.location, placed.quote, event.location
                        ),
                        &event.quote,
                    ));
                }
            }
        }
        apply_object_event(&mut ledger, event);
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
    let mut ledger: Vec<ObjectEvent> = Vec::new();
    for prior in prior_bodies.iter().rev() {
        for event in object_events(prior) {
            apply_object_event(&mut ledger, event);
        }
    }
    ledger
        .into_iter()
        .take(6)
        .map(|event| {
            json!({
                "name": event.object,
                "location": event.location,
                "quote": event.quote.chars().take(160).collect::<String>()
            })
        })
        .collect()
}

/// A derived cross-chapter ledger for the planner: the latest clock, the
/// objects still at their hiding place, and the state changes the newest
/// plan already states (its losses and where the situation stands). The
/// prose is only a fallback for marks the plan did not name, so no genre
/// needs a fixed vocabulary. It is rebuilt from committed chapters, not
/// persisted as a second authority.
#[cfg(test)]
pub(crate) fn state_ledger(prior_bodies: &[String], latest_plan: Option<&Value>) -> Value {
    state_ledger_with_events(prior_bodies, latest_plan, &[])
}

/// Batch 38: the ledger also carries the facts the recent chapters already
/// fixed — counts, dates, body parts, objects taken out of hiding and
/// information already revealed — so the next chapter continues them
/// instead of restating a different number or revealing the same fact as
/// new. `actual_events` are the recorded canon events before this chapter.
pub(crate) fn state_ledger_with_events(
    prior_bodies: &[String],
    latest_plan: Option<&Value>,
    actual_events: &[Value],
) -> Value {
    let mut markers = latest_plan.map(plan_state_markers).unwrap_or_default();
    if markers.len() < 3 {
        if let Some(body) = prior_bodies.first() {
            for marker in state_markers(body) {
                if markers.len() >= 3 {
                    break;
                }
                if markers
                    .iter()
                    .any(|existing| existing["name"] == marker["name"])
                {
                    continue;
                }
                markers.push(marker);
            }
        }
    }
    // A cost on a body part lasts past the chapter that wrote it, so the
    // newest chapter naming the part wins even when the latest chapter did
    // not mention it.
    let mut body_parts: Vec<Value> = Vec::new();
    for body in prior_bodies {
        for part in body_part_states(body) {
            if body_parts.iter().any(|known| known["name"] == part["name"]) {
                continue;
            }
            body_parts.push(part);
            if body_parts.len() >= 6 {
                break;
            }
        }
        if body_parts.len() >= 6 {
            break;
        }
    }
    json!({
        "version": 2,
        "clock": prior_bodies.first().and_then(|body| latest_clock(body)),
        "openObjects": open_objects(prior_bodies),
        "heldObjects": held_objects(prior_bodies),
        "counts": established_counts(prior_bodies),
        "dates": established_dates(prior_bodies),
        "relativeTimes": relative_times(prior_bodies),
        "bodyParts": body_parts,
        "revealedInfo": revealed_info(actual_events),
        "markers": markers,
        "threads": [],
        "hint": "本章从 clock 之后继续；openObjects 是仍藏在原处的物件，heldObjects 是已经被取出、现在在角色手里的物件；counts、dates 是前文已经写定的数量和日期，必须沿用；relativeTimes 是前文已经用过的“N年前/N年后”，同一件事不能改说成另一个年数；bodyParts 是已经付出代价的部位，只能继续发展不能恢复原样；revealedInfo 是已经揭开的信息，不能再当成新发现重讲；markers 是最近的状态变化，threads 是未收束的伏笔，必须继续推进或明确保留。"
    })
}

/// Batch 38: the explicit counts the committed chapters state as facts
/// ("八个字", "四遍", "第三次"), newest chapter first. A later chapter keeps
/// the number instead of drifting to a different count.
fn established_counts(prior_bodies: &[String]) -> Vec<Value> {
    let mut counts: Vec<Value> = Vec::new();
    'chapters: for body in prior_bodies {
        for sentence in sentences(body) {
            for (value, number, unit, context) in count_phrases(sentence) {
                if counts
                    .iter()
                    .any(|item| item["value"].as_str() == Some(value.as_str()))
                {
                    continue;
                }
                counts.push(json!({
                    "value": value,
                    "number": number,
                    "unit": unit,
                    "context": context,
                    "quote": sentence.chars().take(160).collect::<String>(),
                }));
                if counts.len() >= 6 {
                    break 'chapters;
                }
            }
        }
    }
    counts
}

/// Batch 38: the count phrases in one sentence as
/// `(written, number, unit, context)`, where context is the two Han
/// characters before the number. Only counts that name their unit are read,
/// so a bare "一" is never a count.
pub(crate) fn count_phrases(sentence: &str) -> Vec<(String, String, String, String)> {
    let chars = sentence.chars().collect::<Vec<_>>();
    let mut found = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '第' {
            if let Some(end) = number_end(&chars, index + 1) {
                if chars.get(end) == Some(&'次') {
                    let number = chars[index + 1..end].iter().collect::<String>();
                    found.push((
                        format!("第{number}次"),
                        number,
                        "次".to_string(),
                        context_before(&chars, index),
                    ));
                }
            }
        }
        if !is_number_char(chars[index]) {
            index += 1;
            continue;
        }
        let Some(end) = number_end(&chars, index) else {
            index += 1;
            continue;
        };
        let number = chars[index..end].iter().collect::<String>();
        let rest = chars[end..].iter().take(2).collect::<String>();
        for unit in ["个字", "遍", "步", "句", "声"] {
            if rest.starts_with(unit) {
                found.push((
                    format!("{number}{unit}"),
                    number.clone(),
                    unit.to_string(),
                    context_before(&chars, index),
                ));
                break;
            }
        }
        index = end;
    }
    found
}

fn number_end(chars: &[char], start: usize) -> Option<usize> {
    let mut end = start;
    while end < chars.len() && is_number_char(chars[end]) {
        end += 1;
    }
    (end > start).then_some(end)
}

/// The two Han characters immediately before `at`, which keep a count or a
/// date tied to the thing it describes.
fn context_before(chars: &[char], at: usize) -> String {
    let mut end = at;
    while end > 0 && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    let mut start = end;
    let mut taken = 0;
    while start > 0 && taken < 2 && is_han(chars[start - 1]) {
        start -= 1;
        taken += 1;
    }
    chars[start..end].iter().collect()
}

/// Batch 38: the absolute dates the committed chapters state, newest first.
fn established_dates(prior_bodies: &[String]) -> Vec<Value> {
    let mut dates: Vec<Value> = Vec::new();
    'chapters: for body in prior_bodies {
        for sentence in sentences(body) {
            for (value, context) in date_phrases(sentence) {
                if dates
                    .iter()
                    .any(|item| item["value"].as_str() == Some(value.as_str()))
                {
                    continue;
                }
                dates.push(json!({
                    "value": value,
                    "context": context,
                    "quote": sentence.chars().take(160).collect::<String>(),
                }));
                if dates.len() >= 6 {
                    break 'chapters;
                }
            }
        }
    }
    dates
}

/// Batch 38: the relative times the committed chapters already used
/// ("十年前", "三十年后"), newest first. The same event must not shift to
/// another year count.
fn relative_times(prior_bodies: &[String]) -> Vec<Value> {
    const SUFFIXES: [&str; 6] = ["年前", "年后", "个月前", "个月后", "天前", "天后"];
    let mut times: Vec<Value> = Vec::new();
    for body in prior_bodies {
        for sentence in sentences(body) {
            for suffix in SUFFIXES {
                for (at, _) in sentence.match_indices(suffix) {
                    let digits = sentence[..at]
                        .chars()
                        .rev()
                        .take_while(|c| is_number_char(*c))
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>();
                    if digits.is_empty() {
                        continue;
                    }
                    let value = format!("{digits}{suffix}");
                    if times
                        .iter()
                        .any(|known| known["value"].as_str() == Some(value.as_str()))
                    {
                        continue;
                    }
                    times.push(json!({
                        "value": value,
                        "quote": sentence.chars().take(160).collect::<String>(),
                    }));
                    if times.len() >= 6 {
                        return times;
                    }
                }
            }
        }
    }
    times
}

/// Batch 39: relative times in one sentence as `(written, contexts)`, where
/// each context is the word that ties the time to what it describes — the
/// two Han characters before the number and the run of up to four after the
/// suffix. "十年前那个雨夜" yields "那个雨夜"; "断香十年前" yields "断香". A
/// later chapter that restates the same event with another year count shares
/// one of these contexts, which is what lets the deterministic check compare
/// them without a fixed vocabulary.
pub(crate) fn relative_time_phrases(sentence: &str) -> Vec<(String, Vec<String>)> {
    const SUFFIXES: [&str; 6] = ["个月前", "个月后", "年前", "年后", "天前", "天后"];
    const BREAKS: &str = "，。；：！？、…—,.!?;:\"'“”‘’（）()《》〈〉【】";
    let chars = sentence.chars().collect::<Vec<_>>();
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let Some(suffix) = SUFFIXES.iter().find(|suffix| {
            let mut cursor = index;
            suffix.chars().all(|expected| {
                let matched = chars.get(cursor) == Some(&expected);
                cursor += 1;
                matched
            })
        }) else {
            index += 1;
            continue;
        };
        let length = suffix.chars().count();
        let mut number_start = index;
        while number_start > 0 && is_number_char(chars[number_start - 1]) {
            number_start -= 1;
        }
        if number_start == index {
            index += length;
            continue;
        }
        let number = chars[number_start..index].iter().collect::<String>();
        let value = format!("{number}{suffix}");
        let mut contexts = Vec::new();
        let before = context_before(&chars, number_start);
        if before.chars().count() >= 2 {
            contexts.push(before);
        }
        let mut after = index + length;
        while after < chars.len() && (chars[after].is_whitespace() || BREAKS.contains(chars[after]))
        {
            after += 1;
        }
        let after_text = chars[after..]
            .iter()
            .take_while(|character| is_han(**character))
            .take(4)
            .collect::<String>();
        if after_text.chars().count() >= 2 {
            contexts.push(after_text);
        }
        if !contexts.is_empty() {
            found.push((value, contexts));
        }
        index += length;
    }
    found
}

/// Batch 39: the relative times the committed chapters already tied to a
/// concrete word, newest chapter first. Only the newest value for a context
/// is kept, so a later chapter that already corrected an older line is not
/// reported again.
pub(crate) fn relative_time_facts(prior_bodies: &[String]) -> Vec<Value> {
    let mut facts: Vec<Value> = Vec::new();
    for body in prior_bodies {
        for sentence in sentences(body) {
            for (value, contexts) in relative_time_phrases(sentence) {
                for context in contexts {
                    if facts
                        .iter()
                        .any(|fact| fact["context"].as_str() == Some(context.as_str()))
                    {
                        continue;
                    }
                    facts.push(json!({
                        "value": value,
                        "context": context,
                        "quote": sentence.chars().take(160).collect::<String>(),
                    }));
                    if facts.len() >= 12 {
                        return facts;
                    }
                }
            }
        }
    }
    facts
}

/// Batch 38: absolute dates in one sentence as `(written, context)`.
pub(crate) fn date_phrases(sentence: &str) -> Vec<(String, String)> {
    let chars = sentence.chars().collect::<Vec<_>>();
    let mut found = Vec::new();
    let mut index = 0;
    while index + 5 <= chars.len() {
        if chars[index..index + 4].iter().all(|c| c.is_ascii_digit()) {
            let year = chars[index..index + 4].iter().collect::<String>();
            if let Some((used, written)) = date_tail(&chars[index + 4..]) {
                found.push((format!("{year}{written}"), context_before(&chars, index)));
                index += 4 + used;
                continue;
            }
        }
        index += 1;
    }
    found
}

/// A date after its four-digit year: `.04.12`, `-4-12`, `/04/12` or
/// `年4月12日`. Returns the tail as written and how many characters it used.
fn date_tail(chars: &[char]) -> Option<(usize, String)> {
    let mut used = 0;
    let separator = *chars.first()?;
    if ".-/．".contains(separator) {
        used += 1;
        let month_start = used;
        while used < chars.len() && chars[used].is_ascii_digit() && used - month_start < 2 {
            used += 1;
        }
        if used == month_start || !".-/．".contains(*chars.get(used)?) {
            return None;
        }
        used += 1;
        let day_start = used;
        while used < chars.len() && chars[used].is_ascii_digit() && used - day_start < 2 {
            used += 1;
        }
        if used == day_start {
            return None;
        }
    } else if separator == '年' {
        used += 1;
        let month_start = used;
        while used < chars.len() && chars[used].is_ascii_digit() && used - month_start < 2 {
            used += 1;
        }
        if used == month_start || chars.get(used) != Some(&'月') {
            return None;
        }
        used += 1;
        let day_start = used;
        while used < chars.len() && chars[used].is_ascii_digit() && used - day_start < 2 {
            used += 1;
        }
        if used == day_start {
            return None;
        }
        if chars.get(used) == Some(&'日') {
            used += 1;
        }
    } else {
        return None;
    }
    Some((used, chars[..used].iter().collect::<String>()))
}

/// Batch 38: objects a committed chapter took out of their hiding place and
/// no later chapter put back. The writer starts from the protagonist
/// already holding them instead of finding them again.
fn held_objects(prior_bodies: &[String]) -> Vec<Value> {
    let mut hidden: Vec<ObjectEvent> = Vec::new();
    let mut held: Vec<ObjectEvent> = Vec::new();
    for prior in prior_bodies.iter().rev() {
        for event in object_events(prior) {
            match event.kind {
                ObjectEventKind::Placed => {
                    held.retain(|known| !same_object(&known.object, &event.object));
                    apply_object_event(&mut hidden, event);
                }
                ObjectEventKind::Retrieved => {
                    if let Some(index) = hidden.iter().position(|known| {
                        same_object(&known.object, &event.object)
                            && locations_match(&known.location, &event.location)
                    }) {
                        let mut taken = hidden.remove(index);
                        taken.location = String::new();
                        held.retain(|known| !same_object(&known.object, &taken.object));
                        held.push(taken);
                    }
                }
            }
        }
    }
    held.into_iter()
        .take(6)
        .map(|event| {
            json!({
                "name": event.object,
                "quote": event.quote.chars().take(160).collect::<String>()
            })
        })
        .collect()
}

/// Batch 38: what the committed chapters already revealed or obtained, from
/// the recorded canon events, so the next chapter does not present it as a
/// new discovery.
fn revealed_info(actual_events: &[Value]) -> Vec<Value> {
    let mut info: Vec<Value> = Vec::new();
    for event in actual_events {
        let kind = event["eventType"].as_str().unwrap_or_default();
        if !matches!(kind, "REVEAL" | "DISCOVERY" | "GAIN" | "MYSTERY_RESOLVED") {
            continue;
        }
        let quote = event["quote"].as_str().unwrap_or_default();
        if quote.is_empty() || info.iter().any(|item| item["quote"] == quote) {
            continue;
        }
        info.push(json!({
            "kind": kind,
            "chapterNo": event["chapterNo"],
            "quote": quote.chars().take(160).collect::<String>(),
        }));
        if info.len() >= 6 {
            break;
        }
    }
    info
}

/// Batch 38: a body part that a committed chapter already made carry a
/// lasting change, so the next chapter continues it as a cost.
fn body_part_states(body: &str) -> Vec<Value> {
    let mut parts: Vec<Value> = Vec::new();
    for sentence in sentences(body) {
        for clause in sentence.split(|c| "，,；;：:。！？!?—".contains(c)) {
            let clause = clause.trim();
            if clause.is_empty() {
                continue;
            }
            let Some(name) = COST_BODY_PARTS
                .iter()
                .find(|part| clause.contains(**part))
                .copied()
            else {
                continue;
            };
            if !BODY_CHANGES.iter().any(|token| clause.contains(*token)) {
                continue;
            }
            if parts.iter().any(|known| known["name"] == name) {
                continue;
            }
            parts.push(json!({
                "name": name,
                "value": clause.chars().take(120).collect::<String>(),
            }));
            if parts.len() >= 6 {
                return parts;
            }
        }
    }
    parts
}

/// Batch 38: the established count facts, for the deterministic rewrite
/// check that reads the same list.
pub(crate) fn established_count_facts(prior_bodies: &[String]) -> Vec<Value> {
    established_counts(prior_bodies)
}

/// Batch 38: the established date facts, for the deterministic rewrite
/// check that reads the same list.
pub(crate) fn established_date_facts(prior_bodies: &[String]) -> Vec<Value> {
    established_dates(prior_bodies)
}

/// Batch 35: the lasting state the newest plan already states. `newLosses`
/// is what the chapter took away; `situationChange.after` is where the
/// protagonist stands at its end. Neither depends on a fixed noun list, so
/// a relationship, a debt or a science-fiction body state is a marker too.
fn plan_state_markers(plan: &Value) -> Vec<Value> {
    let craft = &plan["craft"];
    if !craft.is_object() {
        return Vec::new();
    }
    let mut markers: Vec<Value> = Vec::new();
    for loss in craft["newLosses"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let loss = loss.trim();
        if loss.is_empty() {
            continue;
        }
        let name = loss.chars().take(20).collect::<String>();
        if markers.iter().any(|marker| marker["name"] == name) {
            continue;
        }
        markers.push(json!({"name": name, "value": loss, "quote": ""}));
        if markers.len() >= 3 {
            return markers;
        }
    }
    let after = craft["situationChange"]["after"]
        .as_str()
        .unwrap_or("")
        .trim();
    if !after.is_empty() && markers.len() < 3 {
        markers.push(json!({"name": "处境", "value": after, "quote": ""}));
    }
    markers
}

/// Batch 23: the lasting marks the next chapter must not reset — the original
/// crack-like progressions and the marks a body or object carries.
const STATE_NOUNS: [&str; 15] = [
    "裂纹", "裂缝", "纹路", "印记", "刻度", "红印", "红痕", "淤青", "淤痕", "青紫", "刮痕", "擦痕",
    "伤口", "疤痕", "茧",
];
/// The body parts this story writes its cost on; a part with a change is a
/// marker even when the prose names no separate mark.
const COST_BODY_PARTS: [&str; 22] = [
    "指甲",
    "指甲盖",
    "小指",
    "食指",
    "中指",
    "无名指",
    "拇指",
    "指根",
    "指节",
    "指腹",
    "指背",
    "指尖",
    "掌心",
    "虎口",
    "手腕",
    "手背",
    "后颈",
    "左耳",
    "右耳",
    "耳朵",
    "耳廓",
    "耳垂",
];
/// How the mark or part changes: reaching, spreading, deepening, fading, or
/// being produced.  A bare mention of the noun is not a change.
const STATE_CHANGES: [&str; 29] = [
    "蔓延",
    "扩大",
    "加深",
    "变深",
    "变浅",
    "退至",
    "停在",
    "永久",
    "压出",
    "勒出",
    "浮起",
    "显出",
    "多出",
    "又添",
    "添了",
    "肿",
    "渗",
    "裂",
    "断",
    "缺",
    "透明",
    "听不见",
    "融进",
    "发麻",
    "麻木",
    "不听使唤",
    "震颤",
    "没了",
    "漫",
];
/// A body part needs a change of its own state; a position word such as
/// "停在" describes a momentary action and is not a lasting change.
const BODY_CHANGES: [&str; 29] = [
    "蔓延",
    "扩大",
    "加深",
    "变深",
    "变浅",
    "永久",
    "压出",
    "勒出",
    "浮起",
    "显出",
    "多出",
    "又添",
    "添了",
    "肿",
    "渗",
    "裂",
    "断",
    "缺",
    "透明",
    "听不见",
    "融进",
    "发麻",
    "麻木",
    "不听使唤",
    "震颤",
    "没了",
    "漫",
    // Batch 29: the cost this story writes on the ear is ringing, which the
    // mark vocabulary did not recognize, so the accepted chapters carried no
    // marker at all.
    "响",
    "鸣",
];

/// The newest chapter's explicit state changes, such as where the crack has
/// reached or which body part now carries the cost.  The planner gets them so
/// the next chapter continues the same progression instead of resetting it.
fn state_markers(body: &str) -> Vec<Value> {
    let mut markers: Vec<Value> = Vec::new();
    for sentence in sentences(body) {
        if markers.len() >= 3 {
            break;
        }
        for clause in sentence.split(|c| "，,；;：:。！？!?—".contains(c)) {
            let clause = clause.trim();
            if clause.is_empty() {
                continue;
            }
            let name = STATE_NOUNS
                .iter()
                .find(|noun| clause.contains(**noun))
                .copied()
                .filter(|_| STATE_CHANGES.iter().any(|token| clause.contains(*token)))
                .or_else(|| {
                    COST_BODY_PARTS
                        .iter()
                        .find(|part| clause.contains(**part))
                        .copied()
                        .filter(|_| BODY_CHANGES.iter().any(|token| clause.contains(*token)))
                });
            let Some(name) = name else {
                continue;
            };
            // One marker per mark or body part: the same cost repeated in
            // several clauses must not fill all three slots.
            if markers.iter().any(|marker| marker["name"] == name) {
                continue;
            }
            markers.push(json!({
                "name": name,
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
/// `ContinuityThreadView` serializes its state as `logicalStatus`; the
/// legacy `status` key is accepted for older persisted payloads.
pub(crate) fn thread_summaries(threads: &[Value]) -> Vec<Value> {
    threads
        .iter()
        .filter(|thread| {
            let status = thread["logicalStatus"]
                .as_str()
                .or_else(|| thread["status"].as_str());
            matches!(thread["authorityLevel"].as_str(), Some("A" | "B"))
                && !matches!(
                    status,
                    Some("RESOLVED" | "ABANDONED" | "CLOSED" | "RETIRED" | "DISMISSED")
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

fn phrase_repetition_findings(
    prior_bodies: &[String],
    body: &str,
    known_phrases: &[String],
) -> Vec<Value> {
    let prior = prior_bodies
        .iter()
        .map(|text| normalize(text))
        .collect::<Vec<_>>();
    let normalized = normalize(body).chars().collect::<Vec<_>>();
    // Batch 36: mark every character that belongs to a story name, place or
    // object. A window overlapping one is a fact, not reused prose; this
    // also stops a window that cuts a name in half from being reported.
    let mut known_mask = vec![false; normalized.len()];
    for phrase in known_phrases {
        let phrase = normalize(phrase).chars().collect::<Vec<_>>();
        if phrase.len() < 2 || phrase.len() > normalized.len() {
            continue;
        }
        for start in 0..=normalized.len() - phrase.len() {
            if normalized[start..start + phrase.len()] == phrase[..] {
                known_mask[start..start + phrase.len()].fill(true);
            }
        }
    }
    let mut findings = Vec::new();
    let mut quotes = Vec::new();
    let mut index = 0;
    while index + PHRASE_WINDOW <= normalized.len() && findings.len() < MAX_PHRASE_FINDINGS {
        let window = normalized[index..index + PHRASE_WINDOW]
            .iter()
            .collect::<String>();
        let han = window.chars().filter(|c| is_han(*c)).count();
        let known = known_mask[index..index + PHRASE_WINDOW]
            .iter()
            .any(|known| *known);
        let common = COMMON_PHRASES.iter().any(|phrase| window.contains(phrase));
        if han >= 8 && !known && !common && prior.iter().any(|chapter| chapter.contains(&window)) {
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
pub(crate) fn rewrite_findings(
    prior_bodies: &[String],
    body: &str,
    known_phrases: &[String],
) -> Vec<Value> {
    prop_location_findings(prior_bodies, body)
        .into_iter()
        .chain(phrase_repetition_findings(
            prior_bodies,
            body,
            known_phrases,
        ))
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
        evaluate(Some(7), plan, body, &prior, &[])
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
    fn batch30_a_current_story_name_is_not_a_reused_phrase() {
        // The check used to carry a fixed list of one sample's names, so any
        // other story's cast could be reported as a copied phrase.
        let prior = ["沈砚把门推开屋里空无一人。".to_owned()];
        let body = "沈砚把门推开屋里空无一人。";
        let with_names = evaluate(Some(7), &json!({}), body, &prior, &["沈砚".to_owned()]);
        assert_eq!(with_names["counts"]["phraseRepetition"], 0);
        let without_names = evaluate(Some(7), &json!({}), body, &prior, &[]);
        assert!(
            without_names["counts"]["phraseRepetition"]
                .as_u64()
                .unwrap_or(0)
                >= 1
        );
    }

    #[test]
    fn rewrite_findings_carry_a_prop_location_conflict() {
        let prior = ["他把U盘塞进恒温箱的散热格栅。".to_owned()];
        let body = "他把U盘从贴身口袋摸出来。";
        let findings = rewrite_findings(&prior, body, &[]);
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
        let findings = rewrite_findings(&prior, body, &[]);
        assert!(findings
            .iter()
            .any(|finding| finding["code"] == "cross_chapter_phrase_repetition"));
    }

    #[test]
    fn batch36_a_scene_place_is_not_a_repeated_phrase() {
        let prior = ["他走进一楼技术安全部的办公室，把门带上。".to_owned()];
        let body = "他走进一楼技术安全部的办公室，灯还亮着。";
        let findings = rewrite_findings(&prior, body, &["一楼技术安全部".to_owned()]);
        assert!(
            !findings
                .iter()
                .any(|finding| finding["code"] == "cross_chapter_phrase_repetition"),
            "{findings:?}"
        );
    }

    #[test]
    fn batch36_a_partial_name_is_not_a_repeated_phrase() {
        let prior = ["沈砚走进库房的门口，灯还亮着。".to_owned()];
        let body = "沈砚走进库房的门口，风从窗缝里进来。";
        let findings = rewrite_findings(&prior, body, &["沈砚".to_owned()]);
        assert!(
            !findings
                .iter()
                .any(|finding| finding["code"] == "cross_chapter_phrase_repetition"),
            "{findings:?}"
        );
    }

    #[test]
    fn batch36_a_gesture_is_still_a_repeated_phrase() {
        let prior = ["他把抹布在手里绞了一绞，水顺着指缝往下滴。".to_owned()];
        let body = "抹布在手里绞了一绞，水顺着指缝往下滴，落在案板上。";
        let findings = rewrite_findings(&prior, body, &["一楼技术安全部".to_owned()]);
        assert!(
            findings
                .iter()
                .any(|finding| finding["code"] == "cross_chapter_phrase_repetition"),
            "{findings:?}"
        );
    }

    #[test]
    fn state_ledger_reports_the_latest_clock_and_open_object() {
        let prior = ["15:40，他把U盘塞进恒温箱的散热格栅。16:02，他锁上门。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["clock"], "16:02");
        assert_eq!(ledger["openObjects"][0]["name"], "U盘");
        assert_eq!(ledger["openObjects"][0]["location"], "恒温箱散热格栅");
    }

    #[test]
    fn batch35_a_loss_from_the_plan_is_a_marker_without_a_fixed_word() {
        let plan = json!({
            "craft": {
                "newLosses": ["失去两周的缓冲期"],
                "situationChange": {"after": "书店暂时保住，但她欠下顾行舟一个人情"}
            }
        });
        let ledger = state_ledger(&["雨停了。".to_string()], Some(&plan));
        let markers = ledger["markers"].as_array().unwrap();
        assert_eq!(markers[0]["name"], json!("失去两周的缓冲期"));
        assert_eq!(markers[1]["name"], json!("处境"));
        assert_eq!(
            markers[1]["value"],
            json!("书店暂时保住，但她欠下顾行舟一个人情")
        );
    }

    #[test]
    fn batch35_the_plan_marker_comes_before_the_prose_fallback() {
        let plan = json!({"craft": {"newLosses": ["欠下一个人情"]}});
        let ledger = state_ledger(&["左耳的耳鸣又响了一阵。".to_string()], Some(&plan));
        let markers = ledger["markers"].as_array().unwrap();
        assert_eq!(markers[0]["name"], json!("欠下一个人情"));
        assert!(markers.len() >= 2, "{ledger}");
        assert!(markers.len() <= 3, "{ledger}");
    }

    #[test]
    fn state_ledger_reads_a_chinese_numeral_clock() {
        let prior = ["九点四十七，他到了。晚上十点整，灯灭了。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["clock"], "22:00");
    }

    #[test]
    fn state_ledger_does_not_read_the_adverb_yi_dian_as_a_clock() {
        let prior = ["纸和塑料碰出一点轻响，红灯一点一点地闪。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["clock"].is_null());
    }

    #[test]
    fn state_ledger_tracks_objects_placed_with_put_down_verbs() {
        let prior = ["沈砚把工牌放在桌沿。他把存储盘搁在抽屉里。".to_owned()];
        let ledger = state_ledger(&prior, None);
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
    fn state_ledger_does_not_track_light_or_a_simile_as_an_object() {
        let prior = ["光压在纸上。像压在门缝里压久了。他把光盘收进抽屉。".to_owned()];
        let ledger = state_ledger(&prior, None);
        let names = ledger["openObjects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|object| object["name"].as_str())
            .collect::<Vec<_>>();
        assert!(!names.contains(&"光"), "{names:?}");
        assert!(!names.contains(&"像"), "{names:?}");
        assert!(names.contains(&"光盘"), "{names:?}");
    }

    #[test]
    fn state_ledger_tracks_an_object_in_another_genre() {
        let prior = ["他把残玉放进青囊里。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["openObjects"][0]["name"], "残玉");
        assert_eq!(ledger["openObjects"][0]["location"], "青囊");
    }

    #[test]
    fn state_ledger_drops_an_object_retrieved_in_another_genre() {
        let prior = [
            "他从青囊里摸出残玉。".to_owned(),
            "他把残玉放进青囊里。".to_owned(),
        ];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_drops_an_object_that_was_unplugged() {
        let prior = [
            "他从卡槽里拔下芯片。".to_owned(),
            "他把芯片插进卡槽。".to_owned(),
        ];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_tracks_a_subject_initial_placement() {
        let prior = ["芯片插进卡槽。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["openObjects"][0]["name"], "芯片");
        assert_eq!(ledger["openObjects"][0]["location"], "卡槽");
    }

    #[test]
    fn state_ledger_ignores_an_adverbial_subject() {
        let prior = ["一条主街斜着插进坡里。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_ignores_a_conjunction_object() {
        let prior = ["地址抄在纸上，折好，塞进外套内袋，和相机贴在一起。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_trims_the_filler_in_a_put_down_frame() {
        let prior = ["男人把匣子往桌上一放。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["openObjects"][0]["name"], "匣子");
        assert_eq!(ledger["openObjects"][0]["location"], "桌上");
    }

    #[test]
    fn state_ledger_keeps_a_noun_that_starts_with_a_measure() {
        let prior = ["他把本子塞进口袋。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["openObjects"][0]["name"], "本子");
        assert_eq!(ledger["openObjects"][0]["location"], "口袋");
    }

    #[test]
    fn state_ledger_ignores_an_adverb_subject() {
        let prior = ["她数出几张钞票，硬塞进他手里。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_carries_an_object_across_clauses() {
        let prior = ["他把硬盘拔下来，塞进外套内袋。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["openObjects"][0]["name"], "硬盘");
        assert_eq!(ledger["openObjects"][0]["location"], "外套袋");
    }

    #[test]
    fn state_ledger_places_a_prepared_object_from_the_previous_clause() {
        let prior = ["他把纸折好，收进内袋。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["openObjects"][0]["name"], "纸");
        assert_eq!(ledger["openObjects"][0]["location"], "袋");
    }

    #[test]
    fn state_ledger_ignores_a_pushed_door_as_a_stored_object() {
        let prior = ["他把门推开，塞进一把钥匙。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_ignores_a_body_part_placement() {
        let prior = ["他把手放在桌沿。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_ignores_a_directional_insertion() {
        let prior = ["他把密钥插进去，红框抖了抖。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_drops_a_retrieved_object() {
        let prior = [
            "他从散热格栅里取出U盘。".to_owned(),
            "他把U盘塞进恒温箱的散热格栅。".to_owned(),
        ];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["openObjects"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_reports_a_crack_marker() {
        let prior = ["左手小指指甲盖的灰白裂纹正缓慢蔓延至指节。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["markers"][0]["name"], "裂纹");
    }

    #[test]
    fn state_markers_need_the_noun_and_change_in_one_clause() {
        let prior = [
            "动作很熟，闭着眼都能做，可今天他拖到第三遍时，指尖停在了半空——那批标注为“损坏”的旧记忆档案里，有一份的损坏纹路不对"
                .to_owned(),
        ];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["markers"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn state_ledger_reports_the_mark_a_body_carries() {
        // Batch 23: the story's cost is written as a mark, not only as a crack.
        let prior =
            ["掌心有一圈秤盘压出的红印。铁皮发红，靠近柜底的地方又添了一道刮痕。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["markers"][0]["name"], "红印");
        assert_eq!(ledger["markers"][1]["name"], "刮痕");
    }

    #[test]
    fn state_ledger_reports_a_body_part_that_changed() {
        let prior = ["他的左耳轮廓显出来，右耳还埋在阴影里。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["markers"][0]["name"], "左耳");
    }

    #[test]
    fn state_ledger_reads_the_cost_the_prose_actually_writes() {
        // Batch 23: the acceptance chapters write the cost as numbness, a
        // spreading feeling, or a part that stops obeying, not only as a mark.
        let prior = [
            "起初只是发麻，从指根往掌心漫。他的右手小指不听使唤。签名栏干干净净，刮痕没了。"
                .to_owned(),
        ];
        let ledger = state_ledger(&prior, None);
        let names: Vec<&str> = ledger["markers"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|marker| marker["name"].as_str())
            .collect();
        assert_eq!(names, ["指根", "小指", "刮痕"]);
    }

    #[test]
    fn batch29_a_ringing_ear_is_a_cost_marker() {
        // The batch 27 acceptance wrote the left ear ringing in eight of ten
        // chapters, but the change vocabulary only knew marks and numbness,
        // so the marker list stayed empty.
        let prior = ["左耳里又响了一下，动静比清早那阵轻。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert_eq!(ledger["markers"][0]["name"], "左耳");
    }

    #[test]
    fn state_markers_do_not_read_a_momentary_action_as_a_lasting_state() {
        let prior = ["他用指节敲了敲门。指尖停在了半空。她把橡皮筋从手腕上褪下来。".to_owned()];
        let ledger = state_ledger(&prior, None);
        assert!(ledger["markers"].as_array().is_some_and(Vec::is_empty));
    }

    #[test]
    fn thread_summaries_skip_resolved_threads() {
        let threads = vec![
            json!({
                "threadId":"thread:1",
                "logicalStatus":"OPEN",
                "threadClass":"FORESHADOW",
                "authorityLevel":"A",
                "evidenceRefs":[{"quote":"胶卷需要在恒温下展开"}]
            }),
            json!({
                "threadId":"thread:2",
                "logicalStatus":"RESOLVED",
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

    #[test]
    fn batch38_the_ledger_carries_counts_dates_and_a_cost_the_chapter_fixed() {
        let prior = [
            "他从青囊里摸出残玉。".to_owned(),
            "他把残玉放进青囊里。".to_owned(),
            "档案日期2003.04.12。".to_owned(),
            "她默念八个字。".to_owned(),
            "右手的食指一阵发麻。".to_owned(),
        ];
        let ledger = state_ledger_with_events(&prior, None, &[]);
        assert!(
            ledger["heldObjects"]
                .as_array()
                .unwrap()
                .iter()
                .any(|object| object["name"] == "残玉"),
            "{ledger}"
        );
        assert_eq!(ledger["dates"][0]["value"], "2003.04.12");
        assert_eq!(ledger["counts"][0]["value"], "八个字");
        assert_eq!(ledger["bodyParts"][0]["name"], "食指");
    }

    #[test]
    fn batch38_the_ledger_records_the_relative_times_already_used() {
        let prior = [
            "三十年前，他把这截香塞给我。".to_owned(),
            "十年前那个雨夜，师父掰了半块饼。".to_owned(),
        ];
        let ledger = state_ledger_with_events(&prior, None, &[]);
        let times = ledger["relativeTimes"].as_array().unwrap();
        assert!(times.iter().any(|time| time["value"] == "三十年前"));
        assert!(times.iter().any(|time| time["value"] == "十年前"));
    }

    #[test]
    fn batch38_the_ledger_records_what_was_already_revealed() {
        let events = vec![
            json!({"chapterNo":3,"eventType":"REVEAL","quote":"盒底压着一张旧照片。"}),
            json!({"chapterNo":3,"eventType":"CONFRONTATION","quote":"两人在走廊争执。"}),
        ];
        let ledger = state_ledger_with_events(&[], None, &events);
        let revealed = ledger["revealedInfo"].as_array().unwrap();
        assert_eq!(revealed.len(), 1);
        assert_eq!(revealed[0]["kind"], "REVEAL");
    }
}
