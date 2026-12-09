//! CRAFT v3 local-only storage: the user's style sample (migration 0017).
//! The sample is deliberately outside artifacts and CommitBundles.

use libsql_rusqlite::{Connection, OptionalExtension};

#[derive(Debug, Clone, PartialEq)]
pub struct StyleSample {
    pub digest: String,
    pub body: String,
    pub saved_at: String,
}

pub fn save_style_sample(
    connection: &Connection,
    project_id: &str,
    digest: &str,
    body: &str,
    now: &str,
) -> Result<(), libsql_rusqlite::Error> {
    connection.execute(
        "INSERT INTO style_samples(project_id, sample_digest, body, saved_at) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(project_id) DO UPDATE SET sample_digest=excluded.sample_digest, body=excluded.body, saved_at=excluded.saved_at",
        libsql_rusqlite::params![project_id, digest, body, now],
    )?;
    Ok(())
}

/// The craft decisions of the committed chapters before `chapter_id`, in
/// chapter order: `(chapter_no, craft)` from each final chapter's r2 plan,
/// each craft also holding its plan's `chapterGoal` (VD-1e). Chapters
/// planned as r1 carry no craft and are skipped.
pub fn prior_plan_crafts(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
) -> Result<Vec<(i64, serde_json::Value)>, libsql_rusqlite::Error> {
    let Some(chapter_no) = connection
        .query_row(
            "SELECT chapter_no FROM chapters WHERE project_id=?1 AND chapter_id=?2",
            [project_id, chapter_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
    else {
        return Ok(Vec::new());
    };
    plan_crafts_before(connection, project_id, chapter_no)
}

/// The same craft decisions for the committed chapters before `chapter_no`.
pub fn plan_crafts_before(
    connection: &Connection,
    project_id: &str,
    chapter_no: i64,
) -> Result<Vec<(i64, serde_json::Value)>, libsql_rusqlite::Error> {
    // The plan's craft is what the writer was told; the committed chapter's
    // canon events are what the prose actually did. The repetition checks
    // compare against both, so a plan that repeats written prose is caught
    // even when the plan said something else.
    let mut statement = connection.prepare(
        "SELECT c.chapter_no, json_set(json_extract(p.payload_json,'$.craft'),'$.chapterGoal',json_extract(p.payload_json,'$.chapterGoal')), \
         (SELECT json_group_array(written.quote) FROM ( \
            SELECT COALESCE(json_extract(e.payload_json,'$.event.outcomeQuote'),x.quote) AS quote \
            FROM canon_events e JOIN canon_evidence x ON x.project_id=e.project_id AND x.event_id=e.event_id AND x.final_chapter_id=e.chapter_id \
            WHERE e.project_id=c.project_id AND e.chapter_id=c.chapter_id \
              AND x.source_artifact_id=c.final_artifact_id AND x.source_version=c.final_version \
              AND COALESCE(json_extract(e.payload_json,'$.event.outcomeQuote'),x.quote) IS NOT NULL \
              AND length(COALESCE(json_extract(e.payload_json,'$.event.outcomeQuote'),x.quote))>0 \
            ORDER BY x.range_start, e.event_id LIMIT 4) AS written) \
         FROM chapters c \
         JOIN canonical_heads h ON h.project_id=c.project_id AND h.artifact_type='FinalChapter' \
         AND h.scope_level='CHAPTER' AND json_extract(h.scope_key,'$.chapterId')=c.chapter_id \
         AND h.artifact_id=c.final_artifact_id AND h.version=c.final_version \
         JOIN artifact_payloads f ON f.artifact_id=h.artifact_id AND f.version=h.version AND f.payload_hash=h.payload_hash \
         JOIN artifact_payloads p ON p.artifact_id=json_extract(f.payload_json,'$.chapterPlanRef.artifactId') AND p.version=json_extract(f.payload_json,'$.chapterPlanRef.version') \
         AND p.payload_hash=json_extract(f.payload_json,'$.chapterPlanRef.payloadHash') \
         WHERE c.project_id=?1 AND c.status='COMMITTED' AND json_extract(p.payload_json,'$.craft') IS NOT NULL \
         AND c.chapter_no < ?2 \
         ORDER BY c.chapter_no",
    )?;
    let rows = statement
        .query_map(libsql_rusqlite::params![project_id, chapter_no], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(chapter, craft, written)| {
            let mut craft = serde_json::from_str::<serde_json::Value>(&craft).ok()?;
            let written = written
                .and_then(|events| serde_json::from_str::<serde_json::Value>(&events).ok())
                .unwrap_or_else(|| serde_json::json!([]));
            if written.as_array().is_some_and(|events| !events.is_empty()) {
                craft["writtenEvents"] = written;
            }
            Some((chapter, craft))
        })
        .collect())
}

pub fn style_sample(
    connection: &Connection,
    project_id: &str,
) -> Result<Option<StyleSample>, libsql_rusqlite::Error> {
    connection
        .query_row(
            "SELECT sample_digest, body, saved_at FROM style_samples WHERE project_id=?1",
            [project_id],
            |row| {
                Ok(StyleSample {
                    digest: row.get(0)?,
                    body: row.get(1)?,
                    saved_at: row.get(2)?,
                })
            },
        )
        .optional()
}
