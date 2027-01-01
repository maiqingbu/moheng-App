//! WM-1 phase 1: the work's memory table (WORK_MEMORY_DESIGN §7), derived
//! from each committed chapter's production receipt.

use crate::work_memory::{Correction, Memory};
use libsql_rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

/// The details of the chapters committed before `chapter_id`. It first
/// brings the memory up to date (see `sync`), so it writes to `connection`.
pub fn earlier_memories(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
) -> Result<Vec<Memory>, String> {
    sync(connection, project_id).map_err(|error| format!("WM1_MEMORY_SYNC_FAILED:{error}"))?;
    let mut statement = connection
        .prepare(
            "SELECT chapter_no, subject, kind, content FROM work_memory WHERE project_id=?1 \
             AND chapter_no < (SELECT chapter_no FROM chapters WHERE project_id=?1 AND chapter_id=?2) \
             ORDER BY chapter_no, ordinal",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(libsql_rusqlite::params![project_id, chapter_id], |row| {
            Ok(Memory {
                chapter: row.get(0)?,
                subject: row.get(1)?,
                kind: row.get(2)?,
                detail: row.get(3)?,
            })
        })
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

/// Brings the derived memory up to date with the receipts right after a
/// chapter commits, so the memory view can read the new chapter at once
/// instead of waiting for the next chapter's planning. A failure leaves the
/// commit standing: the projection is rebuildable from the receipts.
pub fn refresh(connection: &Connection, project_id: &str) -> Result<(), String> {
    sync(connection, project_id)
}

/// Takes the continuity details of each committed chapter whose production
/// receipt the memory has not seen (new, or changed since) into the memory,
/// and lets go of chapters no longer committed. The memory is derived from
/// the receipts and can always be rebuilt from them. Nothing is written
/// when nothing changed.
fn sync(connection: &Connection, project_id: &str) -> Result<(), String> {
    let sql = |error: libsql_rusqlite::Error| error.to_string();
    // Timestamps can tie. Verify source hashes before reusing the watermark.
    let committed = connection
        .query_row(
            "SELECT COUNT(*), COALESCE(MAX(chapter_no),0), COALESCE(MAX(updated_at),'') \
             FROM chapters WHERE project_id=?1 AND status='COMMITTED'",
            [project_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .map_err(sql)?;
    let sources: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM work_memory_sources WHERE project_id=?1",
            [project_id],
            |row| row.get(0),
        )
        .map_err(sql)?;
    let synced: Option<(i64, i64, String)> = connection
        .query_row(
            "SELECT committed_count, last_chapter_no, watermark FROM work_memory_sync_state WHERE project_id=?1",
            [project_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(sql)?;
    if synced.as_ref() == Some(&committed)
        && sources == committed.0
        && !connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM canonical_heads h
             LEFT JOIN work_memory_sources s ON s.project_id=h.project_id
                AND s.chapter_id=json_extract(h.scope_key,'$.chapterId')
             JOIN chapters c ON c.project_id=h.project_id AND c.chapter_id=json_extract(h.scope_key,'$.chapterId')
             WHERE h.project_id=?1 AND h.artifact_type='ProductionReceipt' AND h.scope_level='CHAPTER'
               AND c.status='COMMITTED' AND s.receipt_hash IS NOT h.payload_hash)",
            [project_id],
            |row| row.get::<_, bool>(0),
        ).map_err(sql)?
        && !memory_has_prompt_machinery(connection, project_id)?
    {
        // G9: the memory's subjects stay resolvable even when nothing changed.
        sync_memory_entities(connection, project_id)?;
        return Ok(());
    }
    let mut statement = connection
        .prepare(
            "SELECT c.chapter_id, c.chapter_no, h.payload_hash \
             FROM chapters c \
             JOIN canonical_heads h ON h.project_id=c.project_id AND h.artifact_type='ProductionReceipt' \
               AND h.scope_level='CHAPTER' AND json_extract(h.scope_key,'$.chapterId')=c.chapter_id \
             LEFT JOIN work_memory_sources s ON s.project_id=c.project_id AND s.chapter_id=c.chapter_id \
             WHERE c.project_id=?1 AND c.status='COMMITTED' \
               AND (s.receipt_hash IS NULL OR s.receipt_hash<>h.payload_hash \
                    OR EXISTS (SELECT 1 FROM work_memory m WHERE m.project_id=c.project_id AND m.chapter_id=c.chapter_id \
                               AND (m.content LIKE '%引文后续原文%' OR m.content LIKE '%审计引用的状态%' OR m.content LIKE '%未确认章末%')))",
        )
        .map_err(sql)?;
    let changed = statement
        .query_map([project_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(sql)?;
    let gone: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM work_memory_sources s WHERE s.project_id=?1 AND NOT EXISTS \
             (SELECT 1 FROM chapters c WHERE c.project_id=s.project_id AND c.chapter_id=s.chapter_id AND c.status='COMMITTED'))",
            [project_id],
            |row| row.get(0),
        )
        .map_err(sql)?;
    if changed.is_empty() && !gone {
        record_sync(connection, project_id, &committed)?;
        return Ok(());
    }
    connection
        .execute_batch("SAVEPOINT work_memory_sync")
        .map_err(sql)?;
    let result = (|| {
        for table in ["work_memory", "work_memory_sources"] {
            connection
                .execute(
                    &format!(
                        "DELETE FROM {table} WHERE project_id=?1 AND NOT EXISTS (SELECT 1 FROM chapters c \
                         WHERE c.project_id={table}.project_id AND c.chapter_id={table}.chapter_id AND c.status='COMMITTED')"
                    ),
                    [project_id],
                )
                .map_err(sql)?;
        }
        let mut insert = connection
            .prepare_cached(
                "INSERT INTO work_memory(project_id, chapter_id, ordinal, chapter_no, subject, kind, content) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .map_err(sql)?;
        for (chapter_id, chapter_no, receipt_hash) in &changed {
            let receipt = crate::repositories::project_entry::canonical_chapter_head(
                connection,
                project_id,
                "ProductionReceipt",
                chapter_id,
            )
            .map_err(|error| error.to_string())?;
            let details = receipt
                .map(|row| row.payload["continuityDetails"].clone())
                .unwrap_or(Value::Null);
            connection
                .execute(
                    "DELETE FROM work_memory WHERE project_id=?1 AND chapter_id=?2",
                    libsql_rusqlite::params![project_id, chapter_id],
                )
                .map_err(sql)?;
            for (ordinal, detail) in details.as_array().into_iter().flatten().enumerate() {
                let field = |name: &str| detail[name].as_str().unwrap_or("").trim().to_string();
                let (subject, kind, content) = (field("subject"), field("kind"), field("detail"));
                // WM: a PLACE detail may carry the audit's own annotation and
                // the unverified excerpt after its citation. The memory keeps
                // the stated state and drops the prompt machinery.
                let content = clean_memory_detail(&content);
                if subject.is_empty() || content.is_empty() {
                    continue;
                }
                insert
                    .execute(libsql_rusqlite::params![
                        project_id,
                        chapter_id,
                        ordinal as i64,
                        chapter_no,
                        subject,
                        kind,
                        content
                    ])
                    .map_err(sql)?;
            }
            connection
                .execute(
                    "INSERT INTO work_memory_sources(project_id, chapter_id, receipt_hash) VALUES (?1, ?2, ?3) \
                     ON CONFLICT(project_id, chapter_id) DO UPDATE SET receipt_hash=excluded.receipt_hash",
                    libsql_rusqlite::params![project_id, chapter_id, receipt_hash],
                )
                .map_err(sql)?;
        }
        // G9: everything the work's memory names is an entity the rest of the
        // runtime can resolve; a registered name keeps its definition.
        sync_memory_entities(connection, project_id)?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            record_sync(connection, project_id, &committed)?;
            connection
                .execute_batch("RELEASE work_memory_sync")
                .map_err(sql)
        }
        Err(error) => {
            let _ =
                connection.execute_batch("ROLLBACK TO work_memory_sync; RELEASE work_memory_sync");
            Err(error)
        }
    }
}

/// WM-G4: the committed set the memory was last synced from, so the next
/// sync can skip the full receipt comparison when nothing can have changed.
fn record_sync(
    connection: &Connection,
    project_id: &str,
    committed: &(i64, i64, String),
) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO work_memory_sync_state(project_id, committed_count, last_chapter_no, watermark, synced_at) \
             VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%dT%H:%M:%fZ','now')) \
             ON CONFLICT(project_id) DO UPDATE SET committed_count=excluded.committed_count, \
               last_chapter_no=excluded.last_chapter_no, watermark=excluded.watermark, synced_at=excluded.synced_at",
            libsql_rusqlite::params![project_id, committed.0, committed.1, committed.2],
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// WM-2a: records one of the owner's corrections; recording the same one
/// again (a retried command) changes nothing.
pub fn add_correction(
    connection: &Connection,
    project_id: &str,
    correction: &Correction,
) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO owner_corrections(project_id, correction_id, subject, content, source_decision_id, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(project_id, correction_id) DO NOTHING",
            libsql_rusqlite::params![
                project_id,
                correction.correction_id,
                correction.subject,
                correction.content,
                correction.source_decision_id,
                correction.created_at
            ],
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// WM-2a: revokes a correction; whether there was one to revoke.
pub fn revoke_correction(
    connection: &Connection,
    project_id: &str,
    correction_id: &str,
    now: &str,
) -> Result<bool, String> {
    connection
        .execute(
            "UPDATE owner_corrections SET revoked_at=?3 WHERE project_id=?1 AND correction_id=?2 AND revoked_at IS NULL",
            libsql_rusqlite::params![project_id, correction_id, now],
        )
        .map(|changed| changed > 0)
        .map_err(|error| error.to_string())
}

/// WM-G6: every detail the work's memory holds, in chapter order, for the
/// read-only memory view (staging and remembered alike).
pub fn all_memories(connection: &Connection, project_id: &str) -> Result<Vec<Memory>, String> {
    let mut statement = connection
        .prepare(
            "SELECT chapter_no, subject, kind, content FROM work_memory WHERE project_id=?1 \
             ORDER BY chapter_no, ordinal",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([project_id], |row| {
            Ok(Memory {
                chapter: row.get(0)?,
                subject: row.get(1)?,
                kind: row.get(2)?,
                detail: row.get(3)?,
            })
        })
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

/// WM-G6: the recorded events the memory view shows, newest chapter first,
/// read the same way `ops::event_timeline` reads them for the planner.
pub fn recent_events(
    connection: &Connection,
    project_id: &str,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let mut statement = connection
        .prepare(
            "SELECT c.chapter_no, e.event_type, \
               COALESCE((SELECT en.canonical_name FROM canon_entities en WHERE en.project_id=e.project_id \
                         AND en.entity_id=e.subject_id LIMIT 1),''), \
               COALESCE(json_extract(e.payload_json,'$.event.outcomeQuote'), \
                        (SELECT x.quote FROM canon_evidence x WHERE x.project_id=e.project_id \
                         AND x.event_id=e.event_id AND x.quote IS NOT NULL AND length(x.quote)>0 \
                         ORDER BY x.range_start, x.evidence_id LIMIT 1),'') \
             FROM canon_events e JOIN chapters c ON c.project_id=e.project_id AND c.chapter_id=e.chapter_id \
             WHERE e.project_id=?1 ORDER BY c.chapter_no DESC, e.event_ordinal DESC, e.event_id DESC LIMIT ?2",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(libsql_rusqlite::params![project_id, limit as i64], |row| {
            Ok(serde_json::json!({
                "chapterNo": row.get::<_, i64>(0)?,
                "eventType": row.get::<_, String>(1)?,
                "subject": row.get::<_, String>(2)?,
                "outcome": row.get::<_, String>(3)?
            }))
        })
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

/// WM-G1 (2026-12-08 review): whether the work already states `subject` as a
/// person, thing or event. A correction about a name the work never states
/// would be filtered out of every chapter and never apply, so it is refused
/// when written. Before a bible exists nothing is refused.
pub fn subject_known(
    connection: &Connection,
    project_id: &str,
    subject: &str,
) -> Result<bool, String> {
    let subject = subject.trim();
    if subject.is_empty() {
        return Ok(false);
    }
    // S2-4 G2: a subject must name the stated entity itself. Reverse
    // substring matches ("老董生" containing entity "老董") let a near-name
    // correction slip past validation; single-character fragments ("老", "三")
    // matched half the work and every chapter plan, so they only pass as an
    // exact structured value. Multi-character objects/events still resolve
    // from their event payload or the story bible text.
    let stated: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM canon_entities WHERE project_id=?1 AND canonical_name=?2)",
            libsql_rusqlite::params![project_id, subject],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if stated {
        return Ok(true);
    }
    let multi_character = subject.chars().count() >= 2;
    if multi_character {
        let an_event: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM canon_events WHERE project_id=?1 AND payload_json LIKE '%'||?2||'%')",
                libsql_rusqlite::params![project_id, subject],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        if an_event {
            return Ok(true);
        }
    }
    match crate::repositories::project_entry::canonical_head(connection, project_id, "StoryBible") {
        Ok(Some(row)) => {
            if multi_character {
                Ok(row.payload.to_string().contains(subject))
            } else {
                Ok(json_has_exact_string(&row.payload, subject))
            }
        }
        Ok(None) | Err(_) => Ok(true),
    }
}

fn json_has_exact_string(value: &serde_json::Value, wanted: &str) -> bool {
    match value {
        serde_json::Value::String(text) => text == wanted,
        serde_json::Value::Array(items) => {
            items.iter().any(|item| json_has_exact_string(item, wanted))
        }
        serde_json::Value::Object(fields) => {
            fields.values().any(|item| json_has_exact_string(item, wanted))
        }
        _ => false,
    }
}

/// WM-G9: whether any projected detail still carries the audit's annotation,
/// so a project written before the cleanup is rebuilt once.
fn memory_has_prompt_machinery(connection: &Connection, project_id: &str) -> Result<bool, String> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM work_memory WHERE project_id=?1 AND \
             (content LIKE '%引文后续原文%' OR content LIKE '%审计引用的状态%' OR content LIKE '%未确认章末%'))",
            [project_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())
}

/// WM-G9: registers every name the work's memory uses as an entity, leaving a
/// registered entity's definition untouched.
fn sync_memory_entities(connection: &Connection, project_id: &str) -> Result<(), String> {
    let sql = |error: libsql_rusqlite::Error| error.to_string();
    let covered = {
        let mut statement = connection
            .prepare("SELECT DISTINCT subject, kind FROM work_memory WHERE project_id=?1")
            .map_err(sql)?;
        statement
            .query_map([project_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(sql)?
    };
    let mut entity = connection
        .prepare_cached(
            "INSERT INTO canon_entities(entity_id, project_id, canonical_name, entity_type, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%dT%H:%M:%fZ','now'), strftime('%Y-%m-%dT%H:%M:%fZ','now')) \
             ON CONFLICT(entity_id) DO NOTHING",
        )
        .map_err(sql)?;
    for (subject, kind) in covered {
        let entity_id = subject.split_whitespace().collect::<Vec<_>>().join("-");
        entity
            .execute(libsql_rusqlite::params![
                entity_id,
                project_id,
                subject,
                entity_type_for_memory_kind(&kind)
            ])
            .map_err(sql)?;
    }
    Ok(())
}

/// WM-G9: the receipt's continuity detail is what the chapter states. A PLACE
/// detail also carries the audit's annotation and the unverified excerpt after
/// its citation; the work's memory keeps only the stated detail.
fn clean_memory_detail(detail: &str) -> String {
    const PREFIX: &str = "审计引用的状态（可能早于章末）：";
    const ANNOTATION: &str = "；引文后续原文";
    let mut text = detail.trim();
    if let Some(rest) = text.strip_prefix(PREFIX) {
        text = rest.trim();
    }
    if let Some(index) = text.find(ANNOTATION) {
        text = text[..index].trim_end();
    }
    let text = text.trim();
    if ["审计引用", "引文后续", "未确认章末", "可能早于"]
        .iter()
        .any(|marker| text.contains(marker))
    {
        return String::new();
    }
    text.to_string()
}

/// WM-G9: the entity kind a continuity detail's subject belongs to.
fn entity_type_for_memory_kind(kind: &str) -> &'static str {
    match kind {
        "PLACE" => "PLACE",
        "OBJECT" => "OBJECT",
        "RELATION" | "HABIT" | "PREFERENCE" | "APPEARANCE" => "PERSON",
        _ => "UNKNOWN",
    }
}

/// WM-2a: the owner's corrections in force, oldest first.
pub fn corrections(connection: &Connection, project_id: &str) -> Result<Vec<Correction>, String> {
    let mut statement = connection
        .prepare(
            "SELECT correction_id, subject, content, source_decision_id, created_at FROM owner_corrections \
             WHERE project_id=?1 AND revoked_at IS NULL ORDER BY created_at, rowid",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([project_id], |row| {
            Ok(Correction {
                correction_id: row.get(0)?,
                subject: row.get(1)?,
                content: row.get(2)?,
                source_decision_id: row.get(3)?,
                created_at: row.get(4)?,
            })
        })
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wm_g9_place_detail_keeps_the_state_and_drops_the_audit_annotation() {
        let detail = "审计引用的状态（可能早于章末）：灯管嗡嗡响；引文后续原文（忽略空白，最多160字，可能有省略；未确认章末状态）：王阿姨收废纸篓";
        assert_eq!(clean_memory_detail(detail), "灯管嗡嗡响");
    }

    #[test]
    fn wm_g9_a_detail_that_is_only_machinery_is_empty() {
        assert!(clean_memory_detail("审计引用的状态（可能早于章末）：").is_empty());
        assert_eq!(clean_memory_detail("掌心有血痂"), "掌心有血痂");
    }

    #[test]
    fn wm_g9_memory_kinds_map_to_entity_kinds() {
        assert_eq!(entity_type_for_memory_kind("PLACE"), "PLACE");
        assert_eq!(entity_type_for_memory_kind("OBJECT"), "OBJECT");
        assert_eq!(entity_type_for_memory_kind("HABIT"), "PERSON");
        assert_eq!(entity_type_for_memory_kind("RELATION"), "PERSON");
    }
}
