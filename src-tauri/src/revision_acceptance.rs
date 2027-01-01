//! LIVE-CH01-07: compile an author's revision note into the deterministic
//! acceptance checklist handed to the writer as `revisionDraft.acceptance`.
//!
//! This is the productized C arm of the 2026-12-31 revision-input
//! experiment. It only restates the author's own instruction, the chapter
//! text being replaced, the chapter's own plan scenes, the story's protected
//! names and the configured chapter length range. It invents no facts, makes
//! no model call and does not change the plan, owner corrections or any gate.

use crate::humanity::protected_fact_tokens;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const QUOTE_MIN_CHARS: usize = 2;
const QUOTE_MAX_CHARS: usize = 80;
const REQUIREMENT_MIN_CHARS: usize = 6;
const SCENE_OVERLAP_MIN: usize = 2;

/// Builds `revisionDraft.acceptance` for one revision render request.
pub fn compile_acceptance(
    instruction: &str,
    old_body: &str,
    plan: &Value,
    names: &[String],
    length_range: &Value,
    aim_chars: i64,
) -> Value {
    let facts = protected_fact_tokens(old_body, names);
    let deadline = required_log_deadline(instruction, old_body);
    let mut must_replace = Vec::new();
    let mut must_not_retain = Vec::new();
    let (replacements, literal_keeps) = revision_quotes(instruction);
    for (quote, context) in replacements {
        if let Some(old_quote) = quote_surfaces(old_body, &quote).into_iter().next() {
            must_replace.push(json!({
                "quote": quote,
                "oldSentence": old_sentence_for(old_body, old_quote),
                "instruction": context,
            }));
            must_not_retain.push(json!(quote));
        }
    }
    let scenes: Vec<Value> = plan["craft"]["scenes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut per_scene: Vec<Vec<Value>> = vec![Vec::new(); scenes.len()];
    let mut global = Vec::new();
    for paragraph in instruction.split('\n') {
        let requirement = paragraph.trim();
        if requirement.chars().count() < REQUIREMENT_MIN_CHARS {
            continue;
        }
        let mut best: Option<(usize, usize)> = None;
        for (index, scene) in scenes.iter().enumerate() {
            let score = bigram_overlap(requirement, &scene.to_string());
            if score >= SCENE_OVERLAP_MIN && best.map_or(true, |(_, prior)| score > prior) {
                best = Some((index, score));
            }
        }
        match best {
            Some((index, _)) => per_scene[index].push(json!(requirement)),
            None => global.push(json!(requirement)),
        }
    }
    let per_scene_out: Vec<Value> = scenes
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            json!({
                "scene": index + 1,
                "place": scene["place"],
                "people": scene["people"],
                "mustSatisfy": per_scene[index],
            })
        })
        .collect();
    let mut acceptance = json!({
        "systemCompiled": true,
        "priority": "与 ownerCorrections 同级：逐条满足以下验收标准",
        "mustReplaceOldText": must_replace,
        "mustNotRetainOldText": must_not_retain,
        "perScene": per_scene_out,
        "globalRequirements": global,
        "mustKeepFacts": facts,
        "targetLength": {"range": length_range, "aimChars": aim_chars},
        "checkBeforeReturn": "输出前逐条核对：mustReplaceOldText 中的旧句不得原样出现；mustKeepFacts 中的事实词全部保留；每个场景满足其 mustSatisfy。",
    });
    let mut critical = Vec::new();
    if let Some((deadline, evidence)) = deadline {
        critical.push(json!({
            "key":"log_submission_deadline",
            "hour":deadline.hour,
            "minute":deadline.minute,
            "evidence":evidence,
            "instruction":"保留广播或正式通知中的日志上交时限。午夜等义写法可用，单写期限早过或把时间用于其他事件不能替代通知。",
        }));
    }
    for quote in literal_keeps {
        if old_body.contains(&quote) {
            critical.push(json!({
                "key":format!("author_literal:{quote}"),
                "literal":quote,
                "evidence":quote,
                "context": old_sentence_for(old_body, &quote).unwrap_or_else(|| quote.clone()),
                "instruction":"把作者要求逐字保留的内容放回原有场景。",
            }));
        }
    }
    if !critical.is_empty() {
        acceptance["criticalFacts"] = json!(critical);
    }
    acceptance
}

/// Current mechanically verifiable opening fact: a concrete deadline for
/// handing in the operation logs, announced in the story. Ordinary revision
/// keeps it; a clearly changed deadline follows the author's new instruction.
fn required_log_deadline(instruction: &str, old_body: &str) -> Option<(DeadlineTime, String)> {
    let old = announced_log_deadline(old_body)?;
    let explicit = |clause: &str, term| clause.match_indices(term).any(|(at, _)| {
        !["不", "不要", "不得", "不许", "别", "禁止"]
            .iter().any(|negative| clause[..at].trim_end().ends_with(negative))
    });
    let changes = instruction.split(['。', '；', '\n']).find(|clause| {
        (clause.contains("期限") || clause.contains("截止"))
            && ["改为", "改到", "改成", "延至", "延期到", "删除", "取消"].iter().any(|term| explicit(clause,*term))
    });
    if let Some(changed) = changes {
        return evening_deadline_hour(changed).map(|time| (time, changed.trim().to_owned()));
    }
    if instruction.split(['。', '；', '\n']).any(|clause| {
        ["删掉首场广播", "删除首场广播", "取消首场广播", "去掉首场广播",
         "删掉第一场广播", "删除第一场广播", "去掉第一场广播"]
            .iter().any(|term| explicit(clause,*term))
    }) {
        return None;
    }
    Some(old)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DeadlineTime {
    hour: usize,
    minute: usize,
}

impl DeadlineTime {
    fn minutes(self) -> usize {
        self.hour * 60 + self.minute
    }
}

fn parse_deadline_minutes(tail: &str) -> Option<(usize, &str)> {
    if let Some(rest) = tail.strip_prefix('半') {
        return Some((30, rest));
    }
    let digits = tail
        .chars()
        .take_while(|character| {
            character.is_ascii_digit() || "一二三四五六七八九十零".contains(*character)
        })
        .collect::<String>();
    if digits.is_empty() {
        return Some((0, tail));
    }
    let rest = tail[digits.len()..].strip_prefix('分')?;
    let minute = crate::advisory_diagnostics::parse_number(&digits)?;
    (minute < 60).then_some((minute, rest))
}

fn evening_deadline_hour(text: &str) -> Option<DeadlineTime> {
    let explicit_cutoff = ["截止", "期限", "时限", "最后"].iter().any(|word| text.contains(word));
    let deadline_suffix = |tail: &str| {
        let tail = tail.trim_start();
        tail.starts_with("前") || tail.starts_with("之前") || explicit_cutoff
    };
    for (index, _) in text.match_indices("午夜").chain(text.match_indices("子夜")) {
        if deadline_suffix(&text[index + "午夜".len()..]) {
            return Some(DeadlineTime { hour: 24, minute: 0 });
        }
    }
    ["今晚", "当晚", "今夜", "当夜", "今天晚上", "晚间"].iter().find_map(|marker| {
        let (_, clock) = text.split_once(marker)?;
        let clock = clock.trim_start();
        let (number, tail) = clock.split_once('点').or_else(|| clock.split_once('时'))
            .or_else(|| clock.split_once(":00")).or_else(|| clock.split_once("：00"))?;
        let (minute, tail) = parse_deadline_minutes(tail)?;
        let tail = tail.strip_prefix('整').unwrap_or(tail);
        let hour = crate::advisory_diagnostics::parse_number(number.trim())?;
        let hour = match hour {
            0 => 24,
            12 => 24,
            hour => hour,
        };
        ((1..=24).contains(&hour) && deadline_suffix(tail))
            .then_some(DeadlineTime { hour, minute })
    })
}

fn announced_log_deadline(body: &str) -> Option<(DeadlineTime, String)> {
    for paragraph in body.lines().map(str::trim_start) {
        if ["凌晨", "深夜", "次日", "第二天", "翌日"].iter().any(|marker| paragraph.starts_with(marker)) {
            break;
        }
        let Some(at) = ["广播", "通知", "通告", "公告", "播报"].iter().filter_map(|marker| paragraph.find(marker)).min() else {
            continue;
        };
        let announcement = &paragraph[at..];
        for sentence in announcement.split(['。', '！', '？', '；']) {
            if !sentence.contains("日志") || !sentence.contains('交') {
                continue;
            }
            if let Some(hour) = evening_deadline_hour(sentence) {
                return Some((hour, sentence.trim().to_owned()));
            }
        }
    }
    None
}

pub(crate) fn critical_fact_findings(body: &str, acceptance: &Value) -> Vec<Value> {
    acceptance["criticalFacts"].as_array().into_iter().flatten().filter_map(|fact| {
        let evidence = fact["evidence"].as_str()?;
        let problem = if fact["key"] == "log_submission_deadline" {
            let expected = DeadlineTime {
                hour: fact["hour"].as_u64()? as usize,
                minute: fact["minute"].as_u64().unwrap_or(0) as usize,
            };
            if announced_log_deadline(body).is_some_and(|(actual, _)| actual.minutes() == expected.minutes()) {
                return None;
            }
            format!("修订稿未交代正式通知中的原定日志上交时限。既定依据：{evidence}")
        } else {
            let literal = fact["literal"].as_str()?;
            if body.contains(literal) {
                return None;
            }
            format!("遗漏了作者明确要求逐字保留的正文：{evidence}")
        };
        let quote = fact_relevant_sentence(body, fact, evidence);
        Some(json!({
            "code":"revision_key_fact_missing","key":fact["key"],"severity":"HIGH","quote":quote,
            "problem":problem,
            "suggestion":fact["instruction"],"source":"revisionAcceptance",
        }))
    }).collect()
}

fn fact_relevant_sentence<'a>(body: &'a str, fact: &Value, evidence: &str) -> &'a str {
    let sentences = crate::chapter_craft::sentence_spans(body)
        .into_iter()
        .map(|(start, end)| body[start..end].trim())
        .filter(|sentence| !sentence.is_empty())
        .collect::<Vec<_>>();
    let is_log_deadline = fact["key"] == "log_submission_deadline";
    if is_log_deadline {
        if let Some((_, announcement)) = announced_log_deadline(body) {
            let announcement = announcement.trim();
            if let Some(sentence) = sentences
                .iter()
                .copied()
                .find(|sentence| sentence.contains(announcement) || announcement.contains(*sentence))
            {
                return sentence;
            }
        }
    }
    let reference = fact["context"].as_str().unwrap_or(evidence);
    let keywords: &[&str] = if is_log_deadline {
        &["日志", "广播", "通知", "通告", "公告", "播报", "截止", "期限", "上交"]
    } else {
        &[]
    };
    let mut best: Option<(&str, usize)> = None;
    for sentence in &sentences {
        let keyword = keywords.iter().any(|word| sentence.contains(word));
        let score = bigram_overlap(sentence, reference) + if keyword { 1000 } else { 0 };
        if score > 0 && best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((sentence, score));
        }
    }
    if let Some((sentence, _)) = best {
        return sentence;
    }
    sentences
        .into_iter()
        .find(|sentence| body.matches(sentence).count() == 1)
        .unwrap_or_default()
}

/// B (LIVE-CH01-09): splits the replaced chapter prose into one contiguous,
/// non-empty old draft per plan scene while keeping every paragraph in order.
///
/// Returns `None` when the plan has no scenes or the old body has fewer
/// paragraphs than scenes. This is available to explicit revision experiments;
/// the normal writer receives `previousBody`.
pub fn compile_scene_drafts(old_body: &str, plan: &Value) -> Option<Vec<Value>> {
    let scenes: Vec<&Value> = plan["craft"]["scenes"].as_array()?.iter().collect();
    if scenes.is_empty() {
        return None;
    }
    let paragraphs: Vec<&str> = old_body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if paragraphs.len() < scenes.len() {
        return None;
    }
    let scene_bigrams: Vec<BTreeSet<String>> = scenes
        .iter()
        .map(|scene| semantic_bigrams(&scene_text(scene)))
        .collect();
    let mut doc_freq: BTreeMap<String, usize> = BTreeMap::new();
    for grams in &scene_bigrams {
        for gram in grams {
            *doc_freq.entry(gram.clone()).or_insert(0) += 1;
        }
    }
    let scene_weights: Vec<BTreeMap<String, i64>> = scene_bigrams
        .iter()
        .map(|grams| {
            grams
                .iter()
                .map(|gram| {
                    let weight = if doc_freq.get(gram) == Some(&1) { 3 } else { 1 };
                    (gram.clone(), weight)
                })
                .collect()
        })
        .collect();
    let paragraph_chars: Vec<f64> = paragraphs
        .iter()
        .map(|paragraph| paragraph.chars().count() as f64)
        .collect();
    let total_chars: f64 = paragraph_chars.iter().sum();
    if total_chars <= 0.0 {
        return None;
    }
    let raw_targets: Vec<f64> = scenes
        .iter()
        .map(|scene| {
            scene["estimatedCharacters"]
                .as_f64()
                .filter(|value| *value > 0.0)
                .unwrap_or(0.0)
        })
        .collect();
    let target_sum: f64 = raw_targets.iter().sum();
    let targets: Vec<f64> = if target_sum > 0.0 {
        raw_targets
            .iter()
            .map(|target| total_chars * target / target_sum)
            .collect()
    } else {
        vec![total_chars / scenes.len() as f64; scenes.len()]
    };
    let scene_count = scenes.len();
    let paragraph_count = paragraphs.len();
    let mut paragraph_scores = vec![vec![0i64; paragraph_count]; scene_count];
    for (paragraph_index, paragraph) in paragraphs.iter().enumerate() {
        let grams = semantic_bigrams(paragraph);
        for (scene_index, weights) in scene_weights.iter().enumerate() {
            paragraph_scores[scene_index][paragraph_index] = grams
                .iter()
                .filter_map(|gram| weights.get(gram))
                .sum();
        }
    }
    let mut prefix_chars = vec![0.0; paragraph_count + 1];
    let mut prefix_scores = vec![vec![0i64; paragraph_count + 1]; scene_count];
    for index in 0..paragraph_count {
        prefix_chars[index + 1] = prefix_chars[index] + paragraph_chars[index];
        for scene_index in 0..scene_count {
            prefix_scores[scene_index][index + 1] =
                prefix_scores[scene_index][index] + paragraph_scores[scene_index][index];
        }
    }
    const LENGTH_PENALTY: f64 = 0.05;
    let mut best_score = vec![vec![f64::NEG_INFINITY; paragraph_count + 1]; scene_count + 1];
    let mut back = vec![vec![0usize; paragraph_count + 1]; scene_count + 1];
    best_score[0][0] = 0.0;
    for scene_index in 1..=scene_count {
        let last_start = paragraph_count - (scene_count - scene_index);
        for end in scene_index..=last_start {
            let mut best = f64::NEG_INFINITY;
            let mut best_start = scene_index - 1;
            for start in (scene_index - 1)..end {
                let prior = best_score[scene_index - 1][start];
                if !prior.is_finite() {
                    continue;
                }
                let segment_chars = prefix_chars[end] - prefix_chars[start];
                let segment_score = (prefix_scores[scene_index - 1][end]
                    - prefix_scores[scene_index - 1][start]) as f64;
                let value = prior + segment_score
                    - LENGTH_PENALTY * (segment_chars - targets[scene_index - 1]).abs();
                if value > best {
                    best = value;
                    best_start = start;
                }
            }
            best_score[scene_index][end] = best;
            back[scene_index][end] = best_start;
        }
    }
    if !best_score[scene_count][paragraph_count].is_finite() {
        return None;
    }
    let mut bounds = vec![0usize; scene_count + 1];
    bounds[scene_count] = paragraph_count;
    let mut cursor = paragraph_count;
    for scene_index in (1..=scene_count).rev() {
        cursor = back[scene_index][cursor];
        bounds[scene_index - 1] = cursor;
    }
    let drafts = scenes
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            let segment = paragraphs[bounds[index]..bounds[index + 1]].join("\n");
            let old_chars = segment.chars().count();
            json!({
                "scene": index + 1,
                "place": scene["place"],
                "people": scene["people"],
                "targetCharacters": scene["estimatedCharacters"],
                "events": scene["events"],
                "oldDraft": segment,
                "oldChars": old_chars,
            })
        })
        .collect();
    Some(drafts)
}

/// The comparable text of one plan scene for old-draft assignment.
fn scene_text(scene: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["place", "conflict", "readerQuestion"] {
        if let Some(text) = scene[key].as_str() {
            parts.push(text.to_string());
        }
    }
    if let Some(events) = scene["events"].as_array() {
        for event in events {
            if let Some(text) = event.as_str() {
                parts.push(text.to_string());
            }
        }
    }
    if let Some(people) = scene["people"].as_array() {
        for person in people {
            if let Some(name) = person.as_str().or_else(|| person["name"].as_str()) {
                parts.push(name.to_string());
            }
        }
    }
    parts.join(" ")
}

/// Alphanumeric bigrams of a text, ignoring punctuation and whitespace.
fn semantic_bigrams(text: &str) -> BTreeSet<String> {
    let chars: Vec<char> = text
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect();
    chars
        .windows(2)
        .map(|pair| pair.iter().collect::<String>())
        .collect()
}

/// LIVE-CH01-10: every old text the acceptance requires replacing or dropping.
/// Order follows the acceptance so findings stay deterministic.
pub fn mandatory_old_quotes(acceptance: &Value) -> Vec<String> {
    let mut quotes = Vec::new();
    let mut push = |value: &str| {
        let quote = value.trim();
        if !quote.is_empty() && !quotes.iter().any(|known| known == quote) {
            quotes.push(quote.to_owned());
        }
    };
    for entry in acceptance["mustReplaceOldText"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(quote) = entry["quote"].as_str() {
            push(quote);
        }
    }
    for entry in acceptance["mustNotRetainOldText"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(quote) = entry.as_str() {
            push(quote);
        }
    }
    quotes
}

/// Quotes that are still present verbatim in the candidate body.
pub fn retained_old_quotes(body: &str, acceptance: &Value) -> Vec<String> {
    mandatory_old_quotes(acceptance)
        .into_iter()
        .filter(|quote| !quote_surfaces(body, quote).is_empty())
        .collect()
}

/// Rewrite findings for retained old quotes; they lead `REWRITE_PASSAGES` and
/// quote the exact old text when unique, otherwise the unique sentence holding it.
pub fn retained_old_quote_findings(body: &str, acceptance: &Value) -> Vec<Value> {
    retained_old_quotes(body, acceptance)
        .into_iter()
        .map(|quote| {
            let passage = unique_quote_for_finding(body, &quote);
            json!({
                "code": "revision_old_text_retained",
                "severity": "HIGH",
                "quote": passage,
                "problem": format!("修订验收要求必须替换的旧句仍然原样留在正文里：“{}”。", quote),
                "suggestion": "保留原意与事实，用新的说法或句式重写这句话，单改标点或空格不算替换。",
                "source": "revisionAcceptance"
            })
        })
        .collect()
}

/// Hard gate after every rewrite: any retained old quote blocks candidate/commit.
pub fn old_quote_gate_error(body: &str, acceptance: &Value) -> Option<String> {
    let retained = retained_old_quotes(body, acceptance);
    if retained.is_empty() {
        None
    } else {
        Some(format!(
            "B08_REVISION_OLD_TEXT_RETAINED: 修订必换旧句仍原样保留 {} 处：{}",
            retained.len(),
            retained.join(" / ")
        ))
    }
}

fn unique_quote_for_finding(body: &str, quote: &str) -> String {
    let surfaces = quote_surfaces(body, quote);
    if let [surface] = surfaces.as_slice() {
        return (*surface).to_owned();
    }
    for (start, end) in crate::chapter_craft::sentence_spans(body) {
        let sentence = body[start..end].trim();
        if surfaces.iter().any(|surface| sentence.contains(surface))
            && body.matches(sentence).count() == 1
        {
            return sentence.to_owned();
        }
    }
    quote.to_owned()
}

/// Find occurrences while ignoring typography only. Returned slices point to
/// the actual surface form, so the editor can quote the draft verbatim.
fn quote_surfaces<'a>(body: &'a str, quote: &str) -> Vec<&'a str> {
    let key = quote.chars().filter(|c| c.is_alphanumeric()).collect::<Vec<_>>();
    if key.is_empty() {
        return Vec::new();
    }
    let letters = body.char_indices().filter(|(_, c)| c.is_alphanumeric()).collect::<Vec<_>>();
    letters.windows(key.len()).filter_map(|window| {
        if !window.iter().map(|(_, c)| c).eq(key.iter()) {
            return None;
        }
        let &(end, last) = window.last()?;
        // Prefer the original punctuation when this occurrence is verbatim.
        let start = window[0].0;
        if body[start..].starts_with(quote) {
            Some(&body[start..start + quote.len()])
        } else {
            Some(&body[start..end + last.len_utf8()])
        }
    }).collect()
}

/// Read directives from the clauses next to each quote, not from the whole
/// paragraph. A common suffix can act on a list only when it says so.
fn revision_quotes(instruction: &str) -> (BTreeMap<String, String>, BTreeSet<String>) {
    const CHANGE: &[&str] = &[
        "不要沿用", "别沿用", "不得沿用", "不保留", "不得保留", "不得原样保留",
        "不要保留", "不要原样保留", "不可保留", "换掉", "替换", "删除", "去掉", "改掉", "重写",
    ];
    const KEEP: &[&str] = &[
        "保留", "保留原样", "原样保留", "逐字保留", "一字不改", "照原文保留", "不要删除", "不要删掉", "不要删",
        "不要替换", "不要换掉", "不要改", "不要改掉", "不要重写", "不得删除", "不得改动",
        "不得替换", "别删", "别改", "别重写", "别换", "沿用",
    ];
    let boundary = |c| matches!(c, '。' | '！' | '？' | '；' | ';' | '!' | '?');
    let clause = |c| boundary(c) || matches!(c, '，' | ',' | '：' | ':');
    let mut found = BTreeMap::new();
    let mut kept = BTreeSet::new();
    let mut literal_keeps = BTreeSet::new();
    for paragraph in instruction.lines() {
        let mut items = Vec::new();
        let mut offset = 0;
        while let Some((start, open)) = paragraph[offset..].char_indices()
            .find(|(_, c)| matches!(c, '“' | '「' | '"' | '『'))
        {
            let start = offset + start;
            let content = start + open.len_utf8();
            let close = match open {
                '“' => '”', '「' => '」', '『' => '』', _ => '"',
            };
            let Some(end) = paragraph[content..].find(close).map(|n| content + n) else { break; };
            offset = end + close.len_utf8();
            items.push((start, offset, paragraph[content..end].trim()));
        }

        let mut group_start = 0;
        for (index, &(start, end, quote)) in items.iter().enumerate() {
            let prior_end = index.checked_sub(1).map_or(0, |i| items[i].1);
            let next_start = items.get(index + 1).map_or(paragraph.len(), |item| item.0);
            let preceding = &paragraph[prior_end..start];
            if preceding.contains(clause) {
                group_start = index;
            }
            let before = preceding.trim_end().trim_end_matches(['：', ':']).rsplit(clause).next().unwrap_or("").trim();
            let before = ["原句", "旧句", "这句", "这段", "旧对白"].iter()
                .find_map(|label| before.strip_suffix(label)).unwrap_or(before).trim_end();
            let after = paragraph[end..next_start].split(clause).next().unwrap_or("").trim();
            let valid = |quote: &str| (QUOTE_MIN_CHARS..=QUOTE_MAX_CHARS).contains(&quote.chars().count());
            let trim_modal = |word: &str| ["必须", "需要", "要", "须", "请"].iter()
                .find_map(|prefix| word.strip_prefix(prefix)).unwrap_or(word).to_owned();
            let tail = trim_modal(after);
            let change_prefix = CHANGE.iter().filter(|word| before.ends_with(**word))
                .map(|word| word.len()).max().unwrap_or(0);
            let keep_prefix = KEEP.iter().filter(|word| before.ends_with(**word))
                .map(|word| word.len()).max().unwrap_or(0);
            let explicit_change = change_prefix > keep_prefix
                || CHANGE.iter().any(|word| tail.starts_with(word));
            let explicit_keep = keep_prefix > change_prefix;
            let keep_suffix = KEEP.iter().any(|word| tail.starts_with(word));
            if valid(quote) && (explicit_keep || keep_suffix) {
                kept.insert(quote.to_owned());
                let literal = ["原样保留","照原文保留","逐字保留"].iter().any(|word| before.ends_with(word))
                    || ["原样保留","保留原样","逐字保留","一字不改"].iter().any(|word| tail.starts_with(word));
                if literal && !explicit_change {
                    literal_keeps.insert(quote.to_owned());
                }
            } else if valid(quote) && explicit_change {
                found.entry(quote.to_owned()).or_insert_with(|| paragraph.trim().to_owned());
            }
            if ["都", "均"].iter().filter_map(|prefix| after.strip_prefix(prefix))
                .map(trim_modal).any(|suffix| CHANGE.iter().any(|word| suffix.starts_with(word)))
            {
                for &(_, _, item) in &items[group_start..=index] {
                    if valid(item) {
                        found.entry(item.to_owned()).or_insert_with(|| paragraph.trim().to_owned());
                    }
                }
            }
        }
    }
    found.retain(|quote, _| !kept.contains(quote));
    (found, literal_keeps)
}

/// The sentence around a quote in the replaced chapter, including its
/// terminal punctuation. The quote is already known to be in `old_body`.
fn old_sentence_for(old_body: &str, quote: &str) -> Option<String> {
    let start = old_body.find(quote)?;
    let before = &old_body[..start];
    let left = before
        .char_indices()
        .rev()
        .find(|(_, character)| {
            matches!(
                character,
                '。' | '！' | '？' | '!' | '?' | '；' | ';' | '\n'
            )
        })
        .map(|(index, character)| index + character.len_utf8())
        .unwrap_or(0);
    let after = &old_body[start + quote.len()..];
    let right = after
        .char_indices()
        .find(|(_, character)| {
            matches!(
                character,
                '。' | '！' | '？' | '!' | '?' | '；' | ';' | '\n'
            )
        })
        .map(|(index, character)| start + quote.len() + index + character.len_utf8())
        .unwrap_or(old_body.len());
    Some(old_body[left..right].trim().to_string())
}

/// Distinct non-whitespace bigrams of `requirement` that also appear in the
/// scene text. Used only to route an author's requirement to its scene.
fn bigram_overlap(requirement: &str, scene_text: &str) -> usize {
    let chars: Vec<char> = requirement
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let mut matched = BTreeSet::new();
    for pair in chars.windows(2) {
        let gram: String = pair.iter().collect();
        if scene_text.contains(&gram) {
            matched.insert(gram);
        }
    }
    matched.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fixture exported from the real C-arm log
    // `/private/tmp/moheng-rev-ab/arms/C/logs/call-1-RENDER_CHAPTER_CRAFT.json`:
    // the author's instruction, replaced body, chapter plan, names, target
    // length and the acceptance JSON the experiment injected.
    #[test]
    fn c_arm_fixture_replays_the_experiment_acceptance() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/revision_acceptance/c-arm-input.json"
        ))
        .unwrap();
        let plan_before = fixture["chapterPlan"].clone();
        let names: Vec<String> =
            serde_json::from_value(fixture["names"].clone()).unwrap();
        let mut acceptance = compile_acceptance(
            fixture["instruction"].as_str().unwrap(),
            fixture["previousBody"].as_str().unwrap(),
            &fixture["chapterPlan"],
            &names,
            &fixture["chapterLengthRange"],
            fixture["aimChars"].as_i64().unwrap(),
        );
        assert_eq!(acceptance["criticalFacts"][0]["hour"], 24);
        acceptance.as_object_mut().unwrap().remove("criticalFacts");
        assert_eq!(acceptance, fixture["expectedAcceptance"]);
        assert_eq!(fixture["chapterPlan"], plan_before, "plan is read only");
        assert_eq!(acceptance["mustReplaceOldText"].as_array().unwrap().len(), 4);
        assert_eq!(acceptance["mustNotRetainOldText"].as_array().unwrap().len(), 4);
        let scene_counts: Vec<usize> = acceptance["perScene"]
            .as_array()
            .unwrap()
            .iter()
            .map(|scene| scene["mustSatisfy"].as_array().unwrap().len())
            .collect();
        assert_eq!(scene_counts, vec![3, 0, 1]);
        assert_eq!(acceptance["globalRequirements"], json!([]));
        let facts = acceptance["mustKeepFacts"].as_array().unwrap();
        assert!(facts.iter().any(|fact| fact == "沈砚"));
        assert!(facts.iter().any(|fact| fact == "老张"));
        assert_eq!(
            acceptance["mustKeepFacts"],
            json!(protected_fact_tokens(
                fixture["previousBody"].as_str().unwrap(),
                &names
            ))
        );
    }

    #[test]
    fn quotes_are_sorted_deduped_and_negative_paragraphs_are_listed() {
        let old_body = "“旧句甲”还在。\n“旧句乙”也在。\n“不在旧稿的句子”也提过。";
        let instruction = "“旧句乙”保留原样。\n“旧句甲”必须换掉，不要沿用。\n“旧句甲”再提一次。\n“旧句丙”别沿用，也不算旧稿。";
        let acceptance = compile_acceptance(
            instruction,
            old_body,
            &json!({"craft":{"scenes":[]}}),
            &[],
            &json!({"min":1800,"max":2200}),
            1800,
        );
        let replaced: Vec<&str> = acceptance["mustReplaceOldText"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["quote"].as_str().unwrap())
            .collect();
        assert_eq!(replaced, vec!["旧句甲"]);
        assert_eq!(acceptance["mustReplaceOldText"][0]["oldSentence"], "“旧句甲”还在。");
        assert_eq!(
            acceptance["mustNotRetainOldText"],
            json!(["旧句甲"])
        );
        assert_eq!(acceptance["perScene"], json!([]));
        assert_eq!(
            acceptance["globalRequirements"].as_array().unwrap().len(),
            4
        );
        assert_eq!(
            acceptance["globalRequirements"][0],
            json!("“旧句乙”保留原样。")
        );
    }

    #[test]
    fn paragraphs_map_to_scenes_by_overlap_and_short_or_unmatched_lines_stay_global() {
        let plan = json!({"craft":{"scenes":[
            {"place":"档案局员工食堂","people":["沈砚","老张"],"conflict":"饭卡"},
            {"place":"地下修复室","people":["沈砚"],"conflict":"胶片"}
        ]}});
        let instruction = "食堂里沈砚与老张对话要更自然。\n修复室里胶片被翻动要写清楚。\n这次修订整体节奏再快一些。\n短句\n";
        let acceptance = compile_acceptance(
            instruction,
            "沈砚在食堂说了一句话。",
            &plan,
            &["沈砚".to_string(), "老张".to_string()],
            &json!({"min":1800,"max":2200}),
            1800,
        );
        let scenes = acceptance["perScene"].as_array().unwrap();
        assert_eq!(scenes.len(), 2);
        assert_eq!(scenes[0]["scene"], 1);
        assert_eq!(scenes[0]["place"], "档案局员工食堂");
        assert_eq!(scenes[1]["scene"], 2);
        assert_eq!(scenes[0]["mustSatisfy"], json!(["食堂里沈砚与老张对话要更自然。"]));
        assert_eq!(scenes[1]["mustSatisfy"], json!(["修复室里胶片被翻动要写清楚。"]));
        assert_eq!(
            acceptance["globalRequirements"],
            json!(["这次修订整体节奏再快一些。"])
        );
    }

    #[test]
    fn scene_drafts_keep_every_fixture_paragraph_in_order_on_scene_boundaries() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/revision_acceptance/c-arm-input.json"
        ))
        .unwrap();
        let body = fixture["previousBody"].as_str().unwrap();
        let drafts = compile_scene_drafts(body, &fixture["chapterPlan"]).unwrap();
        assert_eq!(drafts.len(), 3);
        let targets: Vec<i64> = drafts
            .iter()
            .map(|draft| draft["targetCharacters"].as_i64().unwrap())
            .collect();
        assert_eq!(targets, vec![600, 700, 500]);
        let first = drafts[0]["oldDraft"].as_str().unwrap();
        assert!(first.starts_with("登记本翻到了最后一格。"));
        assert!(first.ends_with("现在却踩上去随时会裂。"));
        let second = drafts[1]["oldDraft"].as_str().unwrap();
        assert!(second.starts_with("凌晨两点。"));
        assert!(second.contains("黄铜怀表"));
        let third = drafts[2]["oldDraft"].as_str().unwrap();
        assert!(third.starts_with("第二天中午，食堂人声鼎沸。"));
        let rejoined = drafts
            .iter()
            .map(|draft| draft["oldDraft"].as_str().unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        let normalized = body
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(rejoined, normalized, "every old paragraph stays once, in order");
        for draft in &drafts {
            let old_draft = draft["oldDraft"].as_str().unwrap();
            assert_eq!(draft["oldChars"].as_u64().unwrap() as usize, old_draft.chars().count());
            assert!(draft["events"].is_array());
        }
    }

    #[test]
    fn scene_drafts_fall_back_when_the_plan_or_body_cannot_be_split() {
        let two_scenes = json!({"craft":{"scenes":[{"place":"食堂"},{"place":"修复室"}]}});
        assert_eq!(compile_scene_drafts("只有一段。", &two_scenes), None);
        let no_scenes = json!({"craft":{}});
        assert_eq!(compile_scene_drafts("两段。\n第二段。", &no_scenes), None);
        let one_scene = json!({"craft":{"scenes":[{"place":"食堂","estimatedCharacters":800}]}});
        let drafts = compile_scene_drafts("第一段。\n第二段。", &one_scene).unwrap();
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0]["oldDraft"], "第一段。\n第二段。");
        assert_eq!(drafts[0]["oldChars"].as_u64().unwrap() as usize, "第一段。\n第二段。".chars().count());
    }

    #[test]
    fn retained_old_quotes_lead_rewrite_and_block_the_gate_until_replaced() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/revision_acceptance/c-arm-input.json"
        ))
        .unwrap();
        let body = fixture["previousBody"].as_str().unwrap();
        let acceptance = &fixture["expectedAcceptance"];
        assert_eq!(mandatory_old_quotes(acceptance).len(), 4);
        assert_eq!(retained_old_quotes(body, acceptance).len(), 4);
        let findings = retained_old_quote_findings(body, acceptance);
        assert_eq!(findings.len(), 4);
        assert!(findings.iter().all(|finding| {
            finding["code"] == "revision_old_text_retained"
                && finding["severity"] == "HIGH"
                && finding["source"] == "revisionAcceptance"
                && finding["quote"].as_str().is_some_and(|quote| body.matches(quote).count() == 1)
        }));
        let error = old_quote_gate_error(body, acceptance).expect("all four quotes trigger the gate");
        assert!(error.starts_with("B08_REVISION_OLD_TEXT_RETAINED: "));
        assert!(error.contains("4 处"));

        let mut partially_fixed = body.to_owned();
        for quote in mandatory_old_quotes(acceptance).into_iter().take(3) {
            partially_fixed = partially_fixed.replace(&quote, "换成了全新的说法。");
        }
        assert_eq!(
            retained_old_quotes(&partially_fixed, acceptance),
            vec!["老张，你回个头。我是沈砚。".to_string()]
        );
        assert!(old_quote_gate_error(&partially_fixed, acceptance)
            .unwrap()
            .contains("老张，你回个头。我是沈砚。"));

        let fixed = partially_fixed.replace("老张，你回个头。我是沈砚。", "换成了全新的说法。");
        assert!(retained_old_quotes(&fixed, acceptance).is_empty());
        assert!(retained_old_quote_findings(&fixed, acceptance).is_empty());
        assert_eq!(old_quote_gate_error(&fixed, acceptance), None);
    }

    #[test]
    fn retained_quote_finding_uses_a_unique_sentence_when_the_quote_repeats() {
        let body = "甲说：“借个火。”然后走了。乙也喊：“借个火。”";
        let acceptance = json!({"mustNotRetainOldText": ["借个火。"]});
        let findings = retained_old_quote_findings(body, &acceptance);
        assert_eq!(findings.len(), 1);
        let quote = findings[0]["quote"].as_str().unwrap();
        assert_ne!(quote, "借个火。");
        assert!(quote.contains("借个火。"));
        assert_eq!(body.matches(quote).count(), 1);
    }

    #[test]
    fn mixed_revision_directions_only_replace_the_explicit_old_quote() {
        let old = "广播喊道：“今晚十二点前交日志。”老张说：“回头看看。”";
        let instruction = "保留“今晚十二点前交日志”，不要沿用“回头看看。”，改成“你先别走”。";
        let acceptance = compile_acceptance(instruction, old, &json!({}), &[], &json!({}), 2000);
        assert_eq!(mandatory_old_quotes(&acceptance), vec!["回头看看。"]);
        assert!(old_quote_gate_error("今晚十二点前交日志。你先别走。", &acceptance).is_none());
        assert!(old_quote_gate_error("回头，看看！", &acceptance).is_some());
        assert_eq!(retained_old_quote_findings("回头，看看！", &acceptance)[0]["quote"], "回头，看看");
    }

    #[test]
    fn critical_deadline_requires_an_announced_event_with_the_equivalent_time() {
        let old = "广播说：“今晚十二点前交操作日志。”凌晨两点，期限已经过去。";
        let acceptance = compile_acceptance("保留原有期限，重写开篇。", old, &json!({}), &[], &json!({}), 2000);
        assert_eq!(acceptance["criticalFacts"][0]["hour"], 24);
        assert!(critical_fact_findings("通知再次响起。凌晨两点，昨晚十二点早过了。", &acceptance).len() == 1);
        assert!(critical_fact_findings("广播说今晚十点前交日志。沈砚想起十二点。", &acceptance).len() == 1);
        assert!(critical_fact_findings("广播通知今晚24点前交日志。", &acceptance).is_empty());
        assert!(critical_fact_findings("广播通知今晚24:00前交日志。", &acceptance).is_empty());
        assert_eq!(critical_fact_findings("第二天中午，他听到广播通知今晚十二点前交日志。", &acceptance).len(), 1);
        assert!(critical_fact_findings("广播通知午夜前交日志。", &acceptance).is_empty());

        let changed = compile_acceptance("日志上交的截止改为今晚十点。", old, &json!({}), &[], &json!({}), 2000);
        assert!(critical_fact_findings("广播通知今晚十点前交日志。", &changed).is_empty());
        assert_eq!(critical_fact_findings(old, &changed).len(), 1);
    }

    #[test]
    fn critical_deadline_supports_half_hour_quarter_and_zero_hour() {
        let half_old = "广播说：“今晚十二点半前交操作日志。”";
        let half = compile_acceptance("保留原有期限，重写开篇。", half_old, &json!({}), &[], &json!({}), 2000);
        assert_eq!(half["criticalFacts"][0]["hour"], 24);
        assert_eq!(half["criticalFacts"][0]["minute"], 30);
        assert!(critical_fact_findings("广播通知今晚十二点半前交日志。", &half).is_empty());
        assert!(critical_fact_findings("广播通知今晚零点三十分前交日志。", &half).is_empty());
        assert_eq!(critical_fact_findings("广播通知今晚十一点半前交日志。", &half).len(), 1);

        let quarter_old = "通知说：“今晚九点十五分前交日志。”";
        let quarter = compile_acceptance("保留原有期限，重写开篇。", quarter_old, &json!({}), &[], &json!({}), 2000);
        assert_eq!(quarter["criticalFacts"][0]["hour"], 9);
        assert_eq!(quarter["criticalFacts"][0]["minute"], 15);
        assert!(critical_fact_findings("广播通知今晚九点十五分前交日志。", &quarter).is_empty());
        assert_eq!(critical_fact_findings("广播通知今晚九点前交日志。", &quarter).len(), 1);

        let zero_old = "广播说：“今晚零点前交操作日志。”";
        let zero = compile_acceptance("保留原有期限，重写开篇。", zero_old, &json!({}), &[], &json!({}), 2000);
        assert_eq!(zero["criticalFacts"][0]["hour"], 24);
        assert_eq!(zero["criticalFacts"][0]["minute"], 0);
        assert!(critical_fact_findings("广播通知午夜前交日志。", &zero).is_empty());
        let changed = compile_acceptance("日志上交的截止改为今晚十点半。", zero_old, &json!({}), &[], &json!({}), 2000);
        assert_eq!(changed["criticalFacts"][0]["hour"], 10);
        assert_eq!(changed["criticalFacts"][0]["minute"], 30);
        assert!(critical_fact_findings("广播通知今晚十点半前交日志。", &changed).is_empty());
        assert_eq!(critical_fact_findings("广播通知今晚十点前交日志。", &changed).len(), 1);
    }

    #[test]
    fn explicit_literal_retention_is_checked_beyond_the_opening_deadline() {
        let old = "瓶塞上刻着“洛阳东市”。她把铜钥匙塞回木匣。";
        let acceptance = compile_acceptance(
            "逐字保留“洛阳东市”。重写她拿钥匙时的犹豫。", old, &json!({}), &[], &json!({}), 2000,
        );
        assert!(mandatory_old_quotes(&acceptance).is_empty());
        assert!(critical_fact_findings(old, &acceptance).is_empty());
        assert_eq!(critical_fact_findings("瓶塞上只刻着两个字。", &acceptance).len(), 1);
    }

    #[test]
    fn critical_fact_quote_points_at_the_relevant_sentence_not_the_first_one() {
        let old = "沈砚推门进来，屋里很静。广播说：“今晚十二点前交操作日志。”";
        let acceptance = compile_acceptance(
            "保留原有期限，重写开篇。", old, &json!({}), &[], &json!({}), 2000,
        );
        let body = "沈砚推开屋门，把雨伞靠在墙边。\n广播通知今晚十点前交日志。\n他站在门口没有说话。";
        let findings = critical_fact_findings(body, &acceptance);
        assert_eq!(findings.len(), 1);
        let quote = findings[0]["quote"].as_str().unwrap();
        assert!(quote.contains("广播") && quote.contains("日志"), "quote was {quote}");
        let no_announcement = "沈砚把雨伞靠在墙边。\n远处传来广播声音，提醒大家抓紧处理手头的事。\n他站着没动。";
        let findings = critical_fact_findings(no_announcement, &acceptance);
        assert_eq!(findings.len(), 1);
        let quote = findings[0]["quote"].as_str().unwrap();
        assert!(quote.contains("广播"), "quote was {quote}");

        let old = "雨声遮住了脚步。她把刻着“洛阳东市”的铜钥匙塞回木匣。";
        let acceptance = compile_acceptance(
            "逐字保留“洛阳东市”。重写她拿钥匙时的犹豫。", old, &json!({}), &[], &json!({}), 2000,
        );
        let body = "雨声忽然停了。\n她把铜钥匙握在手里，站在木匣旁边犹豫了很久。\n最后她把钥匙放回原处。";
        let findings = critical_fact_findings(body, &acceptance);
        assert_eq!(findings.len(), 1);
        let quote = findings[0]["quote"].as_str().unwrap();
        assert!(quote.contains("铜钥匙") || quote.contains("木匣"), "quote was {quote}");
    }

    #[test]
    fn empty_instruction_keeps_the_acceptance_shape_and_protected_facts() {
        let old_body = "沈砚三年前把三层胶片放进铁盒，旁边还有两个空盘。";
        let names = vec!["沈砚".to_string()];
        let acceptance = compile_acceptance(
            "",
            old_body,
            &json!({"craft":{}}),
            &names,
            &json!({"min":1800,"max":2200}),
            1800,
        );
        assert_eq!(acceptance["systemCompiled"], true);
        assert_eq!(acceptance["mustReplaceOldText"], json!([]));
        assert_eq!(acceptance["mustNotRetainOldText"], json!([]));
        assert_eq!(acceptance["perScene"], json!([]));
        assert_eq!(acceptance["globalRequirements"], json!([]));
        assert_eq!(
            acceptance["mustKeepFacts"],
            json!(protected_fact_tokens(old_body, &names))
        );
        assert!(acceptance["mustKeepFacts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|fact| fact == "沈砚"));
        assert_eq!(
            acceptance["targetLength"],
            json!({"range":{"min":1800,"max":2200},"aimChars":1800})
        );
        assert!(acceptance["checkBeforeReturn"].as_str().unwrap().contains("mustKeepFacts"));
        assert!(acceptance["priority"].as_str().unwrap().contains("ownerCorrections"));
        assert!(!acceptance.to_string().contains(old_body));
    }
}
