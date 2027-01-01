use crate::generated::types::{
    CanonDelta, DecisionUpdate, DependencyEdge, ForeshadowDelta, GateCertificate, JobUpdate,
    KnowledgeDelta, ObligationDelta, ReaderDesireDelta, StateDelta,
};
use crate::hash::sha256_canonical;
use libsql_rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn invalid(message: impl Into<String>) -> super::CommitError {
    super::CommitError::ContractInvalid(message.into())
}

fn map_json(map: Option<&BTreeMap<String, Value>>) -> Result<String, super::CommitError> {
    Ok(serde_json::to_string(map.unwrap_or(&BTreeMap::new()))?)
}

fn payload_string(map: Option<&BTreeMap<String, Value>>, key: &str) -> Option<String> {
    map.and_then(|value| value.get(key))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

fn payload_i64(map: Option<&BTreeMap<String, Value>>, key: &str) -> Option<i64> {
    map.and_then(|value| value.get(key)).and_then(Value::as_i64)
}

fn payload_json(map: Option<&BTreeMap<String, Value>>, key: &str) -> Option<String> {
    map.and_then(|value| value.get(key)).map(Value::to_string)
}

fn source_artifact(
    payload: Option<&BTreeMap<String, Value>>,
    fallback: Option<(&str, i64)>,
) -> Result<(String, i64), super::CommitError> {
    let id = payload_string(payload, "sourceArtifactId")
        .or_else(|| fallback.map(|(id, _)| id.to_string()))
        .ok_or_else(|| invalid("missing source artifact id"))?;
    let version = payload_i64(payload, "sourceVersion")
        .or_else(|| fallback.map(|(_, version)| version))
        .ok_or_else(|| invalid("missing source artifact version"))?;
    Ok((id, version))
}

fn row_exists(
    connection: &Connection,
    sql: &str,
    params: impl libsql_rusqlite::Params,
) -> Result<bool, super::CommitError> {
    Ok(connection.query_row(sql, params, |row| row.get(0))?)
}

/// A broken constraint names the delta that broke it; other errors (a busy
/// database among them) pass through as they are.
fn in_delta(error: super::CommitError, delta: impl FnOnce() -> String) -> super::CommitError {
    match error {
        super::CommitError::Sqlite(libsql_rusqlite::Error::SqliteFailure(failure, message))
            if failure.code == libsql_rusqlite::ErrorCode::ConstraintViolation =>
        {
            let message = message.unwrap_or_else(|| failure.to_string());
            super::CommitError::DeltaConstraint(format!("{message} (in {})", delta()))
        }
        other => other,
    }
}

/// The GatePolicy predicates whose newest value replaces the previous one.
fn is_single_valued_predicate(predicate: &str) -> bool {
    matches!(
        predicate,
        "alive" | "location" | "faction" | "identity" | "realm" | "status"
    )
}

/// Chapter order used to keep late confirmations from rolling back later
/// chapters. The chapters table is authoritative; synthetic test databases
/// fall back to the trailing number in ids such as `chapter:3`.
fn chapter_ordinal(
    connection: &Connection,
    project_id: &str,
    chapter_id: Option<&str>,
) -> Option<i64> {
    let chapter_id = chapter_id?;
    if let Ok(Some(number)) = connection
        .query_row(
            "SELECT chapter_no FROM chapters WHERE project_id=?1 AND chapter_id=?2",
            libsql_rusqlite::params![project_id, chapter_id],
            |row| row.get::<_, Option<i64>>(0),
        )
        .optional()
    {
        if let Some(number) = number {
            return Some(number);
        }
    }
    chapter_id
        .rsplit(|character: char| !character.is_ascii_digit())
        .next()
        .and_then(|digits| digits.parse::<i64>().ok())
}

fn apply_canon(
    connection: &Connection,
    delta: &CanonDelta,
    now: &str,
    preserve_entity_definition: bool,
) -> Result<i64, super::CommitError> {
    let project_id = delta_project(connection)?;
    let mut inserted = 0;
    if let Some(entity_id) = &delta.entity_id {
        let existed = row_exists(
            connection,
            "SELECT EXISTS(SELECT 1 FROM canon_entities WHERE project_id = ?1 AND entity_id = ?2)",
            libsql_rusqlite::params![project_id, entity_id],
        )?;
        let payload = delta
            .payload_json
            .as_ref()
            .map(|x| x as &BTreeMap<String, Value>);
        let name = payload_string(payload, "canonicalName").unwrap_or_else(|| entity_id.clone());
        let entity_type = payload_string(payload, "entityType").unwrap_or_else(|| "UNKNOWN".into());
        // Chapter extraction can mention a character under a different title.
        // Recording that chapter's fact does not redefine the registered identity.
        connection.execute(
            "INSERT INTO canon_entities(entity_id, project_id, canonical_name, entity_type, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5) \
             ON CONFLICT(entity_id) DO UPDATE SET canonical_name=CASE WHEN ?6 THEN canon_entities.canonical_name ELSE excluded.canonical_name END, \
             entity_type=CASE WHEN ?6 THEN canon_entities.entity_type ELSE excluded.entity_type END, updated_at=excluded.updated_at",
            libsql_rusqlite::params![entity_id, project_id, name, entity_type, now, preserve_entity_definition],
        )?;
        inserted += i64::from(!existed);
    }
    let subject_id = delta
        .subject_id
        .clone()
        .or_else(|| delta.entity_id.clone())
        .ok_or_else(|| invalid("canon delta requires subjectId or entityId"))?;
    let predicate = delta
        .predicate
        .clone()
        .ok_or_else(|| invalid("canon delta requires predicate"))?;
    let object_json = serde_json::to_string(&delta.object_json.clone().unwrap_or_default())?;
    let payload = delta
        .payload_json
        .as_ref()
        .map(|x| x as &BTreeMap<String, Value>);
    let (source_artifact_id, source_version) = match source_artifact(payload, None) {
        Ok(value) => (Some(value.0), Some(value.1)),
        Err(_) => (None, None),
    };
    let story_time_from = payload_string(payload, "storyTime");
    let story_time_to = payload_string(payload, "storyTimeEnd").or_else(|| story_time_from.clone());
    let source_chapter_id = payload_string(payload, "chapterId");
    let evidence_range_json = payload_json(payload, "evidenceRange");
    let fact_existed = row_exists(
        connection,
        "SELECT EXISTS(SELECT 1 FROM canon_facts WHERE project_id = ?1 AND fact_id = ?2)",
        libsql_rusqlite::params![project_id, delta.fact_id],
    )?;
    connection.execute("INSERT INTO canon_facts(fact_id, project_id, subject_id, predicate, object_json, valid_from_chapter_id, valid_to_chapter_id, story_time_from, story_time_to, source_artifact_id, source_version, source_chapter_id, evidence_range_json, authority_level, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15) ON CONFLICT(fact_id) DO UPDATE SET subject_id=excluded.subject_id, predicate=excluded.predicate, object_json=excluded.object_json, valid_from_chapter_id=excluded.valid_from_chapter_id, valid_to_chapter_id=excluded.valid_to_chapter_id, story_time_from=excluded.story_time_from, story_time_to=excluded.story_time_to, source_artifact_id=excluded.source_artifact_id, source_version=excluded.source_version, source_chapter_id=excluded.source_chapter_id, evidence_range_json=excluded.evidence_range_json, authority_level=excluded.authority_level, updated_at=excluded.updated_at", libsql_rusqlite::params![delta.fact_id, project_id, subject_id, predicate, object_json, delta.valid_from_chapter_id, delta.valid_to_chapter_id, story_time_from, story_time_to, source_artifact_id, source_version, source_chapter_id, evidence_range_json, delta.authority_level.as_ref().map(crate::repositories::artifacts::enum_string).transpose()?.unwrap_or_else(|| "C".into()), now])?;
    inserted += i64::from(!fact_existed);
    let also_superseded = payload
        .and_then(|payload| payload.get("alsoSupersedesFactIds"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(ToOwned::to_owned);
    let current_ordinal =
        chapter_ordinal(connection, &project_id, delta.valid_from_chapter_id.as_deref());
    for previous_fact_id in payload_string(payload, "supersedesFactId")
        .into_iter()
        .chain(also_superseded)
    {
        let previous: Option<(Option<String>, Option<String>)> = connection
            .query_row(
                "SELECT superseded_by, valid_from_chapter_id FROM canon_facts WHERE project_id=?1 AND fact_id=?2",
                libsql_rusqlite::params![project_id, previous_fact_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((superseded_by, previous_chapter)) = previous else {
            return Err(invalid(format!(
                "retcon source fact is not a current fact: {previous_fact_id}"
            )));
        };
        if superseded_by.is_some() {
            return Err(invalid(format!(
                "retcon source fact is not a current fact: {previous_fact_id}"
            )));
        }
        // RV-04: a late revision confirmation never closes a fact that belongs
        // to a later chapter.
        if let (Some(current), Some(previous)) = (
            current_ordinal,
            chapter_ordinal(connection, &project_id, previous_chapter.as_deref()),
        ) {
            if previous > current {
                continue;
            }
        }
        let updated = connection.execute(
            "UPDATE canon_facts SET superseded_by=?1,updated_at=?2 WHERE project_id=?3 AND fact_id=?4 AND superseded_by IS NULL",
            libsql_rusqlite::params![delta.fact_id, now, project_id, previous_fact_id],
        )?;
        if updated != 1 {
            return Err(invalid(format!(
                "retcon source fact is not a current fact: {previous_fact_id}"
            )));
        }
    }
    // Canonical duplicates and single-valued predicates: the newest fact is
    // the current one. A restated value closes the earlier copy; a new value
    // closes every older current value of the same subject and predicate.
    // RV-04: only facts from this chapter or earlier are closed; a late
    // confirmation of chapter N is itself marked historical when N+1 already
    // owns the current value.
    if let Some(chapter) = &delta.valid_from_chapter_id {
        let candidates: Vec<(String, Option<String>)> = if is_single_valued_predicate(&predicate)
        {
            let mut statement = connection.prepare(
                "SELECT fact_id, valid_from_chapter_id FROM canon_facts WHERE project_id=?1 AND subject_id=?2 AND predicate=?3 AND fact_id<>?4 AND superseded_by IS NULL",
            )?;
            let rows = statement.query_map(
                libsql_rusqlite::params![project_id, subject_id, predicate, delta.fact_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            rows.collect::<Result<Vec<_>, _>>()?
        } else {
            let mut statement = connection.prepare(
                "SELECT fact_id, valid_from_chapter_id FROM canon_facts WHERE project_id=?1 AND subject_id=?2 AND predicate=?3 AND object_json=?4 AND fact_id<>?5 AND superseded_by IS NULL",
            )?;
            let rows = statement.query_map(
                libsql_rusqlite::params![
                    project_id,
                    subject_id,
                    predicate,
                    object_json,
                    delta.fact_id
                ],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let mut newer_current: Option<(String, Option<String>, i64)> = None;
        for (other_fact_id, other_chapter) in candidates {
            let other_ordinal =
                chapter_ordinal(connection, &project_id, other_chapter.as_deref());
            if let (Some(current), Some(other)) = (current_ordinal, other_ordinal) {
                if other > current {
                    if newer_current
                        .as_ref()
                        .is_none_or(|(_, _, best)| other > *best)
                    {
                        newer_current = Some((other_fact_id, other_chapter, other));
                    }
                    continue;
                }
            }
            connection.execute(
                "UPDATE canon_facts SET superseded_by=?1, valid_to_chapter_id=COALESCE(valid_to_chapter_id,?2), updated_at=?3 WHERE project_id=?4 AND fact_id=?5 AND superseded_by IS NULL",
                libsql_rusqlite::params![delta.fact_id, chapter, now, project_id, other_fact_id],
            )?;
        }
        if let Some((newer_id, newer_chapter, _)) = newer_current {
            connection.execute(
                "UPDATE canon_facts SET superseded_by=?1, valid_to_chapter_id=COALESCE(valid_to_chapter_id,?2), updated_at=?3 WHERE project_id=?4 AND fact_id=?5 AND superseded_by IS NULL",
                libsql_rusqlite::params![newer_id, newer_chapter, now, project_id, delta.fact_id],
            )?;
        }
    }
    if let Some(relation_id) = &delta.relation_id {
        let object_id = payload_string(payload, "objectId")
            .or_else(|| {
                delta
                    .object_json
                    .as_ref()
                    .and_then(|object| object.get("objectId"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
            })
            .ok_or_else(|| invalid("relation canon delta requires payloadJson.objectId"))?;
        if crate::repositories::narrative::NarrativeRepository::relation_identity_conflicts(
            connection,
            &project_id,
            relation_id,
            &subject_id,
            &object_id,
        )? {
            return Err(invalid("RELATION_IDENTITY_CONFLICT"));
        }
        let relation_existed = row_exists(
            connection,
            "SELECT EXISTS(SELECT 1 FROM canon_relations WHERE project_id = ?1 AND relation_id = ?2)",
            libsql_rusqlite::params![project_id, relation_id],
        )?;
        connection.execute("INSERT INTO canon_relations(relation_id, project_id, subject_id, predicate, object_id, valid_from_chapter_id, valid_to_chapter_id, authority_level, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9) ON CONFLICT(relation_id) DO UPDATE SET subject_id=excluded.subject_id, predicate=excluded.predicate, object_id=excluded.object_id, valid_from_chapter_id=excluded.valid_from_chapter_id, valid_to_chapter_id=excluded.valid_to_chapter_id, authority_level=excluded.authority_level, updated_at=excluded.updated_at", libsql_rusqlite::params![relation_id, project_id, subject_id, delta.predicate, object_id, delta.valid_from_chapter_id, delta.valid_to_chapter_id, delta.authority_level.as_ref().map(crate::repositories::artifacts::enum_string).transpose()?.unwrap_or_else(|| "C".into()), now])?;
        inserted += i64::from(!relation_existed);
        // RV-04: a new current relation closes the previous current relation
        // for the same directed subject/predicate/object pair, again respecting
        // chapter order so a late confirmation never rolls back later chapters.
        if let Some(chapter) = &delta.valid_from_chapter_id {
            let current_ordinal = chapter_ordinal(connection, &project_id, Some(chapter));
            let mut statement = connection.prepare(
                "SELECT relation_id, valid_from_chapter_id FROM canon_relations WHERE project_id=?1 AND subject_id=?2 AND predicate=?3 AND object_id=?4 AND relation_id<>?5 AND superseded_by IS NULL",
            )?;
            let rows = statement.query_map(
                libsql_rusqlite::params![project_id, subject_id, delta.predicate, object_id, relation_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
            )?;
            let candidates = rows.collect::<Result<Vec<_>, _>>()?;
            let mut newer_current: Option<(String, Option<String>, i64)> = None;
            for (other_relation_id, other_chapter) in candidates {
                let other_ordinal =
                    chapter_ordinal(connection, &project_id, other_chapter.as_deref());
                if let (Some(current), Some(other)) = (current_ordinal, other_ordinal) {
                    if other > current {
                        if newer_current
                            .as_ref()
                            .is_none_or(|(_, _, best)| other > *best)
                        {
                            newer_current = Some((other_relation_id, other_chapter, other));
                        }
                        continue;
                    }
                }
                connection.execute(
                    "UPDATE canon_relations SET superseded_by=?1, valid_to_chapter_id=COALESCE(valid_to_chapter_id,?2), updated_at=?3 WHERE project_id=?4 AND relation_id=?5 AND superseded_by IS NULL",
                    libsql_rusqlite::params![relation_id, chapter, now, project_id, other_relation_id],
                )?;
            }
            if let Some((newer_id, newer_chapter, _)) = newer_current {
                connection.execute(
                    "UPDATE canon_relations SET superseded_by=?1, valid_to_chapter_id=COALESCE(valid_to_chapter_id,?2), updated_at=?3 WHERE project_id=?4 AND relation_id=?5 AND superseded_by IS NULL",
                    libsql_rusqlite::params![newer_id, newer_chapter, now, project_id, relation_id],
                )?;
            }
        }
    }
    if let Some(event_type) = &delta.event_type {
        let chapter_id = payload_string(payload, "chapterId")
            .or_else(|| delta.valid_from_chapter_id.clone())
            .ok_or_else(|| invalid("canon event delta requires payloadJson.chapterId"))?;
        let event_id = payload_string(payload, "eventId")
            .unwrap_or_else(|| format!("event:{}", delta.fact_id));
        let event_existed = row_exists(
            connection,
            "SELECT EXISTS(SELECT 1 FROM canon_events WHERE project_id = ?1 AND event_id = ?2)",
            libsql_rusqlite::params![project_id, event_id],
        )?;
        let story_time = payload_string(payload, "storyTime");
        let story_time_end = payload_string(payload, "storyTimeEnd");
        let event_ordinal = payload_i64(payload, "eventOrdinal").unwrap_or(0);
        let source_artifact_id = payload_string(payload, "sourceArtifactId");
        let source_version = payload_i64(payload, "sourceVersion");
        connection.execute("INSERT INTO canon_events(event_id, project_id, chapter_id, event_type, subject_id, object_json, story_time, event_ordinal, story_time_end, source_artifact_id, source_version, payload_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) ON CONFLICT(event_id) DO UPDATE SET chapter_id=excluded.chapter_id, event_type=excluded.event_type, subject_id=excluded.subject_id, object_json=excluded.object_json, story_time=excluded.story_time, event_ordinal=excluded.event_ordinal, story_time_end=excluded.story_time_end, source_artifact_id=excluded.source_artifact_id, source_version=excluded.source_version, payload_json=excluded.payload_json", libsql_rusqlite::params![event_id, project_id, chapter_id, event_type, delta.subject_id, object_json, story_time, event_ordinal, story_time_end, source_artifact_id, source_version, map_json(payload)?, now])?;
        inserted += i64::from(!event_existed);
    }
    Ok(inserted)
}

fn delta_project(connection: &Connection) -> Result<String, super::CommitError> {
    connection
        .query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })
        .map_err(Into::into)
}

fn apply_obligation(
    connection: &Connection,
    delta: &ObligationDelta,
    fallback: Option<(&str, i64)>,
    now: &str,
) -> Result<i64, super::CommitError> {
    let project_id = delta_project(connection)?;
    let payload = delta
        .payload_json
        .as_ref()
        .map(|x| x as &BTreeMap<String, Value>);
    let (artifact_id, version) = source_artifact(payload, fallback)?;
    let resume_condition = payload
        .and_then(|payload| payload.get("resumeCondition"))
        .filter(|condition| !condition.is_null())
        .map(serde_json::to_string)
        .transpose()?;
    let source_event_id = payload
        .and_then(|payload| payload.get("sourceEventId"))
        .map(|value| {
            value
                .as_str()
                .filter(|event_id| !event_id.trim().is_empty())
                .map(ToOwned::to_owned)
                .ok_or_else(|| invalid("OBLIGATION_SOURCE_EVENT_ID_INVALID"))
        })
        .transpose()?;
    if let Some(event_id) = &source_event_id {
        let exists = row_exists(
            connection,
            "SELECT EXISTS(SELECT 1 FROM canon_events WHERE project_id = ?1 AND event_id = ?2)",
            libsql_rusqlite::params![project_id, event_id],
        )?;
        if !exists {
            return Err(invalid("OBLIGATION_SOURCE_EVENT_NOT_FOUND"));
        }
    }
    let existed = row_exists(connection, "SELECT EXISTS(SELECT 1 FROM narrative_obligations WHERE project_id = ?1 AND obligation_id = ?2)", libsql_rusqlite::params![project_id, delta.obligation_id])?;
    connection.execute("INSERT INTO narrative_obligations(obligation_id, project_id, scope, obligation_type, authority_level, source_artifact_id, source_version, description, must_resolve_before_chapter, prerequisites_json, lifecycle, decision_ref, source_event_id, resume_condition_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, COALESCE(?14,'{}'), ?15, ?15) ON CONFLICT(obligation_id) DO UPDATE SET scope=excluded.scope, obligation_type=excluded.obligation_type, authority_level=excluded.authority_level, source_artifact_id=excluded.source_artifact_id, source_version=excluded.source_version, description=excluded.description, must_resolve_before_chapter=excluded.must_resolve_before_chapter, prerequisites_json=excluded.prerequisites_json, lifecycle=excluded.lifecycle, decision_ref=excluded.decision_ref, source_event_id=COALESCE(?13,narrative_obligations.source_event_id), resume_condition_json=COALESCE(?14,narrative_obligations.resume_condition_json), updated_at=excluded.updated_at", libsql_rusqlite::params![delta.obligation_id, project_id, delta.scope.clone().unwrap_or_else(|| "CHAPTER".into()), delta.obligation_type, delta.authority_level.clone().unwrap_or_else(|| "C".into()), artifact_id, version, delta.description.clone().unwrap_or_else(|| delta.obligation_id.clone()), delta.must_resolve_before_chapter, serde_json::to_string(&delta.prerequisites.clone().unwrap_or_default())?, delta.lifecycle.clone().unwrap_or_else(|| "PROPOSED".into()), delta.decision_ref, source_event_id, resume_condition, now])?;
    // G7: a mystery obligation and its projected state are the same record;
    // the endgame reads `mystery_states` and must see every production mystery.
    if delta.obligation_type == "MYSTERY" {
        let status = match delta.lifecycle.as_deref().unwrap_or("PROPOSED") {
            "PROGRESSING" => "PROGRESSING",
            "RESOLVED" | "FULFILLED" | "SATISFIED" | "DONE" => "RESOLVED",
            "ABANDONED" | "CANCELLED" | "INVALIDATED" => "ABANDONED",
            _ => "OPEN",
        };
        let mystery_type =
            payload_string(payload, "mysteryType").unwrap_or_else(|| "MYSTERY".into());
        let core_fact_id = payload_string(payload, "coreFactId");
        connection.execute(
            "INSERT INTO mystery_states(mystery_id, project_id, mystery_type, status, core_fact_id, reveal_before_chapter, aging_score, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?7) ON CONFLICT(mystery_id) DO UPDATE SET mystery_type=excluded.mystery_type, status=excluded.status, core_fact_id=COALESCE(excluded.core_fact_id,mystery_states.core_fact_id), reveal_before_chapter=COALESCE(excluded.reveal_before_chapter,mystery_states.reveal_before_chapter), updated_at=excluded.updated_at",
            libsql_rusqlite::params![delta.obligation_id, project_id, mystery_type, status, core_fact_id, delta.must_resolve_before_chapter, now],
        )?;
    }
    Ok(i64::from(!existed))
}

fn apply_foreshadow(
    connection: &Connection,
    delta: &ForeshadowDelta,
    now: &str,
) -> Result<i64, super::CommitError> {
    let project_id = delta_project(connection)?;
    let payload = delta
        .payload_json
        .as_ref()
        .map(|x| x as &BTreeMap<String, Value>);
    let source_authority = payload_string(payload, "sourceAuthority").unwrap_or_else(|| "C".into());
    let existed = row_exists(
        connection,
        "SELECT EXISTS(SELECT 1 FROM foreshadows WHERE project_id = ?1 AND foreshadow_id = ?2)",
        libsql_rusqlite::params![project_id, delta.foreshadow_id],
    )?;
    connection.execute("INSERT INTO foreshadows(foreshadow_id, project_id, intent, secret_payload_ref, plant_chapter_id, recover_window_end_chapter, forbidden_reveal_before_chapter, status, source_authority, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10) ON CONFLICT(foreshadow_id) DO UPDATE SET intent=excluded.intent, secret_payload_ref=excluded.secret_payload_ref, plant_chapter_id=excluded.plant_chapter_id, recover_window_end_chapter=excluded.recover_window_end_chapter, forbidden_reveal_before_chapter=excluded.forbidden_reveal_before_chapter, status=excluded.status, source_authority=excluded.source_authority, updated_at=excluded.updated_at", libsql_rusqlite::params![delta.foreshadow_id, project_id, delta.intent, delta.secret_payload_ref, delta.plant_chapter_id, delta.recover_window_end_chapter, delta.forbidden_reveal_before_chapter, delta.status.clone().unwrap_or_else(|| "PLANTED".into()), source_authority, now])?;
    Ok(i64::from(!existed))
}

fn apply_knowledge(
    connection: &Connection,
    delta: &KnowledgeDelta,
    now: &str,
) -> Result<i64, super::CommitError> {
    let project_id = delta_project(connection)?;
    let payload = delta
        .payload_json
        .as_ref()
        .map(|value| value as &BTreeMap<String, Value>);
    let source_artifact_id = payload_string(payload, "sourceArtifactId");
    let source_version = payload_i64(payload, "sourceVersion");
    let existed = row_exists(
        connection,
        "SELECT EXISTS(SELECT 1 FROM canon_knowledge WHERE project_id = ?1 AND knowledge_id = ?2)",
        libsql_rusqlite::params![project_id, delta.knowledge_id],
    )?;
    connection.execute("INSERT INTO canon_knowledge(knowledge_id, project_id, knower_id, fact_id, epistemic_state, visibility_scope, from_chapter_id, until_chapter_id, source_artifact_id, source_version, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11) ON CONFLICT(knowledge_id) DO UPDATE SET knower_id=excluded.knower_id, fact_id=excluded.fact_id, epistemic_state=excluded.epistemic_state, visibility_scope=excluded.visibility_scope, from_chapter_id=excluded.from_chapter_id, until_chapter_id=excluded.until_chapter_id, source_artifact_id=excluded.source_artifact_id, source_version=excluded.source_version, updated_at=excluded.updated_at", libsql_rusqlite::params![delta.knowledge_id, project_id, delta.knower_id, delta.fact_id, delta.epistemic_state, delta.visibility_scope, delta.from_chapter_id, delta.until_chapter_id, source_artifact_id, source_version, now])?;
    Ok(i64::from(!existed))
}

pub(super) fn reopen_stage_steps_with_replaced_proof(
    connection: &Connection,
    project_id: &str,
    replaced: &[(String, i64)],
    now: &str,
) -> Result<(i64, std::collections::BTreeSet<String>), super::CommitError> {
    if replaced.is_empty() {
        return Ok((0, Default::default()));
    }
    let keys = serde_json::to_string(replaced)?;
    let mut statement = connection.prepare(
        "SELECT d.state_id,d.value_json,d.payload_json,c.volume_id
         FROM state_deltas d LEFT JOIN chapters c ON c.project_id=d.project_id AND c.chapter_id=d.chapter_id
         WHERE d.project_id=?1 AND d.state_type='volume.task.progress'
         AND json_extract(d.value_json,'$.status') IN ('ACTIVE','SATISFIED')
         AND EXISTS (SELECT 1 FROM json_each(d.payload_json,'$.stageStepProgress.evidenceParts') part
                     JOIN json_each(?2) old
                       ON json_extract(part.value,'$.source.finalRef.artifactId')=json_extract(old.value,'$[0]')
                      AND json_extract(part.value,'$.source.finalRef.version')=json_extract(old.value,'$[1]'))",
    )?;
    let rows = statement
        .query_map(libsql_rusqlite::params![project_id, keys], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut volumes = std::collections::BTreeSet::new();
    let mut count = 0;
    for (task_id, state, payload, volume_id) in rows {
        let mut state: Value = serde_json::from_str(&state)?;
        let mut payload: Value = serde_json::from_str(&payload)?;
        if let Some(progress) = crate::production::refresh_replaced_stage_progress(
            connection,
            project_id,
            payload["stageStepProgress"].clone(),
            &mut state,
        )
        .map_err(invalid)?
        {
            payload["stageStepProgress"] = progress;
            count += connection.execute(
                "UPDATE state_deltas SET value_json=?1,payload_json=?2,updated_at=?3
                 WHERE project_id=?4 AND state_id=?5",
                libsql_rusqlite::params![
                    state.to_string(),
                    payload.to_string(),
                    now,
                    project_id,
                    task_id
                ],
            )? as i64;
            volumes.extend(volume_id);
        }
    }
    Ok((count, volumes))
}

fn apply_state(
    connection: &Connection,
    delta: &StateDelta,
    now: &str,
) -> Result<i64, super::CommitError> {
    if delta.state_type.trim().is_empty() {
        return Err(invalid("state delta requires stateType"));
    }
    let project_id = delta_project(connection)?;
    let value_json = serde_json::to_value(delta.value_json.clone().unwrap_or_default())?;
    if delta.state_type == "volume.task.progress" {
        crate::generated::validators::validate_task_progress(&value_json).map_err(invalid)?;
        crate::narrative::validate_task_progress_semantics(&value_json).map_err(invalid)?;
    }
    let existing_chapter: Option<Option<String>> = connection
        .query_row(
            "SELECT chapter_id FROM state_deltas WHERE project_id = ?1 AND state_id = ?2",
            libsql_rusqlite::params![project_id, delta.state_id],
            |row| row.get(0),
        )
        .optional()?;
    // RV-04: a late confirmation of chapter N must not overwrite task progress
    // already advanced by a later chapter. Only overwrite when the incoming
    // chapter is the same or newer than the stored row.
    if let Some(Some(existing_chapter)) = existing_chapter.as_ref() {
        if let (Some(existing_ordinal), Some(incoming_ordinal)) = (
            chapter_ordinal(connection, &project_id, Some(existing_chapter)),
            chapter_ordinal(connection, &project_id, delta.chapter_id.as_deref()),
        ) {
            if existing_ordinal > incoming_ordinal {
                return Ok(0);
            }
        }
    }
    let existed = existing_chapter.is_some();
    connection.execute("INSERT INTO state_deltas(state_id, project_id, state_type, value_json, chapter_id, payload_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7) ON CONFLICT(state_id) DO UPDATE SET state_type=excluded.state_type, value_json=excluded.value_json, chapter_id=excluded.chapter_id, payload_json=excluded.payload_json, updated_at=excluded.updated_at", libsql_rusqlite::params![delta.state_id, project_id, delta.state_type, serde_json::to_string(&delta.value_json.clone().unwrap_or_default())?, delta.chapter_id, map_json(delta.payload_json.as_ref().map(|x| x as &BTreeMap<String, Value>))?, now])?;
    Ok(i64::from(!existed))
}

fn apply_dependency(
    connection: &Connection,
    delta: &DependencyEdge,
    now: &str,
) -> Result<i64, super::CommitError> {
    if delta.source_hash.len() != 64 || !delta.source_hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid(
            "dependency sourceHash must be a 64-character hex digest",
        ));
    }
    let project_id = delta_project(connection)?;
    let payload = delta
        .payload_json
        .as_ref()
        .map(|x| x as &BTreeMap<String, Value>);
    let edge_id = delta.edge_id.clone().unwrap_or_else(|| {
        format!(
            "edge:{}",
            &sha256_canonical(
                &json!({"source":delta.source_ref,"target":delta.target_ref,"scope":delta.scope})
            )
            .unwrap_or_default()[..24]
        )
    });
    let existed = row_exists(
        connection,
        "SELECT EXISTS(SELECT 1 FROM dependency_edges WHERE project_id = ?1 AND edge_id = ?2)",
        libsql_rusqlite::params![project_id, edge_id],
    )?;
    connection.execute("INSERT INTO dependency_edges(edge_id, project_id, source_ref, target_ref, dependency_type, scope, impact_class, source_hash, selector, entity_id, chapter_range_json, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) ON CONFLICT(edge_id) DO UPDATE SET source_ref=excluded.source_ref, target_ref=excluded.target_ref, dependency_type=excluded.dependency_type, scope=excluded.scope, impact_class=excluded.impact_class, source_hash=excluded.source_hash, selector=excluded.selector, entity_id=excluded.entity_id, chapter_range_json=excluded.chapter_range_json, created_by=excluded.created_by", libsql_rusqlite::params![edge_id, project_id, delta.source_ref, delta.target_ref, delta.dependency_type, delta.scope, delta.impact_class, delta.source_hash, delta.selector, delta.entity_id, payload_json(payload, "chapterRangeJson").unwrap_or_else(|| "{}".into()), payload_string(payload, "createdBy").unwrap_or_else(|| "CommitService".into()), now])?;
    crate::repositories::change_retcon::record_dependency_delta(
        connection,
        &project_id,
        &edge_id,
        &delta.source_ref,
        &delta.target_ref,
        &delta.impact_class,
        &delta.source_hash,
        existed,
    )
    .map_err(|error| invalid(format!("dependency summary: {error}")))?;
    Ok(i64::from(!existed))
}

fn apply_job(
    connection: &Connection,
    delta: &JobUpdate,
    now: &str,
) -> Result<i64, super::CommitError> {
    let project_id = delta_project(connection)?;
    let payload = delta
        .payload_json
        .as_ref()
        .map(|x| x as &BTreeMap<String, Value>);
    let job_type = payload_string(payload, "jobType").unwrap_or_else(|| "CHAPTER".into());
    let existed = row_exists(
        connection,
        "SELECT EXISTS(SELECT 1 FROM jobs WHERE project_id = ?1 AND job_id = ?2)",
        libsql_rusqlite::params![project_id, delta.job_id],
    )?;
    connection.execute("INSERT INTO jobs(job_id, project_id, job_type, status, current_stage, attempt_no, repair_round, error_code, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9) ON CONFLICT(job_id) DO UPDATE SET status=COALESCE(?4,status), current_stage=COALESCE(?5,current_stage), attempt_no=COALESCE(?6,attempt_no), repair_round=COALESCE(?7,repair_round), error_code=?8, updated_at=excluded.updated_at", libsql_rusqlite::params![delta.job_id, project_id, job_type, delta.status.clone().unwrap_or_else(|| "QUEUED".into()), delta.current_stage, delta.attempt_no.unwrap_or(0), delta.repair_round.unwrap_or(0), delta.error_code, now])?;
    Ok(i64::from(!existed))
}

fn apply_decision(
    connection: &Connection,
    delta: &DecisionUpdate,
    now: &str,
) -> Result<i64, super::CommitError> {
    if delta.decision_type.trim().is_empty() || delta.outcome.trim().is_empty() {
        return Err(invalid("decision delta requires decisionType and outcome"));
    }
    let project_id = delta_project(connection)?;
    let existed = row_exists(
        connection,
        "SELECT EXISTS(SELECT 1 FROM decisions WHERE project_id = ?1 AND decision_id = ?2)",
        libsql_rusqlite::params![project_id, delta.decision_id],
    )?;
    connection.execute("INSERT INTO decisions(decision_id, project_id, decision_type, outcome, reason, source_ref, payload_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8) ON CONFLICT(decision_id) DO UPDATE SET decision_type=excluded.decision_type, outcome=excluded.outcome, reason=excluded.reason, source_ref=excluded.source_ref, payload_json=excluded.payload_json, updated_at=excluded.updated_at", libsql_rusqlite::params![delta.decision_id, project_id, delta.decision_type, delta.outcome, delta.reason, delta.source_ref, map_json(delta.payload_json.as_ref().map(|x| x as &BTreeMap<String, Value>))?, now])?;
    Ok(i64::from(!existed))
}

fn apply_reader_desire(
    connection: &Connection,
    delta: &ReaderDesireDelta,
    now: &str,
) -> Result<i64, super::CommitError> {
    if delta.desire_type.trim().is_empty() {
        return Err(invalid("reader desire delta requires desireType"));
    }
    let project_id = delta_project(connection)?;
    let existed = row_exists(
        connection,
        "SELECT EXISTS(SELECT 1 FROM reader_desires WHERE project_id = ?1 AND desire_id = ?2)",
        libsql_rusqlite::params![project_id, delta.desire_id],
    )?;
    connection.execute("INSERT INTO reader_desires(desire_id, project_id, desire_type, status, expected_payoff_chapter, created_chapter_id, last_touched_chapter_id, payload_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9) ON CONFLICT(desire_id) DO UPDATE SET desire_type=excluded.desire_type, status=excluded.status, expected_payoff_chapter=excluded.expected_payoff_chapter, created_chapter_id=excluded.created_chapter_id, last_touched_chapter_id=excluded.last_touched_chapter_id, payload_json=excluded.payload_json, updated_at=excluded.updated_at", libsql_rusqlite::params![delta.desire_id, project_id, delta.desire_type, delta.status.clone().unwrap_or_else(|| "OPEN".into()), delta.expected_payoff_chapter, delta.created_chapter_id, delta.last_touched_chapter_id, map_json(delta.payload_json.as_ref().map(|x| x as &BTreeMap<String, Value>))?, now])?;
    Ok(i64::from(!existed))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_all(
    connection: &Connection,
    canon: Option<&Vec<CanonDelta>>,
    obligations: Option<&Vec<ObligationDelta>>,
    foreshadows: Option<&Vec<ForeshadowDelta>>,
    knowledge: Option<&Vec<KnowledgeDelta>>,
    states: Option<&Vec<StateDelta>>,
    dependencies: Option<&Vec<DependencyEdge>>,
    jobs: Option<&Vec<JobUpdate>>,
    decisions: Option<&Vec<DecisionUpdate>>,
    reader_desires: Option<&Vec<ReaderDesireDelta>>,
    now: &str,
    fallback_artifact: Option<(&str, i64)>,
    preserve_entity_definition: bool,
) -> Result<BTreeMap<String, i64>, super::CommitError> {
    let mut counts = BTreeMap::new();
    let mut canon_count = 0;
    if let Some(items) = canon {
        for item in items {
            canon_count += apply_canon(connection, item, now, preserve_entity_definition)
                .map_err(|error| in_delta(error, || format!("canon {}", item.fact_id)))?;
        }
    }
    counts.insert("canon".into(), canon_count);
    let mut obligation_count = 0;
    if let Some(items) = obligations {
        for item in items {
            obligation_count += apply_obligation(connection, item, fallback_artifact, now)
                .map_err(|error| {
                    in_delta(error, || format!("obligation {}", item.obligation_id))
                })?;
        }
    }
    counts.insert("obligation".into(), obligation_count);
    let mut foreshadow_count = 0;
    if let Some(items) = foreshadows {
        for item in items {
            foreshadow_count += apply_foreshadow(connection, item, now).map_err(|error| {
                in_delta(error, || format!("foreshadow {}", item.foreshadow_id))
            })?;
        }
    }
    counts.insert("foreshadow".into(), foreshadow_count);
    let mut knowledge_count = 0;
    if let Some(items) = knowledge {
        for item in items {
            knowledge_count += apply_knowledge(connection, item, now)
                .map_err(|error| in_delta(error, || format!("knowledge {}", item.knowledge_id)))?;
        }
    }
    counts.insert("knowledge".into(), knowledge_count);
    let mut state_count = 0;
    if let Some(items) = states {
        for item in items {
            state_count += apply_state(connection, item, now)
                .map_err(|error| in_delta(error, || format!("state {}", item.state_id)))?;
        }
    }
    counts.insert("state".into(), state_count);
    let mut dependency_count = 0;
    if let Some(items) = dependencies {
        for item in items {
            dependency_count += apply_dependency(connection, item, now).map_err(|error| {
                in_delta(error, || {
                    format!("dependency {}->{}", item.source_ref, item.target_ref)
                })
            })?;
        }
    }
    counts.insert("dependency".into(), dependency_count);
    let mut job_count = 0;
    if let Some(items) = jobs {
        for item in items {
            job_count += apply_job(connection, item, now)
                .map_err(|error| in_delta(error, || format!("job {}", item.job_id)))?;
        }
    }
    counts.insert("job".into(), job_count);
    let mut decision_count = 0;
    if let Some(items) = decisions {
        for item in items {
            decision_count += apply_decision(connection, item, now)
                .map_err(|error| in_delta(error, || format!("decision {}", item.decision_id)))?;
        }
    }
    counts.insert("decision".into(), decision_count);
    let mut reader_desire_count = 0;
    if let Some(items) = reader_desires {
        for item in items {
            reader_desire_count += apply_reader_desire(connection, item, now)
                .map_err(|error| in_delta(error, || format!("reader desire {}", item.desire_id)))?;
        }
    }
    counts.insert("readerDesire".into(), reader_desire_count);
    Ok(counts)
}

pub(crate) fn certificate_digest(
    certificate: &GateCertificate,
) -> Result<String, super::CommitError> {
    let mut value = serde_json::to_value(certificate)?;
    value["certificateDigest"] = Value::String(String::new());
    Ok(sha256_canonical(&value)?)
}

pub(crate) fn certificate_source_digest(
    certificate: &GateCertificate,
) -> Result<String, super::CommitError> {
    Ok(sha256_canonical(&json!({
        "gatePolicyRef": certificate.gate_policy_ref,
        "subjectRef": certificate.subject_ref,
        "evidenceRefs": certificate.evidence_refs
    }))?)
}

#[cfg(test)]
mod relation_identity_tests {
    use super::*;

    fn database() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE project_meta(project_id TEXT); INSERT INTO project_meta VALUES ('p');
            CREATE TABLE chapters(chapter_id TEXT PRIMARY KEY, project_id TEXT, chapter_no INTEGER);
            CREATE TABLE canon_facts(fact_id TEXT PRIMARY KEY, project_id TEXT, subject_id TEXT, predicate TEXT, object_json TEXT, valid_from_chapter_id TEXT, valid_to_chapter_id TEXT, story_time_from TEXT, story_time_to TEXT, source_artifact_id TEXT, source_version INTEGER, source_chapter_id TEXT, evidence_range_json TEXT, authority_level TEXT, created_at TEXT, updated_at TEXT, superseded_by TEXT);
            CREATE TABLE canon_relations(relation_id TEXT PRIMARY KEY, project_id TEXT, subject_id TEXT, predicate TEXT, object_id TEXT, valid_from_chapter_id TEXT, valid_to_chapter_id TEXT, authority_level TEXT, created_at TEXT, updated_at TEXT, superseded_by TEXT);
            INSERT INTO canon_relations(relation_id,project_id,subject_id,predicate,object_id,valid_from_chapter_id,valid_to_chapter_id,authority_level,created_at,updated_at) VALUES ('relation:one','p','陆照','relationship','柳明漪','chapter:3',NULL,'C','now','now');").unwrap();
        conn
    }

    fn delta(subject: &str, object: &str) -> CanonDelta {
        serde_json::from_value(json!({"factId":"fact:new","subjectId":subject,"predicate":"relationship",
            "objectJson":{"objectId":object},"relationId":"relation:one","validFromChapterId":"chapter:5","authorityLevel":"C"})).unwrap()
    }

    #[test]
    fn an_existing_relation_id_cannot_be_reused_for_the_reverse_direction() {
        let conn = database();
        let error = apply_canon(&conn, &delta("柳明漪", "陆照"), "now", true).unwrap_err();
        assert!(error.to_string().contains("RELATION_IDENTITY_CONFLICT"));
    }

    #[test]
    fn an_existing_relation_id_can_update_the_same_directed_pair() {
        let conn = database();
        assert!(apply_canon(&conn, &delta("陆照", "柳明漪"), "now", true).is_ok());
    }

    #[test]
    fn a_chapter_fact_does_not_replace_an_existing_entitys_name_or_type() {
        let conn = database();
        conn.execute_batch("CREATE TABLE canon_entities(entity_id TEXT PRIMARY KEY,project_id TEXT,canonical_name TEXT,entity_type TEXT,created_at TEXT,updated_at TEXT);")
            .unwrap();
        let entity_fact = |id, name, kind| -> CanonDelta {
            serde_json::from_value(json!({"factId":id,"subjectId":"陈伯","entityId":"陈伯",
                "predicate":"alive","objectJson":{"value":true},"validFromChapterId":"chapter:7",
                "payloadJson":{"canonicalName":name,"entityType":kind}}))
            .unwrap()
        };
        apply_canon(
            &conn,
            &entity_fact("fact:first", "陈伯", "PERSON"),
            "now",
            true,
        )
        .unwrap();
        apply_canon(
            &conn,
            &entity_fact("fact:later", "瘸腿老药童陈伯", "UNKNOWN"),
            "later",
            true,
        )
        .unwrap();
        let (name, kind): (String, String) = conn
            .query_row(
                "SELECT canonical_name,entity_type FROM canon_entities WHERE entity_id='陈伯'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((name.as_str(), kind.as_str()), ("陈伯", "PERSON"));
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM canon_facts WHERE subject_id='陈伯'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
    }

    fn alive_fact(id: &str, chapter: &str) -> CanonDelta {
        serde_json::from_value(json!({"factId":id,"subjectId":"沈砚","predicate":"alive",
            "objectJson":{"value":true},"validFromChapterId":chapter,"authorityLevel":"C"}))
        .unwrap()
    }

    #[test]
    fn g2_a_restated_single_value_closes_the_earlier_current_fact() {
        let conn = database();
        apply_canon(&conn, &alive_fact("fact:first", "chapter:3"), "now", true).unwrap();
        apply_canon(&conn, &alive_fact("fact:later", "chapter:5"), "later", true).unwrap();
        let (superseded, valid_to): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT superseded_by,valid_to_chapter_id FROM canon_facts WHERE fact_id='fact:first'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(superseded.as_deref(), Some("fact:later"));
        assert_eq!(valid_to.as_deref(), Some("chapter:5"));
        let current: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM canon_facts WHERE subject_id='沈砚' AND superseded_by IS NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(current, 1);
    }

    #[test]
    fn g2_a_restated_multi_value_closes_only_the_identical_object() {
        let conn = database();
        let owns = |id: &str, item: &str, chapter: &str| -> CanonDelta {
            serde_json::from_value(
                json!({"factId":id,"subjectId":"沈砚","predicate":"owns_item",
                "objectJson":{"itemId":item},"validFromChapterId":chapter,"authorityLevel":"C"}),
            )
            .unwrap()
        };
        apply_canon(&conn, &owns("fact:usb-1", "U盘", "chapter:1"), "now", true).unwrap();
        apply_canon(
            &conn,
            &owns("fact:knife", "折叠刀", "chapter:2"),
            "now",
            true,
        )
        .unwrap();
        apply_canon(
            &conn,
            &owns("fact:usb-2", "U盘", "chapter:3"),
            "later",
            true,
        )
        .unwrap();
        let current: Vec<String> = {
            let mut statement = conn
                .prepare(
                    "SELECT object_json FROM canon_facts WHERE subject_id='沈砚' AND predicate='owns_item' AND superseded_by IS NULL ORDER BY fact_id",
                )
                .unwrap();
            statement
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(
            current,
            vec![
                r#"{"itemId":"折叠刀"}"#.to_string(),
                r#"{"itemId":"U盘"}"#.to_string()
            ]
        );
    }

    #[test]
    fn rv04_a_late_single_value_confirmation_never_rolls_back_a_later_chapter() {
        let conn = database();
        apply_canon(&conn, &alive_fact("fact:later", "chapter:5"), "now", true).unwrap();
        apply_canon(&conn, &alive_fact("fact:late", "chapter:3"), "later", true).unwrap();
        let (superseded, valid_to): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT superseded_by,valid_to_chapter_id FROM canon_facts WHERE fact_id='fact:late'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(superseded.as_deref(), Some("fact:later"));
        assert_eq!(valid_to.as_deref(), Some("chapter:5"));
        let later_current: Option<String> = conn
            .query_row(
                "SELECT superseded_by FROM canon_facts WHERE fact_id='fact:later'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(later_current, None);
        let current: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM canon_facts WHERE subject_id='沈砚' AND superseded_by IS NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(current, 1);
    }

    #[test]
    fn rv04_explicit_supersede_cannot_close_a_later_chapter_fact() {
        let conn = database();
        apply_canon(&conn, &alive_fact("fact:later", "chapter:5"), "now", true).unwrap();
        let mut late: CanonDelta = serde_json::from_value(json!({
            "factId":"fact:late","subjectId":"沈砚","predicate":"status",
            "objectJson":{"value":"changed"},"validFromChapterId":"chapter:3",
            "payloadJson":{"supersedesFactId":"fact:later"}
        })).unwrap();
        late.payload_json
            .as_mut()
            .unwrap()
            .insert("supersedesFactId".into(), json!("fact:later"));
        apply_canon(&conn, &late, "later", true).unwrap();
        let later: Option<String> = conn
            .query_row(
                "SELECT superseded_by FROM canon_facts WHERE fact_id='fact:later'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(later, None);
    }

    #[test]
    fn rv04_a_relation_update_closes_only_the_same_directed_pair() {
        let conn = database();
        conn.execute_batch(
            "INSERT INTO canon_relations(relation_id,project_id,subject_id,predicate,object_id,valid_from_chapter_id,valid_to_chapter_id,authority_level,created_at,updated_at) VALUES ('relation:two','p','陆照','relationship','柳明漪','chapter:4',NULL,'C','now','now');INSERT INTO canon_relations(relation_id,project_id,subject_id,predicate,object_id,valid_from_chapter_id,valid_to_chapter_id,authority_level,created_at,updated_at) VALUES ('relation:three','p','陆照','relationship','顾青','chapter:6',NULL,'C','now','now');INSERT INTO canon_relations(relation_id,project_id,subject_id,predicate,object_id,valid_from_chapter_id,valid_to_chapter_id,authority_level,created_at,updated_at) VALUES ('relation:older','p','陆照','relationship','顾青','chapter:3',NULL,'C','now','now');",
        )
        .unwrap();
        let mut update: CanonDelta = serde_json::from_value(json!({
            "factId":"fact:relation","subjectId":"陆照","predicate":"relationship",
            "objectJson":{"objectId":"顾青"},"relationId":"relation:four",
            "validFromChapterId":"chapter:5","payloadJson":{"objectId":"顾青"}
        }))
        .unwrap();
        update.payload_json
            .as_mut()
            .unwrap()
            .insert("objectId".into(), json!("顾青"));
        apply_canon(&conn, &update, "now", true).unwrap();
        let other_object: Option<String> = conn
            .query_row(
                "SELECT superseded_by FROM canon_relations WHERE relation_id='relation:two'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(other_object, None, "different object relations stay current");
        let older_same_pair: String = conn
            .query_row(
                "SELECT superseded_by FROM canon_relations WHERE relation_id='relation:older'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(older_same_pair, "relation:four");
        let newer: Option<String> = conn
            .query_row(
                "SELECT superseded_by FROM canon_relations WHERE relation_id='relation:three'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(newer, None);
        let late: String = conn
            .query_row(
                "SELECT superseded_by FROM canon_relations WHERE relation_id='relation:four'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(late, "relation:three");
    }

    #[test]
    fn rv04_a_late_state_delta_does_not_overwrite_later_progress() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE project_meta(project_id TEXT); INSERT INTO project_meta VALUES ('p');
             CREATE TABLE chapters(chapter_id TEXT PRIMARY KEY, project_id TEXT, chapter_no INTEGER);
             CREATE TABLE state_deltas(state_id TEXT PRIMARY KEY, project_id TEXT, state_type TEXT, value_json TEXT, chapter_id TEXT, payload_json TEXT, created_at TEXT, updated_at TEXT);",
        )
        .unwrap();
        let state = |chapter: &str, status: &str| -> StateDelta {
            serde_json::from_value(json!({
                "stateId":"task:one","stateType":"custom","chapterId":chapter,
                "valueJson":{"status":status},"payloadJson":{}
            }))
            .unwrap()
        };
        apply_state(&conn, &state("chapter:5", "DONE"), "now").unwrap();
        apply_state(&conn, &state("chapter:3", "ACTIVE"), "later").unwrap();
        let (chapter, value): (String, String) = conn
            .query_row(
                "SELECT chapter_id,value_json FROM state_deltas WHERE state_id='task:one'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(chapter, "chapter:5");
        assert!(value.contains("DONE"));
    }

    #[test]
    fn rv04_late_fact_multi_value_duplicate_keeps_later_chapter_current() {
        let conn = database();
        let owns = |id: &str, item: &str, chapter: &str| -> CanonDelta {
            serde_json::from_value(
                json!({"factId":id,"subjectId":"沈砚","predicate":"owns_item",
                "objectJson":{"itemId":item},"validFromChapterId":chapter,"authorityLevel":"C"}),
            )
            .unwrap()
        };
        apply_canon(&conn, &owns("fact:usb-later", "U盘", "chapter:4"), "now", true).unwrap();
        apply_canon(&conn, &owns("fact:usb-late", "U盘", "chapter:2"), "later", true).unwrap();
        let current: Vec<String> = {
            let mut statement = conn
                .prepare(
                    "SELECT fact_id FROM canon_facts WHERE subject_id='沈砚' AND predicate='owns_item' AND superseded_by IS NULL ORDER BY fact_id",
                )
                .unwrap();
            statement
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(current, vec!["fact:usb-later".to_string()]);
    }

    #[test]
    fn g7_a_mystery_obligation_is_projected_into_mystery_states() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE project_meta(project_id TEXT); INSERT INTO project_meta VALUES ('p');
            CREATE TABLE canon_events(event_id TEXT PRIMARY KEY, project_id TEXT);
            CREATE TABLE narrative_obligations(obligation_id TEXT PRIMARY KEY, project_id TEXT, scope TEXT, obligation_type TEXT, authority_level TEXT, source_artifact_id TEXT, source_version INTEGER, description TEXT, must_resolve_before_chapter TEXT, prerequisites_json TEXT, lifecycle TEXT, decision_ref TEXT, source_event_id TEXT, resume_condition_json TEXT, created_at TEXT, updated_at TEXT);
            CREATE TABLE mystery_states(mystery_id TEXT PRIMARY KEY, project_id TEXT, mystery_type TEXT, status TEXT, core_fact_id TEXT, reveal_before_chapter TEXT, aging_score REAL, created_at TEXT, updated_at TEXT);")
            .unwrap();
        let delta: ObligationDelta = serde_json::from_value(json!({
            "obligationId":"obligation:mystery:1","obligationType":"MYSTERY","lifecycle":"PROGRESSING",
            "description":"谁动过糖纸","mustResolveBeforeChapter":"chapter:9",
            "payloadJson":{"mysteryType":"OBJECT_MYSTERY","sourceArtifactId":"artifact:1","sourceVersion":1}
        }))
        .unwrap();
        apply_obligation(&conn, &delta, None, "now").unwrap();
        let (kind, status, reveal): (String, String, String) = conn
            .query_row(
                "SELECT mystery_type,status,reveal_before_chapter FROM mystery_states WHERE mystery_id='obligation:mystery:1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (kind.as_str(), status.as_str(), reveal.as_str()),
            ("OBJECT_MYSTERY", "PROGRESSING", "chapter:9")
        );
    }
}
