//! Deterministic human-tone (低机器味) measurement for chapter prose.
//!
//! The signing/opening checks already answer "is this chapter sound"; this
//! module answers a different question with numbers a reader can re-check:
//! does the prose read like a person wrote it, or does it carry the flat,
//! symmetrical, exposition-heavy shape that AI detectors flag? Every signal
//! here is counted from the text with plain rules (no model call), and the
//! thresholds live in the versioned contract `contracts/rules/humanity-r1.json`
//! so a policy change is a contract change, not a silent code edit.
//!
//! The report is advisory: `chapter_quality` records it beside the scored
//! dimensions, and the chapter pipeline may spend one local rewrite round
//! when the score falls under the contract's rewrite threshold.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const HUMANITY_RULES: &str = include_str!("../../contracts/rules/humanity-r1.json");

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Limits {
    paragraph_opening_top_share: f64,
    sentence_length_cv_min: f64,
    paragraph_length_cv_min: f64,
    colon_per_1k_max: f64,
    simile_per_1k_max: f64,
    inner_label_per_1k_max: f64,
    precise_number_per_1k_max: f64,
    precise_number_min_hits: f64,
    template_phrase_max: f64,
    dialogue_share_min: f64,
    dialogue_particle_min: f64,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Penalties {
    paragraph_openers: i64,
    uniform_sentences: i64,
    uniform_paragraphs: i64,
    colon_exposition: i64,
    simile_density: i64,
    inner_labeling: i64,
    precise_numbers: i64,
    template_phrases: i64,
    dialogue_voice: i64,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rules {
    rule_version: String,
    base_score: i64,
    attention_below: i64,
    rewrite_below: i64,
    min_paragraphs_for_structure: usize,
    min_chars_for_score: usize,
    limits: Limits,
    penalties: Penalties,
    simile_markers: Vec<String>,
    inner_label_markers: Vec<String>,
    template_phrases: Vec<String>,
    dialogue_particles: Vec<String>,
    dialogue_quote_markers: Vec<String>,
    precision_units: String,
}

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| {
        serde_json::from_str(HUMANITY_RULES).expect("humanity rule contract is valid JSON")
    })
}

pub fn rule_version() -> &'static str {
    rules().rule_version.as_str()
}

/// Measured signals behind the score, kept so a reader can verify the verdict.
#[derive(Debug, Clone)]
pub struct HumanityMetrics {
    pub characters: usize,
    pub paragraphs: usize,
    pub sentences: usize,
    pub paragraph_opening_top: String,
    pub paragraph_opening_top_share: f64,
    pub sentence_length_cv: f64,
    pub paragraph_length_cv: f64,
    pub colon_per_1k: f64,
    pub simile_per_1k: f64,
    pub inner_label_per_1k: f64,
    pub precise_number_per_1k: f64,
    pub template_phrase_hits: usize,
    pub dialogue_share: f64,
    pub dialogue_particles: usize,
}

impl HumanityMetrics {
    pub fn payload(&self) -> Value {
        json!({
            "characters": self.characters,
            "paragraphs": self.paragraphs,
            "sentences": self.sentences,
            "paragraphOpeningTop": self.paragraph_opening_top,
            "paragraphOpeningTopShare": round4(self.paragraph_opening_top_share),
            "sentenceLengthCv": round4(self.sentence_length_cv),
            "paragraphLengthCv": round4(self.paragraph_length_cv),
            "colonPer1k": round2(self.colon_per_1k),
            "similePer1k": round2(self.simile_per_1k),
            "innerLabelPer1k": round2(self.inner_label_per_1k),
            "preciseNumberPer1k": round2(self.precise_number_per_1k),
            "templatePhraseHits": self.template_phrase_hits,
            "dialogueShare": round4(self.dialogue_share),
            "dialogueParticles": self.dialogue_particles,
        })
    }
}

#[derive(Debug, Clone)]
pub struct HumanityReport {
    pub rule_version: String,
    pub score: i64,
    /// `ok`, `attention`, `risk`, or `insufficient` for very short text.
    pub status: &'static str,
    pub metrics: HumanityMetrics,
    /// Advisory findings; `quote` is present only when a unique passage can
    /// be handed to the local rewrite step.
    pub findings: Vec<Value>,
    /// Chapter-level notes handed to the rewrite step as `humanityNotes`.
    pub notes: Vec<String>,
}

const SEVERITY_HIGH: &str = "HIGH";
const SEVERITY_MEDIUM: &str = "MEDIUM";

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn round4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

fn per_1k(count: usize, characters: usize) -> f64 {
    if characters == 0 {
        0.0
    } else {
        round2(count as f64 * 1000.0 / characters as f64)
    }
}

fn paragraphs(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect()
}

/// Splits prose into sentences at Chinese/ASCII terminal punctuation and line
/// breaks; a sentence keeps its closing punctuation.
fn sentences(text: &str) -> Vec<&str> {
    let mut spans = Vec::new();
    let mut start = 0usize;
    for (index, character) in text.char_indices() {
        let terminal = matches!(character, '。' | '！' | '？' | '!' | '?' | '…' | '\n');
        if terminal {
            let end = index + character.len_utf8();
            let piece = text[start..end].trim();
            if !piece.is_empty() {
                spans.push(piece);
            }
            start = end;
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        spans.push(tail);
    }
    spans
}

fn word_count(text: &str) -> usize {
    text.chars().filter(|character| !character.is_whitespace()).count()
}

/// Coefficient of variation (population standard deviation over the mean).
fn coefficient_of_variation(lengths: &[usize]) -> f64 {
    if lengths.is_empty() {
        return 0.0;
    }
    let count = lengths.len() as f64;
    let mean = lengths.iter().sum::<usize>() as f64 / count;
    if mean <= 0.0 {
        return 0.0;
    }
    let variance = lengths
        .iter()
        .map(|&length| {
            let delta = length as f64 - mean;
            delta * delta
        })
        .sum::<f64>()
        / count;
    variance.sqrt() / mean
}

fn marker_hits(text: &str, markers: &[String]) -> usize {
    markers.iter().map(|marker| text.matches(marker.as_str()).count()).sum()
}

/// Colons that explain things to the reader. A colon that introduces a
/// spoken line (说：“……”) or sits inside dialogue quotes is punctuation, not
/// exposition, so it does not count.
fn narration_colon_count(text: &str) -> usize {
    let chars = text.chars().collect::<Vec<_>>();
    let mut count = 0usize;
    let mut in_double = false;
    let mut in_corner = false;
    for (index, &character) in chars.iter().enumerate() {
        match character {
            '“' => in_double = true,
            '”' => in_double = false,
            '「' => in_corner = true,
            '」' => in_corner = false,
            '：' | ':' if !in_double && !in_corner => {
                let next = chars.get(index + 1).copied();
                if !matches!(next, Some('“' | '「' | '"' | ' ')) {
                    count += 1;
                }
            }
            _ => {}
        }
    }
    count
}

/// Simile markers plus a standalone 像 (the "好像"/"像是" colloquial uses are
/// counted elsewhere or not at all).
fn simile_count(text: &str, markers: &[String]) -> usize {
    let chars = text.chars().collect::<Vec<_>>();
    let mut count = marker_hits(text, markers);
    for (index, &character) in chars.iter().enumerate() {
        if character != '像' {
            continue;
        }
        let previous = index.checked_sub(1).map(|i| chars[i]);
        let next = chars.get(index + 1).copied();
        // 好像 / 像是 / 像在 are colloquial uncertainty, not a simile.
        if previous == Some('好')
            || matches!(next, Some('是' | '像'))
            || (next == Some('在') && chars.get(index + 2) == Some(&'诉'))
        {
            continue;
        }
        count += 1;
    }
    count
}

/// Counts runs of ASCII digits (a time, an age, a measurement) and Chinese
/// numeral + unit pairs such as 三秒 / 两步 / 十七个.
fn precise_number_count(text: &str, units: &str) -> usize {
    let mut count = 0usize;
    let mut in_digits = false;
    let chars = text.chars().collect::<Vec<_>>();
    for (index, &character) in chars.iter().enumerate() {
        if character.is_ascii_digit() {
            if !in_digits {
                count += 1;
                in_digits = true;
            }
        } else {
            in_digits = false;
        }
        let unit = chars.get(index + 1).copied();
        // 半 (半天/半步) and 一/两声 (一声/两下) are idiomatic vague amounts,
        // not the measured quantities an AI-flat draft likes to stack up.
        let idiomatic = matches!((character, unit), ('一' | '两', Some('声' | '下' | '点')));
        if "一二三四五六七八九十百千万两".contains(character)
            && !idiomatic
            && !matches!(character, '一' if index > 0 && "同唯第".contains(chars[index - 1]))
            && unit.is_some_and(|next| units.contains(next))
        {
            // A numeral followed by a unit is a precise quantity when the
            // previous character is not part of a larger word.
            count += 1;
        }
    }
    count
}

/// 不是…而是… / 与其说…—counted as a pair inside one sentence so a plain 而是
/// in dialogue is not misread.
fn contrast_pairs(sentence: &str) -> usize {
    let mut count = 0usize;
    for (index, _) in sentence.match_indices("而是") {
        let before = &sentence[..index];
        if let Some(start) = before.rfind("不是") {
            if before[start..].chars().count() <= 24 {
                count += 1;
            }
        }
    }
    count
}

fn contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

/// The first sentence (or paragraph) that occurs exactly once in the body and
/// matches `predicate`, so the rewrite step can quote it unambiguously.
fn unique_quote<'a>(
    body: &'a str,
    candidates: impl Iterator<Item = &'a str>,
    predicate: impl Fn(&str) -> bool,
) -> Option<String> {
    for candidate in candidates {
        let trimmed = candidate.trim();
        if trimmed.chars().count() < 6 || !predicate(trimmed) {
            continue;
        }
        if body.matches(trimmed).count() == 1 {
            return Some(trimmed.to_owned());
        }
    }
    None
}

fn issue(
    code: &str,
    severity: &str,
    problem: String,
    suggestion: &str,
    quote: Option<String>,
    metric: Value,
) -> Value {
    let mut value = json!({
        "code": code,
        "severity": severity,
        "problem": problem,
        "suggestion": suggestion,
        "source": "rule",
        "metric": metric,
    });
    if let Some(quote) = quote {
        value["quote"] = json!(quote);
    }
    value
}

pub fn evaluate(body: &str) -> HumanityReport {
    let rules = rules();
    let paragraphs = paragraphs(body);
    let sentences = sentences(body);
    let characters = word_count(body);
    let sentence_lengths = sentences.iter().map(|sentence| word_count(sentence)).collect::<Vec<_>>();
    let paragraph_lengths = paragraphs.iter().map(|paragraph| word_count(paragraph)).collect::<Vec<_>>();

    // The opening characters of each paragraph: two characters is enough to
    // catch "沈砚……" or "他……" starts that repeat chapter after chapter.
    let mut opener_counts: BTreeMap<String, usize> = BTreeMap::new();
    for paragraph in &paragraphs {
        let opener = paragraph.chars().take(2).collect::<String>();
        if !opener.is_empty() {
            *opener_counts.entry(opener).or_default() += 1;
        }
    }
    let (top_opener, top_count) = opener_counts
        .iter()
        .max_by(|left, right| left.1.cmp(right.1).then_with(|| right.0.cmp(left.0)))
        .map(|(opener, count)| (opener.clone(), *count))
        .unwrap_or_default();
    let top_share = if paragraphs.is_empty() {
        0.0
    } else {
        top_count as f64 / paragraphs.len() as f64
    };

    let colon_count = narration_colon_count(body);
    let simile_count = simile_count(body, &rules.simile_markers);
    let inner_label_count = marker_hits(body, &rules.inner_label_markers);
    let precise_numbers_total = precise_number_count(body, &rules.precision_units);
    let template_hits = marker_hits(body, &rules.template_phrases)
        + sentences.iter().map(|sentence| contrast_pairs(sentence)).sum::<usize>();
    let dialogue_paragraphs = paragraphs
        .iter()
        .filter(|paragraph| contains_any(paragraph, &rules.dialogue_quote_markers.iter().map(String::as_str).collect::<Vec<_>>()))
        .count();
    let dialogue_share = if paragraphs.is_empty() {
        0.0
    } else {
        dialogue_paragraphs as f64 / paragraphs.len() as f64
    };
    let dialogue_particles = marker_hits(body, &rules.dialogue_particles);

    let metrics = HumanityMetrics {
        characters,
        paragraphs: paragraphs.len(),
        sentences: sentences.len(),
        paragraph_opening_top: top_opener.clone(),
        paragraph_opening_top_share: top_share,
        sentence_length_cv: coefficient_of_variation(&sentence_lengths),
        paragraph_length_cv: coefficient_of_variation(&paragraph_lengths),
        colon_per_1k: per_1k(colon_count, characters),
        simile_per_1k: per_1k(simile_count, characters),
        inner_label_per_1k: per_1k(inner_label_count, characters),
        precise_number_per_1k: per_1k(precise_numbers_total, characters),
        template_phrase_hits: template_hits,
        dialogue_share,
        dialogue_particles,
    };

    let attention_below = rules.attention_below;
    let rewrite_below = rules.rewrite_below;
    if characters < rules.min_chars_for_score {
        return HumanityReport {
            rule_version: rules.rule_version.clone(),
            score: rules.base_score,
            status: "insufficient",
            metrics,
            findings: Vec::new(),
            notes: Vec::new(),
        };
    }

    let limits = &rules.limits;
    let penalties = &rules.penalties;
    let mut findings = Vec::new();
    let mut notes = Vec::new();
    let mut penalty = 0i64;
    let trigger = |code: &str,
                       severity: &str,
                       points: i64,
                       problem: String,
                       suggestion: &str,
                       quote: Option<String>,
                       metric: Value,
                       findings: &mut Vec<Value>,
                       notes: &mut Vec<String>,
                       penalty: &mut i64| {
        *penalty += points;
        notes.push(format!("{problem}。{suggestion}"));
        findings.push(issue(code, severity, problem, suggestion, quote, metric));
    };

    if paragraphs.len() >= rules.min_paragraphs_for_structure
        && top_share > limits.paragraph_opening_top_share
    {
        let quote = unique_quote(body, paragraphs.iter().copied(), |paragraph| {
            paragraph.starts_with(top_opener.as_str())
        });
        trigger(
            "humanity_flat_openers",
            SEVERITY_HIGH,
            penalties.paragraph_openers,
            format!(
                "{} 段里有 {} 段都以「{}」开头（占 {:.0}%），段首缺少变化",
                paragraphs.len(),
                top_count,
                top_opener,
                top_share * 100.0
            ),
            "换掉其中几段的开头：从动作、声音、一句话或半截对话起笔，不要每段都先点人名",
            quote,
            json!({"share": round4(top_share), "top": top_opener}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if sentences.len() >= 8 && metrics.sentence_length_cv < limits.sentence_length_cv_min {
        let quote = unique_quote(body, sentences.iter().copied(), |sentence| {
            word_count(sentence) >= 8
        });
        trigger(
            "humanity_uniform_sentences",
            SEVERITY_HIGH,
            penalties.uniform_sentences,
            format!(
                "句长太均匀（变异系数 {:.2}），缺少短促的半句和一口气的长句",
                metrics.sentence_length_cv
            ),
            "把几处完整句打散成短句、半句或逗号连起来的流水句，让长短句错开",
            quote,
            json!({"sentenceLengthCv": round4(metrics.sentence_length_cv)}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if paragraphs.len() >= rules.min_paragraphs_for_structure
        && metrics.paragraph_length_cv < limits.paragraph_length_cv_min
    {
        let quote = unique_quote(body, paragraphs.iter().copied(), |paragraph| {
            word_count(paragraph) >= 8
        });
        trigger(
            "humanity_uniform_paragraphs",
            SEVERITY_MEDIUM,
            penalties.uniform_paragraphs,
            format!(
                "段落长短太整齐（变异系数 {:.2}），像排好的版式",
                metrics.paragraph_length_cv
            ),
            "拆出一些一两句的短段，把重复交代或无关的细枝末节删掉",
            quote,
            json!({"paragraphLengthCv": round4(metrics.paragraph_length_cv)}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if metrics.colon_per_1k > limits.colon_per_1k_max {
        let quote = unique_quote(body, sentences.iter().copied(), |sentence| {
            sentence.contains('：') || sentence.contains(':')
        });
        trigger(
            "humanity_colon_exposition",
            SEVERITY_HIGH,
            penalties.colon_exposition,
            format!(
                "每千字 {} 处冒号（全章 {} 处），习惯用冒号把信息一次交底",
                metrics.colon_per_1k,
                colon_count
            ),
            "把冒号后面的交代改成人物看到的、听到的、说出来的或直接删掉，不要解释给读者听",
            quote,
            json!({"colonPer1k": metrics.colon_per_1k, "colonCount": colon_count}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if metrics.simile_per_1k > limits.simile_per_1k_max {
        let quote = unique_quote(body, sentences.iter().copied(), |sentence| {
            contains_any(sentence, &rules.simile_markers.iter().map(String::as_str).collect::<Vec<_>>())
        });
        trigger(
            "humanity_simile_density",
            SEVERITY_MEDIUM,
            penalties.simile_density,
            format!(
                "每千字 {:} 个比喻标记，叙述里比喻偏多",
                metrics.simile_per_1k
            ),
            "删掉大部分比喻，只留最贴着人物口吻的一处，改用动作或物件本身说话",
            quote,
            json!({"similePer1k": metrics.simile_per_1k}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if metrics.inner_label_per_1k > limits.inner_label_per_1k_max {
        let quote = unique_quote(body, sentences.iter().copied(), |sentence| {
            contains_any(sentence, &rules.inner_label_markers.iter().map(String::as_str).collect::<Vec<_>>())
        });
        trigger(
            "humanity_inner_labeling",
            SEVERITY_MEDIUM,
            penalties.inner_labeling,
            format!(
                "每千字 {:} 处直接写心理或情绪，叙述替人物下了结论",
                metrics.inner_label_per_1k
            ),
            "把「他知道/感到/意识到」改成人物当下的动作、停顿、一句嘟囔或没说出口的话",
            quote,
            json!({"innerLabelPer1k": metrics.inner_label_per_1k}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if metrics.precise_number_per_1k > limits.precise_number_per_1k_max
        && precise_numbers_total as f64 >= limits.precise_number_min_hits
    {
        let quote = unique_quote(body, sentences.iter().copied(), |sentence| {
            precise_number_count(sentence, &rules.precision_units) > 0
        });
        trigger(
            "humanity_precise_numbers",
            SEVERITY_MEDIUM,
            penalties.precise_numbers,
            format!(
                "每千字 {:} 个精确数量词，数字交代过密",
                metrics.precise_number_per_1k
            ),
            "只留情节真正用得上的数字，其余改成模糊说法或换成人物的一句抱怨",
            quote,
            json!({"preciseNumberPer1k": metrics.precise_number_per_1k}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if (template_hits as f64) > limits.template_phrase_max {
        let quote = unique_quote(body, sentences.iter().copied(), |sentence| {
            contrast_pairs(sentence) > 0
                || contains_any(sentence, &rules.template_phrases.iter().map(String::as_str).collect::<Vec<_>>())
        });
        trigger(
            "humanity_template_phrases",
            SEVERITY_HIGH,
            penalties.template_phrases,
            format!(
                "出现 {} 处模板句或套话（如「不是…而是…」、金句腔、网文套词）",
                template_hits
            ),
            "把这些句子改成人会随口说的样子：断开、说半截、换个朴素的动词，不要对仗和拔高",
            quote,
            json!({"templatePhraseHits": template_hits}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if dialogue_share < limits.dialogue_share_min
        || (dialogue_paragraphs > 0 && (dialogue_particles as f64) < limits.dialogue_particle_min)
    {
        let quote = unique_quote(body, paragraphs.iter().copied(), |paragraph| {
            contains_any(paragraph, &rules.dialogue_quote_markers.iter().map(String::as_str).collect::<Vec<_>>())
        });
        trigger(
            "humanity_flat_dialogue",
            SEVERITY_MEDIUM,
            penalties.dialogue_voice,
            format!(
                "对话段占 {:.0}%，语气词 {} 个：人物说话太干净或太少",
                dialogue_share * 100.0,
                dialogue_particles
            ),
            "让人物真正开口，保留吧/呢/啊/啥/咋这类语气词、口头禅和打断，不要让每句话都在交代线索",
            quote,
            json!({"dialogueShare": round4(dialogue_share), "dialogueParticles": dialogue_particles}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    let score = (rules.base_score - penalty).clamp(0, 100);
    let status = if score >= attention_below {
        "ok"
    } else if score >= rewrite_below {
        "attention"
    } else {
        "risk"
    };
    HumanityReport {
        rule_version: rules.rule_version.clone(),
        score,
        status,
        metrics,
        findings,
        notes,
    }
}

impl HumanityReport {
    /// Whether the report asks the chapter pipeline to spend its one local
    /// rewrite round.
    pub fn deserves_rewrite(&self) -> bool {
        self.status == "risk" || self.score < rules().rewrite_below
    }

    /// Rewrite-step findings: only issues whose quote occurs once in the body
    /// can be edited safely.
    pub fn rewrite_findings(&self) -> Vec<Value> {
        self.findings
            .iter()
            .filter(|finding| finding.get("quote").and_then(Value::as_str).is_some())
            .take(6)
            .cloned()
            .collect()
    }

    /// True when `after` is a strict improvement over `before`: a higher
    /// score, or the same score with fewer findings.
    pub fn improves_over(before: &HumanityReport, after: &HumanityReport) -> bool {
        after.score > before.score
            || (after.score == before.score && after.findings.len() < before.findings.len())
    }

    /// The payload embedded in the chapter quality report. Advisory only:
    /// it never changes the scored dimensions or the verdict.
    pub fn payload(&self) -> Value {
        json!({
            "ruleVersion": self.rule_version,
            "advisory": true,
            "score": self.score,
            "status": self.status,
            "metrics": self.metrics.payload(),
            "findings": self.findings,
            "notes": self.notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_machine_prose() -> String {
        // Flat openers, even sentences, colon exposition, stated feelings,
        // precise numbers, similes and template phrases.
        let paragraphs = [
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
        ];
        paragraphs.join("\n\n")
    }

    fn spoken_prose() -> String {
        let paragraphs = [
            "老周把算盘往柜台上一推，眼皮都没抬。",
            "“又来啦？这月的账，你娘还欠着三吊呢。”",
            "沈砚没接话，手揣在袖子里，攥着那把铜钥匙，攥得指节发白。",
            "“咋，哑巴了？”老周哼了一声，“你爹在的时候可不这样，嘴碎得很，啥都敢赊。”",
            "外头雨点砸在瓦上，噼里啪啦的，跟有人拿豆子往下倒似的。",
            "沈砚憋了半天，才说：“周叔，我爹……是不是留了个匣子在您这儿？”",
            "老周的手停在半空，抬头看他，眉毛抖了抖。",
            "“啥匣子？没有。”他嘴上说着没有，脚却悄悄往柜台底下挪了半步。",
            "沈砚没动。他知道。",
            "不对——他其实拿不准，可老周这半步，已经替他答了。",
            "“行吧。”沈砚笑了笑，把钥匙往柜台上一搁，“那我回去问问我娘。”",
            "老周的脸一下就白了，嘴里嘟囔：“问啥问，你娘晓得个啥……”",
            "柜台底下“咚”的一声，像是什么东西磕在了木板上。",
        ];
        paragraphs.join("\n")
    }

    #[test]
    fn flat_machine_prose_is_flagged_and_scores_low() {
        let report = evaluate(&flat_machine_prose());
        assert!(report.deserves_rewrite(), "score={} status={}", report.score, report.status);
        assert!(report.score < 40, "score={}", report.score);
        let codes = report
            .findings
            .iter()
            .filter_map(|finding| finding["code"].as_str())
            .collect::<Vec<_>>();
        for expected in [
            "humanity_flat_openers",
            "humanity_uniform_sentences",
            "humanity_colon_exposition",
            "humanity_inner_labeling",
            "humanity_simile_density",
            "humanity_template_phrases",
            "humanity_flat_dialogue",
        ] {
            assert!(codes.contains(&expected), "missing {expected}: {codes:?}");
        }
        assert!(!report.rewrite_findings().is_empty());
    }

    #[test]
    fn spoken_colloquial_prose_scores_well_without_findings() {
        let report = evaluate(&spoken_prose());
        assert_eq!(report.status, "ok", "findings={:?}", report.findings);
        assert!(report.score >= 82, "score={}", report.score);
        assert!(report.findings.is_empty(), "findings={:?}", report.findings);
        assert!(!report.deserves_rewrite());
    }

    #[test]
    fn short_text_is_insufficient_and_never_flags() {
        let report = evaluate("沈砚推开门。\n雨还在下。");
        assert_eq!(report.status, "insufficient");
        assert_eq!(report.score, 100);
        assert!(report.findings.is_empty());
        assert!(!report.deserves_rewrite());
    }

    #[test]
    fn rewrite_findings_only_quote_unique_passages() {
        let report = evaluate(&flat_machine_prose());
        let body = flat_machine_prose();
        for finding in report.rewrite_findings() {
            let quote = finding["quote"].as_str().unwrap();
            assert_eq!(body.matches(quote).count(), 1, "quote not unique: {quote}");
        }
    }
}
