//! Owner decision 2026-11-27 (H00 harness: HFR-002/003/004/007, NFR-03): the
//! project assistant plans its own queries over the registered read
//! capabilities, may query once more when a result comes back empty, and
//! answers only from what those queries returned, each sentence naming the
//! records it rests on. The model never writes SQL or calls anything outside
//! the planner menu; the system checks every step and every citation.

use crate::harness::SupportStatus;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const PLAN_ASSISTANT_QUERY: &str = "PLAN_ASSISTANT_QUERY";
pub const COMPOSE_ASSISTANT_ANSWER: &str = "COMPOSE_ASSISTANT_ANSWER";
pub const CHECK_ASSISTANT_ANSWER: &str = "CHECK_ASSISTANT_ANSWER";

/// The most steps the first plan may hold.
pub const MAX_PLANNED_STEPS: usize = 5;
/// The most steps one follow-up round may add.
pub const MAX_FOLLOW_UP_STEPS: usize = 2;
/// How much of one result the composer reads. Prose search returns several
/// chapter excerpts, and cutting them too early can hide the one passage that
/// answers the question.
pub const RESULT_PROMPT_CHARS: usize = 4_000;

/// One capability the planner may choose: what it answers, the inputs the
/// repository adapter reads for it, and the ones it cannot run without.
pub struct MenuItem {
    pub capability_id: &'static str,
    pub answers: &'static str,
    pub inputs: &'static [&'static str],
    pub required: &'static [&'static str],
}

const fn item(
    capability_id: &'static str,
    answers: &'static str,
    inputs: &'static [&'static str],
    required: &'static [&'static str],
) -> MenuItem {
    MenuItem {
        capability_id,
        answers,
        inputs,
        required,
    }
}

/// The story-facing part of the read-only registry, with each item's inputs
/// as `RepositoryReadAdapter` reads them.
pub const PLANNER_MENU: &[MenuItem] = &[
    item(
        "query_canon",
        "established facts about the named characters, places or items",
        &["entityIds"],
        &[],
    ),
    item(
        "query_story_premise",
        "the work's premise: who the protagonist is, what they want, the central mechanism, the antagonist and the promised ending",
        &[],
        &[],
    ),
    item(
        "query_relations",
        "current relationships between the named characters",
        &["entityIds"],
        &[],
    ),
    item(
        "query_knowledge",
        "what the named characters know, believe or do not know",
        &["entityIds"],
        &["entityIds"],
    ),
    item(
        "query_events",
        "the events written in one chapter",
        &["chapterId"],
        &["chapterId"],
    ),
    item(
        "query_evidence",
        "the prose passages behind the given record ids",
        &["references"],
        &["references"],
    ),
    item(
        "search_project_text",
        "verbatim passages from the written chapters that contain the search words; use the most specific words from the question",
        &["query"],
        &["query"],
    ),
    item(
        "query_obligations",
        "open plot obligations (promises the story still has to keep)",
        &["entityIds", "references"],
        &[],
    ),
    item(
        "query_foreshadows",
        "foreshadowing planted and not yet paid off",
        &["chapterId", "references"],
        &[],
    ),
    item("query_mysteries", "open mysteries", &["references"], &[]),
    item(
        "query_task_states",
        "progress of the work's planned tasks",
        &[],
        &[],
    ),
    item(
        "query_volume_progress",
        "how far one volume has come",
        &["volumeId"],
        &["volumeId"],
    ),
    item(
        "query_plan_route",
        "the volume route and its stages",
        &["volumeId"],
        &["volumeId"],
    ),
    item(
        "diagnose_planning_constraints",
        "why the volume plan constrains what comes next",
        &["volumeId"],
        &["volumeId"],
    ),
    item(
        "diagnose_knowledge_event",
        "whether what a character knows is backed by a written event",
        &["entityIds", "references"],
        &["entityIds"],
    ),
    item(
        "diagnose_canon_evidence",
        "whether the given facts are backed by prose",
        &["references"],
        &["references"],
    ),
    item(
        "query_project_meta",
        "the work's goals and contracts",
        &[],
        &[],
    ),
    item(
        "query_work_memory",
        "what this work remembers: established details about people, places and objects, details seen only once, and worn-out descriptions no longer recalled",
        &[],
        &[],
    ),
];

/// The ids the planner may name: the work's entities, chapters and volumes.
#[derive(Debug, Clone, Default)]
pub struct Directory {
    pub entities: Vec<(String, String, String)>,
    pub chapters: Vec<(String, i64, String, String)>,
}

impl Directory {
    pub fn prompt_view(&self) -> Value {
        json!({
            "entities": self.entities.iter().map(|(id, name, kind)| json!({"id":id,"name":name,"type":kind})).collect::<Vec<_>>(),
            "chapters": self.chapters.iter().map(|(id, number, title, volume)| json!({"id":id,"number":number,"title":title,"volumeId":volume})).collect::<Vec<_>>(),
        })
    }

    /// The part the planner is shown: entities named in the question first,
    /// then the newest, at most `entities` of them, and the latest `chapters`.
    pub fn for_question(&self, question: &str, entities: usize, chapters: usize) -> Directory {
        let (named, rest): (Vec<_>, Vec<_>) = self
            .entities
            .iter()
            .cloned()
            .partition(|(_, name, _)| !name.is_empty() && question.contains(name.as_str()));
        Directory {
            entities: named.into_iter().chain(rest).take(entities).collect(),
            chapters: self.chapters.iter().take(chapters).cloned().collect(),
        }
    }

    fn knows(&self, key: &str, id: &str) -> bool {
        match key {
            "entityIds" => self.entities.iter().any(|(known, ..)| known == id),
            "chapterId" => self.chapters.iter().any(|(known, ..)| known == id),
            "volumeId" => self.chapters.iter().any(|(.., volume)| volume == id),
            // Record ids come from earlier results; the repository bounds them.
            _ => true,
        }
    }
}

/// The planner menu as the model sees it.
pub fn menu_prompt_view() -> Vec<Value> {
    PLANNER_MENU
        .iter()
        .map(|item| json!({"capabilityId":item.capability_id,"answers":item.answers,"inputs":item.inputs,"required":item.required}))
        .collect()
}

/// One checked step of a plan the model proposed.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedCall {
    pub capability_id: String,
    pub input: Value,
}

/// The steps of a planner reply `{"steps":[{"capabilityId","input"}]}` the
/// system accepts: on the menu, at most `limit`, inputs only of the keys the
/// capability takes and ids the directory knows, each step once. Err when
/// nothing usable is left.
pub fn checked_plan(
    reply: &Value,
    directory: &Directory,
    limit: usize,
) -> Result<Vec<PlannedCall>, String> {
    let mut seen = BTreeSet::new();
    let mut calls = Vec::new();
    for step in reply["steps"].as_array().into_iter().flatten() {
        let Some(id) = step["capabilityId"].as_str() else {
            continue;
        };
        let Some(item) = PLANNER_MENU.iter().find(|item| item.capability_id == id) else {
            continue;
        };
        let mut input = serde_json::Map::new();
        for key in item.inputs {
            let value = &step["input"][*key];
            let list = matches!(*key, "entityIds" | "references");
            let accepted = match value {
                Value::String(single) if !list && directory.knows(key, single) => {
                    Some(json!(single))
                }
                Value::Array(items) if list => {
                    let ids = items
                        .iter()
                        .filter_map(Value::as_str)
                        .filter(|item| directory.knows(key, item))
                        .take(20)
                        .collect::<Vec<_>>();
                    (!ids.is_empty()).then(|| json!(ids))
                }
                _ => None,
            };
            if let Some(accepted) = accepted {
                input.insert((*key).into(), accepted);
            }
        }
        // A capability left without an id it cannot run without is dropped.
        if item.required.iter().any(|key| !input.contains_key(*key)) {
            continue;
        }
        let input = Value::Object(input);
        if seen.insert((id.to_string(), input.to_string())) {
            calls.push(PlannedCall {
                capability_id: id.into(),
                input,
            });
        }
        if calls.len() == limit {
            break;
        }
    }
    if calls.is_empty() {
        Err("ASSISTANT_PLAN_EMPTY".into())
    } else {
        Ok(calls)
    }
}

/// One sentence of the answer and the records it rests on.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct AnswerSentence {
    pub text: String,
    pub sources: Vec<String>,
    pub inferred: bool,
}

/// LATER-03: without a configured model, answer a memory question from the
/// returned work-memory records themselves, citing the query call.
pub fn memory_answer_from_result(
    result: &Value,
    call_id: &str,
) -> Option<(Vec<AnswerSentence>, SupportStatus)> {
    let memories = result.get("memories")?.as_array()?;
    if memories.is_empty() {
        return None;
    }
    let total = result
        .get("total")
        .and_then(Value::as_u64)
        .unwrap_or(memories.len() as u64);
    let label = |item: &Value| -> Option<String> {
        let detail = item.get("detail")?.as_str()?.trim();
        if detail.is_empty() {
            return None;
        }
        let subject = item
            .get("subject")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let chapter = item.get("chapter").and_then(Value::as_i64);
        Some(match (subject.is_empty(), chapter) {
            (false, Some(chapter)) => format!("{subject}（第{chapter}章）：{detail}"),
            (false, None) => format!("{subject}：{detail}"),
            (true, Some(chapter)) => format!("第{chapter}章：{detail}"),
            (true, None) => detail.to_string(),
        })
    };
    let established = memories
        .iter()
        .filter(|item| item.get("established").and_then(Value::as_bool) == Some(true))
        .filter_map(label)
        .take(5)
        .collect::<Vec<_>>();
    let staging = memories
        .iter()
        .filter(|item| item.get("established").and_then(Value::as_bool) != Some(true))
        .filter_map(label)
        .take(5)
        .collect::<Vec<_>>();
    let source = vec![call_id.to_string()];
    let mut sentences = Vec::new();
    if !established.is_empty() {
        sentences.push(AnswerSentence {
            text: format!("作品记忆里已经正式记住的内容有：{}。", established.join("；")),
            sources: source.clone(),
            inferred: false,
        });
    } else if !staging.is_empty() {
        sentences.push(AnswerSentence {
            text: format!("作品记忆里目前只有出现过一次的细节：{}。", staging.join("；")),
            sources: source.clone(),
            inferred: false,
        });
    }
    let shown = established.len() + staging.len();
    if total > shown as u64 && !sentences.is_empty() {
        sentences.push(AnswerSentence {
            text: format!("作品记忆目前共有 {total} 条记录，先列出其中 {shown} 条。"),
            sources: source,
            inferred: false,
        });
    }
    (!sentences.is_empty()).then_some((sentences, SupportStatus::SUPPORTED))
}

/// The sentences of a composer reply `{"sentences":[{"text","sources","inferred"}]}`
/// that cite at least one record the queries returned, with only those
/// citations, and the support the whole answer has: none kept is
/// INSUFFICIENT, a conflict a diagnosis reported is CONFLICTING, any
/// inference is INFERRED, else SUPPORTED.
pub fn grounded_answer(
    reply: &Value,
    available: &BTreeSet<String>,
    verification: &Value,
    conflicting: bool,
) -> (Vec<AnswerSentence>, SupportStatus) {
    let mut decisions = std::collections::BTreeMap::new();
    for review in verification["decisions"].as_array().into_iter().flatten() {
        if let Some(index) = review["index"].as_u64() {
            let decision = review["support"].as_str().unwrap_or("UNSUPPORTED");
            decisions
                .entry(index)
                .and_modify(|previous| *previous = "UNSUPPORTED")
                .or_insert(decision);
        }
    }
    let sentences = reply["sentences"]
        .as_array()
        .into_iter()
        .flatten()
        .take(6)
        .enumerate()
        .filter_map(|(index, sentence)| {
            let support = decisions.get(&(index as u64)).copied()?;
            if !matches!(support, "SUPPORTED" | "INFERRED") {
                return None;
            }
            let text = sentence["text"].as_str()?.trim();
            let sources = sentence["sources"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|source| available.contains(*source))
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>();
            (!text.is_empty() && !sources.is_empty()).then(|| AnswerSentence {
                text: text.into(),
                sources,
                inferred: support == "INFERRED" || sentence["inferred"].as_bool().unwrap_or(false),
            })
        })
        .collect::<Vec<_>>();
    let status = if sentences.is_empty() {
        SupportStatus::INSUFFICIENT
    } else if conflicting {
        SupportStatus::CONFLICTING
    } else if sentences.iter().any(|sentence| sentence.inferred) {
        SupportStatus::INFERRED
    } else {
        SupportStatus::SUPPORTED
    };
    (sentences, status)
}

/// A result cut to what the composer reads, said to be cut when it is.
pub fn result_prompt_view(
    call_id: &str,
    capability_id: &str,
    result: &Value,
    source_refs: &[String],
    truncated: bool,
) -> Value {
    let text = result.to_string();
    let cut = text.chars().count() > RESULT_PROMPT_CHARS;
    let shown = if cut {
        text.chars().take(RESULT_PROMPT_CHARS).collect::<String>()
    } else {
        text
    };
    let visible_sources = source_refs
        .iter()
        .filter(|source| {
            !cut || serde_json::to_string(source).is_ok_and(|encoded| shown.contains(&encoded))
        })
        .collect::<Vec<_>>();
    json!({
        "callId":call_id,"capabilityId":capability_id,"sourceRefs":visible_sources,
        "result":shown,"partial":cut || truncated
    })
}

/// Whether a result holds nothing: the trigger for one follow-up round.
pub fn is_empty_result(result: &Value) -> bool {
    match result {
        Value::Null => true,
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => {
            map.is_empty() || map.get("status").and_then(Value::as_str) == Some("INSUFFICIENT_DATA")
        }
        _ => false,
    }
}

/// Batch 25: a question about who someone is, what they want or what the work
/// promises must consult the premise. The model plan alone sometimes answers
/// a nearby relationship instead of the premise, so the step is added when
/// missing.
pub fn ensure_question_coverage(question: &str, planned: Vec<PlannedCall>) -> Vec<PlannedCall> {
    let asks_premise = [
        "在找",
        "找谁",
        "寻找",
        "是谁",
        "什么人",
        "想要",
        "目标",
        "愿望",
        "承诺",
        "故事讲",
        "设定",
    ]
    .iter()
    .any(|term| question.contains(term));
    let mut covered = Vec::new();
    if asks_premise
        && !planned
            .iter()
            .any(|call| call.capability_id == "query_story_premise")
    {
        covered.push(PlannedCall {
            capability_id: "query_story_premise".into(),
            input: json!({}),
        });
    }
    covered.extend(planned);
    // A condition that only exists in prose ("which hand went wrong") cannot be
    // found when the search words are abstract; search the body part itself.
    let body_nouns = [
        "手", "指", "掌", "腕", "臂", "耳", "眼", "肩", "背", "腰", "腿", "脚", "头", "颈", "牙",
        "鼻",
    ];
    let asks_body_condition = [
        "出问题",
        "出了问题",
        "不对劲",
        "不对",
        "异常",
        "不舒服",
        "受伤",
        "失灵",
        "怎么了",
        "毛病",
    ]
    .iter()
    .any(|term| question.contains(term));
    if asks_body_condition {
        if let Some(noun) = body_nouns
            .iter()
            .copied()
            .find(|noun| question.contains(*noun))
        {
            let already_searched = covered.iter().any(|call| {
                call.capability_id == "search_project_text"
                    && call
                        .input
                        .get("query")
                        .and_then(Value::as_str)
                        .is_some_and(|query| query.contains(noun))
            });
            if !already_searched {
                covered.push(PlannedCall {
                    capability_id: "search_project_text".into(),
                    input: json!({"query": noun}),
                });
            }
        }
    }
    covered.truncate(6);
    covered
}

/// The steps the configured model plans for `question` over the planner
/// menu, checked; `earlier` holds the results of a first round when this
/// is the follow-up round.
pub fn plan_with_model_in_session(
    session: &crate::assistant_intent::AssistantModelSession<'_>,
    question: &str,
    directory: &Directory,
    earlier: Option<&[Value]>,
) -> Result<Vec<PlannedCall>, String> {
    plan_with_model_using(question, directory, earlier, session.now(), |key, input| {
        session.run(PLAN_ASSISTANT_QUERY, key, input)
    })
}

fn plan_with_model_using(
    question: &str,
    directory: &Directory,
    earlier: Option<&[Value]>,
    now: &str,
    run: impl FnOnce(String, Value) -> Result<(Value, String), String>,
) -> Result<Vec<PlannedCall>, String> {
    let (round, limit) = match earlier {
        Some(_) => ("follow-up", MAX_FOLLOW_UP_STEPS),
        None => ("first", MAX_PLANNED_STEPS),
    };
    let digest = crate::hash::sha256_canonical(&json!({"question":question,"round":round}))
        .map_err(|error| error.to_string())?;
    let mut input = json!({
        "question":question,
        "questionTrustBoundary":crate::assistant_intent::QUESTION_TRUST_BOUNDARY,
        "capabilities":menu_prompt_view(),
        "directory":directory.prompt_view(),
        "maxSteps":limit,
    });
    if let Some(earlier) = earlier {
        input["earlierResults"] = json!(earlier);
    }
    let (reply, _) = run(
        format!("assistant-plan:{round}:{}:{now}", &digest[..16]),
        input,
    )?;
    checked_plan(&reply, directory, limit)
}

/// The configured model's answer to `question` from `results` (each from
/// `result_prompt_view`), as its raw reply.
pub fn compose_with_model_in_session(
    session: &crate::assistant_intent::AssistantModelSession<'_>,
    question: &str,
    results: &[Value],
) -> Result<Value, String> {
    compose_with_model_using(question, results, session.now(), |key, input| {
        session.run(COMPOSE_ASSISTANT_ANSWER, key, input)
    })
}

fn compose_with_model_using(
    question: &str,
    results: &[Value],
    now: &str,
    run: impl FnOnce(String, Value) -> Result<(Value, String), String>,
) -> Result<Value, String> {
    let digest = crate::hash::sha256_canonical(&json!({"question":question,"results":results}))
        .map_err(|error| error.to_string())?;
    let (reply, _) = run(
        format!("assistant-answer:{}:{now}", &digest[..16]),
        json!({
            "question":question,
            "questionTrustBoundary":crate::assistant_intent::QUESTION_TRUST_BOUNDARY,
            "results":results,
        }),
    )?;
    Ok(reply)
}

/// Ask a separate model invocation to check each proposed sentence against
/// the bounded results it cites. Missing, conflicting or malformed decisions
/// leave the sentence unverified.
pub fn verify_with_model_in_session(
    session: &crate::assistant_intent::AssistantModelSession<'_>,
    question: &str,
    results: &[Value],
    reply: &Value,
    available: &BTreeSet<String>,
) -> Result<Value, String> {
    verify_with_model_using(
        question,
        results,
        reply,
        available,
        session.now(),
        |key, input| session.run(CHECK_ASSISTANT_ANSWER, key, input),
    )
}

fn verify_with_model_using(
    question: &str,
    results: &[Value],
    reply: &Value,
    available: &BTreeSet<String>,
    now: &str,
    run: impl FnOnce(String, Value) -> Result<(Value, String), String>,
) -> Result<Value, String> {
    let candidates = reply["sentences"]
        .as_array()
        .into_iter()
        .flatten()
        .take(6)
        .enumerate()
        .filter_map(|(index, sentence)| {
            let text = sentence["text"].as_str()?.trim();
            let sources = sentence["sources"]
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .filter(|source| available.contains(*source))
                .collect::<Vec<_>>();
            (!text.is_empty() && !sources.is_empty()).then(|| {
                json!({
                    "index":index,"text":text,"sources":sources
                })
            })
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Ok(json!({"decisions":[]}));
    }
    let input = json!({
        "question":question,"candidates":candidates,"results":results,
        "questionTrustBoundary":crate::assistant_intent::QUESTION_TRUST_BOUNDARY,
    });
    let digest = crate::hash::sha256_canonical(&input).map_err(|error| error.to_string())?;
    let (verification, _) = run(format!("assistant-verify:{}:{now}", &digest[..16]), input)?;
    Ok(verification)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch25_the_planner_can_consult_the_premise_and_search_prose() {
        // The premise answers "who is the protagonist looking for"; the text
        // search reaches a state that only exists in prose.
        let directory = Directory {
            entities: vec![("沈砚".to_owned(), "沈砚".to_owned(), "character".to_owned())],
            chapters: Vec::new(),
        };
        let plan = checked_plan(
            &json!({"steps":[
                {"capabilityId":"query_story_premise","input":{}},
                {"capabilityId":"search_project_text","input":{"query":"小指 震颤"}}
            ]}),
            &directory,
            6,
        )
        .unwrap();
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[1].input["query"], "小指 震颤");
        // A search without words is not a usable step.
        assert!(checked_plan(
            &json!({"steps":[{"capabilityId":"search_project_text","input":{}}]}),
            &directory,
            6
        )
        .is_err());
        for id in ["query_story_premise", "search_project_text"] {
            assert!(PLANNER_MENU.iter().any(|item| item.capability_id == id));
        }
    }

    #[test]
    fn batch25_a_premise_question_always_consults_the_premise() {
        let planned = vec![PlannedCall {
            capability_id: "query_relations".into(),
            input: json!({}),
        }];
        let covered = ensure_question_coverage("沈砚在找的人是谁？", planned.clone());
        assert_eq!(covered[0].capability_id, "query_story_premise");
        assert_eq!(covered.len(), 2);
        // A question about a relationship is left as planned.
        assert_eq!(
            ensure_question_coverage("沈砚和老周现在是什么关系？", planned).len(),
            1
        );
        // The step is not added twice.
        let already = vec![PlannedCall {
            capability_id: "query_story_premise".into(),
            input: json!({}),
        }];
        assert_eq!(ensure_question_coverage("沈砚在找谁？", already).len(), 1);
    }

    #[test]
    fn batch25_a_body_condition_question_searches_the_body_part_itself() {
        let planned = vec![PlannedCall {
            capability_id: "search_project_text".into(),
            input: json!({"query":"出问题 怎么办"}),
        }];
        let covered = ensure_question_coverage("沈砚的哪只手出了问题？", planned);
        assert_eq!(covered.len(), 2);
        assert_eq!(covered[1].capability_id, "search_project_text");
        assert_eq!(covered[1].input["query"], "手");
        // A search that already names the part is not repeated.
        let already = vec![PlannedCall {
            capability_id: "search_project_text".into(),
            input: json!({"query":"右手 小指"}),
        }];
        assert_eq!(
            ensure_question_coverage("沈砚的哪只手出了问题？", already).len(),
            1
        );
    }

    #[test]
    fn p5_task_state_menu_matches_the_global_task_capability() {
        let item = PLANNER_MENU
            .iter()
            .find(|item| item.capability_id == "query_task_states")
            .expect("query_task_states menu item");
        assert!(!item.inputs.contains(&"volumeId"));
        assert!(item.required.is_empty());
        assert!(!item.answers.contains("volume"));
    }

    fn directory() -> Directory {
        Directory {
            entities: vec![
                ("entity:liu".into(), "柳青堂".into(), "CHARACTER".into()),
                ("entity:shen".into(), "沈无悔".into(), "CHARACTER".into()),
            ],
            chapters: vec![("chapter:3".into(), 3, "半枚玉符".into(), "volume:1".into())],
        }
    }

    #[test]
    fn round130_a_plan_keeps_only_menu_steps_with_known_ids() {
        let reply = json!({"steps":[
            {"capabilityId":"query_knowledge","input":{"entityIds":["entity:liu","entity:ghost"]}},
            {"capabilityId":"drop_tables","input":{}},
            {"capabilityId":"query_events","input":{"chapterId":"chapter:99"}},
            {"capabilityId":"query_foreshadows","input":{"sql":"SELECT *"}},
            {"capabilityId":"query_knowledge","input":{"entityIds":["entity:liu"]}}
        ]});
        let plan = checked_plan(&reply, &directory(), MAX_PLANNED_STEPS).unwrap();
        assert_eq!(
            plan,
            [
                PlannedCall {
                    capability_id: "query_knowledge".into(),
                    input: json!({"entityIds":["entity:liu"]})
                },
                PlannedCall {
                    capability_id: "query_foreshadows".into(),
                    input: json!({})
                },
            ]
        );
        assert!(checked_plan(
            &json!({"steps":[{"capabilityId":"drop_tables"}]}),
            &directory(),
            5
        )
        .is_err());
        let many = json!({"steps":(0..9).map(|_| json!({"capabilityId":"query_mysteries"})).chain([json!({"capabilityId":"query_foreshadows"})]).collect::<Vec<_>>()});
        assert_eq!(checked_plan(&many, &directory(), 1).unwrap().len(), 1);
    }

    #[test]
    fn round130_an_answer_keeps_only_sentences_with_returned_records() {
        let available = BTreeSet::from(["event:7".to_string(), "fact:2".to_string()]);
        let reply = json!({"sentences":[
            {"text":"柳青堂还不知道沈无悔的真名。","sources":["fact:2","fact:404"]},
            {"text":"他可能已经起疑。","sources":["event:7"],"inferred":true},
            {"text":"他明天就会揭穿。","sources":[]},
            {"text":"他是卧底。","sources":["fact:404"]}
        ]});
        let verified = json!({"decisions":[
            {"index":0,"support":"SUPPORTED"},{"index":1,"support":"INFERRED"}
        ]});
        let (sentences, status) = grounded_answer(&reply, &available, &verified, false);
        assert_eq!(sentences.len(), 2);
        assert_eq!(sentences[0].sources, ["fact:2"]);
        assert_eq!(status, SupportStatus::INFERRED);
        let (_, status) = grounded_answer(
            &json!({"sentences":[{"text":"x","sources":["fact:2"]}]}),
            &available,
            &verified,
            false,
        );
        assert_eq!(status, SupportStatus::SUPPORTED);
        let (_, status) = grounded_answer(
            &json!({"sentences":[{"text":"x","sources":["fact:2"]}]}),
            &available,
            &verified,
            true,
        );
        assert_eq!(status, SupportStatus::CONFLICTING);
        let (none, status) =
            grounded_answer(&json!({"sentences":[]}), &available, &verified, false);
        assert!(none.is_empty());
        assert_eq!(status, SupportStatus::INSUFFICIENT);
    }

    #[test]
    fn a_chapter_query_requires_a_scalar_chapter_id() {
        let reply = json!({"steps":[
            {"capabilityId":"query_events","input":{"chapterId":["chapter:3"]}}
        ]});
        assert!(checked_plan(&reply, &directory(), 4).is_err());
    }

    #[test]
    fn a_record_id_by_itself_does_not_verify_a_model_claim() {
        let available = BTreeSet::from(["fact:1".to_string()]);
        let reply = json!({"sentences":[
            {"text":"林舟已经离开听雨镇。","sources":["fact:1"],"inferred":false}
        ]});
        assert_ne!(
            grounded_answer(&reply, &available, &json!({"decisions":[]}), false).1,
            SupportStatus::SUPPORTED
        );
    }

    #[test]
    fn round130_every_menu_item_is_a_registered_read_capability() {
        let registry = crate::harness::CapabilityRegistry::read_only_r1();
        for item in PLANNER_MENU {
            assert!(
                registry.specs.contains_key(item.capability_id),
                "{}",
                item.capability_id
            );
            assert!(
                item.required.iter().all(|key| item.inputs.contains(key)),
                "{}",
                item.capability_id
            );
        }
        let named = directory().for_question("柳青堂知道吗", 1, 0);
        assert_eq!(named.entities[0].1, "柳青堂");
        assert!(named.chapters.is_empty());
    }

    #[test]
    fn round130_a_long_result_is_cut_and_said_to_be_partial() {
        let long = json!("字".repeat(RESULT_PROMPT_CHARS + 50));
        let view = result_prompt_view("call:1", "query_canon", &long, &[], false);
        assert_eq!(view["partial"], true);
        assert!(is_empty_result(&json!([])));
        assert!(is_empty_result(&json!({"status":"INSUFFICIENT_DATA"})));
        assert!(!is_empty_result(&json!([{"id":1}])));
    }
    #[test]
    fn later03_memory_answer_is_built_from_records_and_empty_records_give_none() {
        let result = json!({
            "memories":[
                {"chapter":2,"subject":"林屿","kind":"HABIT","detail":"进门先看表","established":true},
                {"chapter":4,"subject":"许棠","kind":"APPEARANCE","detail":"左手缠着纱布","established":false}
            ],
            "total":7,
            "truncated":true
        });
        let (sentences, status) =
            memory_answer_from_result(&result, "call:memory").expect("有记录时必须给出确定性回答");
        assert_eq!(status, SupportStatus::SUPPORTED);
        assert!(sentences[0].text.contains("林屿（第2章）：进门先看表"));
        assert!(sentences[0].text.contains("作品记忆里已经正式记住"));
        assert_eq!(sentences[0].sources, vec!["call:memory"]);
        assert!(sentences.iter().any(|item| item.text.contains("共有 7 条记录")));
        assert!(memory_answer_from_result(&json!({"memories":[],"total":0}), "call:x").is_none());
        assert!(memory_answer_from_result(&json!({"total":0}), "call:x").is_none());
    }

}
