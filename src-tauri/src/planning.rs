//! B07 deterministic planning authority.  It validates plan payloads against
//! existing R1 contracts and never mutates Canon, Knowledge, task reality, or
//! continuity lifecycle.
use crate::commit::CommitService;
use crate::generated::types::ArtifactRef;
use crate::generated::types::{ArtifactEnvelope, CommitBundle, CommitReceipt, HeadChange};
use crate::generated::validators::{
    validate_book_plan_r1, validate_chapter_plan_r1, validate_chapter_plan_r2,
    validate_volume_plan_r1,
};
use crate::hash::sha256_canonical;
use crate::repositories::narrative::OpeningActualState;
use libsql_rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Removes only the confirmed legacy BookPlan payload field that predates the
/// frozen R1 schema. Unknown fields remain untouched for strict validation.
pub fn normalize_legacy_book_plan_payload(payload: &Value) -> (Value, Vec<String>) {
    let mut normalized = payload.clone();
    let ignored_fields = normalized
        .as_object_mut()
        .and_then(|object| object.remove("createdAt"))
        .map(|_| vec!["createdAt".to_owned()])
        .unwrap_or_default();
    (normalized, ignored_fields)
}

/// Validates a chapter plan against its own revision: CRAFT v3 plans are
/// `chapter-plan.r2`, earlier chapters stay readable as `chapter-plan.r1`.
pub fn validate_chapter_plan(plan: &Value) -> Result<(), String> {
    if crate::chapter_craft::is_craft_plan(plan) {
        validate_chapter_plan_r2(plan).map_err(|error| format!("CHAPTER_PLAN_CONTRACT:{error}"))?;
        // Batch 11: the chapter's own name. The row is created with a
        // placeholder, so a plan that keeps one leaves the chapter unnamed.
        if let Some(problem) = plan
            .get("chapterTitle")
            .and_then(Value::as_str)
            .and_then(crate::chapter_craft::chapter_title_problem)
        {
            return Err(format!("CHAPTER_PLAN_TITLE_INVALID:{problem}"));
        }
        Ok(())
    } else {
        validate_chapter_plan_r1(plan).map_err(|error| format!("CHAPTER_PLAN_CONTRACT:{error}"))
    }
}

pub fn normalize_chapter_plan_model_output(
    mut plan: Value,
    triggered_thread_refs: &[String],
    authoritative_bindings: &Value,
) -> Value {
    crate::craft_plan::fold_opening_threat(&mut plan);
    crate::craft_plan::drop_unchosen_beats(&mut plan);
    crate::craft_plan::drop_closed_loops(&mut plan);
    // Batch 74 live run: the planner sometimes writes a scene's events as one
    // sentence instead of a list, and the r2 contract then rejects the whole
    // plan after three attempts. A single sentence is a usable one-event list.
    if let Some(scenes) = plan
        .pointer_mut("/craft/scenes")
        .and_then(Value::as_array_mut)
    {
        for scene in scenes {
            let Some(events) = scene.get_mut("events") else {
                continue;
            };
            if let Some(sentence) = events
                .as_str()
                .map(str::trim)
                .filter(|sentence| !sentence.is_empty())
                .map(ToOwned::to_owned)
            {
                *events = json!([sentence]);
            }
        }
    }
    if let Some(object) = plan.as_object_mut() {
        object.retain(|key, _| {
            matches!(
                key.as_str(),
                "payloadSchema"
                    | "chapterId"
                    | "compiledFromProjectRevision"
                    | "compiledFromStateDigest"
                    | "contextManifestRef"
                    | "chapterTitle"
                    | "chapterGoal"
                    | "chapterRole"
                    | "activeTaskRefs"
                    | "continuityActions"
                    | "requiredStateOutcomes"
                    | "forbiddenTransitions"
                    | "knowledgeBoundaries"
                    | "reservationRefs"
                    | "sceneExecution"
                    | "craft"
                    | "horizonPreview"
            )
        });
    }
    // RV-11 live run: the planner sometimes returns reference lists as objects
    // (`{"ref":"loop:rfid-chip",...}`) instead of strings; the scope binder
    // then rejects the whole plan with FUTURE_RESERVATION_VIOLATION. Keep the
    // reference string and drop the rest.
    for field in ["activeTaskRefs", "reservationRefs"] {
        if let Some(items) = plan.get(field).and_then(Value::as_array).cloned() {
            let mut seen = std::collections::BTreeSet::new();
            let cleaned = items
                .iter()
                .filter_map(|item| {
                    let reference = item.as_str().map(ToOwned::to_owned).or_else(|| {
                        ["ref", "reservationId", "reservationRef", "taskId", "id"]
                            .iter()
                            .find_map(|key| item.get(key).and_then(Value::as_str))
                            .map(str::trim)
                            .filter(|value| !value.is_empty())
                            .map(ToOwned::to_owned)
                    })?;
                    seen.insert(reference.clone()).then_some(reference)
                })
                .map(Value::String)
                .collect::<Vec<_>>();
            plan[field] = Value::Array(cleaned);
        }
    }
    if let Some(object) = plan.as_object_mut() {
        let valid_role = object
            .get("chapterRole")
            .and_then(Value::as_str)
            .is_some_and(|role| crate::chapter_craft::CHAPTER_ROLES.contains(&role));
        if !valid_role {
            object.remove("chapterRole");
        }
    }
    // Batch 34: a plan may name the chapter's concrete change instead of a
    // win. The contract field stays `protagonistWin` so r2 plans and every
    // reader keep working; a non-empty change replaces it.
    if let Some(craft) = plan.get_mut("craft").and_then(Value::as_object_mut) {
        if let Some(change) = craft.remove("protagonistChange") {
            if change.as_str().is_some_and(|text| !text.trim().is_empty()) {
                craft.insert("protagonistWin".into(), change);
            }
        }
    }
    // Owner decision 2026-12-12: chapters 1-3 must state what changed for the
    // protagonist. A plan that names that change only in the required spine
    // still says it, so the opening gate reads the story it states rather than
    // the optional beat the planner happened to fill.
    let opening_chapter = authoritative_bindings
        .get("chapterNumber")
        .and_then(Value::as_i64)
        .is_some_and(|chapter| (1..=3).contains(&chapter));
    if opening_chapter {
        if let Some(craft) = plan.get_mut("craft").and_then(Value::as_object_mut) {
            let missing = craft
                .get("protagonistWin")
                .and_then(Value::as_str)
                .is_none_or(|change| change.trim().is_empty());
            let change = craft
                .get("spine")
                .and_then(|spine| spine.get("change"))
                .and_then(Value::as_str)
                .filter(|change| !change.trim().is_empty())
                .map(str::to_owned);
            if missing {
                if let Some(change) = change {
                    craft.insert("protagonistWin".into(), json!(change));
                }
            }
        }
    }
    // Batch 17 acceptance: a craft object may carry fields the r2 contract
    // does not define (the planner nested `openingThreat` there), which
    // rejects the whole plan after two wasted attempts. Keep only the
    // contract's fields; `fold_opening_threat` has already read that one.
    if let Some(craft) = plan.get_mut("craft").and_then(Value::as_object_mut) {
        craft.retain(|key, _| {
            matches!(
                key.as_str(),
                "bigTurn"
                    | "smallDiscovery"
                    | "protagonistWin"
                    | "device"
                    | "warmth"
                    | "emotionalBeat"
                    | "situationChange"
                    | "scenes"
                    | "newLosses"
                    | "endHook"
                    | "spine"
                    | "openLoops"
                    | "closedLoopIds"
                    | "conflictSignature"
                    | "landmarks"
            )
        });
        if let Some(change) = craft
            .get_mut("situationChange")
            .and_then(Value::as_object_mut)
        {
            change.retain(|key, _| matches!(key.as_str(), "before" | "after"));
        }
        if let Some(device) = craft.get_mut("device").and_then(Value::as_object_mut) {
            device.retain(|key, _| matches!(key.as_str(), "name" | "status" | "howUsed"));
        }
        if let Some(scenes) = craft.get_mut("scenes").and_then(Value::as_array_mut) {
            for scene in scenes {
                let Some(scene) = scene.as_object_mut() else {
                    continue;
                };
                scene.retain(|key, _| {
                    matches!(
                        key.as_str(),
                        "place"
                            | "people"
                            | "conflict"
                            | "events"
                            | "readerQuestion"
                            | "estimatedCharacters"
                    )
                });
                if let Some(people) = scene.get_mut("people").and_then(Value::as_array_mut) {
                    for person in people {
                        if let Some(person) = person.as_object_mut() {
                            person.retain(|key, _| {
                                matches!(key.as_str(), "name" | "wants" | "hides" | "whyHere")
                            });
                        }
                    }
                }
            }
        }
        // Batch 41: keep only the contract fields of the story spine, the
        // hook ledger and the conflict signature.
        if let Some(spine) = craft.get_mut("spine").and_then(Value::as_object_mut) {
            spine.retain(|key, _| matches!(key.as_str(), "goal" | "change" | "cost"));
        }
        if let Some(loops) = craft.get_mut("openLoops").and_then(Value::as_array_mut) {
            for item in loops {
                if let Some(item) = item.as_object_mut() {
                    item.retain(|key, _| {
                        matches!(
                            key.as_str(),
                            "id" | "question" | "openedChapter" | "dueChapter"
                        )
                    });
                }
            }
        }
        if let Some(signature) = craft
            .get_mut("conflictSignature")
            .and_then(Value::as_object_mut)
        {
            signature.retain(|key, _| matches!(key.as_str(), "place" | "people" | "action"));
        }
        // Batch 74: a plan states one landmark per scene, an action the reader
        // can watch happen; the prose check requires it word for word on the
        // page. Invalid entries leave here, so the plan checks report what is
        // missing instead of rejecting the whole plan on shape.
        if let Some(landmarks) = craft.remove("landmarks") {
            let cleaned = landmarks
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| {
                    let scene = item.get("scene").and_then(|scene| {
                        scene
                            .as_i64()
                            .or_else(|| scene.as_f64().map(|number| number.round() as i64))
                    })?;
                    let action = item.get("action").and_then(Value::as_str)?.trim();
                    let new_consequence = item
                        .get("newConsequence")
                        .and_then(Value::as_str)?
                        .trim();
                    (scene >= 1 && !action.is_empty() && !new_consequence.is_empty()).then(|| {
                        json!({
                            "scene":scene,
                            "action":action,
                            "newConsequence":new_consequence
                        })
                    })
                })
                .collect::<Vec<_>>();
            craft.insert("landmarks".into(), Value::Array(cleaned));
        }
    }
    // A plan carrying the CRAFT v3 decisions is r2, which replaces the
    // scene/beat execution list.
    if plan.get("craft").is_some_and(Value::is_object) {
        plan["payloadSchema"] = json!("chapter-plan.r2");
        crate::craft_plan::strip_plan_quotes(&mut plan);
        if let Some(object) = plan.as_object_mut() {
            object.remove("sceneExecution");
        }
        if let Some(title) = plan
            .get("chapterTitle")
            .and_then(Value::as_str)
            .map(crate::chapter_craft::clean_chapter_title)
        {
            plan["chapterTitle"] = json!(title);
        }
        // Batch 11 acceptance: qwen-plus sometimes leaves out an empty list
        // the r2 contract requires (requiredStateOutcomes), and the plan was
        // rejected after three attempts. An omitted empty list means none.
        for field in [
            "activeTaskRefs",
            "continuityActions",
            "requiredStateOutcomes",
            "forbiddenTransitions",
            "knowledgeBoundaries",
            "reservationRefs",
            "horizonPreview",
        ] {
            if !plan.get(field).is_some_and(Value::is_array) {
                plan[field] = json!([]);
            }
        }
    } else {
        plan["payloadSchema"] = json!("chapter-plan.r1");
        if let Some(object) = plan.as_object_mut() {
            object.remove("craft");
        }
    }
    for field in [
        "chapterId",
        "compiledFromProjectRevision",
        "compiledFromStateDigest",
        "contextManifestRef",
    ] {
        if let Some(value) = authoritative_bindings.get(field) {
            plan[field] = value.clone();
        }
    }
    if let Some(digest) = authoritative_bindings.pointer("/volumeDirection/currentStage/ruleDigest")
    {
        plan["stageStepRulesDigest"] = digest.clone();
    }
    if let Some(items) = plan
        .get_mut("knowledgeBoundaries")
        .and_then(Value::as_array_mut)
    {
        for item in items {
            if item.is_string() {
                continue;
            }
            if let Some(object) = item.as_object() {
                let mut parts = Vec::new();
                for key in ["entityId", "factId", "state", "constraint", "description"] {
                    if let Some(value) = object.get(key).and_then(Value::as_str) {
                        if !value.trim().is_empty() {
                            parts.push(format!("{key}={value}"));
                        }
                    }
                }
                *item = Value::String(if parts.is_empty() {
                    Value::Object(object.clone()).to_string()
                } else {
                    parts.join(" · ")
                });
            } else {
                *item = Value::String(item.to_string());
            }
        }
    }
    for field in ["requiredStateOutcomes", "forbiddenTransitions"] {
        if let Some(items) = plan.get_mut(field).and_then(Value::as_array_mut) {
            for item in items {
                let normalized = if let Some(statement) = item
                    .as_str()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    Some(json!({"kind":"MODEL_STATED","value":statement}))
                } else {
                    item.as_object().map(|object| {
                        let kind = object
                            .get("kind")
                            .or_else(|| object.get("stateKey"))
                            .or_else(|| object.get("outcomeId"))
                            .or_else(|| object.get("transitionId"))
                            .or_else(|| object.get("type"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|value| !value.is_empty());
                        let value = object
                            .get("value")
                            .cloned()
                            .or_else(|| object.get("description").cloned())
                            .unwrap_or_else(|| Value::Object(object.clone()));
                        json!({
                            "kind":kind.unwrap_or("MODEL_STATED"),
                            "value":value
                        })
                    })
                };
                if let Some(normalized) = normalized {
                    *item = normalized;
                }
            }
        }
    }
    if triggered_thread_refs.is_empty() {
        if let Some(items) = plan
            .get_mut("continuityActions")
            .and_then(Value::as_array_mut)
        {
            items.retain_mut(|item| {
                let Some(object) = item.as_object_mut() else {
                    return false;
                };
                let thread_ref = object
                    .get("threadRef")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let disposition = object
                    .get("disposition")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| {
                        matches!(
                            *value,
                            "ADVANCE"
                                | "RESOLVE"
                                | "DEFER_WITH_BRIDGE"
                                | "NO_LONGER_APPLICABLE_CHANGE_REQUEST"
                        )
                    });
                thread_ref.is_some() && disposition.is_some()
            });
        }
    }
    if let Some(items) = plan.get_mut("horizonPreview").and_then(Value::as_array_mut) {
        let mut normalized_items = Vec::new();
        for item in items.drain(..) {
            let objective = item
                .as_str()
                .or_else(|| item.get("objective").and_then(Value::as_str))
                .or_else(|| item.get("description").and_then(Value::as_str))
                .or_else(|| item.get("content").and_then(Value::as_str))
                .map(str::trim)
                .filter(|value| !value.is_empty());
            if let Some(objective) = objective {
                normalized_items.push(json!({"slotNo":normalized_items.len() + 1,"objective":objective,"tentative":true}));
            }
        }
        // FX-17: the horizon is the soft rolling preview (architecture: future
        // 3-8 chapters). Extra tentative slots beyond the authoritative capacity
        // are dropped in order; too few still fails in validate_chapter_plan_horizon.
        // The untrimmed model output stays in the persisted raw response.
        if let Some(capacity) = authoritative_bindings
            .get("horizonPreviewCapacity")
            .and_then(Value::as_i64)
        {
            normalized_items.truncate(capacity.clamp(0, 8) as usize);
        }
        *items = normalized_items;
    }
    if triggered_thread_refs.is_empty()
        && plan
            .get("continuityActions")
            .and_then(Value::as_array)
            .is_some_and(|items| items.iter().any(|item| !item.is_object()))
    {
        plan["continuityActions"] = json!([]);
    }
    plan
}

pub fn approve_book_plan(
    seed: &Value,
    signing_pass: bool,
    opening_canon_refs: &[String],
    signing_evidence_refs: &[String],
    actual_state: &OpeningActualState,
    direction: Option<&Value>,
) -> Result<Value, String> {
    let (seed, _) = normalize_legacy_book_plan_payload(seed);
    if !signing_pass || opening_canon_refs.len() < 3 || signing_evidence_refs.is_empty() {
        return Err("BOOK_PLAN_SIGNING_REQUIRED".into());
    }
    if seed.get("planningMaturity").and_then(Value::as_str) != Some("SEED") {
        return Err("BOOK_PLAN_SEED_REQUIRED".into());
    }
    let mut approved = seed.clone();
    let object = approved.as_object_mut().ok_or("BOOK_PLAN_INVALID")?;
    object.insert("planningMaturity".into(), json!("APPROVED"));
    enrich_book_plan_from_opening(
        object,
        opening_canon_refs,
        signing_evidence_refs,
        actual_state,
        direction,
    )?;
    for key in [
        "mustAchieve",
        "relationshipMacroDirections",
        "majorMysteryGoals",
        "futureReservations",
        "volumeIntentSeeds",
    ] {
        if !object.contains_key(key) {
            return Err(format!("BOOK_PLAN_APPROVAL_MISSING:{key}"));
        }
    }
    if object.contains_key("chapters") || object.contains_key("futureVolumeTimeline") {
        return Err("BOOK_PLAN_STATIC_OUTLINE_FORBIDDEN".into());
    }
    validate_book_plan_r1(&approved).map_err(|error| format!("BOOK_PLAN_CONTRACT:{error}"))?;
    Ok(approved)
}

/// P1: each mystery layer the direction planned, as a MYSTERY obligation
/// that stays open until a chapter records its MYSTERY_RESOLVED event.  The
/// opening's own CANON_REFS rule is not a mystery.
fn book_mystery_obligations(book_plan: &Value, artifact_id: &str, version: i64) -> Vec<Value> {
    book_plan
        .get("majorMysteryGoals")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|goal| Some((goal.get("id")?.as_str()?, goal.get("volumeNo")?.as_i64()?, goal)))
        .map(|(id, volume_no, goal)| {
            json!({
                "obligationId":id,"scope":"BOOK","obligationType":"MYSTERY","authorityLevel":"B",
                "lifecycle":"APPROVED","description":goal["description"],"prerequisites":[],
                "payloadJson":{"sourceArtifactId":artifact_id,"sourceVersion":version,"answerInVolume":volume_no,
                    // Open from the start; the volume answering it is answerInVolume.
                    "resumeCondition":{"kind":"AFTER_CHAPTER","value":0}}
            })
        })
        .collect()
}

/// The mystery changes writing approved `book_plan` makes in the project,
/// for its commit; none for a plan not yet approved.
pub fn book_mystery_deltas_for(
    connection: &libsql_rusqlite::Connection,
    project_id: &str,
    book_plan: &Value,
    artifact_id: &str,
    version: i64,
) -> Result<Vec<Value>, String> {
    if book_plan["planningMaturity"] != "APPROVED" {
        return Ok(Vec::new());
    }
    let recorded = crate::repositories::narrative::NarrativeRepository::mystery_obligations(
        connection, project_id,
    )
    .map_err(|error| error.to_string())?;
    Ok(book_mystery_deltas(
        book_plan,
        artifact_id,
        version,
        &recorded,
    ))
}

/// What writing `book_plan` (artifact `artifact_id`, `version`) changes in
/// the `recorded` MYSTERY obligations (id, lifecycle, description): a layer
/// new to the plan opens, a reworded open one takes the new wording with its
/// progress, and an open one the plan no longer has is abandoned; resolved
/// ones stay. Every writer of an approved book plan commits these.
pub fn book_mystery_deltas(
    book_plan: &Value,
    artifact_id: &str,
    version: i64,
    recorded: &[(String, String, String)],
) -> Vec<Value> {
    let open = |lifecycle: &str| matches!(lifecycle, "APPROVED" | "PROGRESSING");
    let planned = book_mystery_obligations(book_plan, artifact_id, version);
    let mut deltas = Vec::new();
    for mut mystery in planned.iter().cloned() {
        match recorded
            .iter()
            .find(|(id, _, _)| mystery["obligationId"] == id.as_str())
        {
            None => deltas.push(mystery),
            Some((_, lifecycle, description))
                if open(lifecycle) && mystery["description"] != description.as_str() =>
            {
                mystery["lifecycle"] = json!(lifecycle);
                deltas.push(mystery);
            }
            Some(_) => {}
        }
    }
    for (id, lifecycle, description) in recorded {
        if open(lifecycle)
            && !planned
                .iter()
                .any(|mystery| mystery["obligationId"] == id.as_str())
        {
            deltas.push(json!({
                "obligationId":id,"scope":"BOOK","obligationType":"MYSTERY","authorityLevel":"B",
                "lifecycle":"ABANDONED","description":description,"prerequisites":[],
                "payloadJson":{"sourceArtifactId":artifact_id,"sourceVersion":version,
                    "resumeCondition":{"kind":"AFTER_CHAPTER","value":0}}
            }));
        }
    }
    deltas
}

/// Seeds the post-signing goal fields from actual opening references when the
/// pre-signing seed did not provide them.  These are deliberately structural
/// continuations of observed Canon, not a new commercial scoring product or a
/// fabricated chapter outline.  The deterministic digest keeps generated IDs
/// stable for the same real opening evidence.
fn append_book_plan_item(object: &mut serde_json::Map<String, Value>, key: &str, item: Value) {
    let items = object
        .entry(key.to_string())
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("book plan array field");
    items.push(item);
}

fn enrich_book_plan_from_opening(
    object: &mut serde_json::Map<String, Value>,
    opening_canon_refs: &[String],
    signing_evidence_refs: &[String],
    actual_state: &OpeningActualState,
    direction: Option<&Value>,
) -> Result<(), String> {
    if opening_canon_refs.is_empty() || actual_state.evidence.is_empty() {
        return Err("BOOK_PLAN_OPENING_CANON_REQUIRED".into());
    }
    let digest = actual_state.semantic_digest.as_str();
    if digest.len() != 64 {
        return Err("BOOK_PLAN_OPENING_STATE_DIGEST_REQUIRED".into());
    }
    let short_digest = &digest[..16];
    let semantic_evidence_refs = actual_state
        .evidence
        .iter()
        .map(|item| item.evidence_id.clone())
        .collect::<Vec<_>>();
    object.insert("openingCanonRefs".into(), json!(opening_canon_refs));
    object.insert("signingEvidenceRefs".into(), json!(semantic_evidence_refs));
    object.insert(
        "openingActualStateDigest".into(),
        json!(actual_state.semantic_digest),
    );
    append_book_plan_item(
        object,
        "mustAchieve",
        json!({
            "id":format!("goal:opening-reality:{short_digest}"),
            "kind":"CANON_REFS",
            "refs":opening_canon_refs,
            "description":"开篇已提交事实不得违背；以 Canon 为准。"
        }),
    );
    append_book_plan_item(
        object,
        "mustNotBreak",
        json!({
            "id":format!("rule:opening-reality:{short_digest}"),
            "kind":"CANON_REFS",
            "refs":opening_canon_refs,
            "description":"开篇已提交事实不得违背；以 Canon 为准。"
        }),
    );
    let prerequisites = opening_canon_refs
        .iter()
        .chain(signing_evidence_refs)
        .cloned()
        .collect::<Vec<_>>();
    // VD-1a: a direction from the model replaces the template goals below.
    if let Some(direction) = direction {
        crate::book_direction::apply(object, direction, &prerequisites);
        return Ok(());
    }
    if actual_state.relations.is_empty() {
        append_book_plan_item(
            object,
            "relationshipMacroDirections",
            json!({
                "id":format!("relationship:opening-facts:{short_digest}"),
                "kind":"CANON_REFS",
                "refs":opening_canon_refs,
                "description":"开篇关系约束以 Canon 为准；不得无证据跳变。"
            }),
        );
    } else {
        for relation in actual_state.relations.iter().take(8) {
            append_book_plan_item(
                object,
                "relationshipMacroDirections",
                json!({
                    "id":format!("relationship:opening:{}", relation.relation_id),
                    "kind":"CANON_REFS",
                    "refs":opening_canon_refs,
                    "description":"开篇关系约束以 Canon 为准；不得无证据跳变。"
                }),
            );
        }
    }
    append_book_plan_item(
        object,
        "majorMysteryGoals",
        json!({
            "id":format!("mystery:opening-reality:{short_digest}"),
            "kind":"CANON_REFS",
            "refs":opening_canon_refs,
            "description":"开篇事实与知识边界以 Canon 为准；不得提前揭示。"
        }),
    );
    append_book_plan_item(
        object,
        "futureReservations",
        json!({
            "reservationId":format!("reservation:opening-reality:{short_digest}"),
            "kind":"CANON_REFS",
            "refs":opening_canon_refs,
            "description":"保留开篇 Canon 已确立的后续责任；以 Canon 为准。",
            "reservedForVolumeNo":2,
            "notBeforeVolumeNo":2,
            "prerequisites":prerequisites,
            "mayForeshadow":true,
            "mayReveal":true,
            "authorityLevel":"B"
        }),
    );
    append_book_plan_item(
        object,
        "volumeIntentSeeds",
        json!({
            "seedId":format!("volume-intent:opening-reality:{short_digest}"),
            "kind":"CANON_REFS",
            "refs":opening_canon_refs,
            "description":"下一卷承接开篇 Canon 所确立的责任；以 Canon 为准。"
        }),
    );
    Ok(())
}

pub fn validate_volume_route(plan: &Value) -> Result<(), String> {
    if plan.get("chapters").is_some() {
        return Err("VOLUME_PLAN_STATIC_CHAPTERS_FORBIDDEN".into());
    }
    if plan.pointer("/tasks/0/status").is_some()
        || plan
            .get("tasks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|task| task.get("status").is_some())
    {
        return Err("VOLUME_PLAN_TASK_REALITY_FORBIDDEN".into());
    }
    validate_volume_plan_r1(plan).map_err(|error| format!("VOLUME_PLAN_CONTRACT:{error}"))
}

pub fn validate_volume_route_reference(plan: &Value, intent: &ArtifactRef) -> Result<(), String> {
    let supplied = plan
        .get("volumeIntentRef")
        .ok_or("VOLUME_PLAN_INTENT_REF_REQUIRED")?;
    let supplied: ArtifactRef = serde_json::from_value(supplied.clone())
        .map_err(|error| format!("VOLUME_PLAN_INTENT_REF_INVALID:{error}"))?;
    if &supplied != intent {
        return Err("VOLUME_PLAN_INTENT_REF_MISMATCH".into());
    }
    Ok(())
}

pub fn validate_volume_intent(plan: &Value) -> Result<(), String> {
    crate::generated::validators::validate_volume_intent_r1(plan)
        .map_err(|error| format!("VOLUME_INTENT_CONTRACT:{error}"))
}

/// Finite B03 predicate vocabulary.  The task route is a plan, so these
/// predicates describe a future, inspectable condition; they never encode a
/// task's own `SATISFIED` state as its completion rule.
pub const B03_COMPLETION_PREDICATE_KINDS: &[&str] = &[
    "TASK_EVIDENCE_RECORDED",
    "CANON_FACT_MATCH",
    "CANON_EVENT_EXISTS",
    "RELATION_STATE_MATCH",
    "KNOWLEDGE_STATE_MATCH",
    "FUTURE_RESERVATION_STATUS",
    "OBLIGATION_STATUS",
];

pub fn is_b03_completion_predicate_kind(kind: &str) -> bool {
    B03_COMPLETION_PREDICATE_KINDS.contains(&kind)
}

fn predicate_object<'a>(predicate: &'a Value, key: &str) -> Result<&'a Value, String> {
    predicate
        .get("value")
        .and_then(Value::as_object)
        .and_then(|object| object.get(key))
        .filter(|value| !value.is_null())
        .ok_or_else(|| format!("VOLUME_PLAN_COMPLETION_PREDICATE_{key}_REQUIRED"))
}

pub fn validate_b03_completion_predicate(predicate: &Value, task_id: &str) -> Result<(), String> {
    let kind = predicate
        .get("kind")
        .and_then(Value::as_str)
        .filter(|kind| !kind.trim().is_empty())
        .ok_or("VOLUME_PLAN_COMPLETION_PREDICATE_REQUIRED")?;
    if kind == "TASK_SATISFIED" {
        return Err("VOLUME_PLAN_COMPLETION_PREDICATE_SELF_REFERENCE".into());
    }
    if !is_b03_completion_predicate_kind(kind) {
        return Err("VOLUME_PLAN_COMPLETION_PREDICATE_UNKNOWN".into());
    }
    if predicate.get("value").is_none_or(Value::is_null) {
        return Err("VOLUME_PLAN_COMPLETION_PREDICATE_VALUE_REQUIRED".into());
    }
    match kind {
        "TASK_EVIDENCE_RECORDED" => {
            let value = predicate_object(predicate, "taskId")?.as_str();
            if value != Some(task_id) {
                return Err("VOLUME_PLAN_COMPLETION_PREDICATE_TASK_MISMATCH".into());
            }
            if predicate_object(predicate, "evidenceType")?
                .as_str()
                .is_none()
            {
                return Err("VOLUME_PLAN_COMPLETION_PREDICATE_EVIDENCE_TYPE_REQUIRED".into());
            }
            if predicate_object(predicate, "requiresNewEvidence")? != &Value::Bool(true) {
                return Err("VOLUME_PLAN_COMPLETION_PREDICATE_FUTURE_EVIDENCE_REQUIRED".into());
            }
        }
        "CANON_FACT_MATCH" => {
            predicate_object(predicate, "factId")?;
            predicate_object(predicate, "expected")?;
        }
        "CANON_EVENT_EXISTS" => {
            if predicate_object(predicate, "eventId").is_err()
                && predicate_object(predicate, "eventType").is_err()
            {
                return Err("VOLUME_PLAN_COMPLETION_PREDICATE_EVENT_REQUIRED".into());
            }
            if predicate_object(predicate, "afterPlanCommit")? != &Value::Bool(true) {
                return Err("VOLUME_PLAN_COMPLETION_PREDICATE_FUTURE_EVENT_REQUIRED".into());
            }
        }
        "RELATION_STATE_MATCH" => {
            predicate_object(predicate, "relationId")?;
            predicate_object(predicate, "expectedTransition")?;
        }
        "KNOWLEDGE_STATE_MATCH" => {
            predicate_object(predicate, "knowledgeId")?;
            predicate_object(predicate, "epistemicState")?;
        }
        "FUTURE_RESERVATION_STATUS" => {
            predicate_object(predicate, "reservationId")?;
            predicate_object(predicate, "requiredStatus")?;
        }
        "OBLIGATION_STATUS" => {
            predicate_object(predicate, "obligationId")?;
            predicate_object(predicate, "requiredStatus")?;
        }
        _ => unreachable!("predicate kind is checked above"),
    }
    Ok(())
}

/// Evaluates the part of a predicate that can be decided from Task Reality.
/// Canon/Relation/Event/Knowledge/Reservation owners provide the referenced
/// state; this function intentionally never infers completion from Plan data.
pub fn evaluate_b03_completion_predicate(
    predicate: &Value,
    task_id: &str,
    reality: &Value,
) -> Result<bool, String> {
    validate_b03_completion_predicate(predicate, task_id)?;
    let status = reality.get("status").and_then(Value::as_str);
    match predicate.get("kind").and_then(Value::as_str) {
        Some("TASK_EVIDENCE_RECORDED") => Ok(status == Some("SATISFIED")
            && reality
                .get("evidenceRefs")
                .and_then(Value::as_array)
                .is_some_and(|refs| !refs.is_empty())
            && reality
                .get("lastAdvancedChapterId")
                .and_then(Value::as_str)
                .is_some_and(|chapter| !chapter.trim().is_empty())),
        Some(
            "CANON_FACT_MATCH"
            | "CANON_EVENT_EXISTS"
            | "RELATION_STATE_MATCH"
            | "KNOWLEDGE_STATE_MATCH"
            | "FUTURE_RESERVATION_STATUS"
            | "OBLIGATION_STATUS",
        ) => Ok(reality
            .get("predicateSatisfied")
            .and_then(Value::as_bool)
            .unwrap_or(false)),
        Some(_) | None => unreachable!("predicate kind is checked above"),
    }
}

fn non_empty_array<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    let items = value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{key} must be an array"))?;
    if items.is_empty() {
        return Err(format!("{key} must not be empty"));
    }
    Ok(items)
}

pub fn validate_volume_intent_semantics(intent: &Value) -> Result<(), String> {
    validate_volume_intent(intent)?;
    if intent
        .get("mustAchieve")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        return Err("VOLUME_INTENT_MUST_ACHIEVE_REQUIRED".into());
    }
    if intent
        .get("mustNotBreak")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        return Err("VOLUME_INTENT_MUST_NOT_BREAK_REQUIRED".into());
    }
    if intent
        .get("requiredExitConditions")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        return Err("VOLUME_INTENT_EXIT_CONDITIONS_REQUIRED".into());
    }
    if intent
        .get("sourceBookPlanRef")
        .and_then(Value::as_object)
        .is_none()
    {
        return Err("VOLUME_INTENT_BOOK_PLAN_REF_REQUIRED".into());
    }
    if intent
        .get("compiledFromProjectRevision")
        .and_then(Value::as_i64)
        .is_none()
    {
        return Err("VOLUME_INTENT_COMPILED_REVISION_REQUIRED".into());
    }
    if intent
        .get("sourceEvidenceRefs")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        return Err("VOLUME_INTENT_SOURCE_EVIDENCE_REQUIRED".into());
    }
    Ok(())
}

pub fn validate_volume_intent_binding(
    intent: &Value,
    book_plan_ref: &ArtifactRef,
    project_revision: i64,
) -> Result<(), String> {
    validate_volume_intent_semantics(intent)?;
    let supplied = serde_json::from_value::<ArtifactRef>(
        intent
            .get("sourceBookPlanRef")
            .cloned()
            .ok_or("VOLUME_INTENT_BOOK_PLAN_REF_REQUIRED")?,
    )
    .map_err(|error| format!("VOLUME_INTENT_BOOK_PLAN_REF_INVALID:{error}"))?;
    if &supplied != book_plan_ref {
        return Err("VOLUME_INTENT_BOOK_PLAN_REF_MISMATCH".into());
    }
    let compiled_revision = intent
        .get("compiledFromProjectRevision")
        .and_then(Value::as_i64)
        .ok_or("VOLUME_INTENT_COMPILED_REVISION_REQUIRED")?;
    if compiled_revision != project_revision {
        return Err("VOLUME_INTENT_COMPILED_REVISION_MISMATCH".into());
    }
    Ok(())
}

fn push_unique_goal(items: &mut Vec<Value>, goal: Value) {
    let id = goal.get("id").and_then(Value::as_str);
    if id.is_some_and(|id| {
        items
            .iter()
            .any(|item| item.get("id").and_then(Value::as_str) == Some(id))
    }) {
        return;
    }
    items.push(goal);
}

fn source_strings(sources: &Value, key: &str, nested_key: &str) -> Vec<String> {
    sources
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.get(nested_key).and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect()
}

pub(crate) fn seed_matches_volume(seed_id: &str, volume_no: i64) -> bool {
    let marker = format!("volume-{volume_no}");
    seed_id == marker
        || seed_id.ends_with(&format!(":{marker}"))
        || seed_id.ends_with(&format!("/{marker}"))
        || seed_id.ends_with(&format!("-{volume_no}"))
}

/// The book plan's seeds for volume `volume_no`.
pub(crate) fn volume_seeds(book_plan: &Value, volume_no: i64) -> impl Iterator<Item = &Value> {
    book_plan["volumeIntentSeeds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |seed| {
            seed["seedId"]
                .as_str()
                .is_some_and(|id| seed_matches_volume(id, volume_no))
        })
}

/// VD-1b: the volume goal a seed stage becomes.
/// How the id of a volume's climax task starts.
pub(crate) const CLIMAX_TASK_PREFIX: &str = "task:climax:";

fn stage_goal_id(volume_id: &str, stage_id: &str) -> String {
    format!("goal:{volume_id}:{stage_id}")
}

/// The REQUIRED route task a volume goal becomes.
fn required_task_id(goal_id: &str) -> String {
    format!("task:required:{goal_id}")
}

/// VD-1c: the route task a seed stage becomes in volume `volume_id`.
pub(crate) fn stage_task_id(volume_id: &str, stage_id: &str) -> String {
    required_task_id(&stage_goal_id(volume_id, stage_id))
}

/// Whether `goal_id` is the goal `stage_id` became in some volume.
fn is_stage_goal(goal_id: &str, stage_id: &str) -> bool {
    goal_id
        .strip_suffix(stage_id)
        .is_some_and(|rest| rest.starts_with("goal:") && rest.ends_with(':'))
}

fn goal_matches_seed(goal: &Value, seed_description: &str) -> bool {
    let Some(goal_description) = goal.get("description").and_then(Value::as_str) else {
        return false;
    };
    let goal_tokens = goal_description
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect::<BTreeSet<_>>();
    if seed_description
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .any(|token| goal_tokens.contains(token))
    {
        return true;
    }
    let compact_seed = seed_description
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<Vec<_>>();
    (4..=8.min(compact_seed.len())).any(|size| {
        compact_seed.windows(size).any(|window| {
            let fragment = window.iter().collect::<String>();
            fragment.len() >= 4 && goal_description.contains(&fragment)
        })
    })
}

#[allow(clippy::too_many_arguments)]
pub fn compile_volume_intent_from_authority(
    volume_id: &str,
    volume_no: i64,
    chapter_start: i64,
    chapter_end: i64,
    target_words: i64,
    book_plan_ref: &ArtifactRef,
    book_plan: &Value,
    sources: &Value,
    project_revision: i64,
) -> Result<Value, String> {
    if book_plan.get("planningMaturity").and_then(Value::as_str) != Some("APPROVED") {
        return Err("GOAL_CONTRACT_BOOK_PLAN_APPROVED_REQUIRED".into());
    }
    if project_revision < 0 {
        return Err("VOLUME_INTENT_COMPILED_REVISION_REQUIRED".into());
    }
    let scoped_seeds = volume_seeds(book_plan, volume_no).collect::<Vec<_>>();
    let global_goals = book_plan
        .get("mustAchieve")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // VD-1b: a seed with stages (a planned direction) sets this volume's
    // goals: its stages in order, then the book's goals for this volume.
    // Real run round 25: a stage's steps are route tasks only (VD-1h), as
    // these goals are part of every chapter's hard context.
    let stage_goals = scoped_seeds
        .iter()
        .flat_map(|seed| seed["stages"].as_array().into_iter().flatten())
        .filter_map(|unit| {
            Some(json!({
                "id":stage_goal_id(volume_id, unit["id"].as_str()?),
                "volumeNo":volume_no,
                "description":unit["goal"].as_str()?
            }))
        })
        .collect::<Vec<_>>();
    let staged = !stage_goals.is_empty();
    let mut must_achieve = if staged {
        stage_goals
            .into_iter()
            .chain(
                global_goals
                    .into_iter()
                    .filter(|goal| goal["volumeNo"] == volume_no),
            )
            .collect()
    } else {
        let scoped_seed_descriptions = scoped_seeds
            .iter()
            .filter_map(|seed| seed.get("description").and_then(Value::as_str))
            .collect::<Vec<_>>();
        let mut must_achieve = if scoped_seeds.is_empty() && volume_no == 1 {
            global_goals
        } else if !scoped_seed_descriptions.is_empty() {
            global_goals
                .into_iter()
                .filter(|goal| {
                    scoped_seed_descriptions
                        .iter()
                        .any(|seed| goal_matches_seed(goal, seed))
                })
                .collect()
        } else {
            Vec::new()
        };
        for seed in &scoped_seeds {
            if let (Some(seed_id), Some(description)) = (
                seed.get("seedId").and_then(Value::as_str),
                seed.get("description").and_then(Value::as_str),
            ) {
                let mut goal = json!({
                    "id":format!("goal:{volume_id}:seed:{seed_id}"),
                    "description":description
                });
                if seed.get("kind").and_then(Value::as_str) == Some("CANON_REFS") {
                    goal["kind"] = json!("CANON_REFS");
                    goal["refs"] = seed.get("refs").cloned().unwrap_or_else(|| json!([]));
                }
                push_unique_goal(&mut must_achieve, goal);
            }
        }
        must_achieve
    };
    for responsibility in sources
        .get("responsibilities")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let (Some(id), Some(description)) = (
            responsibility.get("obligationId").and_then(Value::as_str),
            responsibility.get("description").and_then(Value::as_str),
        ) {
            push_unique_goal(
                &mut must_achieve,
                json!({
                    "id":format!("goal:{volume_id}:responsibility:{id}"),
                    "description":format!("推进跨卷责任：{description}")
                }),
            );
        }
    }
    // Opening events are covered by the stages when there are any.
    if !staged {
        for event in sources
            .get("events")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(8)
        {
            if let (Some(id), Some(event_type)) = (
                event.get("eventId").and_then(Value::as_str),
                event.get("eventType").and_then(Value::as_str),
            ) {
                let object = event
                    .get("objectJson")
                    .and_then(|value| value.get("text"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        event
                            .get("objectJson")
                            .map(ToString::to_string)
                            .unwrap_or_else(|| "未知对象".into())
                    });
                push_unique_goal(
                    &mut must_achieve,
                    json!({
                        "id":format!("goal:{volume_id}:event:{id}"),
                        "description":format!("承接已发生事件 {event_type}：{object} 并给出可核对后果")
                    }),
                );
            }
        }
    }
    if must_achieve.is_empty() {
        for fact in sources
            .get("facts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(8)
        {
            if let (Some(id), Some(predicate), Some(object)) = (
                fact.get("factId").and_then(Value::as_str),
                fact.get("predicate").and_then(Value::as_str),
                fact.get("objectJson"),
            ) {
                push_unique_goal(
                    &mut must_achieve,
                    json!({
                        "id":format!("goal:{volume_id}:fact:{id}"),
                        "description":format!("围绕已确认事实 {predicate}={object} 推进本卷责任")
                    }),
                );
            }
        }
    }
    if must_achieve.is_empty() {
        for event in sources
            .get("events")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(8)
        {
            if let (Some(id), Some(event_type)) = (
                event.get("eventId").and_then(Value::as_str),
                event.get("eventType").and_then(Value::as_str),
            ) {
                push_unique_goal(
                    &mut must_achieve,
                    json!({
                        "id":format!("goal:{volume_id}:event:{id}"),
                        "description":format!("承接已发生事件 {event_type} 并给出可核对后果")
                    }),
                );
            }
        }
    }
    if must_achieve.is_empty() {
        return Err("VOLUME_INTENT_MUST_ACHIEVE_REQUIRED".into());
    }

    let mut must_not_break = book_plan
        .get("mustNotBreak")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for fact in sources
        .get("facts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(8)
    {
        if let (Some(id), Some(predicate), Some(object)) = (
            fact.get("factId").and_then(Value::as_str),
            fact.get("predicate").and_then(Value::as_str),
            fact.get("objectJson"),
        ) {
            push_unique_goal(
                &mut must_not_break,
                json!({"id":format!("rule:{volume_id}:fact:{id}"),"description":format!("不得违背已确认 Canon：{predicate}={object}")}),
            );
        }
    }
    for knowledge in sources
        .get("knowledge")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(8)
    {
        if let (Some(id), Some(state)) = (
            knowledge.get("knowledgeId").and_then(Value::as_str),
            knowledge.get("epistemicState").and_then(Value::as_str),
        ) {
            push_unique_goal(
                &mut must_not_break,
                json!({"id":format!("rule:{volume_id}:knowledge:{id}"),"description":format!("保持知识边界状态 {state}，不得让角色无证据获得未知信息")}),
            );
        }
    }
    for relation in sources
        .get("relations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(8)
    {
        if let (Some(id), Some(predicate), Some(subject), Some(object)) = (
            relation.get("relationId").and_then(Value::as_str),
            relation.get("predicate").and_then(Value::as_str),
            relation.get("subjectId").and_then(Value::as_str),
            relation.get("objectId").and_then(Value::as_str),
        ) {
            push_unique_goal(
                &mut must_not_break,
                json!({
                    "id":format!("rule:{volume_id}:relation:{id}"),
                    "description":format!("保持已确认关系 {subject} {predicate} {object}，不得无证据跳变")
                }),
            );
        }
    }
    if must_not_break.is_empty() {
        return Err("VOLUME_INTENT_MUST_NOT_BREAK_REQUIRED".into());
    }

    let future_reservation_refs = book_plan
        .get("futureReservations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|reservation| {
            let volume_match = reservation
                .get("reservedForVolumeNo")
                .and_then(Value::as_i64)
                .is_some_and(|number| number == volume_no)
                || reservation
                    .get("reservedForVolumeId")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id == volume_id);
            let unscoped = reservation.get("reservedForVolumeNo").is_none()
                && reservation.get("reservedForVolumeId").is_none();
            volume_match || unscoped
        })
        .filter_map(|reservation| {
            reservation
                .get("reservationId")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .collect::<Vec<_>>();
    let source_canon_refs = [
        source_strings(sources, "facts", "factId"),
        source_strings(sources, "relations", "relationId"),
        source_strings(sources, "events", "eventId"),
    ]
    .into_iter()
    .flatten()
    .collect::<BTreeSet<_>>()
    .into_iter()
    .collect::<Vec<_>>();
    let source_evidence_refs = source_strings(sources, "evidence", "evidenceId");
    if source_evidence_refs.is_empty() {
        return Err("VOLUME_INTENT_SOURCE_EVIDENCE_REQUIRED".into());
    }
    let responsibilities = sources
        .get("responsibilities")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("obligationId").and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    let required_exit_conditions = must_achieve
        .iter()
        .filter_map(|goal| goal.get("id").and_then(Value::as_str))
        .map(|id| json!({"kind":"GOAL_ACHIEVED","value":id}))
        .collect::<Vec<_>>();
    let preferred_chapters = (chapter_end - chapter_start + 1).max(1);
    let target_words = target_words
        .max(preferred_chapters.saturating_mul(1000))
        .max(1);
    let semantic_digest = sha256_canonical(&json!({
        "volumeId":volume_id,
        "volumeNo":volume_no,
        "bookPlan":book_plan,
        "sources":sources,
        "revision":project_revision,
    }))
    .map_err(|error| error.to_string())?;
    let seed_description = scoped_seeds
        .first()
        .and_then(|item| item.get("description"))
        .and_then(Value::as_str)
        .unwrap_or("承接全书战略并推进当前卷目标");
    let payload = json!({
        "payloadSchema":"volume-intent.r1",
        "volumeFunction":format!("{seed_description}（第{volume_no}卷，基于当前真实 Canon 与责任）"),
        "entryConditions":[
            {"kind":"BOOK_PLAN_APPROVED","value":book_plan_ref},
            {"kind":"VOLUME_EXISTS","value":volume_id},
            {"kind":"PROJECT_REVISION","value":project_revision}
        ],
        "mustAchieve":must_achieve,
        "mustNotBreak":must_not_break,
        "requiredExitConditions":required_exit_conditions,
        "futureReservationRefs":future_reservation_refs,
        "crossVolumeResponsibilityRefs":responsibilities,
        "targetChapterRange":{"min":preferred_chapters.min(1),"preferred":preferred_chapters,"max":preferred_chapters},
        "targetWordRange":{"preferred":target_words},
        "sourceBookPlanRef":book_plan_ref,
        "compiledFromProjectRevision":project_revision,
        "sourceCanonRefs":source_canon_refs,
        "sourceEvidenceRefs":source_evidence_refs,
        "semanticDigest":semantic_digest
    });
    validate_volume_intent_semantics(&payload)?;
    Ok(payload)
}

#[allow(clippy::too_many_arguments)]
pub fn compile_goal_contract(
    story_constitution_ref: &ArtifactRef,
    story_constitution: &Value,
    main_contract_ref: &ArtifactRef,
    main_contract: &Value,
    book_plan_ref: &ArtifactRef,
    book_plan: &Value,
    volume_intent_ref: &ArtifactRef,
    volume_intent: &Value,
) -> Result<Value, String> {
    if story_constitution.as_object().is_none() {
        return Err("GOAL_CONTRACT_STORY_CONSTITUTION_REQUIRED".into());
    }
    if main_contract.as_object().is_none() {
        return Err("GOAL_CONTRACT_MAIN_CONTRACT_REQUIRED".into());
    }
    if book_plan.get("planningMaturity").and_then(Value::as_str) != Some("APPROVED") {
        return Err("GOAL_CONTRACT_BOOK_PLAN_APPROVED_REQUIRED".into());
    }
    validate_volume_intent_semantics(volume_intent)
        .map_err(|_| "GOAL_CONTRACT_VOLUME_INTENT_REQUIRED".to_string())?;
    Ok(json!({
        "contractType":"GoalContractR1",
        "hard":true,
        "refs":{"storyConstitution":story_constitution_ref,"mainContract":main_contract_ref,"bookPlan":book_plan_ref,"volumeIntent":volume_intent_ref},
        "storyConstitution":story_constitution,
        "mainContract":main_contract,
        "bookPlan":book_plan,
        "volumeIntent":volume_intent
    }))
}

fn task_id(task: &Value) -> Result<&str, String> {
    task.get("taskId")
        .and_then(Value::as_str)
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| "VOLUME_PLAN_TASK_ID_REQUIRED".into())
}

pub fn validate_volume_plan_semantics(plan: &Value) -> Result<(), String> {
    validate_volume_route(plan)?;
    let tasks =
        non_empty_array(plan, "tasks").map_err(|_| "VOLUME_PLAN_TASKS_REQUIRED".to_string())?;
    if plan
        .get("routeInvariants")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        return Err("VOLUME_PLAN_ROUTE_INVARIANTS_REQUIRED".into());
    }
    if plan
        .get("requiredExitConditions")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        return Err("VOLUME_PLAN_EXIT_CONDITIONS_REQUIRED".into());
    }
    let ids = tasks
        .iter()
        .map(task_id)
        .collect::<Result<BTreeSet<_>, _>>()?;
    if ids.len() != tasks.len() {
        return Err("VOLUME_PLAN_TASK_ID_DUPLICATE".into());
    }
    for task in tasks {
        let id = task_id(task)?;
        let predicate = task
            .get("completionPredicate")
            .and_then(Value::as_object)
            .ok_or("VOLUME_PLAN_COMPLETION_PREDICATE_REQUIRED")?;
        validate_b03_completion_predicate(&Value::Object(predicate.clone()), id)?;
        for dependency in task
            .get("dependsOnTaskIds")
            .and_then(Value::as_array)
            .ok_or("VOLUME_PLAN_DEPENDENCIES_REQUIRED")?
        {
            let dependency = dependency
                .as_str()
                .ok_or("VOLUME_PLAN_DEPENDENCY_INVALID")?;
            if !ids.contains(dependency) {
                return Err(format!("VOLUME_PLAN_DANGLING_DEPENDENCY:{dependency}"));
            }
            if dependency == id {
                return Err("VOLUME_PLAN_DEPENDENCY_CYCLE".into());
            }
        }
    }
    let mut unresolved = ids.clone();
    loop {
        let ready = tasks
            .iter()
            .filter(|task| {
                task_id(task)
                    .map(|id| {
                        unresolved.contains(id)
                            && task
                                .get("dependsOnTaskIds")
                                .and_then(Value::as_array)
                                .is_some_and(|dependencies| {
                                    dependencies.iter().all(|dependency| {
                                        dependency.as_str().is_none_or(|dependency| {
                                            !unresolved.contains(dependency)
                                        })
                                    })
                                })
                    })
                    .unwrap_or(false)
            })
            .filter_map(|task| task_id(task).ok())
            .collect::<Vec<_>>();
        if ready.is_empty() {
            break;
        }
        for task_id in ready {
            unresolved.remove(task_id);
        }
    }
    if !unresolved.is_empty() {
        return Err("VOLUME_PLAN_DEPENDENCY_CYCLE".into());
    }
    let budget = plan
        .get("capacityBudget")
        .and_then(Value::as_object)
        .ok_or("VOLUME_PLAN_CAPACITY_REQUIRED")?;
    let min = budget
        .get("minChapters")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let preferred = budget
        .get("preferredChapters")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let max = budget
        .get("maxChapters")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if min < 1 || min > preferred || preferred > max {
        return Err("VOLUME_PLAN_CAPACITY_INVALID".into());
    }
    if !tasks
        .iter()
        .any(|task| task.get("class").and_then(Value::as_str) == Some("REQUIRED"))
    {
        return Err("VOLUME_PLAN_REQUIRED_TASK_MISSING".into());
    }
    Ok(())
}

/// The chapters `goal_id` is estimated to take when it is `stage` or one of
/// its steps (VD-1h: a stage's estimate shared among its steps, the first
/// ones taking the remainder).
fn stage_goal_estimate(stage: &Value, goal_id: &str) -> Option<i64> {
    let estimate = stage["estimatedChapters"].as_i64()?;
    if is_stage_goal(goal_id, stage["id"].as_str()?) {
        return Some(estimate);
    }
    let steps = stage["steps"].as_array()?;
    let index = steps.iter().position(|step| {
        step["id"]
            .as_str()
            .is_some_and(|id| is_stage_goal(goal_id, id))
    })?;
    let count = steps.len() as i64;
    Some((estimate / count + i64::from((index as i64) < estimate % count)).max(1))
}

/// The two people a relationship direction names, from the description
/// `A与B：从X走向Y` that `book_direction::apply` writes. A constraint
/// without names gives none.
fn relation_participants(description: &str) -> Option<Vec<String>> {
    let pair = description.split_once('：')?.0;
    let names = pair
        .split('与')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    (names.len() == 2).then_some(names)
}

pub fn compile_volume_plan_from_authority(
    volume_no: i64,
    volume_intent_ref: &ArtifactRef,
    volume_intent: &Value,
    goal_contract: &Value,
    project_revision: i64,
) -> Result<Value, String> {
    validate_volume_intent_semantics(volume_intent)
        .map_err(|_| "GOAL_CONTRACT_VOLUME_INTENT_REQUIRED".to_string())?;
    if project_revision < 0 {
        return Err("VOLUME_PLAN_COMPILED_REVISION_REQUIRED".into());
    }
    let source_evidence_refs = volume_intent
        .get("sourceEvidenceRefs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let continuity_refs = volume_intent
        .get("crossVolumeResponsibilityRefs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let book_plan = goal_contract
        .get("bookPlan")
        .ok_or("GOAL_CONTRACT_BOOK_PLAN_REQUIRED")?;
    // VD-1b: this volume's seed, when the book plan has one with stages.
    let seed = volume_seeds(book_plan, volume_no).next();
    let stages = volume_seeds(book_plan, volume_no)
        .flat_map(|seed| seed["stages"].as_array().into_iter().flatten())
        .collect::<Vec<_>>();
    let mut tasks = Vec::new();
    let mut previous_required: Option<String> = None;
    for goal in volume_intent
        .get("mustAchieve")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let goal_id = goal
            .get("id")
            .and_then(Value::as_str)
            .ok_or("VOLUME_PLAN_GOAL_ID_REQUIRED")?;
        // VD-1h: a stage with steps is reached through one task per step,
        // named as the step's own goal would be.
        let stage = stages.iter().find(|stage| {
            stage["id"]
                .as_str()
                .is_some_and(|id| is_stage_goal(goal_id, id))
        });
        let units = match stage.and_then(|stage| stage["steps"].as_array()) {
            Some(steps) if !steps.is_empty() => steps
                .iter()
                .filter_map(|step| {
                    let stage_id = stage?["id"].as_str()?;
                    let step_goal = format!(
                        "{}{}",
                        goal_id.strip_suffix(stage_id)?,
                        step["id"].as_str()?
                    );
                    Some((step_goal, step["goal"].clone()))
                })
                .collect::<Vec<_>>(),
            _ => vec![(
                goal_id.to_owned(),
                goal.get("description")
                    .cloned()
                    .unwrap_or_else(|| json!("完成卷目标")),
            )],
        };
        for (unit_goal, objective) in units {
            let task_id = required_task_id(&unit_goal);
            let predicate = json!({
                "kind":"TASK_EVIDENCE_RECORDED",
                "value":{"taskId":task_id,"goalId":goal_id,"evidenceType":"FINAL_CHAPTER","requiresNewEvidence":true}
            });
            let dependencies = previous_required
                .iter()
                .cloned()
                .map(Value::String)
                .collect::<Vec<_>>();
            let estimate = stages
                .iter()
                .find_map(|stage| stage_goal_estimate(stage, &unit_goal))
                .unwrap_or(1);
            tasks.push(json!({
                "taskId":task_id,
                "class":"REQUIRED",
                "objective":objective,
                "dependsOnTaskIds":dependencies,
                "continuityThreadRefs":continuity_refs,
                "reservationRefs":[],
                "completionPredicate":predicate,
                "estimatedChapterCost":{"preferred":estimate}
            }));
            previous_required = Some(task_id);
        }
    }
    // Directions for another volume wait for it; unnumbered ones apply now.
    let for_this_volume = |item: &&Value| item.get("volumeNo").is_none_or(|n| n == volume_no);
    if let Some(items) = book_plan
        .get("relationshipMacroDirections")
        .and_then(Value::as_array)
    {
        for item in items.iter().filter(for_this_volume).take(8) {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("relation");
            let mut predicate = json!({"kind":"RELATION_STATE_MATCH","value":{"relationId":id,"expectedTransition":"ADVANCED","requiresNewEvidence":true}});
            // The audit often names the relation wrong; the pair lets the
            // completion check read this chapter's own evidence instead.
            if let Some(participants) = relation_participants(
                item.get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ) {
                predicate["value"]["participants"] = json!(participants);
            }
            tasks.push(json!({
                "taskId":format!("task:optional:{id}"),
                "class":"OPTIONAL",
                "objective":item.get("description").cloned().unwrap_or_else(|| json!("观察关系变化")),
                "dependsOnTaskIds":[],
                "continuityThreadRefs":continuity_refs,
                "reservationRefs":[],
                "completionPredicate":predicate,
                "estimatedChapterCost":{"preferred":1}
            }));
        }
    }
    let mut climax_task: Option<String> = None;
    if let Some(items) = book_plan.get("majorMysteryGoals").and_then(Value::as_array) {
        for item in items.iter().filter(for_this_volume).take(1) {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("mystery");
            let task_id = format!("{CLIMAX_TASK_PREFIX}{id}");
            let mystery = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("完成本卷关键回报");
            let objective = match seed.and_then(|seed| seed["climax"].as_str()) {
                Some(climax) => format!("{climax}；{mystery}"),
                None => mystery.to_owned(),
            };
            tasks.push(json!({
                "taskId":task_id,
                "class":"CLIMAX",
                "objective":objective,
                "dependsOnTaskIds":previous_required.iter().cloned().map(Value::String).collect::<Vec<_>>(),
                "continuityThreadRefs":continuity_refs,
                "reservationRefs":[],
                "completionPredicate":{"kind":"CANON_EVENT_EXISTS","value":{"eventType":"MYSTERY_RESOLVED","mysteryId":id,"afterPlanCommit":true}},
                "estimatedChapterCost":{"preferred":2}
            }));
            climax_task = Some(task_id);
        }
    }
    let reservations = volume_intent
        .get("futureReservationRefs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    for reservation in reservations {
        tasks.push(json!({
            "taskId":format!("task:reserved:{reservation}"),
            "class":"RESERVED",
            "objective":format!("保护并在授权窗口处理保留项 {reservation}"),
            "dependsOnTaskIds":previous_required.iter().cloned().map(Value::String).collect::<Vec<_>>(),
            "continuityThreadRefs":continuity_refs,
            "reservationRefs":[reservation],
            "completionPredicate":{"kind":"FUTURE_RESERVATION_STATUS","value":{"reservationId":reservation,"requiredStatus":"FULFILLED"}},
            "estimatedChapterCost":{"preferred":1}
        }));
    }
    if tasks.is_empty() {
        return Err("VOLUME_PLAN_TASKS_REQUIRED".into());
    }
    let required_exit_conditions = tasks
        .iter()
        .filter(|task| {
            matches!(
                task.get("class").and_then(Value::as_str),
                Some("REQUIRED" | "CLIMAX" | "RESERVED")
            )
        })
        .filter_map(|task| task.get("taskId").and_then(Value::as_str))
        .map(|id| json!({"kind":"TASK_SATISFIED","value":id}))
        .collect::<Vec<_>>();
    if required_exit_conditions.is_empty() {
        return Err("VOLUME_PLAN_EXIT_CONDITIONS_REQUIRED".into());
    }
    let mut route_invariants = volume_intent
        .get("mustNotBreak")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("description").and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    route_invariants.push("所有任务必须保持 Goal Contract 的 authority 依赖".into());
    route_invariants.push("Task Reality 只能从运行时状态投影读取，不写入本计划".into());
    let chapter_range = volume_intent
        .get("targetChapterRange")
        .cloned()
        .ok_or("VOLUME_PLAN_CAPACITY_REQUIRED")?;
    let min_chapters = chapter_range
        .get("min")
        .and_then(Value::as_i64)
        .unwrap_or(1)
        .max(1);
    let preferred_chapters = chapter_range
        .get("preferred")
        .and_then(Value::as_i64)
        .unwrap_or(min_chapters)
        .max(min_chapters);
    let max_chapters = chapter_range
        .get("max")
        .and_then(Value::as_i64)
        .unwrap_or(preferred_chapters)
        .max(preferred_chapters);
    let semantic_digest = sha256_canonical(&json!({"intent":volume_intent,"goalContract":goal_contract,"tasks":tasks,"revision":project_revision})).map_err(|error| error.to_string())?;
    let payload = json!({
        "payloadSchema":"volume-plan.r1",
        "volumeIntentRef":volume_intent_ref,
        "routeVersion":1,
        "tasks":tasks,
        "routeInvariants":route_invariants,
        "requiredExitConditions":required_exit_conditions,
        "capacityBudget":{"minChapters":min_chapters,"preferredChapters":preferred_chapters,"maxChapters":max_chapters},
        "goalContractRefs":[goal_contract["refs"]["storyConstitution"].clone(),goal_contract["refs"]["mainContract"].clone(),goal_contract["refs"]["bookPlan"].clone(),goal_contract["refs"]["volumeIntent"].clone()],
        "compiledFromProjectRevision":project_revision,
        "sourceEvidenceRefs":source_evidence_refs,
        "semanticDigest":semantic_digest,
        "climaxReservation":climax_task.map(|task_id| json!({"taskId":task_id,"minRemainingCapacity":1}))
    });
    validate_volume_plan_semantics(&payload)?;
    Ok(payload)
}

/// Normalizes an explicitly supplied route against the current Goal Contract.
/// The product path normally supplies no plan and uses the deterministic
/// compiler above; this compatibility normalizer keeps older callers bounded
/// while still preventing empty invariants, exit conditions, or predicates.
pub fn normalize_volume_plan_candidate(
    mut candidate: Value,
    volume_intent_ref: &ArtifactRef,
    volume_intent: &Value,
    goal_contract: &Value,
    project_revision: i64,
) -> Result<Value, String> {
    if !candidate.is_object() {
        return Err("VOLUME_PLAN_REQUIRED".into());
    }
    candidate["payloadSchema"] = json!("volume-plan.r1");
    candidate["volumeIntentRef"] = json!(volume_intent_ref);
    if candidate
        .get("routeVersion")
        .and_then(Value::as_i64)
        .is_none_or(|version| version < 1)
    {
        candidate["routeVersion"] = json!(1);
    }
    {
        let tasks = candidate
            .get_mut("tasks")
            .and_then(Value::as_array_mut)
            .ok_or("VOLUME_PLAN_TASKS_REQUIRED")?;
        for task in tasks.iter_mut() {
            let id = task_id(task)?.to_owned();
            let predicate_kind = task
                .get("completionPredicate")
                .and_then(Value::as_object)
                .and_then(|predicate| predicate.get("kind"))
                .and_then(Value::as_str);
            if predicate_kind == Some("DONE") || predicate_kind.is_none() {
                task["completionPredicate"] = json!({
                    "kind":"TASK_EVIDENCE_RECORDED",
                    "value":{"taskId":id,"evidenceType":"FINAL_CHAPTER","requiresNewEvidence":true}
                });
            }
            if task.get("continuityThreadRefs").is_none() {
                task["continuityThreadRefs"] = json!([]);
            }
            if task.get("reservationRefs").is_none() {
                task["reservationRefs"] = json!([]);
            }
            if task.get("dependsOnTaskIds").is_none() {
                task["dependsOnTaskIds"] = json!([]);
            }
            if task.get("estimatedChapterCost").is_none() {
                task["estimatedChapterCost"] = json!({"preferred":1});
            }
        }
    }
    if candidate
        .get("routeInvariants")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        candidate["routeInvariants"] = json!([
            "所有任务必须遵循当前 Goal Contract 的硬约束",
            "Task Reality 由正式运行状态投影提供，不写入 VolumePlan"
        ]);
        if let Some(items) = volume_intent.get("mustNotBreak").and_then(Value::as_array) {
            for item in items.iter().take(8) {
                if let Some(description) = item.get("description").and_then(Value::as_str) {
                    candidate["routeInvariants"]
                        .as_array_mut()
                        .expect("route invariants array")
                        .push(json!(description));
                }
            }
        }
    }
    if candidate
        .get("requiredExitConditions")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty)
    {
        let task_ids = candidate
            .get("tasks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|task| {
                matches!(
                    task.get("class").and_then(Value::as_str),
                    Some("REQUIRED" | "CLIMAX" | "RESERVED")
                )
            })
            .filter_map(|task| task.get("taskId").and_then(Value::as_str))
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        candidate["requiredExitConditions"] = json!(task_ids
            .iter()
            .map(|id| json!({"kind":"TASK_SATISFIED","value":id}))
            .collect::<Vec<_>>());
    }
    if candidate.get("capacityBudget").is_none() {
        candidate["capacityBudget"] = volume_intent
            .get("targetChapterRange")
            .cloned()
            .map(|range| {
                json!({
                    "minChapters":range.get("min").and_then(Value::as_i64).unwrap_or(1).max(1),
                    "preferredChapters":range.get("preferred").and_then(Value::as_i64).unwrap_or(1).max(1),
                    "maxChapters":range.get("max").and_then(Value::as_i64).unwrap_or(1).max(1)
                })
            })
            .unwrap_or_else(|| json!({"minChapters":1,"preferredChapters":1,"maxChapters":1}));
    }
    let goal_contract_refs = [
        "storyConstitution",
        "mainContract",
        "bookPlan",
        "volumeIntent",
    ]
    .into_iter()
    .filter_map(|key| goal_contract.get("refs")?.get(key).cloned())
    .filter(|reference| !reference.is_null())
    .collect::<Vec<_>>();
    candidate["goalContractRefs"] = json!(goal_contract_refs);
    candidate["compiledFromProjectRevision"] = json!(project_revision);
    candidate["sourceEvidenceRefs"] = volume_intent
        .get("sourceEvidenceRefs")
        .cloned()
        .unwrap_or_else(|| json!([]));
    candidate["semanticDigest"] =
        json!(sha256_canonical(&candidate).map_err(|error| error.to_string())?);
    validate_volume_plan_semantics(&candidate)?;
    Ok(candidate)
}

/// Batch 22: the whole-book plan fields the assistant may draft a change for.
pub const BOOK_PLAN_DRAFT_FIELDS: &[&str] = &[
    "storyPromise",
    "protagonistMacroDirection",
    "endingBoundary",
    "mustAchieve",
    "mustNotBreak",
    "relationshipMacroDirections",
    "majorMysteryGoals",
    "futureReservations",
    "volumeIntentSeeds",
    "openingHypotheses",
    "globalLengthBudget",
];

/// Batch 22: the volume route fields the assistant may draft a change for.
pub const VOLUME_PLAN_DRAFT_FIELDS: &[&str] = &[
    "tasks",
    "routeInvariants",
    "requiredExitConditions",
    "capacityBudget",
    "climaxReservation",
];

/// The BookPlan check a change must pass, whether it comes from the page
/// being submitted or from an assistant draft.
pub fn validate_book_plan_change(candidate: &Value) -> Result<(), String> {
    let (candidate, _) = normalize_legacy_book_plan_payload(candidate);
    validate_book_plan_r1(&candidate).map_err(|error| format!("BOOK_PLAN_CONTRACT:{error}"))?;
    if !matches!(
        candidate.get("planningMaturity").and_then(Value::as_str),
        Some("SEED" | "APPROVED")
    ) {
        return Err("BOOK_PLAN_MATURITY_INVALID".into());
    }
    Ok(())
}

/// Batch 22: the plan change the model drafted from the owner's words
/// (`output`: `applies` and `changes`, each an existing dotted `path` into the
/// plan and its new value `after`), or `None` when the words are not about the
/// plan. Each change is an item with what the plan says now (`before`); `patch`
/// carries the whole top-level fields it touches, and the changed plan passes
/// the same owner check as a submitted change.
pub fn draft_plan_change(
    artifact_type: &str,
    artifact_id: &str,
    plan: &Value,
    output: &Value,
    fields: &[&str],
    check: impl FnOnce(&Value) -> Result<(), String>,
) -> Result<Option<Value>, String> {
    let changes = output["changes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if output["applies"] != json!(true) || changes.is_empty() {
        return Ok(None);
    }
    let mut changed = plan.clone();
    let mut items = Vec::new();
    let mut touched: Vec<&str> = Vec::new();
    for change in changes {
        let path = change["path"].as_str().unwrap_or_default();
        let invalid = || format!("PLAN_DRAFT_PATH_INVALID:{path}");
        let field = path.split('.').next().unwrap_or_default();
        if !fields.contains(&field) || change["after"].is_null() {
            return Err(invalid());
        }
        let pointer = format!("/{}", path.replace('.', "/"));
        let slot = changed.pointer_mut(&pointer).ok_or_else(invalid)?;
        let before = std::mem::replace(slot, change["after"].clone());
        items.push(json!({"path":path,"before":before,"after":change["after"]}));
        if !touched.contains(&field) {
            touched.push(field);
        }
    }
    check(&changed)?;
    let pick = |source: &Value| {
        touched
            .iter()
            .map(|field| ((*field).to_owned(), source[*field].clone()))
            .collect::<serde_json::Map<_, _>>()
    };
    Ok(Some(json!({
        "targetAuthority":{"artifactType":artifact_type,"artifactId":artifact_id},
        "items":items,
        "base":pick(plan),
        "patch":pick(&changed)
    })))
}

/// B07's semantic boundary for a Change target.  B12 may assemble the outer
/// CommitBundle, but it cannot turn a JSON patch into a planning authority
/// without this owner validation having accepted the candidate.
pub fn validate_change_target_owner(
    _connection: &Connection,
    _project_id: &str,
    artifact_type: &str,
    candidate: &Value,
    scope: &Value,
) -> Result<(), String> {
    match artifact_type {
        "BookPlan" => validate_book_plan_change(candidate)?,
        "ChapterPlan" => {
            validate_chapter_plan(candidate)?;
            let scope_chapter = scope
                .get("chapterId")
                .and_then(Value::as_str)
                .ok_or("CHAPTER_PLAN_SCOPE_REQUIRED")?;
            if candidate.get("chapterId").and_then(Value::as_str) != Some(scope_chapter) {
                return Err("CHAPTER_PLAN_CHAPTER_MISMATCH".into());
            }
        }
        _ => return Err(format!("B12_CHANGE_TARGET_UNSUPPORTED:{artifact_type}")),
    }
    Ok(())
}

/// The typed planning mutation returned to an outer B12 transaction.  The
/// owner performs all current-head and plan semantics here; B12 only embeds
/// this exact result in its CommitBundle.
#[derive(Debug, Clone)]
pub struct PlanningChangeMutation {
    pub artifact: ArtifactEnvelope,
    pub head: HeadChange,
    pub owner_receipt: Value,
}

pub struct PlanningOwner;

pub(crate) fn merge_change_patch(target: &mut Value, patch: &Value) {
    match (target.as_object_mut(), patch.as_object()) {
        (Some(target), Some(patch)) => {
            for (key, value) in patch {
                if value.is_null() {
                    target.remove(key);
                } else {
                    merge_change_patch(target.entry(key.clone()).or_insert(Value::Null), value);
                }
            }
        }
        _ => *target = patch.clone(),
    }
}

#[derive(Debug, Clone)]
struct ChapterPlanChangeSemantics {
    route_task_refs_checked: usize,
    triggered_continuity_checked: usize,
    reservation_refs_checked: usize,
    stale_refs_checked: usize,
}

fn validate_chapter_plan_change_semantics(
    connection: &Connection,
    project_id: &str,
    candidate: &Value,
    expected_scope: &Value,
) -> Result<ChapterPlanChangeSemantics, String> {
    let chapter_id = expected_scope
        .get("chapterId")
        .and_then(Value::as_str)
        .ok_or("CHAPTER_PLAN_SCOPE_REQUIRED")?;
    let context_ref: ArtifactRef = serde_json::from_value(
        candidate
            .get("contextManifestRef")
            .cloned()
            .ok_or("CONTEXT_MANIFEST_REF_REQUIRED")?,
    )
    .map_err(|error| format!("CONTEXT_MANIFEST_REF_INVALID:{error}"))?;
    if crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
        connection,
        project_id,
        &context_ref,
    )
    .map_err(|error| error.to_string())?
    .is_none()
    {
        return Err("CONTEXT_MANIFEST_NOT_FOUND".into());
    }
    let volume_id = crate::repositories::narrative::NarrativeRepository::chapter_volume_id(
        connection, project_id, chapter_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or("CHAPTER_NOT_FOUND")?;
    let route_ref = crate::repositories::narrative::NarrativeRepository::volume_plan_route(
        connection, project_id, &volume_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or("VOLUME_PLAN_NOT_FOUND")?;
    if crate::repositories::change_retcon::has_pending_stale_for_refs(
        connection,
        project_id,
        &[
            context_ref.artifact_id.as_str(),
            route_ref.artifact_id.as_str(),
        ],
    )
    .map_err(|error| error.to_string())?
    {
        return Err("PLAN_STALE".into());
    }
    let route = crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
        connection, project_id, &route_ref,
    )
    .map_err(|error| error.to_string())?
    .ok_or("VOLUME_PLAN_PAYLOAD_NOT_FOUND")?;
    let route_task_ids = route
        .get("tasks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|task| task.get("taskId").and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    if candidate
        .get("activeTaskRefs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|task_ref| {
            !route_task_ids
                .iter()
                .any(|route_task| route_task == task_ref)
        })
    {
        return Err("TASK_SCOPE_VIOLATION".into());
    }
    let project_revision = crate::repositories::narrative::NarrativeRepository::project_revision(
        connection, project_id,
    )
    .map_err(|error| error.to_string())?;
    let current_chapter_no = crate::repositories::narrative::NarrativeRepository::chapter_number(
        connection, project_id, chapter_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or("CHAPTER_NOT_FOUND")?;
    let context = crate::commands::context_input_from_authority(
        connection,
        &json!({
            "chapterId":chapter_id,
            "volumeId":volume_id,
            "currentVolumeId":volume_id,
            "currentChapter":current_chapter_no,
            "executionMode":"LONG_FORM",
            "chapterPlan":candidate
        }),
        project_id,
        project_revision,
    )?;
    let triggered_threads = context
        .continuity_threads
        .iter()
        .filter(|thread| matches!(thread.authority_level.as_str(), "A" | "B"))
        .map(|thread| thread.thread_id.clone())
        .collect::<Vec<_>>();
    validate_current_chapter_plan(
        candidate,
        chapter_id,
        &route_task_ids,
        &triggered_threads,
        horizon_capacity_after_chapter(connection, project_id, chapter_id)?,
    )?;
    let states = route_task_states(connection, project_id, &volume_id, &route)?;
    let states = states
        .iter()
        .map(|state| {
            (
                state.state_id.as_str(),
                state
                    .value
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("NOT_STARTED"),
            )
        })
        .collect::<Vec<_>>();
    validate_task_reality(candidate, &route, &states)?;
    let current_volume_no = crate::repositories::narrative::NarrativeRepository::volume_number(
        connection, project_id, &volume_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or("VOLUME_NOT_FOUND")?;
    let reservations = [
        crate::repositories::narrative::NarrativeRepository::latest_artifact_payload(
            connection, project_id, "BookPlan",
        )
        .map_err(|error| error.to_string())?,
        crate::repositories::narrative::NarrativeRepository::artifact_payload(
            connection,
            project_id,
            "VolumeIntent",
            &volume_id,
        )
        .map_err(|error| error.to_string())?,
    ]
    .into_iter()
    .flatten()
    .flat_map(|payload| {
        payload
            .get("futureReservations")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    })
    .collect::<Vec<_>>();
    let reservation_volume_numbers =
        crate::repositories::narrative::NarrativeRepository::future_reservation_volume_numbers(
            connection,
            project_id,
            &reservations,
        )
        .map_err(|error| error.to_string())?;
    validate_reservation_actions_with_volume_numbers(
        candidate,
        &reservations,
        current_volume_no,
        &reservation_volume_numbers,
    )?;
    Ok(ChapterPlanChangeSemantics {
        route_task_refs_checked: route_task_ids.len(),
        triggered_continuity_checked: triggered_threads.len(),
        reservation_refs_checked: reservations.len(),
        stale_refs_checked: 2,
    })
}

#[allow(clippy::too_many_arguments)]
impl PlanningOwner {
    /// Applies one approved typed plan operation without committing it.  The
    /// caller must later put the returned artifact and head into the same
    /// CommitBundle as the surrounding B12 lifecycle changes.
    pub fn apply_typed_change(
        connection: &Connection,
        project_id: &str,
        artifact_type: &str,
        artifact_id: &str,
        expected_version: i64,
        expected_payload_hash: &str,
        expected_scope: &Value,
        patch: &Value,
        decision_id: &str,
        command_id: &str,
        now: &str,
    ) -> Result<PlanningChangeMutation, String> {
        if !matches!(artifact_type, "BookPlan" | "ChapterPlan") {
            return Err(format!("B12_CHANGE_TARGET_UNSUPPORTED:{artifact_type}"));
        }
        if !patch.is_object() {
            return Err("B12_CHANGE_TARGET_PATCH_REQUIRED".into());
        }
        let current = crate::repositories::change_retcon::load_authority_head(
            connection,
            project_id,
            Some(artifact_type),
            Some(artifact_id),
            None,
            None,
        )
        .map_err(|error| format!("B07_DB:{error}"))?
        .ok_or_else(|| "B07_CHANGE_TARGET_NOT_FOUND".to_string())?;
        let current_scope: Value = serde_json::from_str(&current.scope_key)
            .map_err(|error| format!("B07_CHANGE_SCOPE_INVALID:{error}"))?;
        if sha256_canonical(&current_scope).map_err(|error| error.to_string())?
            != sha256_canonical(expected_scope).map_err(|error| error.to_string())?
        {
            return Err("B07_CHANGE_SCOPE_STALE".into());
        }
        if current.version != expected_version || current.payload_hash != expected_payload_hash {
            return Err("B07_CHANGE_TARGET_STALE".into());
        }
        let current_hash = sha256_canonical(&current.payload).map_err(|error| error.to_string())?;
        if current_hash != current.payload_hash {
            return Err("B07_CHANGE_HEAD_PAYLOAD_MISMATCH".into());
        }

        let mut candidate = current.payload.clone();
        merge_change_patch(&mut candidate, patch);
        validate_change_target_owner(
            connection,
            project_id,
            artifact_type,
            &candidate,
            expected_scope,
        )?;
        let chapter_semantics = (artifact_type == "ChapterPlan")
            .then(|| {
                validate_chapter_plan_change_semantics(
                    connection,
                    project_id,
                    &candidate,
                    expected_scope,
                )
            })
            .transpose()?;
        let payload_hash = sha256_canonical(&candidate).map_err(|error| error.to_string())?;
        let artifact: ArtifactEnvelope = serde_json::from_value(json!({
            "artifactId":artifact_id,
            "projectId":project_id,
            "artifactType":artifact_type,
            "scope":expected_scope,
            "version":current.version + 1,
            "schemaVersion":"m0a.artifact.v1",
            "artifactStatus":"CANDIDATE",
            "semanticLifecycle":"APPROVED_PLAN",
            "authorityLevel":"B",
            "payload":candidate,
            "payloadHash":payload_hash,
            "dependencyRefs":[],
            "provenance":{"createdBy":"B07::PlanningOwner","commandId":command_id,"decisionRefs":[decision_id]},
            "createdAt":now
        }))
        .map_err(|error| format!("B07_ARTIFACT:{error}"))?;
        let head: HeadChange = serde_json::from_value(json!({
            "artifactType":artifact_type,
            "scope":expected_scope,
            "artifactId":artifact.artifact_id,
            "version":artifact.version,
            "payloadHash":artifact.payload_hash
        }))
        .map_err(|error| format!("B07_HEAD:{error}"))?;
        let owner_receipt = json!({
            "owner":"B07::PlanningOwner",
            "operation":"apply_typed_change",
            "artifactType":artifact_type,
            "artifactId":artifact_id,
            "sourceHead":{"version":current.version,"payloadHash":current.payload_hash},
            "resultHead":{"version":artifact.version,"payloadHash":artifact.payload_hash},
            "invocationCount":1,
            "directB12HeadMutationCount":0,
            "semanticValidation":"PASS",
            "routeTaskRefsChecked":chapter_semantics.as_ref().map(|value| value.route_task_refs_checked).unwrap_or(0),
            "triggeredContinuityChecked":chapter_semantics.as_ref().map(|value| value.triggered_continuity_checked).unwrap_or(0),
            "reservationRefsChecked":chapter_semantics.as_ref().map(|value| value.reservation_refs_checked).unwrap_or(0),
            "taskRealityChecked":chapter_semantics.is_some(),
            "staleRefsChecked":chapter_semantics.as_ref().map(|value| value.stale_refs_checked).unwrap_or(0)
        });
        Ok(PlanningChangeMutation {
            artifact,
            head,
            owner_receipt,
        })
    }
}

pub fn validate_task_reality(
    chapter_plan: &Value,
    route_plan: &Value,
    task_states: &[(&str, &str)],
) -> Result<(), String> {
    for task_ref in chapter_plan
        .get("activeTaskRefs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        task_ready(task_ref, route_plan, task_states)?;
    }
    Ok(())
}

/// Whether a chapter may work on `task_ref` now: a planned, unreserved task
/// that is neither invalidated nor blocked and whose dependencies are met.
pub fn task_ready(
    task_ref: &str,
    route_plan: &Value,
    task_states: &[(&str, &str)],
) -> Result<(), String> {
    let tasks = route_plan
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or("VOLUME_PLAN_TASKS_REQUIRED")?;
    let states = task_states
        .iter()
        .copied()
        .collect::<std::collections::BTreeMap<_, _>>();
    let task = tasks
        .iter()
        .find(|item| item.get("taskId").and_then(Value::as_str) == Some(task_ref))
        .ok_or("TASK_SCOPE_VIOLATION")?;
    if task.get("class").and_then(Value::as_str) == Some("RESERVED") {
        return Err("TASK_SCOPE_VIOLATION".into());
    }
    match states.get(task_ref).copied() {
        Some("INVALIDATED") => return Err("TASK_SCOPE_VIOLATION".into()),
        Some("BLOCKED") => return Err("TASK_DEPENDENCY_UNMET".into()),
        _ => {}
    }
    for dependency in task_prerequisite_ids(task_ref, route_plan)? {
        if !states
            .get(dependency)
            .copied()
            .is_some_and(lets_the_next_go_on)
        {
            return Err("TASK_DEPENDENCY_UNMET".into());
        }
    }
    Ok(())
}

pub(crate) fn task_prerequisite_ids<'a>(
    task_ref: &str,
    route_plan: &'a Value,
) -> Result<BTreeSet<&'a str>, String> {
    let tasks = route_plan["tasks"]
        .as_array()
        .ok_or("VOLUME_PLAN_TASKS_REQUIRED")?;
    let by_id = tasks
        .iter()
        .filter_map(|task| Some((task["taskId"].as_str()?, task)))
        .collect::<std::collections::BTreeMap<_, _>>();
    let root = by_id.get(task_ref).ok_or("TASK_SCOPE_VIOLATION")?;
    let dependencies = |task: &'a Value| {
        task["dependsOnTaskIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
    };
    let mut pending = dependencies(root);
    let mut visited = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if id == task_ref {
            return Err("TASK_DEPENDENCY_UNMET".into());
        }
        if visited.insert(id) {
            pending.extend(dependencies(by_id.get(id).ok_or("TASK_DEPENDENCY_UNMET")?));
        }
    }
    Ok(visited)
}

fn lets_the_next_go_on(status: &str) -> bool {
    matches!(status, "SATISFIED" | AWAITING_EVIDENCE)
}

/// Whether a task whose `route_task_states` value this is no longer holds the
/// tasks that depend on it.
pub(crate) fn dependency_met(state: &Value) -> bool {
    state["status"].as_str().is_some_and(lets_the_next_go_on)
}

/// How a step in `steps_awaiting_evidence` reads among the states a chapter's
/// tasks are checked against. Never stored: the step itself stays open.
const AWAITING_EVIDENCE: &str = "AWAITING_EVIDENCE";

/// Owner decision 2026-11-25: a step its estimated chapters worked on without
/// proving it waits for its proof while the next one goes on; mapped to the
/// last chapter that worked on it. It is not done, and once every other step
/// is passed the volume comes back to it. `closed` steps wait for nothing.
pub(crate) fn steps_awaiting_evidence(
    connection: &libsql_rusqlite::Connection,
    (project_id, volume_id): (&str, &str),
    route: &Value,
    closed: &BTreeSet<&str>,
    before_chapter_no: i64,
) -> Result<BTreeMap<String, i64>, String> {
    let open = route["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|task| {
            task["taskId"].as_str().is_some_and(|id| {
                crate::production::is_required_stage_step(id) && !closed.contains(id)
            })
        })
        .collect::<Vec<_>>();
    if open.is_empty() {
        return Ok(BTreeMap::new());
    }
    let attempts = crate::repositories::narrative::NarrativeRepository::unproved_stage_attempts(
        connection,
        project_id,
        volume_id,
        before_chapter_no,
    )
    .map_err(|error| error.to_string())?;
    Ok(steps_left_waiting(&open, &attempts))
}

/// `steps_awaiting_evidence` from the `open` steps and, for each step and
/// objective, how many chapters worked on it without proving it and the last
/// of them.
fn steps_left_waiting(
    open: &[&Value],
    attempts: &crate::repositories::narrative::UnprovedStageAttempts,
) -> BTreeMap<String, i64> {
    let waiting = open
        .iter()
        .filter_map(|task| {
            let id = task["taskId"].as_str()?.to_owned();
            let objective = task["objective"].as_str()?.to_owned();
            let &(count, last) = attempts.get(&(id.clone(), objective))?;
            let estimate = task
                .pointer("/estimatedChapterCost/preferred")
                .and_then(Value::as_i64)
                .unwrap_or(1);
            (count >= estimate).then_some((id, last))
        })
        .collect::<BTreeMap<_, _>>();
    if waiting.len() == open.len() {
        BTreeMap::new()
    } else {
        waiting
    }
}

#[cfg(test)]
#[test]
fn a_step_waits_for_its_evidence_until_every_other_step_is_passed() {
    let step = |n: i64, objective: &str| {
        json!({"taskId":format!("step:{n}"),"objective":objective,
            "estimatedChapterCost":{"preferred":2}})
    };
    let (first, second) = (step(1, "比对碎纸"), step(2, "取回年鉴"));
    let attempts = |count| {
        [(("step:1".to_owned(), "比对碎纸".to_owned()), (count, 5))]
            .into_iter()
            .collect::<BTreeMap<_, _>>()
    };
    assert!(steps_left_waiting(&[&first, &second], &attempts(1)).is_empty());
    assert_eq!(
        steps_left_waiting(&[&first, &second], &attempts(2)),
        [("step:1".to_owned(), 5)].into_iter().collect()
    );
    // Reworded, it is another step.
    let reworded = step(1, "比对年鉴");
    assert!(steps_left_waiting(&[&reworded, &second], &attempts(2)).is_empty());
    // Step 2 is passed: the volume comes back to step 1.
    assert!(steps_left_waiting(&[&first], &attempts(2)).is_empty());
}

/// The states of the route's tasks, for checking which a chapter may work on.
pub(crate) fn route_task_states(
    connection: &libsql_rusqlite::Connection,
    project_id: &str,
    volume_id: &str,
    route: &Value,
) -> Result<Vec<crate::repositories::narrative::TaskStateRecord>, String> {
    let ids = route["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|task| task["taskId"].as_str())
        .collect::<Vec<_>>();
    let mut states =
        crate::repositories::narrative::NarrativeRepository::task_states_by_ids_complete(
            connection, project_id, &ids,
        )
        .map_err(|error| error.to_string())?;
    let closed = states
        .iter()
        .filter(|state| {
            matches!(
                state.value["status"].as_str(),
                Some("SATISFIED" | "INVALIDATED" | "BLOCKED")
            )
        })
        .map(|state| state.state_id.as_str())
        .collect();
    let mut waiting = steps_awaiting_evidence(
        connection,
        (project_id, volume_id),
        route,
        &closed,
        i64::MAX,
    )?;
    for state in &mut states {
        if waiting.remove(&state.state_id).is_some() {
            state.value["status"] = json!(AWAITING_EVIDENCE);
        }
    }
    states.extend(waiting.into_keys().map(|state_id| {
        crate::repositories::narrative::TaskStateRecord {
            state_id,
            value: json!({"status":AWAITING_EVIDENCE}),
            chapter_id: None,
        }
    }));
    Ok(states)
}

#[cfg(test)]
#[test]
fn a_satisfied_immediate_dependency_cannot_hide_a_reopened_prerequisite() {
    let route = json!({"tasks":[
        {"taskId":"task:a","class":"REQUIRED","dependsOnTaskIds":[]},
        {"taskId":"task:b","class":"REQUIRED","dependsOnTaskIds":["task:a"]},
        {"taskId":"task:c","class":"REQUIRED","dependsOnTaskIds":["task:b"]}
    ]});
    assert_eq!(
        task_ready(
            "task:c",
            &route,
            &[("task:a", "ACTIVE"), ("task:b", "SATISFIED")]
        )
        .unwrap_err(),
        "TASK_DEPENDENCY_UNMET"
    );
    assert!(task_ready(
        "task:c",
        &route,
        &[("task:a", "SATISFIED"), ("task:b", "SATISFIED")]
    )
    .is_ok());
}

pub fn validate_reservation_actions(
    plan: &Value,
    reservations: &[Value],
    current_volume_no: i64,
) -> Result<(), String> {
    validate_reservation_actions_with_volume_numbers(
        plan,
        reservations,
        current_volume_no,
        &BTreeMap::new(),
    )
}

pub fn validate_reservation_actions_with_volume_numbers(
    plan: &Value,
    reservations: &[Value],
    current_volume_no: i64,
    volume_numbers: &BTreeMap<String, i64>,
) -> Result<(), String> {
    let reservation_map = reservations
        .iter()
        .filter_map(|item| {
            item.get("reservationId")
                .and_then(Value::as_str)
                .map(|id| (id, item))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let declared_reservations = plan
        .get("reservationRefs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<std::collections::BTreeSet<_>>();
    for reference in &declared_reservations {
        if !reservation_map.contains_key(*reference) {
            return Err("FUTURE_RESERVATION_VIOLATION".into());
        }
    }
    for intent in plan
        .get("sceneExecution")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let action = intent
            .get("action")
            .or_else(|| intent.get("intent"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let reference = intent
            .get("reservationRef")
            .and_then(Value::as_str)
            .or_else(|| intent.get("reservationId").and_then(Value::as_str));
        let Some(reference) = reference else { continue };
        if !declared_reservations.contains(reference) {
            return Err("FUTURE_RESERVATION_VIOLATION".into());
        }
        let Some(reservation) = reservation_map.get(reference) else {
            return Err("FUTURE_RESERVATION_VIOLATION".into());
        };
        let reserved_for_volume_no = reservation
            .get("reservedForVolumeNo")
            .and_then(Value::as_i64);
        let reserved_for_volume_id_no = reservation
            .get("reservedForVolumeId")
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty())
            .and_then(|id| volume_numbers.get(id).copied());
        if (reservation
            .get("reservedForVolumeId")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.trim().is_empty())
            && reserved_for_volume_id_no.is_none())
            || (reserved_for_volume_no.is_some()
                && reserved_for_volume_id_no.is_some()
                && reserved_for_volume_no != reserved_for_volume_id_no)
        {
            return Err("FUTURE_RESERVATION_VIOLATION".into());
        }
        let reserved_for_volume_no = reserved_for_volume_no.or(reserved_for_volume_id_no);
        let before_reserved_volume =
            reserved_for_volume_no.is_some_and(|volume| current_volume_no < volume);
        let before_not_before = reservation
            .get("notBeforeVolumeNo")
            .and_then(Value::as_i64)
            .is_some_and(|volume| current_volume_no < volume);
        let allowed = match action {
            "FORESHADOW" => reservation.get("mayForeshadow").and_then(Value::as_bool) == Some(true),
            "REVEAL" => {
                reservation.get("mayReveal").and_then(Value::as_bool) == Some(true)
                    && !before_reserved_volume
                    && !before_not_before
            }
            _ => true,
        };
        if !allowed {
            return Err("FUTURE_RESERVATION_VIOLATION".into());
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeCapacityContext {
    pub committed_in_volume: i64,
    pub max_chapters: i64,
    pub remaining_chapter_capacity: i64,
    pub current_chapter_no: i64,
    pub current_chapter_id: Option<String>,
}

/// Resolve the volume-relative capacity and whole-book current chapter from
/// committed authority. Every planning and lifecycle projection uses this
/// result instead of deriving either value from request input.
pub fn volume_capacity_context(
    connection: &Connection,
    project_id: &str,
    volume_id: &str,
) -> Result<VolumeCapacityContext, String> {
    let metadata =
        crate::repositories::volume_lifecycle::VolumeLifecycleRepository::volume_metadata(
            connection, project_id, volume_id,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "VOLUME_NOT_FOUND".to_string())?;
    let committed_in_volume =
        crate::repositories::volume_lifecycle::VolumeLifecycleRepository::committed_chapters(
            connection, project_id, volume_id,
        )
        .map_err(|error| error.to_string())?;
    let range_capacity = metadata.chapter_end - metadata.chapter_start + 1;
    let route_ref = crate::repositories::narrative::NarrativeRepository::volume_plan_route(
        connection, project_id, volume_id,
    )
    .map_err(|error| error.to_string())?;
    let max_chapters = if let Some(route_ref) = route_ref {
        crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
            connection, project_id, &route_ref,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "VOLUME_PLAN_PAYLOAD_NOT_FOUND".to_string())?
        .pointer("/capacityBudget/maxChapters")
        .and_then(Value::as_i64)
        .unwrap_or(range_capacity)
    } else {
        range_capacity
    };
    let current_chapter_id =
        crate::repositories::narrative::NarrativeRepository::next_unsubmitted_chapter_id(
            connection, project_id, volume_id,
        )
        .map_err(|error| error.to_string())?;
    let current_chapter_no = match current_chapter_id.as_deref() {
        Some(chapter_id) => crate::repositories::narrative::NarrativeRepository::chapter_number(
            connection, project_id, chapter_id,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "CHAPTER_NOT_FOUND".to_string())?,
        None => crate::repositories::narrative::NarrativeRepository::next_chapter_number(
            connection, project_id, volume_id,
        )
        .map_err(|error| error.to_string())?
        .unwrap_or(metadata.chapter_end + 1),
    };
    let remaining_chapter_capacity = (max_chapters - committed_in_volume).max(0);
    Ok(VolumeCapacityContext {
        committed_in_volume,
        max_chapters,
        remaining_chapter_capacity,
        current_chapter_no,
        current_chapter_id,
    })
}

pub fn planning_pressure(
    remaining_chapter_capacity: i64,
    current_chapter_no: i64,
    required_remaining: i64,
    blocked_required: i64,
    exit_gap: i64,
    overdue_threads: i64,
    reservations: i64,
) -> Value {
    let remaining = remaining_chapter_capacity.max(0);
    let score = required_remaining.saturating_mul(4)
        + blocked_required.saturating_mul(6)
        + exit_gap.saturating_mul(5)
        + overdue_threads.saturating_mul(3)
        + reservations.saturating_mul(2)
        + if remaining <= 8 { 8 } else { 0 };
    let readiness_gap = required_remaining
        .saturating_mul(40)
        .saturating_add(blocked_required.saturating_mul(40))
        .saturating_add(exit_gap.saturating_mul(20));
    let climax_readiness = 100_i64.saturating_sub(readiness_gap.min(100));
    let continuity_aging = overdue_threads.saturating_mul(current_chapter_no.max(1));
    json!({
        "remainingChapterCapacity":remaining,
        "requiredTasksRemaining":required_remaining,
        "blockedRequiredTasks":blocked_required,
        "exitConditionGap":exit_gap,
        "overdueThreadPressure":overdue_threads,
        "continuityAging":continuity_aging,
        "climaxReadiness":climax_readiness,
        "reservationPressure":reservations,
        "priorityScore":score
    })
}

/// Inputs for the production planning pressure projection. Every field is
/// sourced from the authoritative route/reality/continuity readers; no plan
/// task status or shorthand `threadRef` is accepted as a substitute.
pub struct PlanningPressureInput<'a> {
    pub remaining_chapter_capacity: i64,
    pub current_chapter_no: i64,
    pub route_tasks: &'a [Value],
    pub task_reality: &'a [Value],
    pub continuity_threads: &'a [Value],
    pub reservations: &'a [Value],
    pub exit_conditions: &'a [Value],
}

/// Resolve the structured FutureReservation authority used by pressure and
/// chapter planning. A route's `reservationRefs` are only identifiers; they
/// are never treated as pressure by themselves.
pub fn future_reservation_authority(book_plan: &Value, intent: &Value) -> Vec<Value> {
    let allowed = intent
        .get("futureReservationRefs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            item.as_str()
                .or_else(|| item.get("reservationId").and_then(Value::as_str))
        })
        .collect::<BTreeSet<_>>();
    book_plan
        .get("futureReservations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|reservation| {
            reservation
                .get("reservationId")
                .and_then(Value::as_str)
                .is_some_and(|id| allowed.is_empty() || allowed.contains(id))
        })
        .map(|reservation| {
            let mut value = reservation.clone();
            if value.get("status").is_none() && value.get("lifecycle").is_none() {
                value["status"] = json!("DECLARED");
            }
            value
        })
        .collect()
}

/// Build one pressure projection for every production caller. Route task
/// refs and intent refs are merged here, then resolved against the supplied
/// authority projections, so VolumeProgress and VolumeLifecycle cannot drift.
pub fn compile_planning_pressure(
    capacity: &VolumeCapacityContext,
    route: &Value,
    intent: &Value,
    task_reality: &[Value],
    continuity_authority: &[Value],
    reservation_authority: &[Value],
) -> Value {
    let route_tasks = route
        .get("tasks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let continuity_refs = intent
        .get("crossVolumeResponsibilityRefs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .chain(route_tasks.iter().flat_map(|task| {
            task.get("continuityThreadRefs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
        }))
        .collect::<BTreeSet<_>>();
    let continuity = continuity_authority
        .iter()
        .filter(|thread| {
            thread
                .get("threadId")
                .or_else(|| thread.get("threadRef"))
                .and_then(Value::as_str)
                .is_some_and(|id| continuity_refs.contains(id))
        })
        .cloned()
        .collect::<Vec<_>>();
    let reservation_refs = route_tasks
        .iter()
        .flat_map(|task| {
            task.get("reservationRefs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
        })
        .chain(
            intent
                .get("futureReservationRefs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        )
        .collect::<BTreeSet<_>>();
    let reservations = reservation_authority
        .iter()
        .filter(|reservation| {
            reservation
                .get("reservationId")
                .and_then(Value::as_str)
                .is_some_and(|id| reservation_refs.is_empty() || reservation_refs.contains(id))
        })
        .cloned()
        .collect::<Vec<_>>();
    planning_pressure_from_authority(PlanningPressureInput {
        remaining_chapter_capacity: capacity.remaining_chapter_capacity,
        current_chapter_no: capacity.current_chapter_no,
        route_tasks: &route_tasks,
        task_reality,
        continuity_threads: &continuity,
        reservations: &reservations,
        exit_conditions: route
            .get("requiredExitConditions")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
    })
}

/// Calculate pressure from the actual B07/B06 authority inputs. The legacy
/// `planning_pressure` helper remains for frozen compatibility tests, while
/// product projections call this function so CLIMAX readiness, thread age,
/// deadlines, and task status all have explicit sources.
pub fn planning_pressure_from_authority(input: PlanningPressureInput<'_>) -> Value {
    let remaining_capacity = input.remaining_chapter_capacity.max(0);
    let status_by_task = input
        .task_reality
        .iter()
        .filter_map(|state| {
            let id = state
                .get("taskId")
                .or_else(|| state.get("stateId"))
                .and_then(Value::as_str)?;
            let status = state
                .get("status")
                .or_else(|| state.pointer("/value/status"))
                .and_then(Value::as_str)
                .unwrap_or("NOT_STARTED");
            Some((id.to_string(), status.to_string()))
        })
        .collect::<BTreeMap<_, _>>();
    let task_status = |task_id: &str| {
        status_by_task
            .get(task_id)
            .map(String::as_str)
            .unwrap_or("NOT_STARTED")
    };
    let is_required = |task: &Value| {
        matches!(
            task.get("class").and_then(Value::as_str),
            Some("REQUIRED" | "CLIMAX" | "RESERVED")
        )
    };
    let required_remaining = input
        .route_tasks
        .iter()
        .filter(|task| is_required(task))
        .filter(|task| {
            task.get("taskId")
                .and_then(Value::as_str)
                .is_none_or(|id| task_status(id) != "SATISFIED")
        })
        .count() as i64;
    let blocked_required = input
        .route_tasks
        .iter()
        .filter(|task| is_required(task))
        .filter(|task| {
            task.get("taskId")
                .and_then(Value::as_str)
                .is_some_and(|id| task_status(id) == "BLOCKED")
        })
        .count() as i64;
    let exit_gap = input
        .exit_conditions
        .iter()
        .filter(|condition| {
            if condition.get("kind").and_then(Value::as_str) == Some("TASK_SATISFIED") {
                return condition
                    .get("value")
                    .and_then(Value::as_str)
                    .is_none_or(|task_id| task_status(task_id) != "SATISFIED");
            }
            true
        })
        .count() as i64;

    let climax_tasks = input
        .route_tasks
        .iter()
        .filter(|task| task.get("class").and_then(Value::as_str) == Some("CLIMAX"))
        .collect::<Vec<_>>();
    let climax_blocked_prerequisites = climax_tasks
        .iter()
        .map(|task| {
            task.get("dependsOnTaskIds")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|task_id| task_status(task_id) != "SATISFIED")
                .count() as i64
        })
        .sum::<i64>();
    let climax_remaining_cost = climax_tasks
        .iter()
        .filter(|task| {
            task.get("taskId")
                .and_then(Value::as_str)
                .is_none_or(|id| task_status(id) != "SATISFIED")
        })
        .map(|task| {
            task.pointer("/estimatedChapterCost/preferred")
                .and_then(Value::as_i64)
                .unwrap_or(1)
        })
        .sum::<i64>();
    let climax_readiness = if climax_tasks.is_empty() {
        Value::Null
    } else if climax_blocked_prerequisites > 0 || climax_remaining_cost > remaining_capacity {
        json!(0)
    } else if climax_remaining_cost == 0 {
        json!(100)
    } else {
        json!(75)
    };

    let mut overdue_threads = 0_i64;
    let mut continuity_aging = 0_i64;
    let mut aged_threads = 0_i64;
    for thread in input.continuity_threads {
        let status = thread
            .get("logicalStatus")
            .or_else(|| thread.get("status"))
            .or_else(|| thread.get("lifecycle"))
            .and_then(Value::as_str)
            .unwrap_or("OPEN");
        if matches!(status, "RESOLVED" | "ABANDONED" | "SUPERSEDED") {
            continue;
        }
        let deadline = thread
            .get("mustResolveBeforeChapter")
            .or_else(|| thread.get("deadline"))
            .and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()));
        if deadline.is_some_and(|value| value < input.current_chapter_no) {
            overdue_threads += 1;
        }
        if let Some(last_touched) = thread
            .get("lastTouchedChapter")
            .or_else(|| thread.get("lastTouchedChapterNo"))
            .and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()))
        {
            continuity_aging += (input.current_chapter_no - last_touched).max(0);
            aged_threads += 1;
        }
    }
    let reservation_pressure = input
        .reservations
        .iter()
        .filter(|reservation| reservation.is_object())
        .filter(|reservation| {
            reservation
                .get("status")
                .or_else(|| reservation.get("lifecycle"))
                .and_then(Value::as_str)
                .is_none_or(|status| !matches!(status, "RESOLVED" | "SATISFIED" | "ABANDONED"))
        })
        .count() as i64;
    let priority_score = required_remaining.saturating_mul(4)
        + blocked_required.saturating_mul(6)
        + exit_gap.saturating_mul(5)
        + overdue_threads.saturating_mul(3)
        + reservation_pressure.saturating_mul(2)
        + if remaining_capacity <= 8 { 8 } else { 0 };
    json!({
        "remainingChapterCapacity": remaining_capacity,
        "requiredTasksRemaining": required_remaining,
        "blockedRequiredTasks": blocked_required,
        "exitConditionGap": exit_gap,
        "overdueThreadPressure": overdue_threads,
        "continuityAging": continuity_aging,
        "continuityAgedThreads": aged_threads,
        "climaxReadiness": climax_readiness,
        "climaxTaskCount": climax_tasks.len() as i64,
        "climaxBlockedPrerequisites": climax_blocked_prerequisites,
        "climaxRemainingChapterCost": climax_remaining_cost,
        "reservationPressure": reservation_pressure,
        "priorityScore": priority_score
    })
}

pub fn validate_current_chapter_plan(
    plan: &Value,
    current_chapter_id: &str,
    route_task_ids: &[String],
    triggered_threads: &[String],
    remaining_chapter_capacity: i64,
) -> Result<(), String> {
    validate_chapter_plan(plan)?;
    if plan.get("chapterId").and_then(Value::as_str) != Some(current_chapter_id) {
        return Err("CHAPTER_PLAN_CURRENT_ONLY".into());
    }
    validate_chapter_plan_horizon(plan, remaining_chapter_capacity)?;
    let route = route_task_ids.iter().collect::<BTreeSet<_>>();
    if plan
        .get("activeTaskRefs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|task| !route.contains(&task.to_string()))
    {
        return Err("TASK_SCOPE_VIOLATION".into());
    }
    let dispositions = plan
        .get("continuityActions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|action| {
            action
                .get("threadRef")
                .and_then(Value::as_str)
                .map(|thread| (thread, action))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    for thread in triggered_threads {
        let action = dispositions
            .get(thread.as_str())
            .ok_or("CONTINUITY_BRIDGE_REQUIRED")?;
        if action.get("disposition").and_then(Value::as_str) == Some("DEFER_WITH_BRIDGE")
            && action
                .get("bridge")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
        {
            return Err("CONTINUITY_BRIDGE_REQUIRED".into());
        }
    }
    Ok(())
}

/// How many tentative horizon slots a plan may preview: none to all of a
/// capacity under 3, otherwise 3 to at most 8.
pub fn horizon_slot_range(remaining_chapter_capacity: i64) -> (usize, usize) {
    let capacity = remaining_chapter_capacity.clamp(0, 8) as usize;
    (if capacity >= 3 { 3 } else { 0 }, capacity)
}

/// 2026-12-22 cost review: the model returned 2 or 8 horizon slots where the
/// contract wanted 3..capacity, and the whole 24k-token plan was sent again
/// just to re-count a tentative preview. Fit the preview deterministically on
/// every round: invalid slots are dropped, extra slots truncated, missing
/// slots filled with the same placeholder the lenient pass already used.
pub fn fit_horizon_preview(plan: &mut Value, remaining_chapter_capacity: i64) {
    let (minimum, maximum) = horizon_slot_range(remaining_chapter_capacity);
    let Some(object) = plan.as_object_mut() else {
        return;
    };
    let incoming = object.get("horizonPreview").cloned().unwrap_or(Value::Null);
    let mut fitted = Vec::new();
    for item in incoming.as_array().into_iter().flatten() {
        if fitted.len() >= maximum {
            break;
        }
        let objective = item
            .get("objective")
            .and_then(Value::as_str)
            .or_else(|| item.as_str())
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let Some(objective) = objective else {
            continue;
        };
        let slot = fitted.len() + 1;
        fitted.push(json!({
            "slotNo": slot,
            "objective": objective,
            "tentative": true
        }));
    }
    while fitted.len() < minimum {
        let slot = fitted.len() + 1;
        fitted.push(json!({
            "slotNo": slot,
            "objective": "待后续规划确定",
            "tentative": true
        }));
    }
    object.insert("horizonPreview".into(), Value::Array(fitted));
}

/// LD-1 step 2: the last lenient pass fits a plan its planner could not fix
/// to its contract, and returns what it changed for the plan reminder. A
/// short preview gets tentative slots up to the minimum; a scene with fewer
/// than two people is folded into its neighbour, and beyond the third the
/// neighbours with the fewest events together are folded into one; a
/// scene keeps at most five events, its first four and its last (the shape
/// in `craft_plan`). The
/// changes come back as one plan-craft problem.
pub fn fit_lenient_plan_shape(plan: &mut Value, remaining_chapter_capacity: i64) -> Option<String> {
    fit_horizon_preview(plan, remaining_chapter_capacity);
    use crate::craft_plan::{event_count, text, MIN_SCENE_PEOPLE, SCENE_COUNT, SCENE_EVENTS};
    let mut notes = crate::craft_plan::complete_plan_fields(plan)
        .into_iter()
        .map(|field| format!("系统补上了{field}"))
        .collect::<Vec<_>>();
    let as_problem = |notes: Vec<String>| {
        (!notes.is_empty()).then(|| {
            format!(
                "{}:{}",
                crate::craft_plan::PLAN_CRAFT_ERROR,
                notes.join("；")
            )
        })
    };
    if !plan.pointer("/craft/scenes").is_some_and(Value::is_array) {
        return as_problem(notes);
    }
    // Batch 74: landmarks are one per scene, so they follow a fold: the
    // folded scene's landmark leaves with its event, later scenes keep theirs.
    let mut landmarks = plan
        .pointer_mut("/craft/landmarks")
        .and_then(Value::as_array_mut)
        .map(std::mem::take);
    let scenes = plan
        .pointer_mut("/craft/scenes")
        .and_then(Value::as_array_mut)
        .expect("scenes checked above");
    let reported = scenes.len();
    scenes.retain(Value::is_object);
    if scenes.len() != reported {
        notes.push(format!(
            "系统剔除了 {} 个非对象场景",
            reported - scenes.len()
        ));
    }
    let people = |scene: &Value| scene["people"].as_array().map_or(0, Vec::len);
    while scenes.len() > 1 {
        // Too many scenes: the last joins the one before it (round 10: a
        // scene is one event, so the folded event waits for a later chapter).
        let Some(from) = scenes
            .iter()
            .position(|scene| people(scene) < MIN_SCENE_PEOPLE)
            .or_else(|| (scenes.len() > *SCENE_COUNT.end()).then(|| scenes.len() - 1))
        else {
            break;
        };
        let mut scene = scenes.remove(from);
        let into = &mut scenes[from.saturating_sub(1)];
        notes.push(format!(
            "系统把场景「{}」并入「{}」",
            text(&scene["place"]),
            text(&into["place"])
        ));
        if let Some(landmarks) = landmarks.as_mut() {
            let folded = (from + 1) as i64;
            landmarks.retain(|item| item["scene"].as_i64() != Some(folded));
            for item in landmarks.iter_mut() {
                if let Some(shifted) = item["scene"]
                    .as_i64()
                    .filter(|scene| *scene > folded)
                    .map(|scene| scene - 1)
                {
                    item["scene"] = json!(shifted);
                }
            }
        }
        into["conflict"] = json!(format!(
            "{}；{}",
            text(&into["conflict"]),
            text(&scene["conflict"])
        ));
        if from > 0 {
            into["readerQuestion"] = scene["readerQuestion"].take();
        }
        if let (Value::Array(people), Some(list)) =
            (scene["people"].take(), into["people"].as_array_mut())
        {
            let names = list
                .iter()
                .map(|person| person["name"].clone())
                .collect::<Vec<_>>();
            list.extend(
                people
                    .into_iter()
                    .filter(|person| !names.contains(&person["name"])),
            );
        }
        if let (Value::Array(events), Some(list)) =
            (scene["events"].take(), into["events"].as_array_mut())
        {
            list.extend(events);
        }
    }
    let most = *SCENE_EVENTS.end();
    for scene in scenes.iter_mut() {
        let count = event_count(scene);
        if count > most {
            // Round 10: a scene is one event; the rest wait for later
            // chapters rather than come back as a list of actions.
            notes.push(format!(
                "系统只留下场景「{}」的第一件事，另外 {} 件留给后面的章节",
                text(&scene["place"]),
                count - most
            ));
            if let Some(events) = scene["events"].as_array_mut() {
                events.truncate(most);
            }
        }
    }
    if let Some(landmarks) = landmarks {
        plan["craft"]["landmarks"] = json!(landmarks);
    }
    as_problem(notes)
}

pub fn validate_chapter_plan_horizon(
    plan: &Value,
    remaining_chapter_capacity: i64,
) -> Result<(), String> {
    let horizon = plan
        .get("horizonPreview")
        .and_then(Value::as_array)
        .ok_or("CHAPTER_PLAN_HORIZON_REQUIRED")?;
    let (minimum, capacity) = horizon_slot_range(remaining_chapter_capacity);
    if horizon.len() < minimum
        || horizon.len() > capacity
        || horizon
            .iter()
            .any(|slot| slot.get("tentative").and_then(Value::as_bool) != Some(true))
    {
        return Err("ROLLING_HORIZON_CAPACITY_INVALID".into());
    }
    Ok(())
}

/// Return the capacity available to preview chapters after this chapter.
/// An unsubmitted chapter reserves one slot from the volume capacity; a
/// committed chapter is already included in the committed chapter count.
pub fn horizon_capacity_after_chapter(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
) -> Result<i64, String> {
    let volume_id = crate::repositories::narrative::NarrativeRepository::chapter_volume_id(
        connection, project_id, chapter_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "CHAPTER_NOT_FOUND".to_string())?;
    let capacity = volume_capacity_context(connection, project_id, &volume_id)?;
    let status = crate::repositories::narrative::NarrativeRepository::chapter_status(
        connection, project_id, chapter_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "CHAPTER_NOT_FOUND".to_string())?;
    if status == "COMMITTED" {
        Ok(capacity.remaining_chapter_capacity)
    } else {
        Ok(capacity.remaining_chapter_capacity.saturating_sub(1))
    }
}

pub fn resolve_chapter_execution_mode(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
) -> Result<&'static str, String> {
    crate::repositories::narrative::NarrativeRepository::chapter_volume_id(
        connection, project_id, chapter_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "CHAPTER_NOT_FOUND".to_string())?;
    let book_plan_ref =
        crate::repositories::narrative::NarrativeRepository::canonical_project_head_ref(
            connection, project_id, "BookPlan",
        )
        .map_err(|error| error.to_string())?;
    if let Some(book_plan_ref) = book_plan_ref {
        let payload = crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
            connection,
            project_id,
            &book_plan_ref,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "GOAL_CONTRACT_BOOK_PLAN_REQUIRED".to_string())?;
        let (payload, _) = normalize_legacy_book_plan_payload(&payload);
        if payload.get("planningMaturity").and_then(Value::as_str) == Some("APPROVED") {
            return Ok("LONG_FORM");
        }
    }
    if crate::repositories::project_entry::is_opening_chapter(connection, project_id, chapter_id)
        .map_err(|error| error.to_string())?
    {
        return Ok("OPENING_BOOTSTRAP");
    }
    Ok("LONG_FORM")
}

fn validate_planning_owner_prerequisites(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    execution_mode: &str,
) -> Result<(), String> {
    if execution_mode == "LONG_FORM" {
        crate::gate_policy::require_long_form_policy_supported(connection, project_id)?;
    }
    for (artifact_type, error_code) in [
        (
            "StoryConstitution",
            "GOAL_CONTRACT_STORY_CONSTITUTION_REQUIRED",
        ),
        ("MainContract", "GOAL_CONTRACT_MAIN_CONTRACT_REQUIRED"),
    ] {
        crate::repositories::narrative::NarrativeRepository::canonical_project_head_ref(
            connection,
            project_id,
            artifact_type,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| error_code.to_string())?;
    }
    let book_plan_ref =
        crate::repositories::narrative::NarrativeRepository::canonical_project_head_ref(
            connection, project_id, "BookPlan",
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "GOAL_CONTRACT_BOOK_PLAN_REQUIRED".to_string())?;
    let raw_book_plan =
        crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
            connection,
            project_id,
            &book_plan_ref,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "GOAL_CONTRACT_BOOK_PLAN_REQUIRED".to_string())?;
    let (book_plan, _) = normalize_legacy_book_plan_payload(&raw_book_plan);
    validate_book_plan_r1(&book_plan)
        .map_err(|error| format!("GOAL_CONTRACT_BOOK_PLAN_INVALID|{error}"))?;
    let maturity = book_plan.get("planningMaturity").and_then(Value::as_str);
    if execution_mode == "OPENING_BOOTSTRAP" {
        if !matches!(maturity, Some("SEED" | "APPROVED")) {
            return Err("GOAL_CONTRACT_BOOK_PLAN_SEED_OR_APPROVED_REQUIRED".into());
        }
        crate::repositories::narrative::NarrativeRepository::canonical_project_head_ref(
            connection,
            project_id,
            "OpeningContract",
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "GOAL_CONTRACT_OPENING_CONTRACT_REQUIRED".to_string())?;
        return Ok(());
    }
    if maturity != Some("APPROVED") {
        return Err("GOAL_CONTRACT_BOOK_PLAN_APPROVED_REQUIRED".into());
    }
    let volume_id = crate::repositories::narrative::NarrativeRepository::chapter_volume_id(
        connection, project_id, chapter_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "CHAPTER_NOT_FOUND".to_string())?;
    let intent_ref = crate::repositories::narrative::NarrativeRepository::canonical_head_ref(
        connection,
        project_id,
        "VolumeIntent",
        &volume_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "GOAL_CONTRACT_VOLUME_INTENT_REQUIRED".to_string())?;
    let intent = crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
        connection,
        project_id,
        &intent_ref,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "GOAL_CONTRACT_VOLUME_INTENT_REQUIRED".to_string())?;
    validate_volume_intent_semantics(&intent)
        .map_err(|_| "GOAL_CONTRACT_VOLUME_INTENT_REQUIRED".to_string())?;
    let route_ref = crate::repositories::narrative::NarrativeRepository::volume_plan_route(
        connection, project_id, &volume_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "VOLUME_PLAN_NOT_FOUND".to_string())?;
    let route = crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
        connection, project_id, &route_ref,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "VOLUME_PLAN_PAYLOAD_NOT_FOUND".to_string())?;
    validate_volume_route(&route)?;
    crate::signing::require_current_signing_for_long_form_if_present(connection, project_id)?;
    Ok(())
}

pub fn preflight_chapter_plan_owner(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
) -> Result<&'static str, String> {
    let execution_mode = resolve_chapter_execution_mode(connection, project_id, chapter_id)?;
    validate_planning_owner_prerequisites(connection, project_id, chapter_id, execution_mode)?;
    Ok(execution_mode)
}

#[allow(clippy::too_many_arguments)]
/// RV-11: keep the planner's chosen task/reservation scope and reject choices
/// outside the hard scope. Only when the planner omitted a field (or the model
/// left it out before normalization) does the hard scope fill that field.
pub(crate) fn bind_planner_scope_choices(
    plan: &mut Value,
    hard_scope: &Value,
    fallback_tasks: bool,
    fallback_reservations: bool,
) -> Result<(), String> {
    let bind = |key: &str,
                scope_key: &str,
                error_code: &str,
                fallback: bool|
     -> Result<Value, String> {
        if fallback {
            return Ok(hard_scope[scope_key].clone());
        }
        let Some(items) = plan.get(key).and_then(Value::as_array) else {
            return Ok(hard_scope[scope_key].clone());
        };
        let allowed = hard_scope[scope_key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        for item in items {
            let reference = item
                .as_str()
                .ok_or_else(|| format!("{error_code}:{key}"))?;
            if !allowed.contains(reference) {
                return Err(format!("{error_code}:{reference}"));
            }
        }
        Ok(Value::Array(items.clone()))
    };
    let active_tasks = bind(
        "activeTaskRefs",
        "taskRefs",
        "B08_TASK_SCOPE_VIOLATION",
        fallback_tasks,
    )?;
    let reservation_refs = bind(
        "reservationRefs",
        "reservationRefs",
        "FUTURE_RESERVATION_VIOLATION",
        fallback_reservations,
    )?;
    plan["activeTaskRefs"] = active_tasks;
    plan["entityRefs"] = hard_scope["entityRefs"].clone();
    plan["reservationRefs"] = reservation_refs;
    plan["hardScope"] = hard_scope.clone();
    Ok(())
}

/// RV-11: deterministic submission-side reservation check. It reloads the
/// BookPlan/VolumeIntent reservation authority and the chapter plan's declared
/// reservationRefs, so a scene action cannot reference an undeclared or
/// out-of-volume reservation even if the authoring side skipped validation.
pub fn validate_chapter_reservation_authority(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    plan: &Value,
) -> Result<(), String> {
    let volume_id = crate::repositories::narrative::NarrativeRepository::chapter_volume_id(
        connection, project_id, chapter_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "CHAPTER_NOT_FOUND".to_string())?;
    let current_volume_no = crate::repositories::narrative::NarrativeRepository::volume_number(
        connection, project_id, &volume_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "VOLUME_NOT_FOUND".to_string())?;
    let reservations = [
        crate::repositories::narrative::NarrativeRepository::latest_artifact_payload(
            connection, project_id, "BookPlan",
        )
        .map_err(|error| error.to_string())?,
        crate::repositories::narrative::NarrativeRepository::artifact_payload(
            connection,
            project_id,
            "VolumeIntent",
            &volume_id,
        )
        .map_err(|error| error.to_string())?,
    ]
    .into_iter()
    .flatten()
    .flat_map(|payload| {
        payload
            .get("futureReservations")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    })
    .collect::<Vec<_>>();
    let reservation_volume_numbers =
        crate::repositories::narrative::NarrativeRepository::future_reservation_volume_numbers(
            connection,
            project_id,
            &reservations,
        )
        .map_err(|error| error.to_string())?;
    validate_reservation_actions_with_volume_numbers(
        plan,
        &reservations,
        current_volume_no,
        &reservation_volume_numbers,
    )
}

pub fn recompile_chapter_plan_owner(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    plan: &Value,
    authority_request: &Value,
    command_id: &str,
    idempotency_key: &str,
    expected_revision: i64,
    now: &str,
    model_run_id: Option<&str>,
) -> Result<CommitReceipt, String> {
    recompile_chapter_plan_owner_with_decisions(
        connection,
        project_id,
        chapter_id,
        plan,
        authority_request,
        command_id,
        idempotency_key,
        expected_revision,
        now,
        model_run_id,
        &[],
    )
}

/// Commits a chapter plan together with `decisions` (LD-1 step 2: the
/// reminder about plan problems the planner could not fix).
#[allow(clippy::too_many_arguments)]
pub fn recompile_chapter_plan_owner_with_decisions(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    plan: &Value,
    authority_request: &Value,
    command_id: &str,
    idempotency_key: &str,
    expected_revision: i64,
    now: &str,
    model_run_id: Option<&str>,
    decisions: &[Value],
) -> Result<CommitReceipt, String> {
    let execution_mode = preflight_chapter_plan_owner(connection, project_id, chapter_id)?;
    validate_chapter_plan_target(connection, project_id, chapter_id, execution_mode)?;
    let volume_id = crate::repositories::narrative::NarrativeRepository::chapter_volume_id(
        connection, project_id, chapter_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "CHAPTER_NOT_FOUND".to_string())?;
    validate_chapter_plan(plan)?;
    if plan.get("chapterId").and_then(Value::as_str) != Some(chapter_id) {
        return Err("CHAPTER_PLAN_CHAPTER_MISMATCH".into());
    }
    let context_ref: ArtifactRef = serde_json::from_value(
        plan.get("contextManifestRef")
            .cloned()
            .ok_or_else(|| "CONTEXT_MANIFEST_REF_REQUIRED".to_string())?,
    )
    .map_err(|error| format!("CONTEXT_MANIFEST_REF_INVALID:{error}"))?;
    if crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
        connection,
        project_id,
        &context_ref,
    )
    .map_err(|error| error.to_string())?
    .is_none()
    {
        return Err("CONTEXT_MANIFEST_NOT_FOUND".into());
    }
    if crate::repositories::change_retcon::has_pending_stale_for_refs(
        connection,
        project_id,
        &[context_ref.artifact_id.as_str()],
    )
    .map_err(|error| error.to_string())?
    {
        return Err("PLAN_STALE".into());
    }
    let mut context_authority = authority_request.clone();
    context_authority["executionMode"] = json!(execution_mode);
    context_authority["chapterPlan"] = plan.clone();
    let context = crate::commands::context_input_from_authority(
        connection,
        &context_authority,
        project_id,
        expected_revision,
    )?;
    let current_digest = crate::narrative::relevant_state_digest(&context)?;
    if matches!(
        crate::narrative::evaluate_plan_stale(
            plan.get("compiledFromProjectRevision")
                .and_then(Value::as_i64)
                .ok_or_else(|| "CHAPTER_PLAN_REVISION_REQUIRED".to_string())?,
            plan.get("compiledFromStateDigest")
                .and_then(Value::as_str)
                .ok_or_else(|| "CHAPTER_PLAN_STATE_DIGEST_REQUIRED".to_string())?,
            expected_revision,
            &current_digest,
        ),
        crate::narrative::PlanStaleStatus::PlanStale
    ) {
        return Err("PLAN_STALE".into());
    }
    let triggered_threads = context
        .continuity_threads
        .iter()
        .filter(|thread| matches!(thread.authority_level.as_str(), "A" | "B"))
        .map(|thread| thread.thread_id.clone())
        .collect::<Vec<_>>();
    let (route_task_ids, route_payload) = if execution_mode == "LONG_FORM" {
        let route_ref = crate::repositories::narrative::NarrativeRepository::volume_plan_route(
            connection, project_id, &volume_id,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "VOLUME_PLAN_NOT_FOUND".to_string())?;
        let route = crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
            connection, project_id, &route_ref,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "VOLUME_PLAN_PAYLOAD_NOT_FOUND".to_string())?;
        if crate::repositories::change_retcon::has_pending_stale_for_refs(
            connection,
            project_id,
            &[route_ref.artifact_id.as_str()],
        )
        .map_err(|error| error.to_string())?
        {
            return Err("PLAN_STALE".into());
        }
        let task_ids = route
            .get("tasks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|task| task.get("taskId").and_then(Value::as_str))
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        (task_ids, Some(route))
    } else {
        (context.active_task_refs.clone(), None)
    };
    let mut bound_plan = plan.clone();
    let hard_scope = crate::narrative::context_hard_scope(&context);
    bind_planner_scope_choices(
        &mut bound_plan,
        &hard_scope,
        plan.get("activeTaskRefs").and_then(Value::as_array).is_none(),
        plan.get("reservationRefs").and_then(Value::as_array).is_none(),
    )?;
    validate_current_chapter_plan(
        &bound_plan,
        chapter_id,
        &route_task_ids,
        &triggered_threads,
        horizon_capacity_after_chapter(connection, project_id, chapter_id)?,
    )?;
    if let Some(route) = route_payload.as_ref() {
        let states = route_task_states(connection, project_id, &volume_id, route)?;
        let states = states
            .iter()
            .map(|state| {
                (
                    state.state_id.as_str(),
                    state
                        .value
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("NOT_STARTED"),
                )
            })
            .collect::<Vec<_>>();
        validate_task_reality(&bound_plan, route, &states)?;
    }
    let current_volume_no = crate::repositories::narrative::NarrativeRepository::volume_number(
        connection, project_id, &volume_id,
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "VOLUME_NOT_FOUND".to_string())?;
    let reservations = [
        crate::repositories::narrative::NarrativeRepository::latest_artifact_payload(
            connection, project_id, "BookPlan",
        )
        .map_err(|error| error.to_string())?,
        crate::repositories::narrative::NarrativeRepository::artifact_payload(
            connection,
            project_id,
            "VolumeIntent",
            &volume_id,
        )
        .map_err(|error| error.to_string())?,
    ]
    .into_iter()
    .flatten()
    .flat_map(|payload| {
        payload
            .get("futureReservations")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    })
    .collect::<Vec<_>>();
    let reservation_volume_numbers =
        crate::repositories::narrative::NarrativeRepository::future_reservation_volume_numbers(
            connection,
            project_id,
            &reservations,
        )
        .map_err(|error| error.to_string())?;
    validate_reservation_actions_with_volume_numbers(
        &bound_plan,
        &reservations,
        current_volume_no,
        &reservation_volume_numbers,
    )?;
    let artifact_id = format!("plan:chapterplan:{chapter_id}");
    // Batch 11: the plan names the chapter; the row was created with a
    // placeholder before the plan existed.
    if let Some(title) = bound_plan.get("chapterTitle").and_then(Value::as_str) {
        crate::repositories::narrative::NarrativeRepository::update_chapter_title(
            connection, project_id, chapter_id, title, now,
        )
        .map_err(|error| error.to_string())?;
    }
    let version = crate::repositories::narrative::NarrativeRepository::next_artifact_version(
        connection,
        project_id,
        &artifact_id,
    )
    .map_err(|error| error.to_string())?;
    let hash = sha256_canonical(&bound_plan).map_err(|error| error.to_string())?;
    let artifact: ArtifactEnvelope = serde_json::from_value(json!({
        "artifactId":artifact_id,"projectId":project_id,"artifactType":"ChapterPlan",
        "scope":{"level":"CHAPTER","chapterId":chapter_id},"version":version,
        "schemaVersion":"m0a.artifact.v1","artifactStatus":"CANDIDATE","payload":bound_plan,
        "payloadHash":hash,"dependencyRefs":[context_ref],
        "provenance":{"createdBy":"B07::PlanningOwner","commandId":command_id,"contextManifestRef":context_ref.artifact_id,"modelRunId":model_run_id},
        "createdAt":now
    }))
    .map_err(|error| error.to_string())?;
    let bundle: CommitBundle = serde_json::from_value(json!({
        "commitId":format!("commit:{command_id}"),"projectId":project_id,"commandId":command_id,
        "idempotencyKey":idempotency_key,"expectedProjectRevision":expected_revision,
        "contractVersion":"m0a.v1","createdAt":now,"artifacts":[artifact],
        "headUpdates":[{"artifactType":"ChapterPlan","scope":{"level":"CHAPTER","chapterId":chapter_id},
            "artifactId":artifact_id,"version":version,"payloadHash":hash}],
        "decisionUpdates":decisions
    }))
    .map_err(|error| error.to_string())?;
    CommitService::commit(connection, &bundle, now).map_err(|error| error.to_string())
}

pub fn validate_chapter_plan_target(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    execution_mode: &str,
) -> Result<(), String> {
    let next_chapter = if execution_mode == "OPENING_BOOTSTRAP" {
        crate::repositories::project_entry::next_opening_chapter_id(connection, project_id)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "B08_OPENING_ORDER_REQUIRED".to_string())?
    } else {
        let volume_id = crate::repositories::narrative::NarrativeRepository::chapter_volume_id(
            connection, project_id, chapter_id,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "CHAPTER_NOT_FOUND".to_string())?;
        crate::repositories::narrative::NarrativeRepository::next_unsubmitted_chapter_id(
            connection, project_id, &volume_id,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "B08_CHAPTER_ORDER_REQUIRED".to_string())?
    };
    if next_chapter != chapter_id {
        return Err(if execution_mode == "OPENING_BOOTSTRAP" {
            "B08_OPENING_ORDER_REQUIRED"
        } else {
            "B08_CHAPTER_ORDER_REQUIRED"
        }
        .into());
    }
    let other_executable_plan_exists =
        crate::repositories::narrative::NarrativeRepository::has_other_executable_chapter_plan(
            connection, project_id, chapter_id,
        )
        .map_err(|error| error.to_string())?;
    if other_executable_plan_exists {
        return Err("B07_EXECUTABLE_PLAN_EXISTS".into());
    }
    Ok(())
}

/// B07 owner entry used by B11's opening bootstrap. The caller supplies the
/// context reference produced by B06; this owner builds only the current
/// ChapterPlan and routes it through the same validation/commit function used
/// by ordinary planning and stale recompile paths.
#[allow(clippy::too_many_arguments)]
pub fn commit_opening_chapter_plan_owner(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    context_ref: &ArtifactRef,
    authority_request: &Value,
    expected_revision: i64,
    command_id: &str,
    idempotency_key: &str,
    now: &str,
) -> Result<CommitReceipt, String> {
    let context_payload =
        crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
            connection,
            project_id,
            context_ref,
        )
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "CONTEXT_MANIFEST_NOT_FOUND".to_string())?;
    let authority = {
        let mut request = authority_request.clone();
        request["executionMode"] = json!("OPENING_BOOTSTRAP");
        request["chapterId"] = json!(chapter_id);
        request
    };
    let context_input = crate::commands::context_input_from_authority(
        connection,
        &authority,
        project_id,
        expected_revision,
    )?;
    let current_digest = crate::narrative::relevant_state_digest(&context_input)?;
    let chapter_goal = authority
        .get("openingChapterGoal")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("让主角面对一个必须主动回应的异常");
    let continuity_actions = context_input
        .continuity_threads
        .iter()
        .map(|thread| {
            json!({
                "threadRef":thread.thread_id,
                "disposition":"ADVANCE",
            })
        })
        .collect::<Vec<_>>();
    let opening_horizon = [
        json!({"slotNo":1,"objective":"展示当前异常并迫使主角选择","tentative":true}),
        json!({"slotNo":2,"objective":"给出局部回报并留下代价","tentative":true}),
        json!({"slotNo":3,"objective":"把问题推向首卷主线","tentative":true}),
    ]
    .into_iter()
    .take(horizon_capacity_after_chapter(connection, project_id, chapter_id)?.clamp(0, 8) as usize)
    .collect::<Vec<_>>();
    let plan = json!({
        "payloadSchema":"chapter-plan.r1",
        "chapterId":chapter_id,
        "compiledFromProjectRevision":expected_revision,
        "compiledFromStateDigest":current_digest,
        "contextManifestRef":context_ref,
        "chapterGoal":chapter_goal,
        "activeTaskRefs":context_input.active_task_refs,
        "continuityActions":continuity_actions,
        "requiredStateOutcomes":[],
        "forbiddenTransitions":[],
        "knowledgeBoundaries":[],
        "reservationRefs":[],
        "sceneExecution":[],
        "horizonPreview":opening_horizon
    });
    if context_payload
        .get("compiledFromStateDigest")
        .and_then(Value::as_str)
        .is_none()
    {
        return Err("CONTEXT_MANIFEST_STATE_DIGEST_MISSING".into());
    }
    recompile_chapter_plan_owner(
        connection,
        project_id,
        chapter_id,
        &plan,
        &authority,
        command_id,
        idempotency_key,
        expected_revision,
        now,
        None,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn round55_lenient_plan_preserves_scenes_when_the_model_appends_key_names() {
        let scene = |place: &str| {
            json!({
                "place":place,"conflict":"需要对照刻度","readerQuestion":"谁校准过刻度？",
                "people":[{"name":"陆照"},{"name":"师姐"}],"events":["对照刻度"]
            })
        };
        let mut plan = json!({"chapterGoal":"查明刻度来源","craft":{"scenes":[
            scene("石缝"),scene("丹房"),"readerQuestion","estimatedCharacters"
        ]}});
        let reminder = fit_lenient_plan_shape(&mut plan, 10).unwrap();
        let scenes = plan["craft"]["scenes"].as_array().unwrap();
        assert_eq!(scenes.len(), 2);
        assert_eq!(scenes[1]["place"], "丹房");
        assert!(reminder.contains("2 个非对象场景"));
    }

    #[test]
    fn a_book_plan_keeps_its_mysteries_in_step_with_what_is_recorded() {
        // Debt from P1: a revised book plan neither added nor withdrew its
        // mysteries.
        let plan = json!({"majorMysteryGoals":[
            {"id":"mystery:book:1","volumeNo":1,"description":"第 1 层：缺页记着谁的债"},
            {"id":"mystery:book:3","volumeNo":2,"description":"第 3 层：谁改了租约"}
        ]});
        let recorded = vec![
            (
                "mystery:book:1".to_owned(),
                "PROGRESSING".to_owned(),
                "第 1 层：缺页去哪了".to_owned(),
            ),
            (
                "mystery:book:2".to_owned(),
                "APPROVED".to_owned(),
                "第 2 层：师父怎么死的".to_owned(),
            ),
            (
                "mystery:book:9".to_owned(),
                "RESOLVED".to_owned(),
                "已揭开的一层".to_owned(),
            ),
        ];
        let deltas = book_mystery_deltas(&plan, "plan:book:x", 2, &recorded);
        let lifecycle = |id: &str| {
            deltas
                .iter()
                .find(|delta| delta["obligationId"] == id)
                .map(|delta| (delta["lifecycle"].clone(), delta["description"].clone()))
        };
        // Reworded: the new wording, its progress kept.
        assert_eq!(
            lifecycle("mystery:book:1"),
            Some((json!("PROGRESSING"), json!("第 1 层：缺页记着谁的债")))
        );
        // No longer planned: withdrawn.
        assert_eq!(lifecycle("mystery:book:2").unwrap().0, json!("ABANDONED"));
        // Newly planned: opened.
        assert_eq!(lifecycle("mystery:book:3").unwrap().0, json!("APPROVED"));
        // Already resolved: left as it is.
        assert_eq!(lifecycle("mystery:book:9"), None);
        assert_eq!(deltas.len(), 3);
        // Nothing changed: nothing to write.
        let same = vec![
            (
                "mystery:book:1".to_owned(),
                "APPROVED".to_owned(),
                "第 1 层：缺页记着谁的债".to_owned(),
            ),
            (
                "mystery:book:3".to_owned(),
                "APPROVED".to_owned(),
                "第 3 层：谁改了租约".to_owned(),
            ),
        ];
        assert!(book_mystery_deltas(&plan, "plan:book:x", 2, &same).is_empty());
    }

    use super::*;

    #[test]
    fn craft_plan_normalization_keeps_the_chapter_role() {
        let plan = normalize_chapter_plan_model_output(
            json!({"chapterGoal":"目标","chapterRole":"回报","unexpected":1,"sceneExecution":[]}),
            &[],
            &json!({}),
        );
        assert_eq!(plan["chapterRole"], "回报");
        assert!(plan.get("unexpected").is_none());
    }

    #[test]
    fn craft_plan_normalization_drops_an_unknown_or_null_role() {
        for role in [json!(null), json!("主线"), json!(3)] {
            let plan = normalize_chapter_plan_model_output(
                json!({"chapterGoal":"目标","chapterRole":role,"sceneExecution":[]}),
                &[],
                &json!({}),
            );
            assert!(plan.get("chapterRole").is_none());
        }
    }

    #[test]
    fn craft_plan_normalization_reads_a_nested_opening_threat_and_drops_craft_extras() {
        // Batch 17 acceptance: the planner nested `openingThreat` under
        // `craft`, the contract rejected it twice, and the retry cost two
        // model calls. It now folds from either place and the r2 contract's
        // craft shape stays clean.
        let plan = normalize_chapter_plan_model_output(
            json!({
                "chapterGoal":"目标",
                "craft":{
                    "openingThreat":{
                        "event":"沈砚接到房东的电话，说今晚十二点前不交钱就清房",
                        "deadline":"今晚十二点前",
                        "onPage":"房东把催缴单从门缝塞了进来"
                    },
                    "situationChange":{"before":"欠着房租","after":"被限期清房","stray":true},
                    "scenes":[{
                        "place":"出租屋",
                        "people":[{"name":"沈砚","wants":"保住房子","hides":"没钱","whyHere":"回家"}],
                        "conflict":"房东要清房",
                        "events":["沈砚读催缴单"],
                        "readerQuestion":"钱从哪里来"
                    }],
                    "endHook":"门外有人敲门",
                    "stray":"契约外字段"
                }
            }),
            &[],
            &json!({}),
        );
        let craft = plan["craft"].as_object().unwrap();
        assert!(craft.get("openingThreat").is_none());
        assert!(craft.get("stray").is_none());
        assert_eq!(craft["situationChange"].get("stray"), None);
        let conflict = craft["scenes"][0]["conflict"].as_str().unwrap();
        assert!(conflict.contains("今晚十二点前"), "{conflict}");
    }

    fn fx17_real_horizon_items() -> Vec<Value> {
        let fixture: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/fx17_plan_horizon_45_items.json"
        ))
        .unwrap();
        fixture["horizonPreview"].as_array().unwrap().clone()
    }

    #[test]
    fn fx17_model_horizon_beyond_capacity_is_trimmed_in_order() {
        let items = fx17_real_horizon_items();
        assert_eq!(items.len(), 45);
        for (capacity, expected) in [(8_i64, 8_usize), (20, 8), (5, 5)] {
            let plan = json!({"horizonPreview":items.clone()});
            let normalized = normalize_chapter_plan_model_output(
                plan,
                &[],
                &json!({"horizonPreviewCapacity":capacity}),
            );
            let horizon = normalized["horizonPreview"].as_array().unwrap();
            assert_eq!(horizon.len(), expected, "capacity {capacity}");
            assert_eq!(horizon[0]["objective"], items[0]["description"]);
            assert_eq!(horizon[expected - 1]["slotNo"], expected);
            assert!(validate_chapter_plan_horizon(&normalized, capacity).is_ok());
        }
    }

    #[test]
    fn fx17_horizon_items_written_as_content_are_kept() {
        let fixture: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fx17_plan_horizon_content_key.json"
        )))
        .unwrap();
        let items = fixture["horizonPreview"].as_array().unwrap().clone();
        assert_eq!(items.len(), 8);
        let normalized = normalize_chapter_plan_model_output(
            json!({"horizonPreview":items.clone()}),
            &[],
            &json!({"horizonPreviewCapacity":35}),
        );
        let horizon = normalized["horizonPreview"].as_array().unwrap();
        assert_eq!(horizon.len(), 8);
        assert_eq!(horizon[0]["objective"], items[0]["content"]);
        assert!(validate_chapter_plan_horizon(&normalized, 35).is_ok());
    }

    #[test]
    fn fx17_horizon_below_minimum_still_fails_closed() {
        let items = fx17_real_horizon_items();
        let plan = json!({"horizonPreview":items[..2].to_vec()});
        let normalized =
            normalize_chapter_plan_model_output(plan, &[], &json!({"horizonPreviewCapacity":8}));
        assert_eq!(
            validate_chapter_plan_horizon(&normalized, 8),
            Err("ROLLING_HORIZON_CAPACITY_INVALID".into())
        );
    }

    fn chapter_plan() -> Value {
        json!({"payloadSchema":"chapter-plan.r1","chapterId":"chapter:1","compiledFromProjectRevision":1,"compiledFromStateDigest":"a".repeat(64),"contextManifestRef":{"artifactId":"context:1","version":1,"payloadHash":"b".repeat(64)},"chapterGoal":"advance","activeTaskRefs":["task:required"],"continuityActions":[{"threadRef":"thread:promise","disposition":"DEFER_WITH_BRIDGE","bridge":"interrupted meeting"}],"requiredStateOutcomes":[],"forbiddenTransitions":[],"knowledgeBoundaries":[],"reservationRefs":[],"sceneExecution":[],"horizonPreview":[{"slotNo":1,"objective":"one","tentative":true},{"slotNo":2,"objective":"two","tentative":true},{"slotNo":3,"objective":"three","tentative":true}]})
    }

    fn craft_chapter_plan(title: &str) -> Value {
        json!({
            "payloadSchema":"chapter-plan.r2","chapterId":"chapter:1","chapterTitle":title,
            "compiledFromProjectRevision":1,"compiledFromStateDigest":"a".repeat(64),
            "contextManifestRef":{"artifactId":"context:1","version":1,"payloadHash":"b".repeat(64)},
            "chapterGoal":"沈砚拿到门禁记录","activeTaskRefs":[],
            "continuityActions":[],"requiredStateOutcomes":[],"forbiddenTransitions":[],
            "knowledgeBoundaries":[],"reservationRefs":[],"horizonPreview":[],
            "craft":{
                "situationChange":{"before":"没有记录","after":"拿到记录"},
                "scenes":[{"place":"档案室","people":[{"name":"沈砚","wants":"取记录","hides":"怕被发现","whyHere":"值班"}],"conflict":"门禁失效","events":["他在纸质登记本上找到记录"],"readerQuestion":"谁删的"}],
                "endHook":"登记本上少了一页"
            }
        })
    }

    #[test]
    fn batch11_a_craft_plan_names_its_chapter_and_rejects_placeholders() {
        assert!(validate_chapter_plan(&craft_chapter_plan("门禁记录少了一页")).is_ok());
        assert_eq!(
            validate_chapter_plan(&craft_chapter_plan("第3章 · 当前卷推进")),
            Err("CHAPTER_PLAN_TITLE_INVALID:placeholder".into())
        );
        assert_eq!(
            validate_chapter_plan(&craft_chapter_plan("第3章 · 开篇")),
            Err("CHAPTER_PLAN_TITLE_INVALID:placeholder".into())
        );
    }

    #[test]
    fn batch11_a_models_placeholder_prefix_is_not_kept_as_the_name() {
        let plan = craft_chapter_plan("第3章 · 门禁记录少了一页");
        let normalized = normalize_chapter_plan_model_output(
            plan,
            &[],
            &json!({
                "chapterId":"chapter:1",
                "compiledFromProjectRevision":1,
                "compiledFromStateDigest":"a".repeat(64),
                "contextManifestRef":{"artifactId":"context:1","version":1,"payloadHash":"b".repeat(64)}
            }),
        );
        assert_eq!(normalized["chapterTitle"], "门禁记录少了一页");
    }

    #[test]
    fn batch11_an_omitted_empty_list_is_filled_not_rejected() {
        let mut plan = craft_chapter_plan("门禁记录少了一页");
        let object = plan.as_object_mut().unwrap();
        object.remove("requiredStateOutcomes");
        object.remove("activeTaskRefs");
        let normalized = normalize_chapter_plan_model_output(
            plan,
            &[],
            &json!({
                "chapterId":"chapter:1",
                "compiledFromProjectRevision":1,
                "compiledFromStateDigest":"a".repeat(64),
                "contextManifestRef":{"artifactId":"context:1","version":1,"payloadHash":"b".repeat(64)}
            }),
        );
        assert_eq!(normalized["requiredStateOutcomes"], json!([]));
        assert_eq!(normalized["activeTaskRefs"], json!([]));
        assert!(validate_chapter_plan(&normalized).is_ok());
    }

    #[test]
    fn model_plan_normalization_strips_contract_extras() {
        let normalized = normalize_chapter_plan_model_output(
            json!({
                "chapterGoal":"推进",
                "activeTaskRefs":[],
                "continuityActions":[],
                "requiredStateOutcomes":[],
                "forbiddenTransitions":[],
                "knowledgeBoundaries":[],
                "reservationRefs":[],
                "sceneExecution":[],
                "horizonPreview":[],
                "from":"hallucinated"
            }),
            &[],
            &json!({
                "chapterId":"chapter:bound",
                "compiledFromProjectRevision":7,
                "compiledFromStateDigest":"a".repeat(64),
                "contextManifestRef":{"artifactId":"context:bound","version":1,"payloadHash":"b".repeat(64)}
            }),
        );
        assert!(normalized.get("from").is_none());
    }

    #[test]
    fn rv11_reference_lists_returned_as_objects_are_kept_as_strings() {
        let mut plan = craft_chapter_plan("门禁记录少了一页");
        plan["reservationRefs"] = json!([
            {"ref":"loop:rfid-chip","reservedFor":"data-packet-decoding","status":"ACTIVE"},
            "reservation:future:id",
            {"nothing":true}
        ]);
        plan["activeTaskRefs"] = json!([{"taskId":"task:1"}, 7, "task:1"]);
        let normalized = normalize_chapter_plan_model_output(
            plan,
            &[],
            &json!({"horizonPreviewCapacity":8}),
        );
        assert_eq!(
            normalized["reservationRefs"],
            json!(["loop:rfid-chip", "reservation:future:id"])
        );
        assert_eq!(normalized["activeTaskRefs"], json!(["task:1"]));
    }

    #[test]
    fn batch74_landmarks_are_kept_and_cleaned() {
        let mut plan = craft_chapter_plan("门禁记录少了一页");
        plan["craft"]["landmarks"] = json!([
            {"scene":1.0,"action":" 把登记本翻到最后一页 ","newConsequence":" 发现缺页的记录指向夜班 "},
            {"scene":2,"action":"   ","newConsequence":"不该保留"},
            {"scene":3,"action":"把断掉的封条收进口袋","newConsequence":"确认有人夜里进过档案室","extra":"drop"}
        ]);
        let normalized = normalize_chapter_plan_model_output(
            plan,
            &[],
            &json!({
                "chapterId":"chapter:1",
                "compiledFromProjectRevision":1,
                "compiledFromStateDigest":"a".repeat(64),
                "contextManifestRef":{"artifactId":"context:1","version":1,"payloadHash":"b".repeat(64)}
            }),
        );
        assert_eq!(
            normalized["craft"]["landmarks"],
            json!([
                {"scene":1,"action":"把登记本翻到最后一页","newConsequence":"发现缺页的记录指向夜班"},
                {"scene":3,"action":"把断掉的封条收进口袋","newConsequence":"确认有人夜里进过档案室"}
            ])
        );
        assert!(validate_chapter_plan(&normalized).is_ok());
    }

    #[test]
    fn model_plan_normalization_repairs_only_typed_container_shapes() {
        let plan = json!({
            "requiredStateOutcomes":["完成首次委托"],
            "forbiddenTransitions":["不得揭晓幕后者"],
            "continuityActions":["继续追查"],
            "horizonPreview":["发现代价","主动追查","锁定线索"]
        });
        let bindings = json!({
            "chapterId":"chapter:bound",
            "compiledFromProjectRevision":7,
            "compiledFromStateDigest":"a".repeat(64),
            "contextManifestRef":{"artifactId":"context:bound","version":1,"payloadHash":"b".repeat(64)}
        });
        let normalized = normalize_chapter_plan_model_output(plan, &[], &bindings);
        assert_eq!(normalized["payloadSchema"], "chapter-plan.r1");
        assert_eq!(normalized["chapterId"], "chapter:bound");
        assert_eq!(normalized["compiledFromProjectRevision"], 7);
        assert_eq!(
            normalized["requiredStateOutcomes"][0]["kind"],
            "MODEL_STATED"
        );
        assert_eq!(
            normalized["forbiddenTransitions"][0]["value"],
            "不得揭晓幕后者"
        );
        assert_eq!(normalized["continuityActions"], json!([]));
        assert_eq!(normalized["horizonPreview"][0]["slotNo"], 1);
        assert_eq!(normalized["horizonPreview"][0]["tentative"], true);

        let knowledge_boundary = normalize_chapter_plan_model_output(
            json!({"knowledgeBoundaries":[{"entityId":"entity:hero","factId":"fact:secret","state":"BELIEVES_TRUE","constraint":"不得越权知晓"}]}),
            &[],
            &bindings,
        );
        assert!(knowledge_boundary["knowledgeBoundaries"][0].is_string());
        assert!(knowledge_boundary["knowledgeBoundaries"][0]
            .as_str()
            .unwrap()
            .contains("fact:secret"));

        let with_required_thread = normalize_chapter_plan_model_output(
            json!({"continuityActions":["不能推断对应线程"]}),
            &["thread:required".into()],
            &bindings,
        );
        assert_eq!(
            with_required_thread["continuityActions"][0],
            "不能推断对应线程"
        );

        let aliased = normalize_chapter_plan_model_output(
            json!({
                "requiredStateOutcomes":[{"outcomeId":"FIRST_CASE","stateKey":"case.status","value":"DONE","description":"完成委托"}],
                "forbiddenTransitions":[{"transitionId":"NO_REVEAL","description":"不得揭晓"}],
                "horizonPreview":[{"horizonId":"H1","description":"追查线索","refs":[]}]
            }),
            &[],
            &bindings,
        );
        let typed = normalize_chapter_plan_model_output(
            json!({"requiredStateOutcomes":[{"type":"FACT_VERIFICATION","description":"必须有新证据"}]}),
            &[],
            &bindings,
        );
        assert_eq!(
            typed["requiredStateOutcomes"][0]["kind"],
            "FACT_VERIFICATION"
        );
        assert_eq!(typed["requiredStateOutcomes"][0]["value"], "必须有新证据");
        assert_eq!(
            aliased["requiredStateOutcomes"][0],
            json!({"kind":"case.status","value":"DONE"})
        );
        assert_eq!(
            aliased["forbiddenTransitions"][0],
            json!({"kind":"NO_REVEAL","value":"不得揭晓"})
        );
        assert_eq!(
            aliased["horizonPreview"][0],
            json!({"slotNo":1,"objective":"追查线索","tentative":true})
        );
        assert_eq!(aliased["horizonPreview"].as_array().unwrap().len(), 1);
        assert!(aliased["horizonPreview"]
            .as_array()
            .unwrap()
            .iter()
            .all(|slot| slot["tentative"] == true));
    }

    #[test]
    fn model_plan_normalization_drops_unbound_continuity_and_horizon_items_without_threads() {
        let normalized = normalize_chapter_plan_model_output(
            json!({
                "continuityActions":[{"type":"STATE_INHERITANCE","description":"继承状态"}],
                "horizonPreview":[{"type":"LOCATION_SHIFT","target":"未知地点"}]
            }),
            &[],
            &json!({
                "chapterId":"chapter:bound",
                "compiledFromProjectRevision":7,
                "compiledFromStateDigest":"a".repeat(64),
                "contextManifestRef":{"artifactId":"context:bound","version":1,"payloadHash":"b".repeat(64)}
            }),
        );
        assert_eq!(normalized["continuityActions"], json!([]));
        assert_eq!(normalized["horizonPreview"], json!([]));
    }

    #[test]
    fn model_plan_normalization_wraps_untyped_outcome_objects_as_model_stated() {
        let normalized = normalize_chapter_plan_model_output(
            json!({
                "requiredStateOutcomes":[{"factId":"fact:new","predicate":"OBSERVED","objectJson":{"ok":true}}],
                "forbiddenTransitions":[{"target":"entity:unknown","reason":"不得越权"}]
            }),
            &[],
            &json!({
                "chapterId":"chapter:bound",
                "compiledFromProjectRevision":7,
                "compiledFromStateDigest":"a".repeat(64),
                "contextManifestRef":{"artifactId":"context:bound","version":1,"payloadHash":"b".repeat(64)}
            }),
        );
        assert_eq!(
            normalized["requiredStateOutcomes"][0]["kind"],
            "MODEL_STATED"
        );
        assert!(normalized["requiredStateOutcomes"][0]["value"]["factId"].is_string());
        assert_eq!(
            normalized["forbiddenTransitions"][0]["kind"],
            "MODEL_STATED"
        );
        assert!(normalized["forbiddenTransitions"][0]["value"]["reason"].is_string());
    }

    #[test]
    fn chapter_plan_rejects_reserved_reveal_and_out_of_route_task() {
        let mut plan = chapter_plan();
        plan["sceneExecution"] = json!([{ "action":"REVEAL", "reservationRef":"secret:v5" }]);
        assert_eq!(
            validate_reservation_actions(
                &plan,
                &[json!({"reservationId":"secret:v5","mayForeshadow":true,"mayReveal":false})],
                3
            ),
            Err("FUTURE_RESERVATION_VIOLATION".into())
        );
        plan["sceneExecution"] = json!([]);
        plan["activeTaskRefs"] = json!(["task:future"]);
        assert_eq!(
            validate_current_chapter_plan(
                &plan,
                "chapter:1",
                &["task:required".into()],
                &["thread:promise".into()],
                8,
            ),
            Err("TASK_SCOPE_VIOLATION".into())
        );
    }

    #[test]
    fn chapter_plan_rejects_reveal_before_reserved_volume_id() {
        let mut plan = chapter_plan();
        plan["reservationRefs"] = json!(["reservation:future:id"]);
        plan["sceneExecution"] = json!([{
            "action":"REVEAL",
            "reservationRef":"reservation:future:id"
        }]);
        let reservations = [json!({
            "reservationId":"reservation:future:id",
            "reservedForVolumeId":"volume:5",
            "mayForeshadow":true,
            "mayReveal":true
        })];
        let volume_numbers = BTreeMap::from([("volume:5".to_string(), 5)]);
        assert_eq!(
            validate_reservation_actions_with_volume_numbers(
                &plan,
                &reservations,
                1,
                &volume_numbers,
            ),
            Err("FUTURE_RESERVATION_VIOLATION".into())
        );
    }

    #[test]
    fn rv11_binder_keeps_the_planner_scope_and_rejects_out_of_scope_choices() {
        let hard_scope = json!({
            "taskRefs":["task:prerequisite","task:actual"],
            "reservationRefs":["reservation:future:id"],
            "entityRefs":["entity:actual:linzhou"]
        });
        let mut plan = json!({
            "activeTaskRefs":["task:actual"],
            "reservationRefs":[]
        });
        bind_planner_scope_choices(&mut plan, &hard_scope, false, false).unwrap();
        assert_eq!(plan["activeTaskRefs"], json!(["task:actual"]));
        assert_eq!(plan["reservationRefs"], json!([]));
        assert_eq!(plan["entityRefs"], hard_scope["entityRefs"]);
        let mut plan = json!({"activeTaskRefs":["task:future"],"reservationRefs":[]});
        assert_eq!(
            bind_planner_scope_choices(&mut plan, &hard_scope, false, false),
            Err("B08_TASK_SCOPE_VIOLATION:task:future".into())
        );
        let mut plan = json!({"activeTaskRefs":[],"reservationRefs":["reservation:future:other"]});
        assert_eq!(
            bind_planner_scope_choices(&mut plan, &hard_scope, false, false),
            Err("FUTURE_RESERVATION_VIOLATION:reservation:future:other".into())
        );
        // Only an omitted field falls back to the full hard scope.
        let mut plan = json!({});
        bind_planner_scope_choices(&mut plan, &hard_scope, true, true).unwrap();
        assert_eq!(plan["activeTaskRefs"], json!(["task:prerequisite","task:actual"]));
        assert_eq!(plan["reservationRefs"], json!(["reservation:future:id"]));
    }

    #[test]
    fn rv11_scene_reservation_must_be_declared_in_the_plan() {
        let mut plan = chapter_plan();
        plan["reservationRefs"] = json!([]);
        plan["sceneExecution"] = json!([{
            "action":"REVEAL",
            "reservationRef":"reservation:future:id"
        }]);
        let reservations = [json!({
            "reservationId":"reservation:future:id",
            "mayForeshadow":true,
            "mayReveal":true
        })];
        assert_eq!(
            validate_reservation_actions_with_volume_numbers(
                &plan,
                &reservations,
                1,
                &BTreeMap::new(),
            ),
            Err("FUTURE_RESERVATION_VIOLATION".into())
        );
        // Declaring it in reservationRefs makes the same scene action pass.
        plan["reservationRefs"] = json!(["reservation:future:id"]);
        assert!(validate_reservation_actions_with_volume_numbers(
            &plan,
            &reservations,
            1,
            &BTreeMap::new(),
        )
        .is_ok());
    }

    #[test]
    fn chapter_plan_requires_bridge_and_tentative_horizon() {
        let mut plan = chapter_plan();
        plan["continuityActions"][0]["bridge"] = Value::Null;
        assert_eq!(
            validate_current_chapter_plan(
                &plan,
                "chapter:1",
                &["task:required".into()],
                &["thread:promise".into()],
                8,
            ),
            Err("CONTINUITY_BRIDGE_REQUIRED".into())
        );
        plan["continuityActions"][0]["bridge"] = json!("bridge");
        plan["horizonPreview"][0]["tentative"] = json!(false);
        assert!(validate_current_chapter_plan(
            &plan,
            "chapter:1",
            &["task:required".into()],
            &["thread:promise".into()],
            8,
        )
        .is_err());
    }

    #[test]
    fn book_approval_and_volume_route_fail_closed_on_static_truth() {
        let seed = json!({"payloadSchema":"book-plan.r1","planningMaturity":"SEED","storyPromise":"promise","protagonistMacroDirection":"direction","endingBoundary":"end","mustNotBreak":[],"openingHypotheses":[],"globalLengthBudget":{"preferredWords":1000}});
        assert_eq!(
            approve_book_plan(&seed, false, &[], &[], &OpeningActualState::default(), None),
            Err("BOOK_PLAN_SIGNING_REQUIRED".into())
        );
        let route = json!({"payloadSchema":"volume-plan.r1","volumeIntentRef":{"artifactId":"intent:1","version":1,"payloadHash":"a".repeat(64)},"routeVersion":1,"tasks":[],"routeInvariants":[],"requiredExitConditions":[],"capacityBudget":{"minChapters":1,"preferredChapters":2,"maxChapters":3},"chapters":[]});
        assert_eq!(
            validate_volume_route(&route),
            Err("VOLUME_PLAN_STATIC_CHAPTERS_FORBIDDEN".into())
        );
    }

    #[test]
    fn a_drafted_book_plan_change_shows_before_and_after_and_passes_the_owner_check() {
        let plan = json!({"payloadSchema":"book-plan.r1","planningMaturity":"SEED","storyPromise":"旧承诺","protagonistMacroDirection":"direction","endingBoundary":"end","mustNotBreak":[],"openingHypotheses":[],"globalLengthBudget":{"preferredWords":1000}});
        let draft = draft_plan_change(
            "BookPlan",
            "book-plan:1",
            &plan,
            &json!({"applies":true,"changes":[{"path":"storyPromise","after":"新承诺"}]}),
            BOOK_PLAN_DRAFT_FIELDS,
            validate_book_plan_change,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            draft["targetAuthority"],
            json!({"artifactType":"BookPlan","artifactId":"book-plan:1"})
        );
        assert_eq!(
            draft["items"][0],
            json!({"path":"storyPromise","before":"旧承诺","after":"新承诺"})
        );
        assert_eq!(draft["base"]["storyPromise"], "旧承诺");
        assert_eq!(draft["patch"]["storyPromise"], "新承诺");
        // The plan itself is not changed.
        assert_eq!(plan["storyPromise"], "旧承诺");
    }

    #[test]
    fn a_drafted_plan_change_refuses_fields_and_paths_it_cannot_touch() {
        let plan = json!({"payloadSchema":"book-plan.r1","planningMaturity":"SEED","storyPromise":"旧承诺","protagonistMacroDirection":"direction","endingBoundary":"end","mustNotBreak":[],"openingHypotheses":[],"globalLengthBudget":{"preferredWords":1000}});
        for change in [
            json!({"path":"planningMaturity","after":"APPROVED"}),
            json!({"path":"storyPromise.missing","after":"新"}),
            json!({"path":"storyPromise","after":null}),
        ] {
            let error = draft_plan_change(
                "BookPlan",
                "book-plan:1",
                &plan,
                &json!({"applies":true,"changes":[change]}),
                BOOK_PLAN_DRAFT_FIELDS,
                validate_book_plan_change,
            )
            .unwrap_err();
            assert!(error.starts_with("PLAN_DRAFT_PATH_INVALID"), "{error}");
        }
        let none = draft_plan_change(
            "BookPlan",
            "book-plan:1",
            &plan,
            &json!({"applies":false,"changes":[]}),
            BOOK_PLAN_DRAFT_FIELDS,
            validate_book_plan_change,
        )
        .unwrap();
        assert!(none.is_none());
    }

    #[test]
    fn a_drafted_volume_route_change_keeps_the_route_contract() {
        let route = json!({
            "payloadSchema":"volume-plan.r1",
            "volumeIntentRef":{"artifactId":"intent:1","version":1,"payloadHash":"a".repeat(64)},
            "routeVersion":1,
            "tasks":[{"taskId":"task:1","class":"REQUIRED","objective":"比对碎纸","dependsOnTaskIds":[],"continuityThreadRefs":[],"reservationRefs":[],"completionPredicate":{"kind":"TASK_EVIDENCE_RECORDED","value":{}},"estimatedChapterCost":{"preferred":2}}],
            "routeInvariants":["不提前写出卷末高潮"],
            "requiredExitConditions":[{"kind":"TASK_SATISFIED","value":"task:1"}],
            "capacityBudget":{"minChapters":1,"preferredChapters":2,"maxChapters":3}
        });
        let draft = draft_plan_change(
            "VolumePlan",
            "volume-plan:1",
            &route,
            &json!({"applies":true,"changes":[{"path":"tasks.0.objective","after":"比对碎纸和扫描件"}]}),
            VOLUME_PLAN_DRAFT_FIELDS,
            validate_volume_route,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            draft["items"][0],
            json!({"path":"tasks.0.objective","before":"比对碎纸","after":"比对碎纸和扫描件"})
        );
        assert_eq!(draft["patch"]["tasks"][0]["objective"], "比对碎纸和扫描件");
        // A route breaking the contract is refused, not shown as a draft.
        let error = draft_plan_change(
            "VolumePlan",
            "volume-plan:1",
            &route,
            &json!({"applies":true,"changes":[{"path":"tasks.0.class","after":"UNKNOWN"}]}),
            VOLUME_PLAN_DRAFT_FIELDS,
            validate_volume_route,
        )
        .unwrap_err();
        assert!(error.starts_with("VOLUME_PLAN_CONTRACT"), "{error}");
    }

    #[test]
    fn pressure_rises_for_required_blocked_and_exit_constraints() {
        let calm = planning_pressure(30, 10, 1, 0, 0, 0, 0);
        let pressured = planning_pressure(5, 35, 3, 1, 2, 1, 1);
        assert!(
            pressured["priorityScore"].as_i64().unwrap() > calm["priorityScore"].as_i64().unwrap()
        );
        assert_eq!(pressured["remainingChapterCapacity"], 5);
        assert_eq!(calm["climaxReadiness"], 60);
        assert_eq!(calm["continuityAging"], 0);
    }

    #[test]
    fn authority_pressure_reads_climax_reality_and_thread_timing() {
        let tasks = vec![
            json!({"taskId":"task:climax","class":"CLIMAX","dependsOnTaskIds":["task:prereq"],"estimatedChapterCost":{"preferred":2}}),
            json!({"taskId":"task:prereq","class":"REQUIRED","dependsOnTaskIds":[],"estimatedChapterCost":{"preferred":1}}),
        ];
        let reality = vec![
            json!({"stateId":"task:climax","value":{"status":"NOT_STARTED"}}),
            json!({"stateId":"task:prereq","value":{"status":"BLOCKED"}}),
        ];
        let threads = vec![json!({
            "threadId":"thread:promise",
            "lifecycle":"PROGRESSING",
            "mustResolveBeforeChapter":3,
            "lastTouchedChapterNo":1
        })];
        let pressure = planning_pressure_from_authority(PlanningPressureInput {
            remaining_chapter_capacity: 4,
            current_chapter_no: 4,
            route_tasks: &tasks,
            task_reality: &reality,
            continuity_threads: &threads,
            reservations: &[],
            exit_conditions: &[],
        });
        assert_eq!(pressure["climaxReadiness"], 0);
        assert_eq!(pressure["climaxBlockedPrerequisites"], 1);
        assert_eq!(pressure["overdueThreadPressure"], 1);
        assert_eq!(pressure["continuityAging"], 3);
    }

    #[test]
    fn authority_pressure_without_climax_is_schema_neutral() {
        let pressure = planning_pressure_from_authority(PlanningPressureInput {
            remaining_chapter_capacity: 9,
            current_chapter_no: 1,
            route_tasks: &[],
            task_reality: &[],
            continuity_threads: &[],
            reservations: &[],
            exit_conditions: &[],
        });
        assert!(pressure["climaxReadiness"].is_null());
        assert_eq!(pressure["climaxTaskCount"], 0);
    }

    #[test]
    fn pressure_does_not_count_ref_only_reservations() {
        let route = json!({"tasks":[],"requiredExitConditions":[]});
        let intent = json!({"futureReservationRefs":["reservation:future"]});
        let ref_only = vec![json!("reservation:future")];
        let object = vec![
            json!({"reservationId":"reservation:future","status":"DECLARED","mayReveal":false}),
        ];
        let capacity = VolumeCapacityContext {
            committed_in_volume: 1,
            max_chapters: 10,
            remaining_chapter_capacity: 9,
            current_chapter_no: 2,
            current_chapter_id: Some("chapter:2".into()),
        };
        assert_eq!(
            compile_planning_pressure(&capacity, &route, &intent, &[], &[], &ref_only)
                ["reservationPressure"],
            0
        );
        assert_eq!(
            compile_planning_pressure(&capacity, &route, &intent, &[], &[], &object)
                ["reservationPressure"],
            1
        );
    }

    #[test]
    fn task_reality_rejects_unmet_dependency_blocked_invalidated_and_reserved() {
        let chapter = json!({"activeTaskRefs":["task:b"]});
        let route = json!({"tasks":[{"taskId":"task:a","class":"REQUIRED","dependsOnTaskIds":[],"objective":"a"},{"taskId":"task:b","class":"REQUIRED","dependsOnTaskIds":["task:a"],"objective":"b"}]});
        assert_eq!(
            validate_task_reality(
                &chapter,
                &route,
                &[("task:a", "ACTIVE"), ("task:b", "ACTIVE")]
            ),
            Err("TASK_DEPENDENCY_UNMET".into())
        );
        assert!(validate_task_reality(
            &chapter,
            &route,
            &[("task:a", "SATISFIED"), ("task:b", "ACTIVE")]
        )
        .is_ok());
        assert_eq!(
            validate_task_reality(
                &chapter,
                &route,
                &[("task:a", "SATISFIED"), ("task:b", "INVALIDATED")]
            ),
            Err("TASK_SCOPE_VIOLATION".into())
        );
        let reserved_route = json!({"tasks":[{"taskId":"task:b","class":"RESERVED","dependsOnTaskIds":[],"objective":"reserved"}]});
        assert_eq!(
            validate_task_reality(&chapter, &reserved_route, &[("task:b", "ACTIVE")]),
            Err("TASK_SCOPE_VIOLATION".into())
        );
    }

    #[test]
    fn a_scene_written_as_one_event_sentence_becomes_a_one_event_list() {
        // Batch 74 live run: a scene's events written as one sentence made the
        // r2 contract reject the plan after three attempts.
        let plan = json!({
            "craft":{"scenes":[{
                "place":"户籍司值房","people":[{"name":"沈砚","wants":"抄完","hides":"怕","whyHere":"当值"}],
                "conflict":"名字在褪色","events":"沈砚低头抄写时，发现工牌背面的名字正一划一划地淡去。","readerQuestion":"谁在抹掉他？"
            }],"endHook":"名字消失了"}
        });
        let normalized = normalize_chapter_plan_model_output(plan, &[], &json!({}));
        assert_eq!(
            normalized["craft"]["scenes"][0]["events"],
            json!(["沈砚低头抄写时，发现工牌背面的名字正一划一划地淡去。"])
        );
    }
}
