//! WM-1 phase 1 (owner decision 2026-11-01, WORK_MEMORY_DESIGN §3): each
//! work's long-term memory of the details its chapters fixed (habits, looks,
//! preferences, objects, places, relations), kept in the work's own
//! database and recalled by what a chapter plans rather than only by how
//! recent it is. State facts (where someone is, what they hold) stay in the
//! canon ledger, which already keeps only the current value of each. The
//! memory's table is kept by `repositories::work_memory`.

use serde_json::{json, Value};
use std::collections::BTreeSet;

/// One detail an earlier chapter fixed, as its production receipt states it.
#[derive(Debug, Clone, PartialEq)]
pub struct Memory {
    pub chapter: i64,
    pub subject: String,
    pub kind: String,
    pub detail: String,
}

/// WM-2a: one of the owner's corrections. `subject` is the person or thing
/// it holds for; none for a writing rule of the whole work.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Correction {
    pub correction_id: String,
    pub subject: Option<String>,
    pub content: String,
    pub source_decision_id: Option<String>,
    pub created_at: String,
}

impl Correction {
    /// What the planner and the writer are told of it.
    pub fn prompt_view(&self) -> Value {
        json!({"subject":self.subject,"content":self.content})
    }
}

/// What a chapter is about: who is in it, everyone the story names as a
/// person, and the plan's text.
pub struct RecallQuery<'a> {
    pub on_stage: &'a [String],
    pub people: &'a [String],
    pub text: &'a str,
}

/// Kinds that are a person's own (how they act, look and like things):
/// never recalled for a person absent from the chapter, so they cannot be
/// written onto someone else (§4, the worst error).
const PERSONAL_KINDS: [&str; 4] = ["HABIT", "APPEARANCE", "PREFERENCE", "RELATION"];
/// WM-2c: the memory type a receipt kind belongs to. The map is part of the
/// design (WORK_MEMORY_DESIGN §3.2), never a model decision. Iron rules,
/// identity facts and state values live in the story bible and the canon
/// ledger; the memory table holds lasting details and relations. Relations
/// weigh more than plain details when both are equally close to the chapter.
pub fn memory_type(kind: &str) -> &'static str {
    if kind == "RELATION" {
        "RELATION"
    } else {
        "DETAIL"
    }
}

/// How many telling character pairs a detail shares with the plan to count
/// as what the chapter brings back.
const RELEVANT_PAIRS: usize = 2;

/// How many telling pairs (beside the person's name) two looks share to be
/// the same look recorded twice.
const SAME_LOOK_PAIRS: usize = 3;
/// WM-G2: the same threshold for other details: "钥匙柄上刻着一只缺耳的猫"
/// and "钥匙柄刻着缺耳的猫" are one detail, however worded.
const SAME_DETAIL_PAIRS: usize = 3;

/// WM-G3: memories of one bucket grouped by "the same detail, however worded"
/// (WM-G2), through an index of telling pairs, so a bucket of thousands is
/// not compared pair by pair (the scale test's 3,000 chapters). Pairs every
/// group holds (a wording every record repeats) say nothing about which group
/// it is; a group matches when three shared pairs in all make it.
#[derive(Default)]
struct SameDetails {
    /// The pairs of each group's first wording.
    pairs: Vec<BTreeSet<(char, char)>>,
    /// Each wording already seen, to its group, so the same words always
    /// find their group.
    exact: std::collections::HashMap<String, usize>,
    /// Telling pair to the groups whose first wording holds it.
    index: std::collections::HashMap<(char, char), Vec<usize>>,
}

impl SameDetails {
    /// The group `memory` belongs to, and whether it is a new one.
    fn find_or_insert(&mut self, memory: &Memory, pairs: &BTreeSet<(char, char)>) -> (usize, bool) {
        if let Some(&group) = self.exact.get(memory.detail.trim()) {
            return (group, false);
        }
        let all = self.pairs.len();
        let held_by_all = |pair: &(char, char)| {
            all > 0
                && self
                    .index
                    .get(pair)
                    .is_some_and(|groups| groups.len() == all)
        };
        // Pairs held by every group are shared with all of them already.
        let universal = pairs.iter().filter(|pair| held_by_all(pair)).count();
        let needed = SAME_DETAIL_PAIRS.saturating_sub(universal);
        let group = if all == 0 {
            None
        } else if needed == 0 {
            Some(0)
        } else {
            let mut counts = std::collections::BTreeMap::<usize, usize>::new();
            for pair in pairs {
                if held_by_all(pair) {
                    continue;
                }
                for &group in self.index.get(pair).into_iter().flatten() {
                    *counts.entry(group).or_insert(0) += 1;
                }
            }
            counts
                .into_iter()
                .find(|(_, count)| *count >= needed)
                .map(|(group, _)| group)
        };
        let Some(group) = group else {
            self.pairs.push(pairs.clone());
            self.exact.insert(memory.detail.trim().to_string(), all);
            for pair in pairs {
                self.index.entry(*pair).or_default().push(all);
            }
            return (all, true);
        };
        (group, false)
    }
}

/// WM-G2: the pairs two memories of one bucket are compared by: a person's
/// look without their name in it (their name is in every look), otherwise
/// the detail's own wording.
fn compared_pairs(memory: &Memory) -> BTreeSet<(char, char)> {
    let detail = crate::chapter_craft::telling_pairs(&memory.detail);
    if SHOWN_KINDS.contains(&memory.kind.as_str()) {
        &detail - &crate::chapter_craft::telling_pairs(&memory.subject)
    } else {
        detail
    }
}

/// Kinds a person shows on the page: how they look and what they do.
const SHOWN_KINDS: [&str; 2] = ["APPEARANCE", "HABIT"];

/// A look or habit with its telling pairs beside the person's name.
type Look<'a> = (&'a Memory, BTreeSet<(char, char)>);

/// `memory` as a look, when it is a look or a habit.
fn look(memory: &Memory) -> Option<Look<'_>> {
    SHOWN_KINDS.contains(&memory.kind.as_str()).then(|| {
        let pairs = &crate::chapter_craft::telling_pairs(&memory.detail)
            - &crate::chapter_craft::telling_pairs(&memory.subject);
        (memory, pairs)
    })
}

/// Whether two looks are the same look or habit of one person recorded
/// twice, however worded.
fn same_look((one, one_pairs): &Look<'_>, (other, other_pairs): &Look<'_>) -> bool {
    one.subject == other.subject && one_pairs.intersection(other_pairs).count() >= SAME_LOOK_PAIRS
}

/// WM-G3: the memories of one subject and kind, in chapter order, so the
/// grouping below compares only within a bucket instead of every pair.
fn buckets(memories: &[Memory]) -> std::collections::BTreeMap<(&str, &str), Vec<usize>> {
    let mut buckets: std::collections::BTreeMap<(&str, &str), Vec<usize>> =
        std::collections::BTreeMap::new();
    for (index, memory) in memories.iter().enumerate() {
        // Looks and habits are one family: an appearance and the habit that
        // shows it are the same worn look.
        let kind = if look(memory).is_some() {
            "LOOK"
        } else {
            memory.kind.as_str()
        };
        buckets
            .entry((memory.subject.as_str(), kind))
            .or_default()
            .push(index);
    }
    buckets
}

/// Round 10 (real run round 10): looks and habits both the newest chapter
/// and the one before it recorded (a red mark spreading, a sleeve sliding
/// down), at their newest. The chapters keep writing them, so they are not
/// recalled as facts again; the writer is told to stop dwelling on them.
///
/// Batch 6: once a look has been worn it stays worn. Checking only the two
/// newest chapters made it bounce: the writer stopped writing the look
/// because it was worn, the next chapter no longer saw two chapters in a
/// row recording it, and it came back. A look recorded in any two
/// consecutive chapters anywhere in the book is worn from then on.
fn worn_memories(memories: &[Memory]) -> Vec<Look<'_>> {
    struct Group<'a> {
        look: Look<'a>,
        chapters: BTreeSet<i64>,
        newest: i64,
    }
    let mut worn = Vec::new();
    for indexes in buckets(memories).into_values() {
        let mut same = SameDetails::default();
        let mut groups: Vec<Group<'_>> = Vec::new();
        for index in indexes {
            let Some(candidate) = look(&memories[index]) else {
                continue;
            };
            let pairs = compared_pairs(&memories[index]);
            let (group, is_new) = same.find_or_insert(&memories[index], &pairs);
            if is_new {
                let chapter = candidate.0.chapter;
                groups.push(Group {
                    look: candidate,
                    chapters: [chapter].into_iter().collect(),
                    newest: chapter,
                });
                continue;
            }
            let group = &mut groups[group];
            group.chapters.insert(candidate.0.chapter);
            if candidate.0.chapter > group.newest {
                group.newest = candidate.0.chapter;
                group.look = candidate;
            }
        }
        worn.extend(
            groups
                .into_iter()
                .filter(|group| {
                    group
                        .chapters
                        .iter()
                        .any(|chapter| group.chapters.contains(&(chapter + 1)))
                })
                .map(|group| group.look),
        );
    }
    worn
}

/// The worn looks and habits as `subject：detail`, for the writer's
/// details to stop dwelling on.
pub fn worn(memories: &[Memory]) -> Vec<String> {
    worn_memories(memories)
        .into_iter()
        .map(|(memory, _)| format!("{}：{}", memory.subject, memory.detail))
        .collect()
}

/// WM-2b: the memories that may be recalled, one flag per input. A detail is
/// formally remembered only once two different chapters state it; a single
/// mention stays in the receipt (and in the table as staging) but does not
/// reach the planner or the writer. WM-G2: looks compare by their telling
/// pairs, and so do other details of one subject and kind now; short details
/// still need the same wording. WM-G6: the read-only memory view shows the
/// same flags, so the owner sees what is staging and what is remembered.
pub fn established(memories: &[Memory]) -> Vec<bool> {
    let mut established = vec![false; memories.len()];
    for indexes in buckets(memories).into_values() {
        let mut same = SameDetails::default();
        let mut groups: Vec<(BTreeSet<i64>, Vec<usize>)> = Vec::new();
        for index in indexes {
            let memory = &memories[index];
            let pairs = compared_pairs(memory);
            let (group, is_new) = same.find_or_insert(memory, &pairs);
            if is_new {
                groups.push((BTreeSet::new(), Vec::new()));
            }
            groups[group].0.insert(memory.chapter);
            groups[group].1.push(index);
        }
        for (chapters, members) in groups {
            if chapters.len() >= 2 {
                for index in members {
                    established[index] = true;
                }
            }
        }
    }
    established
}

/// WM-G5: what a chapter's recall keeps and what its context budget cut.
pub struct RecallSelection {
    pub items: Vec<Value>,
    /// Established details left out because the chapter's budget was full.
    pub omitted: usize,
}

/// LATER-02: a small, deterministic local vector for hybrid recall. It is
/// not a vector database and creates no table: each text is mapped to fixed
/// semantic axes plus hashed character n-grams, normalized so cosine
/// similarity can rank a memory against the chapter plan. The axes capture
/// common story domains (food/allergy, appearance, habits, objects, places,
/// relations, work, danger), so related wording without exact pairs can be
/// recalled; the hashed n-grams keep the vector sensitive to the actual text.
const VECTOR_DIM: usize = 64;
const VECTOR_AXES: usize = 8;
const VECTOR_SIMILARITY_THRESHOLD: f32 = 0.35;

const SEMANTIC_AXES: [&[&str]; VECTOR_AXES] = [
    &[
        "吃", "喝", "过敏", "食物", "饭", "菜", "饼干", "花生", "辣", "甜", "咸", "酒", "药",
    ],
    &[
        "脸", "眼", "手", "头发", "身体", "伤", "疤", "眉", "唇", "皮肤", "外套", "鞋", "瘦",
        "高", "矮",
    ],
    &[
        "习惯", "总是", "喜欢", "抽烟", "烟", "左手", "右手", "签字", "走路", "睡", "醒", "笑",
    ],
    &[
        "钥匙", "工牌", "信", "照片", "单据", "账本", "包", "笔", "纸", "手机", "门", "锁",
        "灯",
    ],
    &[
        "港", "渡轮", "登记处", "走廊", "地下", "会议", "办公室", "房间", "街", "店", "仓库",
        "销毁区",
    ],
    &[
        "朋友", "同事", "主管", "信任", "害怕", "担心", "怒", "哭", "依赖", "怀疑", "保护",
    ],
    &[
        "登记员", "见习", "主管", "保安", "队长", "警察", "身份", "工作", "值班", "证",
    ],
    &[
        "秘密", "危险", "藏", "查", "证据", "威胁", "警告", "发现", "追", "逃", "封存", "真相",
    ],
];

fn vector_hash(chars: &[char]) -> usize {
    let mut hash = 1469598103934665603u64;
    for ch in chars {
        hash ^= *ch as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    hash as usize
}

fn normalize_vector(vector: &mut [f32; VECTOR_DIM]) {
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in vector.iter_mut() {
            *value /= norm;
        }
    }
}

fn text_vector(text: &str) -> [f32; VECTOR_DIM] {
    let mut vector = [0.0f32; VECTOR_DIM];
    for (axis, words) in SEMANTIC_AXES.iter().enumerate() {
        let hits = words.iter().filter(|word| text.contains(**word)).count() as f32;
        if hits > 0.0 {
            vector[axis] = hits * 2.0;
        }
    }
    let mut previous = None;
    for ch in text.chars().filter(|ch| !ch.is_whitespace()) {
        let index = VECTOR_AXES + vector_hash(&[ch]) % (VECTOR_DIM - VECTOR_AXES);
        vector[index] += 0.25;
        if let Some(previous) = previous {
            let index = VECTOR_AXES + vector_hash(&[previous, ch]) % (VECTOR_DIM - VECTOR_AXES);
            vector[index] += 1.0;
        }
        previous = Some(ch);
    }
    normalize_vector(&mut vector);
    vector
}

fn cosine_similarity(left: &[f32; VECTOR_DIM], right: &[f32; VECTOR_DIM]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

/// LATER-02: the local vector similarity between two author texts. Exposed
/// for tests and for documenting the deterministic threshold; never stored
/// as authority.
pub fn local_vector_similarity(left: &str, right: &str) -> f32 {
    cosine_similarity(&text_vector(left), &text_vector(right))
}

/// At most `limit` of `memories` for the chapter `query` describes, as
/// `{chapter, subject, kind, memoryType, detail}`, each detail once at its
/// newest: first what the people of the chapter (on stage or named in the
/// plan) fixed, then the things and places the plan brings back, then the
/// newest of the rest. An absent person's own traits never come in. Only
/// details two chapters have stated are recalled (WM-2b); relations come
/// before plain details at the same closeness (WM-2c).
pub fn recall(memories: &[Memory], query: &RecallQuery<'_>, limit: usize) -> Vec<Value> {
    recall_within(memories, query, limit, usize::MAX).items
}

/// WM-G5 (WORK_MEMORY_DESIGN §3.5): `recall` bounded by what the chapter's
/// context can take, in characters of subject and detail, not only by a
/// count; what does not fit is counted in `omitted` instead of silently
/// dropped. A long detail can be skipped while shorter ones still fit.
pub fn recall_within(
    memories: &[Memory],
    query: &RecallQuery<'_>,
    limit: usize,
    max_chars: usize,
) -> RecallSelection {
    let plan_pairs = crate::chapter_craft::telling_pairs(query.text);
    let query_vector = text_vector(query.text);
    let query_has_vector = query_vector.iter().any(|value| *value > 0.0);
    let query_axis_words = SEMANTIC_AXES
        .iter()
        .enumerate()
        .filter(|(axis, _)| query_vector[*axis] > 0.0)
        .flat_map(|(_, words)| words.iter().copied())
        .collect::<Vec<_>>();
    let in_chapter = |subject: &str| {
        query
            .on_stage
            .iter()
            .any(|name| subject == name || subject.contains(name.as_str()))
            || (!subject.is_empty() && query.text.contains(subject))
    };
    let a_person = |subject: &str| {
        query.people.iter().any(|name| {
            !name.is_empty() && (subject.contains(name.as_str()) || name.contains(subject))
        })
    };
    let established = established(memories);
    let mut newest_first = memories
        .iter()
        .zip(&established)
        .filter(|(_, established)| **established)
        .map(|(memory, _)| memory)
        .collect::<Vec<_>>();
    newest_first.sort_by_key(|memory| std::cmp::Reverse(memory.chapter));
    // Real run round 9: a look recorded again each chapter (a ribbon on a
    // finger, bleeding) was recalled as many facts and written every chapter;
    // a look like a newer one of the same person is left out, and a worn one
    // is left out altogether.
    let worn = worn_memories(memories);
    let mut kept: std::collections::HashMap<(&str, &str), SameDetails> =
        std::collections::HashMap::new();
    let mut looks: Vec<Look<'_>> = Vec::new();
    let mut ranked = newest_first
        .into_iter()
        .filter(|memory| {
            // WM-G2: a detail restated in other words is the same detail,
            // so it is recalled once at its newest; WM-G3: the grouping runs
            // through the pair index instead of every kept memory.
            let same = kept
                .entry((memory.subject.as_str(), memory.kind.as_str()))
                .or_default();
            same.find_or_insert(memory, &compared_pairs(memory)).1
        })
        .filter(|memory| {
            let Some(look) = look(memory) else {
                return true;
            };
            let known = worn
                .iter()
                .chain(&looks)
                .any(|other| same_look(other, &look));
            if !known {
                looks.push(look);
            }
            !known
        })
        .filter_map(|memory| {
            let combined = format!("{}{}", memory.subject, memory.detail);
            let lexical = crate::chapter_craft::telling_pairs(&combined)
                .intersection(&plan_pairs)
                .count();
            let vector = query_has_vector
                && query_axis_words.iter().any(|word| combined.contains(*word))
                && cosine_similarity(&query_vector, &text_vector(&combined))
                    >= VECTOR_SIMILARITY_THRESHOLD;
            let relevant = lexical >= RELEVANT_PAIRS || vector;
            let tier = if in_chapter(&memory.subject) {
                0
            } else if a_person(&memory.subject) && PERSONAL_KINDS.contains(&memory.kind.as_str()) {
                return None;
            } else if relevant {
                1
            } else {
                2
            };
            // Only a detail the plan genuinely names (two telling pairs or
            // more) is promoted above newer ones; a single shared axis word
            // stays a weak signal and keeps the newest-first order.
            let named = lexical >= RELEVANT_PAIRS;
            let strength = if named { lexical } else { 0 };
            Some((tier, named, strength, memory))
        })
        .collect::<Vec<_>>();
    // Stable, so each tier stays newest first. A detail the plan brings back
    // comes before other details of the same tier, and the more strongly the
    // plan points at it the earlier it comes, so an old detail of a person on
    // stage is not crowded out by newer or weakly related ones at 2000万字
    // scale. WM-2c: at the same closeness a relation weighs more than a plain
    // detail.
    ranked.sort_by_key(|(tier, named, strength, memory)| {
        (
            *tier,
            !*named,
            std::cmp::Reverse(*strength),
            memory_type(&memory.kind) != "RELATION",
        )
    });
    let mut selected = Vec::new();
    let mut used = 0usize;
    let mut omitted = 0usize;
    for (_, _, _, memory) in ranked {
        if selected.len() >= limit {
            omitted += 1;
            continue;
        }
        let size = memory.subject.chars().count() + memory.detail.chars().count();
        if size > max_chars.saturating_sub(used) {
            omitted += 1;
            continue;
        }
        used += size;
        selected.push(
            json!({"chapter":memory.chapter,"subject":memory.subject,"kind":memory.kind,"memoryType":memory_type(&memory.kind),"detail":memory.detail}),
        );
    }
    RecallSelection {
        items: selected,
        omitted,
    }
}

/// WM-2d: one recorded event as the story timeline reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkEvent {
    pub chapter: i64,
    pub ordinal: i64,
    pub event_id: String,
    pub event_type: String,
    pub story_time: Option<String>,
    pub subject: String,
    pub outcome: String,
}

/// WM-2d: the latest `limit` recorded events in story order, plus any older
/// event the chapter's plan or stage direction names (at least two telling
/// pairs with `focus`). The planner reads it to keep an event that already
/// happened from being planned as new. The duplicate-event check itself is
/// still deferred; this is its evidence.
pub fn timeline(events: &[WorkEvent], limit: usize, focus: &str) -> Vec<Value> {
    if events.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut ordered = events.to_vec();
    ordered.sort_by(|left, right| {
        left.chapter
            .cmp(&right.chapter)
            .then(left.ordinal.cmp(&right.ordinal))
            .then(left.event_id.cmp(&right.event_id))
    });
    let mut chosen: BTreeSet<usize> =
        (ordered.len().saturating_sub(limit)..ordered.len()).collect();
    let focus_pairs = crate::chapter_craft::telling_pairs(focus);
    if !focus_pairs.is_empty() {
        for (index, event) in ordered.iter().enumerate() {
            let pairs =
                crate::chapter_craft::telling_pairs(&format!("{}{}", event.subject, event.outcome));
            if pairs.intersection(&focus_pairs).count() >= RELEVANT_PAIRS {
                chosen.insert(index);
            }
        }
    }
    chosen
        .into_iter()
        .map(|index| {
            let event = &ordered[index];
            json!({
                "chapterNo": event.chapter,
                "eventType": event.event_type,
                "subject": event.subject,
                "storyTime": event.story_time,
                "outcome": event.outcome
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(chapter: i64, kind: &str, detail: &str) -> Memory {
        Memory {
            chapter,
            subject: "沈砚".into(),
            kind: kind.into(),
            detail: detail.into(),
        }
    }

    #[test]
    fn wm_g5_a_chapter_budget_cuts_the_rest_of_the_recall() {
        let on_stage = ["沈砚".to_string()];
        let query = RecallQuery {
            on_stage: &on_stage,
            people: &on_stage,
            text: "",
        };
        let memories = [
            memory(1, "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
            memory(3, "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
            memory(2, "OBJECT", "烟盒里压着半张车票"),
            memory(4, "OBJECT", "烟盒里压着半张车票"),
            memory(5, "OBJECT", "茶碗底有一道裂纹"),
            memory(6, "OBJECT", "茶碗底有一道裂纹"),
            memory(7, "OBJECT", "袖口内侧缝着一枚铜钱"),
            memory(8, "OBJECT", "袖口内侧缝着一枚铜钱"),
        ];
        let all = recall_within(&memories, &query, 40, usize::MAX);
        assert_eq!((all.items.len(), all.omitted), (4, 0));
        // Room for one detail only: the newest comes in, the rest are counted.
        let bounded = recall_within(&memories, &query, 40, 20);
        assert_eq!(bounded.items.len(), 1);
        assert_eq!(bounded.items[0]["chapter"], 8);
        assert_eq!(bounded.omitted, 3);
        // Even the first detail must fit. All four are counted as omitted.
        let tight = recall_within(&memories, &query, 40, 1);
        assert!(tight.items.is_empty());
        assert_eq!(tight.omitted, 4);
    }

    #[test]
    fn wm_g2_a_reworded_detail_seen_in_two_chapters_is_established() {
        let on_stage = ["沈砚".to_string()];
        let query = RecallQuery {
            on_stage: &on_stage,
            people: &on_stage,
            text: "",
        };
        let memories = [
            memory(1, "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
            memory(4, "OBJECT", "钥匙柄刻着缺耳猫"),
        ];
        let recalled = recall(&memories, &query, 40);
        assert_eq!(recalled.len(), 1);
        assert_eq!(recalled[0]["chapter"], 4);
    }

    #[test]
    fn wm_g3_different_habits_of_one_person_are_not_merged() {
        let on_stage = ["沈砚".to_string()];
        let query = RecallQuery {
            on_stage: &on_stage,
            people: &on_stage,
            text: "",
        };
        let memories = [
            memory(1, "HABIT", "习惯把手机扣在桌上"),
            memory(3, "HABIT", "习惯把手机扣在桌上"),
            memory(4, "HABIT", "习惯把铅笔别在耳后"),
            memory(6, "HABIT", "进门先看表"),
        ];
        let recalled = recall(&memories, &query, 40);
        assert_eq!(recalled.len(), 1);
        assert_eq!(recalled[0]["detail"], "习惯把手机扣在桌上");
    }

    #[test]
    fn round90_a_state_recorded_every_chapter_is_recalled_once_at_its_newest() {
        // Batch 6: this tests dedupe, not wear. Records in chapters 4 and 5
        // would now be worn (two chapters in a row), so they sit two apart.
        let memories = [
            memory(
                3,
                "APPEARANCE",
                "左小指缠着七圈蓝丝带，根部有一道细而深的新痕",
            ),
            memory(5, "APPEARANCE", "左手小指缠着蓝丝带，旧痕被辣油染成暗红色"),
            memory(7, "APPEARANCE", "左手小指缠着蓝丝带，末端洇出暗红血迹"),
            memory(1, "APPEARANCE", "戴眼镜，镜片会被蒸汽糊住"),
            memory(3, "APPEARANCE", "戴眼镜，镜片会被蒸汽糊住"),
            memory(1, "HABIT", "习惯把帆布包挂在椅背"),
            memory(3, "HABIT", "习惯把帆布包挂在椅背"),
            memory(1, "HABIT", "习惯把铅笔别在耳后"),
            memory(3, "HABIT", "习惯把铅笔别在耳后"),
        ];
        let on_stage = ["沈砚".to_string()];
        let query = RecallQuery {
            on_stage: &on_stage,
            people: &on_stage,
            text: "",
        };
        let recalled = recall(&memories, &query, 40)
            .into_iter()
            .map(|item| item["detail"].as_str().unwrap().to_string())
            .collect::<Vec<_>>();
        assert_eq!(
            recalled,
            [
                "左手小指缠着蓝丝带，末端洇出暗红血迹",
                "戴眼镜，镜片会被蒸汽糊住",
                "习惯把帆布包挂在椅背",
                "习惯把铅笔别在耳后"
            ]
        );
    }

    #[test]
    fn round100_a_trait_written_in_both_latest_chapters_is_worn_not_recalled() {
        // Real run round 10: the red marks and the sleeve sliding down were
        // recorded every chapter, recalled every chapter, and written five
        // times in a chapter.
        let memories = [
            memory(7, "APPEARANCE", "左手腕内侧有第五道红痕，颜色比前四道深"),
            memory(8, "APPEARANCE", "左手腕有第六道红痕，蔓延至肘弯上方"),
            memory(7, "APPEARANCE", "袖口会自然下滑露出手腕"),
            memory(8, "HABIT", "袖口常滑下去露出手腕"),
            memory(8, "HABIT", "习惯把手机扣在桌上"),
            memory(3, "HABIT", "习惯把手机扣在桌上"),
            memory(1, "APPEARANCE", "戴眼镜，镜片会被蒸汽糊住"),
            memory(3, "APPEARANCE", "戴眼镜，镜片会被蒸汽糊住"),
        ];
        let on_stage = ["沈砚".to_string()];
        let query = RecallQuery {
            on_stage: &on_stage,
            people: &on_stage,
            text: "",
        };
        let recalled = recall(&memories, &query, 40)
            .into_iter()
            .map(|item| item["detail"].as_str().unwrap().to_string())
            .collect::<Vec<_>>();
        assert_eq!(recalled, ["习惯把手机扣在桌上", "戴眼镜，镜片会被蒸汽糊住"]);
        assert_eq!(
            worn(&memories),
            [
                "沈砚：左手腕有第六道红痕，蔓延至肘弯上方",
                "沈砚：袖口常滑下去露出手腕"
            ]
        );
    }

    #[test]
    fn batch6_a_look_worn_once_stays_worn_after_the_writer_stops() {
        // Batch 6: chapters 3 and 4 both wrote it; the writer then stopped,
        // so chapters 5 and 6 did not. It stays worn instead of bouncing
        // back into the recall list.
        let memories = [
            memory(3, "HABIT", "习惯把帆布包挂在椅背"),
            memory(4, "HABIT", "习惯把帆布包挂在椅背"),
            memory(5, "HABIT", "习惯把铅笔别在耳后"),
            memory(6, "HABIT", "习惯把铅笔别在耳后"),
        ];
        let on_stage = ["沈砚".to_string()];
        let query = RecallQuery {
            on_stage: &on_stage,
            people: &on_stage,
            text: "",
        };
        let recalled = recall(&memories, &query, 40)
            .into_iter()
            .map(|item| item["detail"].as_str().unwrap().to_string())
            .collect::<Vec<_>>();
        assert!(!recalled.contains(&"习惯把帆布包挂在椅背".to_string()));
        assert!(worn(&memories)
            .iter()
            .any(|detail| detail.contains("帆布包")));
    }

    #[test]
    fn batch6_a_look_recorded_two_chapters_apart_is_not_worn() {
        let memories = [
            memory(3, "HABIT", "习惯把帆布包挂在椅背"),
            memory(5, "HABIT", "习惯把帆布包挂在椅背"),
        ];
        assert!(!worn(&memories)
            .iter()
            .any(|detail| detail.contains("帆布包")));
    }

    #[test]
    fn wm2b_a_detail_seen_in_one_chapter_is_not_recalled_until_a_second_names_it() {
        let on_stage = ["沈砚".to_string()];
        let query = RecallQuery {
            on_stage: &on_stage,
            people: &on_stage,
            text: "",
        };
        let once = [memory(1, "OBJECT", "钥匙柄上刻着一只缺耳的猫")];
        assert!(recall(&once, &query, 40).is_empty());
        let twice = [
            memory(1, "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
            memory(3, "OBJECT", "钥匙柄上刻着一只缺耳的猫"),
        ];
        let recalled = recall(&twice, &query, 40);
        assert_eq!(recalled.len(), 1);
        assert_eq!(recalled[0]["chapter"], 3);
    }

    #[test]
    fn wm2c_a_relation_weighs_more_than_a_detail_of_the_same_closeness() {
        let on_stage = ["沈砚".to_string()];
        let query = RecallQuery {
            on_stage: &on_stage,
            people: &on_stage,
            text: "",
        };
        let memories = [
            memory(1, "RELATION", "林薇信任沈砚"),
            memory(6, "RELATION", "林薇信任沈砚"),
            memory(9, "HABIT", "进门先看表"),
            memory(11, "HABIT", "进门先看表"),
        ];
        let recalled = recall(&memories, &query, 40);
        assert_eq!(recalled[0]["detail"], "林薇信任沈砚");
        assert_eq!(recalled[0]["memoryType"], "RELATION");
        assert_eq!(recalled[1]["detail"], "进门先看表");
        assert_eq!(recalled[1]["memoryType"], "DETAIL");
    }

    #[test]
    fn wm2d_the_timeline_is_in_story_order_and_keeps_an_older_named_event() {
        let events = [
            WorkEvent {
                chapter: 1,
                ordinal: 0,
                event_id: "event:one".into(),
                event_type: "LOSS".into(),
                story_time: Some("1998-07-12".into()),
                subject: "沈砚".into(),
                outcome: "沈砚的调职文件被人取走".into(),
            },
            WorkEvent {
                chapter: 2,
                ordinal: 0,
                event_id: "event:two".into(),
                event_type: "REVEAL".into(),
                story_time: None,
                subject: "林薇".into(),
                outcome: "林薇承认自己改过档案".into(),
            },
            WorkEvent {
                chapter: 3,
                ordinal: 0,
                event_id: "event:three".into(),
                event_type: "GAIN".into(),
                story_time: None,
                subject: "沈砚".into(),
                outcome: "沈砚拿到一把铜钥匙".into(),
            },
        ];
        let latest = timeline(&events, 1, "");
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[0]["chapterNo"], 3);
        assert_eq!(latest[0]["eventType"], "GAIN");
        let named = timeline(&events, 1, "沈砚要查那份调职文件被谁取走");
        assert_eq!(named.len(), 2);
        assert_eq!(named[0]["chapterNo"], 1);
        assert_eq!(named[1]["chapterNo"], 3);
    }
}
