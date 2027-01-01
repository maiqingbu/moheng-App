//! Manual external validation of an exact, already committed chapter body.

use libsql_rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const RESULT_EVENT: &str = "ZHUQUE_RESULT_RECORDED";
const PASS_VERDICT: &str = "人工创作特征显著";

fn binding(
    connection: &Connection,
    project: &str,
    chapter: &str,
) -> Result<Option<(Value, String)>, String> {
    let scope = json!({"level":"CHAPTER","chapterId":chapter}).to_string();
    connection.query_row(
        "SELECT h.artifact_id,h.version,h.payload_hash,json_extract(p.payload_json,'$.body')
         FROM canonical_heads h JOIN chapters c ON c.project_id=h.project_id
           AND c.chapter_id=?2 AND c.status='COMMITTED'
           AND c.final_artifact_id=h.artifact_id AND c.final_version=h.version
         JOIN artifact_payloads p ON p.artifact_id=h.artifact_id AND p.version=h.version AND p.payload_hash=h.payload_hash
         WHERE h.project_id=?1 AND h.artifact_type='FinalChapter' AND h.scope_level='CHAPTER' AND h.scope_key=?3",
        params![project,chapter,scope],
        |row| {
            let body: Option<String> = row.get(3)?;
            let digest = body.filter(|body| !body.trim().is_empty())
                .map(|body| format!("{:x}", Sha256::digest(body.as_bytes())));
            Ok((json!({"artifactId":row.get::<_,String>(0)?,"version":row.get::<_,i64>(1)?,"payloadHash":row.get::<_,String>(2)?}), digest))
        },
    ).optional().map(|result| result.and_then(|(reference, digest)| digest.map(|digest| (reference, digest))))
        .map_err(|error| error.to_string())
}

pub(crate) fn record(
    connection: &Connection,
    project: &str,
    command: &str,
    at: &str,
    input: &Value,
) -> Result<(), String> {
    let required = |key: &str| {
        input[key]
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("ZHUQUE_RESULT_INVALID:{key}"))
    };
    let chapter = required("chapterId")?;
    let (reference, digest) =
        binding(connection, project, chapter)?.ok_or("ZHUQUE_CHAPTER_NOT_COMMITTED")?;
    if input["finalChapterRef"] != reference || required("bodySha256")? != digest {
        return Err("ZHUQUE_RESULT_STALE".into());
    }
    let evidence = required("evidence")?;
    let verdict = required("reportedVerdict")?;
    if evidence.chars().count() > 1024 || verdict.chars().count() > 160 {
        return Err("ZHUQUE_RESULT_INVALID:evidence".into());
    }
    let (status, rates) = match required("outcome")? {
        "ERROR" if input["rates"].is_null() => ("ERROR", Value::Null),
        "COMPLETED" => {
            let read_rate = |key: &str| {
                input["rates"][key]
                    .as_f64()
                    .filter(|rate| (0.0..=100.0).contains(rate))
                    .ok_or_else(|| format!("ZHUQUE_RESULT_INVALID:rates.{key}"))
            };
            let human = read_rate("human")?;
            let suspected = read_rate("suspectedAI")?;
            let ai = read_rate("ai")?;
            if (human + suspected + ai - 100.0).abs() > 0.021
                || (verdict == PASS_VERDICT && human == 0.0)
            {
                return Err("ZHUQUE_RESULT_INVALID:rates".into());
            }
            (
                if verdict == PASS_VERDICT {
                    "PASS"
                } else {
                    "FAIL"
                },
                json!({"human":human,"suspectedAI":suspected,"ai":ai}),
            )
        }
        _ => return Err("ZHUQUE_RESULT_INVALID:outcome".into()),
    };
    let result = json!({
        "chapterId":chapter,"finalChapterRef":reference,"bodySha256":digest,
        "detector":"zhuque","source":"MANUAL","status":status,"rates":rates,
        "reportedVerdict":verdict,"evidence":evidence,"recordedAt":at,
    });
    connection.execute(
        "INSERT INTO production_events(event_id,project_id,event_type,payload_json,created_at) VALUES (?1,?2,?3,?4,?5)",
        params![format!("event:zhuque:{command}"),project,RESULT_EVENT,result.to_string(),at],
    ).map_err(|error| error.to_string())?;
    Ok(())
}

pub(crate) fn current_result(
    connection: &Connection,
    project: &str,
    chapter: &str,
) -> Result<Option<Value>, String> {
    let Some((reference, digest)) = binding(connection, project, chapter)? else {
        return Ok(None);
    };
    let raw: Option<String> = connection
        .query_row(
            "SELECT payload_json FROM production_events
         WHERE project_id=?1 AND event_type=?2 AND json_extract(payload_json,'$.chapterId')=?3
         ORDER BY rowid DESC LIMIT 1",
            params![project, RESULT_EVENT, chapter],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let evidence: Option<Value> = raw
        .map(|raw| serde_json::from_str(&raw))
        .transpose()
        .map_err(|error| error.to_string())?;
    let status = match &evidence {
        Some(result)
            if result["finalChapterRef"] == reference && result["bodySha256"] == digest =>
        {
            result["status"].clone()
        }
        Some(_) => json!("STALE"),
        None => json!("PENDING"),
    };
    Ok(Some(
        json!({"status":status,"finalChapterRef":reference,"bodySha256":digest,"evidence":evidence}),
    ))
}
