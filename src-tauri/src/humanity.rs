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
//! Balanced policy records the report beside the scored dimensions; strict
//! policy makes a non-ok reading a gate (S2-3), and the chapter pipeline may
//! spend one directed local rewrite round before the gate decides.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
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
    oral_dialogue_paragraph_share_min: f64,
    storyboard_narration_share_max: f64,
    storyboard_narration_avg_chars_max: f64,
    written_paraphrase_max: f64,
    short_sentence_share_max: f64,
    sentence_opener_top_share_max: f64,
    four_gram_repeat_share_max: f64,
    adjacent_sentence_change_min: f64,
    char_bigram_entropy_max: f64,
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
    oral_roughness_missing: i64,
    storyboard_paragraphs: i64,
    written_paraphrase: i64,
    jagged_short_sentences: i64,
    sentence_pattern_reuse: i64,
    phrase_loop: i64,
    adjacent_sentence_change: i64,
    bigram_entropy: i64,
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
    min_narration_paragraphs_for_storyboard: usize,
    limits: Limits,
    penalties: Penalties,
    simile_markers: Vec<String>,
    inner_label_markers: Vec<String>,
    template_phrases: Vec<String>,
    dialogue_particles: Vec<String>,
    oral_markers: Vec<String>,
    written_paraphrase_markers: Vec<String>,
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
    pub oral_marker_hits: usize,
    pub dialogue_paragraphs: usize,
    pub oral_dialogue_paragraphs: usize,
    pub oral_dialogue_paragraph_share: f64,
    pub narration_single_sentence_share: f64,
    pub narration_avg_chars: f64,
    pub oral_marker_per_1k: f64,
    pub written_paraphrase_hits: usize,
    /// Local AI-trace proxies (burstiness / perplexity / sentence pattern /
    /// repetition). They are recorded on every report and the ones with a
    /// contract threshold also deduct score and feed the rewrite loop.
    pub short_sentence_share: f64,
    pub long_sentence_share: f64,
    pub sentence_opener_top_share: f64,
    pub sentence_opener_top: String,
    pub adjacent_sentence_change: f64,
    pub char_bigram_entropy: f64,
    pub four_gram_repeat_share: f64,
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
            "dialogueParagraphs": self.dialogue_paragraphs,
            "oralDialogueParagraphs": self.oral_dialogue_paragraphs,
            "oralDialogueParagraphShare": round4(self.oral_dialogue_paragraph_share),
            "narrationSingleSentenceShare": round4(self.narration_single_sentence_share),
            "narrationAvgChars": round2(self.narration_avg_chars),
            "oralMarkerPer1k": round2(self.oral_marker_per_1k),
            "writtenParaphraseHits": self.written_paraphrase_hits,
            "shortSentenceShare": round4(self.short_sentence_share),
            "longSentenceShare": round4(self.long_sentence_share),
            "sentenceOpenerTop": self.sentence_opener_top,
            "sentenceOpenerTopShare": round4(self.sentence_opener_top_share),
            "fourGramRepeatShare": round4(self.four_gram_repeat_share),
            "aiTrace": {
                "burstiness": {
                    "sentenceLengthCv": round4(self.sentence_length_cv),
                    "paragraphLengthCv": round4(self.paragraph_length_cv),
                    "adjacentSentenceChange": round4(self.adjacent_sentence_change),
                },
                "perplexity": {
                    "charBigramEntropy": round4(self.char_bigram_entropy),
                },
                "sentencePattern": {
                    "sentenceOpenerTop": self.sentence_opener_top,
                    "sentenceOpenerTopShare": round4(self.sentence_opener_top_share),
                    "shortSentenceShare": round4(self.short_sentence_share),
                    "longSentenceShare": round4(self.long_sentence_share),
                },
                "repetition": {
                    "fourGramRepeatShare": round4(self.four_gram_repeat_share),
                },
            },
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

/// Mean absolute sentence-length change between neighbours, relative to the
/// mean sentence length: high for a mix of long and short sentences, low for
/// even or consistently jagged runs.
fn adjacent_change(lengths: &[usize]) -> f64 {
    if lengths.len() < 2 {
        return 0.0;
    }
    let mean = lengths.iter().sum::<usize>() as f64 / lengths.len() as f64;
    if mean <= 0.0 {
        return 0.0;
    }
    let deltas = lengths
        .windows(2)
        .map(|pair| (pair[0] as f64 - pair[1] as f64).abs())
        .sum::<f64>();
    deltas / (lengths.len() - 1) as f64 / mean
}

/// Shannon entropy (bits) of non-whitespace character bigrams, a local
/// perplexity proxy: repetitive, template-heavy prose piles onto fewer
/// bigrams and scores lower.
fn bigram_entropy(text: &str) -> f64 {
    let chars = text
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<Vec<_>>();
    if chars.len() < 2 {
        return 0.0;
    }
    let mut counts: BTreeMap<(char, char), usize> = BTreeMap::new();
    for pair in chars.windows(2) {
        *counts.entry((pair[0], pair[1])).or_default() += 1;
    }
    let total = (chars.len() - 1) as f64;
    counts
        .values()
        .map(|&count| {
            let probability = count as f64 / total;
            -probability * probability.log2()
        })
        .sum()
}

/// Share of punctuation-free four-character windows that occur more than
/// once: a plain phrase-loop proxy.
fn four_gram_repeat_share(text: &str) -> f64 {
    let chars = text.chars().collect::<Vec<_>>();
    let punctuation = |character: char| {
        character.is_whitespace()
            || "，。！？…；：、“”‘’「」『』（）().,!?;:-—《》".contains(character)
    };
    let mut counts: BTreeMap<[char; 4], usize> = BTreeMap::new();
    let mut total = 0usize;
    for window in chars.windows(4) {
        if window.iter().any(|&character| punctuation(character)) {
            continue;
        }
        total += 1;
        *counts
            .entry([window[0], window[1], window[2], window[3]])
            .or_default() += 1;
    }
    if total == 0 {
        0.0
    } else {
        counts.values().filter(|&&count| count > 1).sum::<usize>() as f64 / total as f64
    }
}

pub fn evaluate(body: &str) -> HumanityReport {
    evaluate_inner(body, false)
}

/// RV-09: score a single paragraph/passage with the same rules without the
/// whole-chapter minimum-length gate, so local rewrite checks are meaningful
/// on normal 40–120 character paragraphs.
pub fn evaluate_passage(body: &str) -> HumanityReport {
    evaluate_inner(body, true)
}

fn evaluate_inner(body: &str, allow_short: bool) -> HumanityReport {
    let rules = rules();
    let paragraphs = paragraphs(body);
    let sentence_list = sentences(body);
    let characters = word_count(body);
    let sentence_lengths = sentence_list.iter().map(|sentence| word_count(sentence)).collect::<Vec<_>>();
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
        + sentence_list.iter().map(|sentence| contrast_pairs(sentence)).sum::<usize>();
    let dialogue_paragraph_list = paragraphs
        .iter()
        .copied()
        .filter(|paragraph| {
            contains_any(
                paragraph,
                &rules
                    .dialogue_quote_markers
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    let dialogue_paragraphs = dialogue_paragraph_list.len();
    let dialogue_share = if paragraphs.is_empty() {
        0.0
    } else {
        dialogue_paragraphs as f64 / paragraphs.len() as f64
    };
    let oral_dialogue_paragraphs = dialogue_paragraph_list
        .iter()
        .filter(|paragraph| {
            contains_any(
                paragraph,
                &rules.oral_markers.iter().map(String::as_str).collect::<Vec<_>>(),
            )
        })
        .count();
    let oral_dialogue_paragraph_share = if dialogue_paragraphs == 0 {
        0.0
    } else {
        oral_dialogue_paragraphs as f64 / dialogue_paragraphs as f64
    };
    let dialogue_particles = marker_hits(body, &rules.dialogue_particles);
    let narration_paragraphs = paragraphs
        .iter()
        .copied()
        .filter(|paragraph| {
            !contains_any(
                paragraph,
                &rules.dialogue_quote_markers.iter().map(String::as_str).collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    let single_sentence_narration = narration_paragraphs
        .iter()
        .filter(|paragraph| sentences(paragraph).len() <= 1)
        .count();
    let narration_single_sentence_share = if narration_paragraphs.is_empty() {
        0.0
    } else {
        single_sentence_narration as f64 / narration_paragraphs.len() as f64
    };
    let narration_avg_chars = if narration_paragraphs.is_empty() {
        0.0
    } else {
        narration_paragraphs
            .iter()
            .map(|paragraph| word_count(paragraph))
            .sum::<usize>() as f64
            / narration_paragraphs.len() as f64
    };
    let oral_marker_count = marker_hits(body, &rules.oral_markers);
    let written_paraphrase_hits = marker_hits(body, &rules.written_paraphrase_markers);
    let short_sentence_share = if sentence_lengths.is_empty() {
        0.0
    } else {
        sentence_lengths
            .iter()
            .filter(|&&length| length <= 10)
            .count() as f64
            / sentence_lengths.len() as f64
    };
    let long_sentence_share = if sentence_lengths.is_empty() {
        0.0
    } else {
        sentence_lengths
            .iter()
            .filter(|&&length| length >= 35)
            .count() as f64
            / sentence_lengths.len() as f64
    };
    let mut sentence_openers: BTreeMap<String, usize> = BTreeMap::new();
    for sentence in &sentence_list {
        let opener = sentence.trim().chars().take(2).collect::<String>();
        if !opener.is_empty() {
            *sentence_openers.entry(opener).or_default() += 1;
        }
    }
    let (sentence_opener_top, sentence_opener_top_count) = sentence_openers
        .iter()
        .max_by(|left, right| left.1.cmp(right.1).then_with(|| right.0.cmp(left.0)))
        .map(|(opener, count)| (opener.clone(), *count))
        .unwrap_or_default();
    let sentence_opener_top_share = if sentence_list.is_empty() {
        0.0
    } else {
        sentence_opener_top_count as f64 / sentence_list.len() as f64
    };

    let metrics = HumanityMetrics {
        characters,
        paragraphs: paragraphs.len(),
        sentences: sentence_list.len(),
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
        oral_marker_hits: oral_marker_count,
        dialogue_paragraphs,
        oral_dialogue_paragraphs,
        oral_dialogue_paragraph_share,
        narration_single_sentence_share,
        narration_avg_chars,
        oral_marker_per_1k: per_1k(oral_marker_count, characters),
        written_paraphrase_hits,
        short_sentence_share,
        long_sentence_share,
        sentence_opener_top_share,
        sentence_opener_top: sentence_opener_top.clone(),
        adjacent_sentence_change: adjacent_change(&sentence_lengths),
        char_bigram_entropy: bigram_entropy(body),
        four_gram_repeat_share: four_gram_repeat_share(body),
    };

    let attention_below = rules.attention_below;
    let rewrite_below = rules.rewrite_below;
    if !allow_short && characters < rules.min_chars_for_score {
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
            "换掉其中几段的开头：从动作、声音、一句话或半截对话起笔；只有读者可能认错是谁在做、谁在说时，才补人名或「他/她」",
            quote,
            json!({"share": round4(top_share), "top": top_opener}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if sentence_list.len() >= 8 && metrics.sentence_length_cv < limits.sentence_length_cv_min {
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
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
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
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
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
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
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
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
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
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
            "把数量写进人物正在做的事，去掉重复交代，保留原文的时间、地点、数量和物件",
            quote,
            json!({"preciseNumberPer1k": metrics.precise_number_per_1k}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if (template_hits as f64) > limits.template_phrase_max {
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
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

    let spoken_quote = || {
        unique_quote(body, paragraphs.iter().copied(), |paragraph| {
            [("“", '”'), ("「", '」'), ("\"", '"')]
                .iter()
                .any(|&(open, close)| {
                    paragraph
                        .strip_prefix(open)
                        .and_then(|rest| rest.split_once(close))
                        .is_some_and(|(speech, _)| speech.ends_with(['。', '！', '？', '…', '!', '?']))
                        || ["说：", "问：", "喊：", "答：", "嘟囔："].iter().any(|cue| {
                            paragraph.split_once(*cue).is_some_and(|(_, rest)| {
                                rest.trim_start().starts_with(open)
                            })
                        })
                })
        })
    };
    if dialogue_share < limits.dialogue_share_min
        || (dialogue_paragraphs > 0 && (dialogue_particles as f64) < limits.dialogue_particle_min)
    {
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
            spoken_quote(),
            json!({"dialogueShare": round4(dialogue_share), "dialogueParticles": dialogue_particles}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if narration_paragraphs.len() >= rules.min_narration_paragraphs_for_storyboard
        && metrics.narration_single_sentence_share > limits.storyboard_narration_share_max
        && metrics.narration_avg_chars <= limits.storyboard_narration_avg_chars_max
    {
        let quote = unique_quote(body, narration_paragraphs.iter().copied(), |paragraph| {
            sentences(paragraph).len() <= 1
        });
        trigger(
            "humanity_storyboard_paragraphs",
            SEVERITY_HIGH,
            penalties.storyboard_paragraphs,
            format!(
                "叙述段 {:.0}% 都是一句一段、平均每段 {:.0} 字，成了分镜体",
                metrics.narration_single_sentence_share * 100.0,
                metrics.narration_avg_chars
            ),
            "把连续的一句一段合并成有前因后果的叙述段，只在动作转折和对话处留短段",
            quote,
            json!({
                "narrationParagraphs": narration_paragraphs.len(),
                "singleSentenceNarration": single_sentence_narration,
                "narrationSingleSentenceShare": round4(metrics.narration_single_sentence_share),
                "narrationAvgChars": round2(metrics.narration_avg_chars),
            }),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if dialogue_paragraphs == 0
        || oral_dialogue_paragraph_share < limits.oral_dialogue_paragraph_share_min
    {
        trigger(
            "humanity_oral_roughness_missing",
            SEVERITY_HIGH,
            penalties.oral_roughness_missing,
            format!(
                "{} 段对白里只有 {} 段带人物自己的口语口气（占 {:.0}%），对白分布偏书面转述",
                dialogue_paragraphs,
                oral_dialogue_paragraphs,
                oral_dialogue_paragraph_share * 100.0
            ),
            "让一部分对白带上语气词、半截话、改口或口头禅，保留吧/呢/啥/咋这类粗糙口吻；不用为了凑数量每句都加",
            spoken_quote(),
            json!({
                "dialogueParagraphs": dialogue_paragraphs,
                "oralDialogueParagraphs": oral_dialogue_paragraphs,
                "oralDialogueParagraphShare": round4(oral_dialogue_paragraph_share),
                "oralDialogueParagraphShareMin": limits.oral_dialogue_paragraph_share_min,
            }),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if (written_paraphrase_hits as f64) > limits.written_paraphrase_max {
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
            contains_any(
                sentence,
                &rules.written_paraphrase_markers.iter().map(String::as_str).collect::<Vec<_>>(),
            )
        });
        trigger(
            "humanity_written_paraphrase",
            SEVERITY_MEDIUM,
            penalties.written_paraphrase,
            format!(
                "出现 {} 处书面转述或总结腔（如「也就是说」「这意味着」「由此可见」）",
                written_paraphrase_hits
            ),
            "删掉替读者总结的书面转述，让人物直接说、直接做，把意思留在动作和对白里",
            quote,
            json!({"writtenParaphraseHits": written_paraphrase_hits}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    // Local AI-trace proxies beyond the original human-tone set: a chapter
    // written entirely in clipped one-line sentences is as machine-flat as
    // one with even long sentences, repeated sentence openers read as a
    // template, and repeated four-character loops read as a phrase machine.
    if sentence_list.len() >= 8 && metrics.short_sentence_share > limits.short_sentence_share_max
    {
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
            word_count(sentence) <= 10
        });
        trigger(
            "humanity_jagged_short_sentences",
            SEVERITY_HIGH,
            penalties.jagged_short_sentences,
            format!(
                "{}% 的句子都在 10 字以内（{} 句），整章碎成一行一顿的短句，节奏可预测",
                (metrics.short_sentence_share * 100.0).round(),
                sentence_lengths.iter().filter(|&&length| length <= 10).count()
            ),
            "把几处连续短句合并成有前因后果的长句或逗号流水句，让长句、中句、短句随场景自然错开，不要每句都断成一行",
            quote,
            json!({
                "shortSentenceShare": round4(metrics.short_sentence_share),
                "longSentenceShare": round4(metrics.long_sentence_share),
            }),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if sentence_list.len() >= 8
        && metrics.sentence_opener_top_share > limits.sentence_opener_top_share_max
    {
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
            sentence.trim().starts_with(sentence_opener_top.as_str())
        });
        trigger(
            "humanity_sentence_pattern_reuse",
            SEVERITY_MEDIUM,
            penalties.sentence_pattern_reuse,
            format!(
                "{} 句里有 {} 句都以「{}」起头（占 {:.0}%），句子骨架重复",
                sentence_list.len(),
                sentence_opener_top_count,
                sentence_opener_top,
                metrics.sentence_opener_top_share * 100.0
            ),
            "换掉其中几句的起头：从声音、半截对话、时间或物件写起；只有读者可能认错是谁在做、谁在说时，才补人名或「他/她」",
            quote,
            json!({
                "sentenceOpenerTop": sentence_opener_top,
                "sentenceOpenerTopShare": round4(metrics.sentence_opener_top_share),
            }),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if metrics.four_gram_repeat_share > limits.four_gram_repeat_share_max {
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
            sentence.chars().count() >= 12
        });
        trigger(
            "humanity_phrase_loop",
            SEVERITY_MEDIUM,
            penalties.phrase_loop,
            format!(
                "每 100 个四字片段就有 {:.1} 个重复出现，措辞在原地打转",
                metrics.four_gram_repeat_share * 100.0
            ),
            "把重复出现的短语换成具体的动作、物件或另一种说法，删掉只换了个字的重复交代",
            quote,
            json!({"fourGramRepeatShare": round4(metrics.four_gram_repeat_share)}),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    // RV-08: the remaining AI-trace proxies (burstiness and bigram entropy)
    // now deduct score and feed the same directed rewrite instead of being
    // recorded only. Threshold directions follow the labelled replay set:
    // human-written control has much higher adjacent-sentence variation, and
    // unusually high bigram entropy indicates patched, unnatural collocations.
    if sentence_list.len() >= 8
        && metrics.adjacent_sentence_change < limits.adjacent_sentence_change_min
    {
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
            word_count(sentence) >= 8
        });
        trigger(
            "humanity_adjacent_sentence_change",
            SEVERITY_MEDIUM,
            penalties.adjacent_sentence_change,
            format!(
                "相邻句长变化只有 {:.2}，句子长短过渡太顺滑，节奏像一路铺过去的",
                metrics.adjacent_sentence_change
            ),
            "在平顺的长句之间插进一两句短的反应、动作或半截话，让句子长短真的错开，而不是每句都停在同一口气",
            quote,
            json!({
                "adjacentSentenceChange": round4(metrics.adjacent_sentence_change),
                "adjacentSentenceChangeMin": limits.adjacent_sentence_change_min,
            }),
            &mut findings,
            &mut notes,
            &mut penalty,
        );
    }

    if (allow_short || characters >= rules.min_chars_for_score)
        && metrics.char_bigram_entropy > limits.char_bigram_entropy_max
    {
        let quote = unique_quote(body, sentence_list.iter().copied(), |sentence| {
            sentence.chars().count() >= 12
        });
        trigger(
            "humanity_bigram_entropy_high",
            SEVERITY_MEDIUM,
            penalties.bigram_entropy,
            format!(
                "字词搭配熵 {:.2} 偏高，措辞组合显得生硬发散",
                metrics.char_bigram_entropy
            ),
            "把生硬拼接的词换回人物平时会说的具体说法，减少名词堆叠和刻意换词，宁可朴素也要顺口",
            quote,
            json!({
                "charBigramEntropy": round4(metrics.char_bigram_entropy),
                "charBigramEntropyMax": limits.char_bigram_entropy_max,
            }),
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
    /// S2-3: whether the proxy reading is below the contract's attention line
    /// (`attention` or `risk`); a short `insufficient` chapter never is.
    pub fn is_noncompliant(&self) -> bool {
        matches!(self.status, "attention" | "risk")
    }



    /// Whether the report asks the chapter pipeline to spend its one local
    /// rewrite round.
    pub fn deserves_rewrite(&self) -> bool {
        self.status == "risk" || self.score < rules().rewrite_below
    }

    /// S2-3: strict policy rewrites any non-ok reading; balanced keeps the
    /// original risk-only trigger.
    pub fn needs_directed_rewrite(&self, quality_policy: &str) -> bool {
        if quality_policy == "strict" {
            self.is_noncompliant()
        } else {
            self.deserves_rewrite()
        }
    }

    /// S2-3: an accepted targeted rewrite must improve the proxy score without
    /// smoothing away the rough spoken edges the score rewards.
    pub fn improves_with_rough_edges(before: &HumanityReport, after: &HumanityReport) -> bool {
        Self::improves_over(before, after)
            && after.metrics.oral_marker_hits >= before.metrics.oral_marker_hits
            && after.metrics.dialogue_particles >= before.metrics.dialogue_particles
    }

    /// LIVE-CH01-06: a directed human-tone edit is kept when it does not make
    /// the proxy worse: no lower score, no new finding code, and no fewer
    /// rough spoken edges. One line edited in a chapter rarely moves the
    /// whole-chapter score, so demanding a strict score jump rejected valid
    /// dialogue rewrites (v4 e1: 62→62; 2026-12-31 arms: 0 accepted).
    pub fn does_not_worsen_with_rough_edges(before: &HumanityReport, after: &HumanityReport) -> bool {
        Self::does_not_worsen(before, after)
            && after.metrics.oral_marker_hits >= before.metrics.oral_marker_hits
            && after.metrics.dialogue_particles >= before.metrics.dialogue_particles
    }

    /// True when `after` adds no finding code the chapter did not already
    /// have, without lowering the proxy score.
    pub fn does_not_worsen(before: &HumanityReport, after: &HumanityReport) -> bool {
        if after.score < before.score {
            return false;
        }
        let before_codes = before
            .findings
            .iter()
            .filter_map(|finding| finding["code"].as_str())
            .collect::<BTreeSet<_>>();
        after.findings.iter().all(|finding| {
            finding["code"]
                .as_str()
                .is_some_and(|code| before_codes.contains(code))
        })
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

    /// The payload embedded in the chapter quality report. The quality report
    /// changes `advisory` and `policyAction` under strict policy (S2-3).
    pub fn payload(&self) -> Value {
        json!({
            "ruleVersion": self.rule_version,
            "advisory": true,
            "policyAction": "RECORD_ONLY",
            "score": self.score,
            "status": self.status,
            "metrics": self.metrics.payload(),
            "findings": self.findings,
            "notes": self.notes,
        })
    }
}

/// S2-3: the deterministic write-before style anchor and anti-AI hard
/// constraints built from the same rule contract the post-write proxy scores.
pub fn style_anchor() -> Value {
    let rules = rules();
    let limits = &rules.limits;
    json!({
        "ruleVersion": rules.rule_version,
        "purpose": "写前风格锚点与反AI腔硬约束：把这一章写成人随口讲出来的故事，不是书面报告。",
        "hardRules": [
            "写人说话，不写文档：对话和人物嘟囔带口语语气词、口头禅、半截话、改口和打断，禁止润色成工整书面句。",
            "中文可以承前省主语：连续动作或上下文明确时，不必每句都重复人名或「他/她」；只有读者可能认错是谁在做、谁在说时，才补上主语，别为了补主语把句子写僵。",
            "段末停在动作、物件或对白上，不补一句解释含义或情绪的话。",
            format!(
                "对白里自然留下人物自己的口气：一部分对话段要有语气词、口头禅、半截话、改口或打断（{}）；不必硬凑每千字固定数量，但不能整章对白都像书面转述。",
                rules.oral_markers.join("、")
            ),
            format!(
                "禁用模板句与套话：{}；以及「不是…而是…」「与其说…不如说…」。",
                rules.template_phrases.join("、")
            ),
            format!(
                "禁用书面转述和总结腔：{}。",
                rules.written_paraphrase_markers.join("、")
            ),
            "段首不要扎堆同一写法；句长和段长随场景自然错落，允许残句、半句和一口气的长句，但不要把全章写成每句都断成一行、10 字以内的碎短句。",
            format!(
                "句子长短要起伏：10 字以内的短句不超过全章 {:.0}%，也要有 35 字以上的长句；相邻句长要自然错开（变化值保持在 {:.2} 以上），同一开头不超过 {:.0}%，四字片段重复要少。",
                limits.short_sentence_share_max * 100.0,
                limits.adjacent_sentence_change_min,
                limits.sentence_opener_top_share_max * 100.0
            ),
            "叙述里尽量不用比喻；不直接写「他知道/感到/意识到」，改用动作、停顿或对白。",
            "不用冒号向读者一次交底；不用三连排比；不替读者总结因果和情绪。",
            format!(
                "不要一句一段的分镜体：叙述段单句占比不超过 {:.0}%；段落平均字数按 styleCard.targets 的 avgParagraphChars 区间执行（风格卡未给区间时保持在 {} 字以上），不要为了压低平均段长把每句都断成一行。",
                limits.storyboard_narration_share_max * 100.0,
                limits.storyboard_narration_avg_chars_max
            ),
            format!(
                "同时保持本作既有风格卡与事实：人物名、地名、数字、已有事件和字数范围不得改动；styleCard.targets 里列出的元素逐项按区间核对——avgParagraphChars（段落平均字数）、shortParagraphPct（短段占比）、dialogueParagraphPct（对话段占比）、questionPer1k（问句密度）、exclaimPer1k（感叹密度）、ellipsisPer1k（省略密度）、explainPer1k（解释密度）、similePer1k（比喻密度），冲突时以更具体、更严的区间为准；写完的内部检查低于 {} 分会定向改写并记录，不因此单独扣章。",
                rules.attention_below
            ),
        ],
        "rewriteBelow": rules.rewrite_below,
        "attentionBelow": rules.attention_below,
    })
}

/// RV-09: widen a sentence-level rewrite quote to its containing paragraph
/// when the paragraph is unique in the chapter and not too long, so a rewrite
/// can replace a whole multi-sentence passage instead of one sentence at a
/// time. Falls back to the original quote when widening is unsafe.
pub fn expand_quote_to_paragraph(body: &str, quote: &str) -> String {
    let quote = quote.trim();
    if quote.is_empty() {
        return quote.to_owned();
    }
    let paragraph = paragraphs(body).into_iter().find(|paragraph| {
        paragraph.contains(quote) && paragraph.matches(quote).count() == 1
    });
    let Some(paragraph) = paragraph else {
        return quote.to_owned();
    };
    if paragraph == quote
        || paragraph.chars().count() > 600
        || paragraph.chars().count() < quote.chars().count()
        || body.matches(paragraph).count() != 1
    {
        return quote.to_owned();
    }
    paragraph.to_owned()
}

/// RV-09: compare only the paragraphs a rewrite touched, so a local passage
/// that actually improves is not rejected because the whole-chapter average
/// stayed flat.
pub fn paragraph_edit_does_not_worsen(before_body: &str, after_body: &str) -> bool {
    let before = paragraphs(before_body);
    let after = paragraphs(after_body);
    let changed_before = before
        .iter()
        .filter(|paragraph| !after.contains(paragraph))
        .copied()
        .collect::<Vec<_>>();
    let changed_after = after
        .iter()
        .filter(|paragraph| !before.contains(paragraph))
        .copied()
        .collect::<Vec<_>>();
    if changed_before.is_empty() || changed_after.is_empty() {
        return true;
    }
    let score = |parts: &[&str]| {
        if parts.is_empty() {
            return 100_i64;
        }
        parts
            .iter()
            .map(|part| evaluate_passage(part).score)
            .sum::<i64>()
            / parts.len() as i64
    };
    score(&changed_after) + 1 >= score(&changed_before)
}

/// S2-3: names and numbers in the body that a targeted human-tone rewrite
/// must not drop or change. Protected names come from the story bible and
/// plan; number tokens are ASCII digit runs and Chinese numerals (alone when
/// two or more characters, or before a quantity unit).
pub fn protected_fact_tokens(body: &str, protected_names: &[String]) -> Vec<String> {
    let mut tokens = BTreeMap::new();
    for name in protected_names {
        let name = name.trim();
        if !name.is_empty() && body.contains(name) {
            tokens.insert(name.to_owned(), ());
        }
    }
    let rules = rules();
    let chars = body.chars().collect::<Vec<_>>();
    let mut index = 0usize;
    while index < chars.len() {
        if chars[index].is_ascii_digit() {
            let start = index;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
            tokens.insert(chars[start..index].iter().collect(), ());
        } else {
            index += 1;
        }
    }
    let numerals = "一二三四五六七八九十百千万两零";
    let units = rules.precision_units.chars().collect::<Vec<_>>();
    let mut index = 0usize;
    while index < chars.len() {
        if numerals.contains(chars[index]) {
            let start = index;
            while index < chars.len() && numerals.contains(chars[index]) {
                index += 1;
            }
            let followed_unit = chars
                .get(index)
                .is_some_and(|character| units.contains(character));
            if followed_unit || index - start >= 2 {
                let end = if followed_unit { index + 1 } else { index };
                tokens.insert(chars[start..end].iter().collect(), ());
            }
        } else {
            index += 1;
        }
    }
    tokens.into_keys().collect()
}

/// True when every protected name/number token is still present verbatim.
pub fn preserves_fact_tokens(tokens: &[String], after: &str) -> bool {
    tokens.iter().all(|token| after.contains(token.as_str()))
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

    #[test]
    fn oral_rewrite_targets_speech_when_an_earlier_label_has_quotes() {
        let label = "沈砚从修复室取出一卷标记为“待销毁”的胶片，靠近灯光看编号。";
        let speech = "“借过一下。”沈砚低声说，把餐盘挪到手边。";
        let body = format!("{label}\n\n{speech}\n\n{}", flat_machine_prose());
        let report = evaluate(&body);
        let finding = report.findings.iter()
            .find(|item| item["code"] == "humanity_oral_roughness_missing")
            .unwrap();
        assert_eq!(finding["quote"], speech);
    }

    #[test]
    fn oral_rewrite_records_a_missing_voice_without_rewriting_a_label() {
        let label = "沈砚翻过胶片，纸套标着“待销毁”，下面另有一行编号。";
        let body = format!("{label}\n\n{}", flat_machine_prose());
        let report = evaluate(&body);
        let finding = report.findings.iter()
            .find(|item| item["code"] == "humanity_oral_roughness_missing")
            .unwrap();
        assert!(finding.get("quote").and_then(Value::as_str).is_none());
    }

    #[test]
    fn ai_trace_proxies_record_metrics_and_flag_all_clipped_sentences() {
        let jagged = [
            "他推开了门。",
            "屋里黑得很。",
            "桌上压着信。",
            "信封白得扎眼。",
            "他拆开看了看。",
            "里面只有半张。",
            "字迹潦草得很。",
            "他凑近灯下看。",
            "半天没认出字。",
            "门外忽然有响动。",
            "脚步声慢慢近了。",
            "他赶紧把信收好。",
            "转身去吹灯。",
            "黑暗一下压下来。",
            "他背贴着墙站。",
            "连气都不敢喘。",
            "门闩轻轻响了一声。",
            "有人从外头推门。",
            "门缝里透进一线光。",
            "影子先探了进来。",
            "他攥紧了袖口。",
            "手心全是冷汗。",
            "那人站在门槛上。",
            "没说话也没进屋。",
            "风从后窗灌进来。",
            "吹得灯芯晃了晃。",
            "他等着那人开口。",
            "屋里静得发闷。",
            "过了好一阵子。",
            "那人才把门带上。",
        ]
        .join("\n");
        let report = evaluate(&jagged);
        let codes = report
            .findings
            .iter()
            .filter_map(|finding| finding["code"].as_str())
            .collect::<Vec<_>>();
        assert!(
            codes.contains(&"humanity_jagged_short_sentences"),
            "codes={codes:?}"
        );
        let payload = report.metrics.payload();
        assert!(payload["aiTrace"]["burstiness"]["adjacentSentenceChange"].is_number());
        assert!(payload["aiTrace"]["perplexity"]["charBigramEntropy"].is_number());
        assert!(payload["aiTrace"]["sentencePattern"]["shortSentenceShare"].is_number());
        assert!(payload["aiTrace"]["repetition"]["fourGramRepeatShare"].is_number());
        assert!(report.deserves_rewrite());

        let spoken = evaluate(&spoken_prose());
        let spoken_codes = spoken
            .findings
            .iter()
            .filter_map(|finding| finding["code"].as_str())
            .collect::<Vec<_>>();
        assert!(
            !spoken_codes.contains(&"humanity_jagged_short_sentences"),
            "spoken control flagged: {spoken_codes:?}"
        );
        assert!(spoken.metrics.payload()["aiTrace"]["perplexity"]["charBigramEntropy"].is_number());
    }

    #[test]
    fn non_degrading_guard_keeps_an_edit_that_holds_score_and_rejects_new_findings_or_roughness_loss() {
        let before = evaluate(&flat_machine_prose());
        let same = before.clone();
        assert!(
            !HumanityReport::improves_with_rough_edges(&before, &same),
            "the old strict guard rejects an unchanged whole-chapter score"
        );
        assert!(
            HumanityReport::does_not_worsen_with_rough_edges(&before, &same),
            "one edit that leaves the whole-chapter score unchanged must not be swallowed"
        );

        let mut lower_score = before.clone();
        lower_score.score -= 10;
        assert!(!HumanityReport::does_not_worsen_with_rough_edges(&before, &lower_score));

        let mut new_finding = before.clone();
        new_finding.findings.push(json!({"code":"humanity_new_problem"}));
        assert!(!HumanityReport::does_not_worsen_with_rough_edges(&before, &new_finding));

        let mut swapped_finding = before.clone();
        if let Some(first) = swapped_finding.findings.first_mut() {
            first["code"] = json!("humanity_other_problem");
            assert!(!HumanityReport::does_not_worsen_with_rough_edges(&before, &swapped_finding));
        }

        let mut voiced = before.clone();
        voiced.metrics.oral_marker_hits = 2;
        voiced.metrics.dialogue_particles = 2;
        let mut flat_voice = voiced.clone();
        flat_voice.metrics.oral_marker_hits = 1;
        assert!(!HumanityReport::does_not_worsen_with_rough_edges(&voiced, &flat_voice));

        let mut fewer_particles = voiced.clone();
        fewer_particles.metrics.dialogue_particles = 1;
        assert!(!HumanityReport::does_not_worsen_with_rough_edges(&voiced, &fewer_particles));
    }

    #[test]
    fn style_anchor_defers_paragraph_length_to_the_style_card() {
        let anchor = style_anchor();
        let rules = anchor["hardRules"]
            .as_array()
            .expect("hardRules must be an array")
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            rules.contains("按 styleCard.targets 的 avgParagraphChars 区间执行"),
            "the anchor must defer paragraph length to the chapter style card"
        );
        assert!(
            !rules.contains("平均段长保持在"),
            "the old unconditional 25-char paragraph floor must not survive alongside a 21-25 style card"
        );
        for target in [
            "avgParagraphChars",
            "shortParagraphPct",
            "dialogueParagraphPct",
            "questionPer1k",
            "exclaimPer1k",
            "ellipsisPer1k",
            "explainPer1k",
            "similePer1k",
        ] {
            assert!(rules.contains(target), "anchor must name style target {target}");
        }
    }
}
