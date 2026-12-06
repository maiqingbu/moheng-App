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
    let mut groups: Vec<Group<'_>> = Vec::new();
    for memory in memories {
        let Some(candidate) = look(memory) else {
            continue;
        };
        match groups
            .iter_mut()
            .find(|group| same_look(&group.look, &candidate))
        {
            Some(group) => {
                group.chapters.insert(memory.chapter);
                if memory.chapter > group.newest {
                    group.newest = memory.chapter;
                    group.look = candidate;
                }
            }
            None => groups.push(Group {
                look: candidate,
                chapters: [memory.chapter].into_iter().collect(),
                newest: memory.chapter,
            }),
        }
    }
    groups
        .into_iter()
        .filter(|group| {
            group
                .chapters
                .iter()
                .any(|chapter| group.chapters.contains(&(chapter + 1)))
        })
        .map(|group| group.look)
        .collect()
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
/// reach the planner or the writer. Looks and habits are compared by their
/// telling pairs, as elsewhere; other kinds need the same subject, kind and
/// wording.
fn established(memories: &[Memory]) -> Vec<bool> {
    let mut established = vec![false; memories.len()];
    let mut groups: Vec<(Look<'_>, BTreeSet<i64>, Vec<usize>)> = Vec::new();
    for (index, memory) in memories.iter().enumerate() {
        let Some(candidate) = look(memory) else {
            continue;
        };
        match groups
            .iter_mut()
            .find(|(known, _, _)| same_look(known, &candidate))
        {
            Some((_, chapters, members)) => {
                chapters.insert(memory.chapter);
                members.push(index);
            }
            None => groups.push((
                candidate,
                [memory.chapter].into_iter().collect(),
                vec![index],
            )),
        }
    }
    for (_, chapters, members) in groups {
        if chapters.len() >= 2 {
            for index in members {
                established[index] = true;
            }
        }
    }
    let mut occurrences: std::collections::BTreeMap<
        (String, String, String),
        (BTreeSet<i64>, Vec<usize>),
    > = std::collections::BTreeMap::new();
    for (index, memory) in memories.iter().enumerate() {
        if look(memory).is_some() {
            continue;
        }
        let entry = occurrences
            .entry((
                memory.subject.clone(),
                memory.kind.clone(),
                memory.detail.trim().to_string(),
            ))
            .or_default();
        entry.0.insert(memory.chapter);
        entry.1.push(index);
    }
    for (_, (chapters, members)) in occurrences {
        if chapters.len() >= 2 {
            for index in members {
                established[index] = true;
            }
        }
    }
    established
}

/// At most `limit` of `memories` for the chapter `query` describes, as
/// `{chapter, subject, kind, memoryType, detail}`, each detail once at its
/// newest: first what the people of the chapter (on stage or named in the
/// plan) fixed, then the things and places the plan brings back, then the
/// newest of the rest. An absent person's own traits never come in. Only
/// details two chapters have stated are recalled (WM-2b); relations come
/// before plain details at the same closeness (WM-2c).
pub fn recall(memories: &[Memory], query: &RecallQuery<'_>, limit: usize) -> Vec<Value> {
    let plan_pairs = crate::chapter_craft::telling_pairs(query.text);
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
    let mut seen = BTreeSet::new();
    let mut looks: Vec<Look<'_>> = Vec::new();
    let mut ranked = newest_first
        .into_iter()
        .filter(|memory| {
            seen.insert((
                memory.subject.as_str(),
                memory.kind.as_str(),
                memory.detail.as_str(),
            ))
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
            let tier = if in_chapter(&memory.subject) {
                0
            } else if a_person(&memory.subject) && PERSONAL_KINDS.contains(&memory.kind.as_str()) {
                return None;
            } else if crate::chapter_craft::telling_pairs(&format!(
                "{}{}",
                memory.subject, memory.detail
            ))
            .intersection(&plan_pairs)
            .count()
                >= RELEVANT_PAIRS
            {
                1
            } else {
                2
            };
            Some((tier, memory))
        })
        .collect::<Vec<_>>();
    // Stable, so each tier stays newest first. WM-2c: within a tier a
    // relation weighs more than a plain detail, however old it is.
    ranked.sort_by_key(|(tier, memory)| (*tier, memory_type(&memory.kind) != "RELATION"));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, memory)| {
            json!({"chapter":memory.chapter,"subject":memory.subject,"kind":memory.kind,"memoryType":memory_type(&memory.kind),"detail":memory.detail})
        })
        .collect()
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
