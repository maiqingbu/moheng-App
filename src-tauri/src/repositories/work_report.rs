//! S3-5: per-work automatic run report (read-only projection).
//!
//! Every number here is derived from authoritative tables the pipeline
//! already writes — chapters, jobs/model runs, cost ledger, receipts and
//! autopilot events. The report is read-only, creates no table and never
//! becomes a second source of truth; it is the single local shape that the
//! Production Center, the assistant and export consume.

use libsql_rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const WORK_RUN_REPORT_SCHEMA: &str = "work-run-report.r1";

fn round4(value: f64) -> f64 {
    (value * 10000.0).round() / 10000.0
}

fn receipt_summary(payload: &Value) -> Value {
    let prose_edits = payload
        .pointer("/craftSkills/proseReview/editsApplied")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let prose_discarded = payload
        .pointer("/craftSkills/proseReview/discarded")
        .is_some_and(|value| !value.is_null());
    let unresolved = payload
        .pointer("/craftSkills/continuity/unresolved")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let first_pass = prose_edits == 0 && !prose_discarded && unresolved == 0;
    let humanity = payload.pointer("/craftSkills/humanity").cloned().unwrap_or(Value::Null);
    json!({
        "verdict": payload.get("qualityStatus").cloned().unwrap_or(Value::Null),
        "overall": payload.get("qualityScore").cloned().unwrap_or(Value::Null),
        "qualityRuleVersion": payload.get("qualityRuleVersion").cloned().unwrap_or(Value::Null),
        "firstPass": first_pass,
        "humanity": {
            "score": humanity.get("finalScore").or_else(|| humanity.get("score")).cloned().unwrap_or(Value::Null),
            "status": humanity.get("status").cloned().unwrap_or(Value::Null),
            "policy": humanity.get("policy").cloned().unwrap_or(Value::Null),
            "rewriteAttempted": humanity.pointer("/rewrite/attempted").cloned().unwrap_or(json!(false)),
            "rewriteApplied": humanity.pointer("/rewrite/applied").cloned().unwrap_or(json!(0)),
            "rewriteResolved": humanity.pointer("/rewrite/resolved").cloned().unwrap_or(Value::Null),
        },
    })
}

fn failure_class_of(payload: &Value) -> Option<String> {
    payload
        .pointer("/failure/class")
        .or_else(|| payload.get("failureClass"))
        .or_else(|| payload.pointer("/failure/failureClass"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

fn is_self_heal_action(action: &str) -> bool {
    matches!(action, "RETRY_CHAPTER" | "REGENERATE_CHAPTER" | "RESUME_CHAPTER")
}

/// Read the whole-work run report: summary metrics, per-chapter calls/cost and
/// quality trend, autopilot failures/self-heal actions, and manual
/// intervention points (pending decisions and change requests).
pub fn work_run_report(connection: &Connection, project_id: &str) -> Result<Value, String> {
    let (committed_chapters, committed_words): (i64, i64) = connection
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(word_count),0) FROM chapters WHERE project_id=?1 AND status='COMMITTED'",
            [project_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| error.to_string())?;
    let actual_cost_cents: i64 = connection
        .query_row(
            "SELECT COALESCE(SUM(cost_cents),0) FROM model_cost_ledger WHERE project_id=?1 AND cost_type='ACTUAL'",
            [project_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let (receipt_total, receipt_first_pass): (i64, i64) = connection
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN COALESCE(json_extract(p.payload_json,'$.craftSkills.proseReview.editsApplied'),0)=0 AND json_extract(p.payload_json,'$.craftSkills.proseReview.discarded') IS NULL AND COALESCE(json_array_length(json_extract(p.payload_json,'$.craftSkills.continuity.unresolved')),0)=0 THEN 1 ELSE 0 END),0)
             FROM canonical_heads h JOIN artifact_payloads p ON p.artifact_id=h.artifact_id AND p.version=h.version
             WHERE h.project_id=?1 AND h.artifact_type='ProductionReceipt' AND h.scope_level='CHAPTER'",
            [project_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| error.to_string())?;
    let first_pass_rate = if receipt_total > 0 {
        round4(receipt_first_pass as f64 / receipt_total as f64)
    } else {
        0.0
    };

    let mut statement = connection
        .prepare(
            "SELECT chapter_id, chapter_no, title, status, word_count FROM chapters WHERE project_id=?1 ORDER BY chapter_no",
        )
        .map_err(|error| error.to_string())?;
    let chapter_rows = statement
        .query_map([project_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    let mut chapters = Vec::new();
    let (total_calls, total_failed_calls): (i64, i64) = connection.query_row(
        "SELECT COUNT(*), COALESCE(SUM(CASE WHEN status IN ('FAILED','CANCELLED','UNKNOWN_REMOTE_OUTCOME') THEN 1 ELSE 0 END),0)
         FROM model_runs WHERE project_id=?1",
        [project_id], |row| Ok((row.get(0)?, row.get(1)?)),
    ).map_err(|error| error.to_string())?;
    let mut quality_sum = 0_i64;
    let mut quality_count = 0_i64;
    let mut review_chapters = 0_i64;
    let mut humanity_sum = 0_i64;
    let mut humanity_count = 0_i64;
    let mut humanity_noncompliant = 0_i64;
    let mut humanity_rewrites = 0_i64;
    let mut quality_trend = Vec::new();
    for (chapter_id, chapter_no, title, status, word_count) in chapter_rows {
        let (calls, failed_calls): (i64, i64) = connection
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(CASE WHEN r.status IN ('FAILED','CANCELLED','UNKNOWN_REMOTE_OUTCOME') THEN 1 ELSE 0 END),0)
                 FROM model_runs r
                 LEFT JOIN jobs j ON j.project_id=r.project_id AND j.job_id=r.job_id
                 LEFT JOIN artifacts a ON a.project_id=r.project_id AND a.artifact_id=r.context_manifest_ref AND a.artifact_type='ContextManifest'
                 WHERE r.project_id=?1 AND (
                   j.chapter_id=?2
                   OR (r.job_id IS NULL AND json_extract(a.scope_key,'$.chapterId')=?2)
                 )",
                libsql_rusqlite::params![project_id, chapter_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|error| error.to_string())?;
        let (chapter_cost, token_total): (i64, i64) = connection
            .query_row(
                "SELECT COALESCE(SUM(l.cost_cents),0), COALESCE(SUM(l.token_total),0)
                 FROM model_cost_ledger l
                 JOIN model_runs r ON r.project_id=l.project_id AND r.model_run_id=l.model_run_id
                 LEFT JOIN jobs j ON j.project_id=r.project_id AND j.job_id=r.job_id
                 LEFT JOIN artifacts a ON a.project_id=r.project_id AND a.artifact_id=r.context_manifest_ref AND a.artifact_type='ContextManifest'
                 WHERE l.project_id=?1 AND l.cost_type='ACTUAL' AND (
                   j.chapter_id=?2
                   OR (r.job_id IS NULL AND json_extract(a.scope_key,'$.chapterId')=?2)
                 )",
                libsql_rusqlite::params![project_id, chapter_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|error| error.to_string())?;
        let receipt_payload = connection
            .query_row(
                "SELECT p.payload_json FROM canonical_heads h
                 JOIN artifact_payloads p ON p.artifact_id=h.artifact_id AND p.version=h.version
                 WHERE h.project_id=?1 AND h.artifact_type='ProductionReceipt' AND h.scope_level='CHAPTER'
                   AND json_extract(h.scope_key,'$.chapterId')=?2
                 LIMIT 1",
                libsql_rusqlite::params![project_id, chapter_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| error.to_string())?
            .map(|raw| serde_json::from_str::<Value>(&raw))
            .transpose()
            .map_err(|error| error.to_string())?;
        let summary = receipt_payload.as_ref().map(receipt_summary);
        if let Some(summary) = &summary {
            if let Some(overall) = summary["overall"].as_i64() {
                quality_sum += overall;
                quality_count += 1;
            }
            if summary["verdict"].as_str() == Some("REVIEW") {
                review_chapters += 1;
            }
            if let Some(score) = summary.pointer("/humanity/score").and_then(Value::as_i64) {
                humanity_sum += score;
                humanity_count += 1;
            }
            if matches!(summary.pointer("/humanity/status").and_then(Value::as_str), Some("attention" | "risk")) {
                humanity_noncompliant += 1;
            }
            if summary.pointer("/humanity/rewriteAttempted").and_then(Value::as_bool) == Some(true) {
                humanity_rewrites += 1;
            }
            quality_trend.push(json!({
                "chapterNo": chapter_no,
                "chapterId": chapter_id,
                "verdict": summary["verdict"],
                "overall": summary["overall"],
                "humanityScore": summary.pointer("/humanity/score").cloned().unwrap_or(Value::Null),
                "humanityStatus": summary.pointer("/humanity/status").cloned().unwrap_or(Value::Null),
                "humanityRewriteAttempted": summary.pointer("/humanity/rewriteAttempted").cloned().unwrap_or(json!(false)),
            }));
        }
        chapters.push(json!({
            "chapterId": chapter_id,
            "chapterNo": chapter_no,
            "title": title,
            "status": status,
            "wordCount": word_count,
            "calls": calls,
            "failedCalls": failed_calls,
            "costCents": chapter_cost,
            "tokenTotal": token_total,
            "receipt": summary,
        }));
    }

    let mut event_statement = connection
        .prepare(
            "SELECT event_type, payload_json, created_at FROM production_events
             WHERE project_id=?1 AND event_type IN ('AUTOPILOT_ACTION','AUTOPILOT_FAILURE','AUTOPILOT_STOPPED')
             ORDER BY created_at, rowid",
        )
        .map_err(|error| error.to_string())?;
    let events = event_statement
        .query_map([project_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut actions = Vec::new();
    let mut self_heal_actions = Vec::new();
    let mut failures = Vec::new();
    let mut stops = Vec::new();
    let mut failure_classes = BTreeMap::<String, i64>::new();
    let mut stop_classes = BTreeMap::<String, i64>::new();
    for (event_type, raw, created_at) in events {
        let payload = serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null);
        match event_type.as_str() {
            "AUTOPILOT_ACTION" => {
                let action = payload
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("UNKNOWN")
                    .to_owned();
                let record = json!({
                    "action": action,
                    "target": payload.get("target").cloned().unwrap_or(Value::Null),
                    "commandType": payload.get("commandType").cloned().unwrap_or(Value::Null),
                    "status": payload.get("finalStatus").or_else(|| payload.get("status")).cloned().unwrap_or(Value::Null),
                    "createdAt": created_at,
                });
                if is_self_heal_action(&action) {
                    self_heal_actions.push(record.clone());
                }
                if actions.len() < 100 {
                    actions.push(record);
                }
            }
            "AUTOPILOT_FAILURE" | "AUTOPILOT_STOPPED" => {
                let class = failure_class_of(&payload).unwrap_or_else(|| "UNKNOWN".into());
                if event_type == "AUTOPILOT_FAILURE" {
                    *failure_classes.entry(class.clone()).or_insert(0) += 1;
                } else {
                    *stop_classes.entry(class.clone()).or_insert(0) += 1;
                }
                let record = json!({
                    "eventType": event_type,
                    "failureClass": class,
                    "action": payload.get("action").cloned().unwrap_or(Value::Null),
                    "reason": payload.pointer("/failure/reason").or_else(|| payload.get("reason")).cloned().unwrap_or(Value::Null),
                    "createdAt": created_at,
                });
                if event_type == "AUTOPILOT_FAILURE" && failures.len() < 100 {
                    failures.push(record);
                } else if event_type == "AUTOPILOT_STOPPED" && stops.len() < 100 {
                    stops.push(record);
                }
            }
            _ => {}
        }
    }
    // RV-06: a failure followed by its stop record must not count the same
    // failure twice; stop-only classes (such as waiting for author) still appear.
    for (class, count) in stop_classes {
        failure_classes.entry(class).or_insert(count);
    }

    let mut decision_statement = connection
        .prepare(&format!(
            "SELECT decision_id, decision_type, created_at FROM decisions
             WHERE project_id=?1 AND outcome IN ('OPEN','PENDING')
               AND NOT ({}) ORDER BY created_at LIMIT 100",
            crate::repositories::production::OUTDATED_REVISION_DECISION
        ))
        .map_err(|error| error.to_string())?;
    let pending_decisions = decision_statement
        .query_map([project_id], |row| {
            Ok(json!({
                "decisionId": row.get::<_, String>(0)?,
                "decisionType": row.get::<_, String>(1)?,
                "createdAt": row.get::<_, String>(2)?,
            }))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let (change_total, change_pending): (i64, i64) = connection
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN status IN ('DRAFT','IMPACT_READY','PENDING_APPROVAL','APPROVED','APPLYING') THEN 1 ELSE 0 END),0)
             FROM change_requests WHERE project_id=?1",
            [project_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| error.to_string())?;

    let quality_average = if quality_count > 0 {
        json!((quality_sum as f64 / quality_count as f64).round() as i64)
    } else {
        Value::Null
    };
    let humanity_average = if humanity_count > 0 {
        json!((humanity_sum as f64 / humanity_count as f64).round() as i64)
    } else {
        Value::Null
    };
    let failure_class_counts = failure_classes
        .into_iter()
        .map(|(class, count)| (class, json!(count)))
        .collect::<serde_json::Map<_, _>>();

    Ok(json!({
        "schema": WORK_RUN_REPORT_SCHEMA,
        "source": "LOCAL_READ_ONLY_PROJECTION",
        "projectId": project_id,
        "summary": {
            "committedChapters": committed_chapters,
            "committedWords": committed_words,
            "receiptChapters": receipt_total,
            "firstPassChapters": receipt_first_pass,
            "firstPassRate": first_pass_rate,
            "firstPassDefinition": "正式提交回执中未发生改写丢弃、且连续性未决项为 0 的章节占比",
            "actualCostCents": actual_cost_cents,
            "calls": total_calls,
            "failedCalls": total_failed_calls,
            "qualityAverage": quality_average,
            "reviewChapters": review_chapters,
            "humanityAverage": humanity_average,
            "humanityNoncompliantChapters": humanity_noncompliant,
            "humanityRewriteChapters": humanity_rewrites,
            "failureClasses": Value::Object(failure_class_counts),
            "selfHealActionCount": self_heal_actions.len(),
            "pendingDecisionCount": pending_decisions.len(),
            "pendingChangeRequestCount": change_pending,
        },
        "chapters": chapters,
        "qualityTrend": quality_trend,
        "autopilot": {
            "actions": actions,
            "selfHealActions": self_heal_actions,
            "failures": failures,
            "stops": stops,
        },
        "manualInterventions": {
            "pendingDecisions": pending_decisions,
            "pendingDecisionCount": pending_decisions.len(),
            "changeRequestTotal": change_total,
            "pendingChangeRequestCount": change_pending,
        },
    }))
}
