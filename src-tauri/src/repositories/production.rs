//! B08 Production Center bounded read projection owner.

use libsql_rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

pub(crate) const NARRATIVE_REVIEW_REQUIRED: &str = "B08_NARRATIVE_REVIEW_REQUIRED";
pub(crate) const REVISION_FACT_DECISION: &str = "CHAPTER_REVISION_FACT_REVIEW";
pub(crate) const REVISION_DECISION_STALE_REASON: &str =
    "这条决定对应的正文已被更新的修订取代。请回当前稿核对剧情事实。";

// Older projects can contain pending decisions whose source was already
// replaced. Treat them as historical even before the next chapter revision.
pub(crate) const OUTDATED_REVISION_DECISION: &str = "
    decisions.decision_type='CHAPTER_REVISION_FACT_REVIEW'
    AND decisions.outcome IN ('OPEN','PENDING')
    AND CASE WHEN json_valid(decisions.payload_json) THEN
        json_extract(decisions.payload_json,'$.chapterId') IS NOT NULL AND NOT EXISTS (
        SELECT 1 FROM chapters c
        JOIN canonical_heads h ON h.project_id=c.project_id
            AND h.artifact_type='FinalChapter' AND h.scope_level='CHAPTER'
            AND json_extract(h.scope_key,'$.chapterId')=c.chapter_id
            AND h.artifact_id=c.final_artifact_id AND h.version=c.final_version
        JOIN artifacts a ON a.project_id=h.project_id AND a.artifact_id=h.artifact_id
            AND a.version=h.version AND a.payload_hash=h.payload_hash
            AND a.artifact_type='FinalChapter' AND a.artifact_status='COMMITTED'
        WHERE c.project_id=decisions.project_id AND c.status='COMMITTED'
            AND c.chapter_id=json_extract(decisions.payload_json,'$.chapterId')
            AND h.artifact_id=decisions.source_ref
            AND h.artifact_id=json_extract(decisions.payload_json,'$.finalRef.artifactId')
            AND h.version=json_extract(decisions.payload_json,'$.finalRef.version')
            AND h.payload_hash=json_extract(decisions.payload_json,'$.finalRef.payloadHash')
    ) ELSE 0 END";

/// The source the reading page stamps on a note that rewrites a chapter. Kept
/// in step with `READER_REVISION_REWRITE_SOURCE` in the reader flow.
const REVISION_CHANGE_SOURCE: &str = "MANUSCRIPT_READER_REWRITE";

#[derive(Debug, thiserror::Error)]
pub enum ProductionRepositoryError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] libsql_rusqlite::Error),
    #[error("serialization: {0}")]
    Serialization(String),
    #[error("narrative: {0}")]
    Narrative(String),
}

pub struct ProductionRepository;

/// One decision row, without the shape its owner gives the payload.
pub struct DecisionRecord {
    pub decision_type: String,
    pub outcome: String,
    pub reason: String,
    pub source_ref: String,
    pub payload: Value,
    pub outdated_revision: bool,
}

type ProductionJobRow = (String, String, Option<String>, String, Option<String>);

fn configured_budget_cents(
    connection: &Connection,
    project_id: &str,
    setting_key: &str,
) -> Result<Option<i64>, ProductionRepositoryError> {
    let raw: Option<String> = connection
        .query_row(
            "SELECT setting_value FROM project_settings WHERE project_id=?1 AND setting_key=?2",
            libsql_rusqlite::params![project_id, setting_key],
            |row| row.get(0),
        )
        .optional()?;
    let Some(raw) = raw else {
        return Ok(None);
    };
    let value: Value = serde_json::from_str(&raw)
        .map_err(|error| ProductionRepositoryError::Serialization(error.to_string()))?;
    if value.is_null() {
        return Ok(None);
    }
    let amount = value
        .as_f64()
        .filter(|amount| amount.is_finite() && *amount >= 0.0)
        .ok_or_else(|| ProductionRepositoryError::Serialization("invalid budget setting".into()))?;
    Ok(Some((amount * 100.0).ceil() as i64))
}

fn production_cost_summary(
    connection: &Connection,
    project_id: &str,
    chapter_id: Option<&str>,
    project_total_cents: i64,
) -> Result<Value, ProductionRepositoryError> {
    let chapter_budget = configured_budget_cents(connection, project_id, "chapterBudget")?;
    let monthly_budget = configured_budget_cents(connection, project_id, "monthlyBudget")?;
    let chapter_budget_id = if let Some(chapter_id) = chapter_id {
        connection
            .query_row(
                "SELECT budget_id FROM chapter_production_budgets WHERE project_id=?1 AND chapter_id=?2",
                libsql_rusqlite::params![project_id, chapter_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?
    } else {
        None
    };
    let chapter_used = if let Some(budget_id) = chapter_budget_id.as_deref() {
        let actual: i64 = connection.query_row(
            "SELECT COALESCE(SUM(cost_cents),0) FROM model_cost_ledger WHERE project_id=?1 AND budget_id=?2 AND cost_type='ACTUAL'",
            libsql_rusqlite::params![project_id,budget_id],
            |row| row.get(0),
        )?;
        let unknown: i64 = connection.query_row(
            "SELECT COALESCE(SUM(reservation.settled_cents),0) FROM budget_reservations reservation LEFT JOIN model_usage usage ON usage.project_id=reservation.project_id AND usage.model_run_id=reservation.model_run_id WHERE reservation.project_id=?1 AND reservation.budget_ref=?2 AND reservation.status='SETTLED' AND usage.model_run_id IS NULL",
            libsql_rusqlite::params![project_id,budget_id],
            |row| row.get(0),
        )?;
        let reserved: i64 = connection.query_row(
            "SELECT COALESCE(SUM(reserved_cents),0) FROM budget_reservations WHERE project_id=?1 AND budget_ref=?2 AND status IN ('RESERVED','OVER_LIMIT')",
            libsql_rusqlite::params![project_id,budget_id],
            |row| row.get(0),
        )?;
        actual + unknown + reserved
    } else {
        0
    };
    let month_actual: i64 = connection.query_row(
        "SELECT COALESCE(SUM(cost_cents),0) FROM model_cost_ledger WHERE project_id=?1 AND cost_type='ACTUAL' AND strftime('%Y-%m',datetime(created_at,'localtime'))=strftime('%Y-%m','now','localtime')",
        [project_id],
        |row| row.get(0),
    )?;
    let month_unknown: i64 = connection.query_row(
        "SELECT COALESCE(SUM(reservation.settled_cents),0) FROM budget_reservations reservation LEFT JOIN model_usage usage ON usage.project_id=reservation.project_id AND usage.model_run_id=reservation.model_run_id WHERE reservation.project_id=?1 AND reservation.status='SETTLED' AND usage.model_run_id IS NULL AND strftime('%Y-%m',datetime(reservation.created_at,'localtime'))=strftime('%Y-%m','now','localtime')",
        [project_id],
        |row| row.get(0),
    )?;
    let month_reserved: i64 = connection.query_row(
        "SELECT COALESCE(SUM(reserved_cents),0) FROM budget_reservations WHERE project_id=?1 AND status IN ('RESERVED','OVER_LIMIT') AND strftime('%Y-%m',datetime(created_at,'localtime'))=strftime('%Y-%m','now','localtime')",
        [project_id],
        |row| row.get(0),
    )?;
    let month_used = month_actual + month_unknown + month_reserved;
    let chapter_remaining = chapter_budget.map(|limit| (limit - chapter_used).max(0));
    let monthly_remaining = monthly_budget.map(|limit| (limit - month_used).max(0));
    Ok(json!({
        "currentVolume":0,
        "projectTotal":project_total_cents as f64 / 100.0,
        "budgetRemaining":monthly_remaining.map(|value| value as f64 / 100.0),
        "chapterUsed":chapter_used as f64 / 100.0,
        "chapterBudget":chapter_budget.map(|value| value as f64 / 100.0),
        "chapterRemaining":chapter_remaining.map(|value| value as f64 / 100.0),
        "monthUsed":month_used as f64 / 100.0,
        "monthlyBudget":monthly_budget.map(|value| value as f64 / 100.0),
        "monthRemaining":monthly_remaining.map(|value| value as f64 / 100.0)
    }))
}

fn b02_phase_steps(phases: &[&str], current: Option<&str>, status: &str) -> Vec<Value> {
    let current_index = current.and_then(|phase| phases.iter().position(|item| *item == phase));
    phases
        .iter()
        .enumerate()
        .map(|(index, phase)| {
            let step_status = if status == "COMPLETED" {
                "done"
            } else if let Some(current_index) = current_index {
                if index < current_index {
                    "done"
                } else if index == current_index {
                    match status {
                        "FAILED" => "failed",
                        "RUNNING" | "WAITING_MODEL" => "active",
                        "PAUSED" | "WAITING_DECISION" | "WAITING_BUDGET" => "waiting",
                        _ => "pending",
                    }
                } else {
                    "pending"
                }
            } else {
                "pending"
            };
            json!({"id":phase,"label":phase,"status":step_status})
        })
        .collect()
}

fn b02_phase_label(phase: &str) -> &'static str {
    match phase {
        "READ_OPENING_CANON" => "读取三章事实",
        "SUMMARIZE_OPENING" => "汇总开篇状态",
        "EVALUATE_SIGNING" => "校验开篇评估",
        "COMMIT_RECEIPT" => "提交正式签约结果",
        "GENERATE_BOOK_PLAN" => "生成正式总纲",
        "VALIDATE_CONSTRAINTS" => "校验约束",
        "COMMIT_BOOK_PLAN" => "提交正式版本",
        "COMPLETED" => "已完成",
        _ => "处理中",
    }
}

fn b02_phase_steps_with_labels(phases: &[&str], current: Option<&str>, status: &str) -> Vec<Value> {
    b02_phase_steps(phases, current, status)
        .into_iter()
        .map(|mut step| {
            if let Some(id) = step.get("id").and_then(Value::as_str) {
                step["label"] = json!(b02_phase_label(id));
            }
            step
        })
        .collect()
}

/// Model runs a chapter gets per allowance; also the size of a manual reset.
/// WRITE-04 (2026-12-22): 32. The 16 set on 2026-10-19 was sized for a shorter
/// chain. 2026-12-22 cost review: do not keep raising the default to mask
/// control-chain waste. Plan horizon fitting removes the 2 extra plan calls,
/// observation-only plan landing no longer calls a model, verify drops three
/// chapters of unused prose, and prompts receive only the fields they read.
/// Normal chapter: 1 plan call + 6–10 production calls; 16 leaves room for one
/// real retry. Cancellation/failure is topped up by hand instead of raising
/// the default for every chapter. The monthly cost guard still caps spend.
/// RV-11 (owner decision 2026-12-31): keep 16 as the hard per-chapter ceiling;
/// the architecture's NORMAL 3 calls is a soft design target only and the
/// existing repair/retry chain is not rewritten around it.
pub const CHAPTER_RUN_ALLOWANCE: i64 = 16;

impl ProductionRepository {
    /// RV-06: a retry request that still points at a cancelled job starts a
    /// fresh task instead of trying to retry the cancelled one.
    pub(crate) fn job_status(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
    ) -> Result<Option<String>, ProductionRepositoryError> {
        connection
            .query_row(
                "SELECT status FROM jobs WHERE project_id=?1 AND job_id=?2",
                libsql_rusqlite::params![project_id, job_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
    }

    pub(crate) fn expects_first_volume_direction(
        connection: &Connection,
        project_id: &str,
    ) -> Result<bool, ProductionRepositoryError> {
        if crate::craft_plan::confirmed_bible(connection, project_id)
            .map_err(ProductionRepositoryError::Narrative)?
            .is_some()
        {
            return Ok(true);
        }
        Ok(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM model_runs WHERE project_id=?1 AND capability='PLAN_BOOK_DIRECTION')",
            [project_id], |row| row.get(0),
        )?)
    }

    /// One decision row, as the pending-revision confirmation reads it.
    pub(crate) fn decision_record(
        connection: &Connection,
        project_id: &str,
        decision_id: &str,
    ) -> Result<Option<DecisionRecord>, ProductionRepositoryError> {
        connection
            .query_row(
                &format!("SELECT decision_type,outcome,COALESCE(reason,''),COALESCE(source_ref,''),COALESCE(payload_json,'{{}}'),({OUTDATED_REVISION_DECISION}) FROM decisions WHERE project_id=?1 AND decision_id=?2"),
                libsql_rusqlite::params![project_id, decision_id],
                |row| {
                    let payload: String = row.get(4)?;
                    Ok(DecisionRecord {
                        decision_type: row.get(0)?,
                        outcome: row.get(1)?,
                        reason: row.get(2)?,
                        source_ref: row.get(3)?,
                        payload: serde_json::from_str(&payload).unwrap_or_else(|_| json!({})),
                        outdated_revision: row.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub(crate) fn superseded_revision_decisions(
        connection: &Connection,
        project_id: &str,
        chapter_id: &str,
    ) -> Result<Vec<crate::generated::types::DecisionUpdate>, ProductionRepositoryError> {
        let mut statement = connection.prepare(
            "SELECT decision_id,source_ref,payload_json FROM decisions
             WHERE project_id=?1 AND decision_type=?2 AND outcome IN ('OPEN','PENDING')
             AND CASE WHEN json_valid(payload_json)
                 THEN json_extract(payload_json,'$.chapterId')=?3 ELSE 0 END
             ORDER BY decision_id",
        )?;
        let rows = statement.query_map(
            libsql_rusqlite::params![project_id, REVISION_FACT_DECISION, chapter_id],
            |row| Ok((row.get::<_, String>(0)?, row.get(1)?, row.get::<_, String>(2)?)),
        )?;
        rows.map(|row| {
            let (decision_id, source_ref, raw) = row?;
            let mut payload: crate::generated::types::DecisionUpdatePayloadJson =
                serde_json::from_str(&raw)
                    .map_err(|error| ProductionRepositoryError::Serialization(error.to_string()))?;
            payload.insert("supersededByRevision".into(), json!(true));
            Ok(crate::generated::types::DecisionUpdate {
                decision_id,
                decision_type: REVISION_FACT_DECISION.into(),
                outcome: "CANCELLED".into(),
                reason: Some(REVISION_DECISION_STALE_REASON.into()),
                source_ref,
                payload_json: Some(payload),
            })
        })
        .collect()
    }

    /// Save the uncommitted text and pause its production attempt together.
    pub(crate) fn hold_continuity_candidate(
        connection: &Connection,
        candidate: &crate::generated::types::ArtifactEnvelope,
        job_id: &str,
        now: &str,
    ) -> Result<(), ProductionRepositoryError> {
        let project_id = &candidate.project_id;
        connection.execute_batch("SAVEPOINT narrative_review_hold")?;
        let result = (|| {
            super::artifacts::ArtifactRepository::insert_candidate(
                connection, project_id, candidate,
            )
            .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
            let changed = connection.execute(
                // RV-05: a failed continuity call can mark the job FAILED before
                // the candidate stage decides to HOLD it; the hold still owns
                // the final state and replaces the provider failure code.
                "UPDATE jobs SET status='BLOCKED',current_stage='CANDIDATE',error_code=?1,updated_at=?2 WHERE project_id=?3 AND job_id=?4 AND status IN ('RUNNING','WAITING_MODEL','FAILED')",
                libsql_rusqlite::params![NARRATIVE_REVIEW_REQUIRED, now, project_id, job_id],
            )?;
            if changed != 1 {
                return Err(ProductionRepositoryError::Narrative(
                    "B08_CHAPTER_JOB_NOT_ACTIVE".into(),
                ));
            }
            super::runtime::DurableJobService::release_lease(connection, project_id, job_id, now)
                .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
            super::runtime::DurableJobService::set_runtime_state(
                connection,
                project_id,
                "PAUSED",
                Some(NARRATIVE_REVIEW_REQUIRED),
                now,
            )
            .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
            Ok(())
        })();
        match result {
            Ok(()) => connection
                .execute_batch("RELEASE narrative_review_hold")
                .map_err(Into::into),
            Err(error) => {
                connection.execute_batch(
                    "ROLLBACK TO narrative_review_hold; RELEASE narrative_review_hold",
                )?;
                Err(error)
            }
        }
    }

    /// The held candidate of a previous job ("2026-12-29 retry feedback"),
    /// read back so the next render is told exactly which gate failed
    /// (quality report, text integrity or body integrity) instead of
    /// blind-regenerating the same chapter.
    pub(crate) fn held_candidate_payload(
        connection: &Connection,
        project_id: &str,
        held_job: &str,
    ) -> Result<Option<Value>, ProductionRepositoryError> {
        let raw: Option<String> = connection
            .query_row(
                "SELECT p.payload_json FROM artifacts a JOIN artifact_payloads p USING(artifact_id,version) WHERE a.project_id=?1 AND a.artifact_type='ChapterCandidate' AND a.artifact_status='CANDIDATE' AND json_extract(a.provenance_json,'$.jobId')=?2 ORDER BY a.created_at DESC,a.rowid DESC LIMIT 1",
                libsql_rusqlite::params![project_id, held_job],
                |row| row.get(0),
            )
            .optional()?;
        let Some(raw) = raw else { return Ok(None) };
        serde_json::from_str(&raw)
            .map(Some)
            .map_err(|error| ProductionRepositoryError::Serialization(error.to_string()))
    }

    pub(crate) fn active_continuity_hold(
        connection: &Connection,
        project_id: &str,
    ) -> Result<Option<(String, String)>, ProductionRepositoryError> {
        Ok(connection.query_row(
            "SELECT j.job_id,j.chapter_id FROM jobs j JOIN chapters c ON c.project_id=j.project_id AND c.chapter_id=j.chapter_id WHERE j.project_id=?1 AND j.job_type='CHAPTER' AND j.status='BLOCKED' AND j.error_code=?2 AND c.status<>'COMMITTED' ORDER BY c.chapter_no,j.updated_at DESC,j.rowid DESC LIMIT 1",
            libsql_rusqlite::params![project_id, NARRATIVE_REVIEW_REQUIRED],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?)
    }

    /// Batch 5: a chapter that is committed after a held draft was retried
    /// and passed no longer waits for its author, but the job it was held
    /// from stays `BLOCKED` for good. Cancel those holds so the job list
    /// shows only what still needs a decision.
    pub(crate) fn supersede_review_holds(
        connection: &Connection,
        project_id: &str,
        chapter_id: &str,
        now: &str,
    ) -> Result<usize, ProductionRepositoryError> {
        Ok(connection.execute(
            "UPDATE jobs SET status='CANCELLED',error_code=NULL,updated_at=?3 WHERE project_id=?1 AND chapter_id=?2 AND job_type='CHAPTER' AND status='BLOCKED' AND error_code=?4",
            libsql_rusqlite::params![project_id, chapter_id, now, NARRATIVE_REVIEW_REQUIRED],
        )?)
    }

    /// Whether the plan's model run completed on this chapter's retry chain:
    /// the previous job, or one of the jobs it retried.
    pub fn plan_run_is_on_retry_chain(
        connection: &Connection,
        project_id: &str,
        previous_job_id: &str,
        chapter_id: &str,
        planning_model_run_id: &str,
    ) -> Result<bool, ProductionRepositoryError> {
        Ok(connection.query_row(
            "WITH RECURSIVE lineage(job_id) AS (
            SELECT ?2
            UNION
            SELECT earlier.job_id FROM lineage
            JOIN production_events e ON e.project_id=?1 AND e.job_id=lineage.job_id AND e.event_type='JOB_RETRY_CREATED'
            JOIN jobs earlier ON earlier.project_id=e.project_id AND earlier.chapter_id=?3
              AND earlier.job_id=json_extract(e.payload_json,'$.retryOfJobId')
         )
         SELECT EXISTS(SELECT 1 FROM model_runs m JOIN lineage l ON l.job_id=m.job_id
                        JOIN model_parse_results p USING(project_id,model_run_id)
                       WHERE m.project_id=?1 AND m.model_run_id=?4 AND m.status='COMPLETED'
                         AND p.status='OK' AND m.capability IN ('PLAN_CHAPTER_CRAFT','PLAN_STRATEGY'))",
            libsql_rusqlite::params![project_id, previous_job_id, chapter_id, planning_model_run_id],
            |row| row.get(0),
        )?)
    }

    /// Model runs the chapter has used against its limit: the larger of the
    /// commit gate's count (model runs of the chapter's jobs) and the runtime
    /// budget's count (reservations), so a limit above it satisfies both.
    pub fn chapter_quota(
        connection: &Connection,
        project_id: &str,
        chapter_id: &str,
    ) -> Result<Option<Value>, ProductionRepositoryError> {
        let Some((budget_id, limit)) = connection
            .query_row(
                "SELECT budget_id, hard_max_model_runs FROM chapter_production_budgets WHERE project_id=?1 AND chapter_id=?2",
                [project_id, chapter_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let used = crate::repositories::runtime::chapter_model_runs_used(
            connection, project_id, chapter_id, &budget_id,
        )?;
        Ok(Some(
            json!({"used":used,"limit":limit,"allowance":CHAPTER_RUN_ALLOWANCE}),
        ))
    }

    /// Owner decision (2026-10-17): the user may give a chapter a fresh
    /// allowance by hand. History is kept; the limit moves to what is already
    /// used plus one allowance, and jobs held for budget become retryable.
    pub fn reset_chapter_quota(
        connection: &Connection,
        project_id: &str,
        chapter_id: &str,
        now: &str,
    ) -> Result<Value, ProductionRepositoryError> {
        let quota = Self::chapter_quota(connection, project_id, chapter_id)?.ok_or_else(|| {
            ProductionRepositoryError::Narrative("CHAPTER_BUDGET_NOT_FOUND".into())
        })?;
        let used = quota["used"].as_i64().unwrap_or(0);
        let limit = used + CHAPTER_RUN_ALLOWANCE;
        connection.execute(
            "UPDATE chapter_production_budgets SET hard_max_model_runs=?3 WHERE project_id=?1 AND chapter_id=?2",
            libsql_rusqlite::params![project_id, chapter_id, limit],
        )?;
        connection.execute(
            "UPDATE jobs SET status='FAILED', updated_at=?3 WHERE project_id=?1 AND chapter_id=?2 AND status='WAITING_BUDGET'",
            [project_id, chapter_id, now],
        )?;
        connection.execute(
            "UPDATE project_runtime_state SET run_state='IDLE', block_reason=NULL, updated_at=?2 WHERE project_id=?1 AND run_state='WAITING_BUDGET'",
            [project_id, now],
        )?;
        connection.execute(
            "INSERT INTO decisions(decision_id, project_id, decision_type, outcome, reason, payload_json, created_at, updated_at) VALUES (?1, ?2, 'CHAPTER_QUOTA_RESET', 'APPLIED', '用户手动重置本章额度', ?3, ?4, ?4) ON CONFLICT(decision_id) DO NOTHING",
            libsql_rusqlite::params![
                format!("decision:quota-reset:{chapter_id}:{used}"),
                project_id,
                json!({"chapterId":chapter_id,"usedBefore":used,"limitBefore":quota["limit"],"limitAfter":limit}).to_string(),
                now
            ],
        )?;
        Ok(json!({"used":used,"limit":limit,"allowance":CHAPTER_RUN_ALLOWANCE}))
    }

    pub fn center_projection(
        connection: &Connection,
        project_id: &str,
    ) -> Result<Value, ProductionRepositoryError> {
        let runtime: (String, i64, i64, i64, String, String) = connection
            .query_row(
                "SELECT COALESCE(run_state,'IDLE'), COALESCE(committed_chapters,0), COALESCE(total_cost_cents,0), COALESCE(candidate_chapters,0), COALESCE(signing_status,'NOT_STARTED'), COALESCE(current_phase,'SETUP') FROM project_runtime_state WHERE project_id=?1",
                [project_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
            )
            .unwrap_or_else(|_| ("IDLE".into(), 0, 0, 0, "NOT_STARTED".into(), "SETUP".into()));
        let actual_committed: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM chapters WHERE project_id=?1 AND status='COMMITTED'",
                [project_id],
                |row| row.get(0),
            )
            .unwrap_or(runtime.1);
        let runtime = (
            runtime.0,
            actual_committed,
            runtime.2,
            runtime.3,
            runtime.4,
            runtime.5,
        );
        let gate_policy_ref =
            crate::repositories::narrative::NarrativeRepository::canonical_project_head_ref(
                connection,
                project_id,
                "GatePolicy",
            )
            .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
        let gate_policy = if let Some(reference) = gate_policy_ref {
            let payload =
                crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
                    connection, project_id, &reference,
                )
                .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?
                .ok_or_else(|| {
                    ProductionRepositoryError::Narrative("B08_GATE_POLICY_REQUIRED".into())
                })?;
            json!({
                "version":reference.version,
                "policyId":payload.get("policyId").cloned().unwrap_or(Value::Null),
                "needsUpgrade":payload.get("policyId").and_then(Value::as_str)==Some("b11-opening"),
                "resourceRef":payload.get("resourceRef").cloned().unwrap_or(Value::Null),
                "rules":payload.pointer("/canonSemantics/rules").cloned().unwrap_or_else(|| json!([]))
            })
        } else {
            json!({"version":0,"policyId":Value::Null,"needsUpgrade":true,"resourceRef":Value::Null,"rules":[]})
        };
        let opening_progress =
            crate::repositories::project_entry::opening_progress(connection, project_id)
                .map_err(|error| ProductionRepositoryError::Serialization(error.to_string()))?;
        let opening_progress = serde_json::to_value(opening_progress)
            .map_err(|error| ProductionRepositoryError::Serialization(error.to_string()))?;
        let job: Option<ProductionJobRow> = connection
            .query_row(
                "SELECT job_id, COALESCE(current_stage,'IDLE'), chapter_id, status, error_code FROM jobs WHERE project_id=?1 ORDER BY CASE WHEN job_type='CHAPTER' THEN 0 ELSE 1 END, updated_at DESC, rowid DESC LIMIT 1",
                [project_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .optional()?;
        let b02_operation: Option<(String, String, String, String, Option<String>)> = connection
            .query_row(
                "SELECT job_id,book_id,current_stage,status,error_code FROM jobs WHERE project_id=?1 AND book_id IN (?2,?3) ORDER BY updated_at DESC,job_id DESC LIMIT 1",
                libsql_rusqlite::params![
                    project_id,
                    crate::repositories::runtime::B02_OPENING_EVALUATION_KIND,
                    crate::repositories::runtime::B02_BOOK_PLAN_KIND
                ],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .optional()?;
        let current_stage = job
            .as_ref()
            .map(|(_, stage, _, _, _)| stage.clone())
            .unwrap_or_else(|| "IDLE".into());
        let active_detail = job
            .as_ref()
            .map(|(id, _, chapter, status, error_code)| {
                format!(
                    "{status} · {id} · {}{}",
                    chapter.as_deref().unwrap_or("未绑定章节"),
                    error_code
                        .as_deref()
                        .map(|value| format!(" · {value}"))
                        .unwrap_or_default()
                )
            })
            .unwrap_or_else(|| "暂无生产任务".into());
        let stages = [
            "CONTEXT",
            "PLAN",
            "RENDER",
            "CANDIDATE",
            "AUDIT",
            "GATE",
            "COMMIT",
            "COMPLETED",
        ];
        let stage_order = stages.iter().position(|stage| *stage == current_stage);
        let timeline_status = |order: usize| {
            let Some((_, _, _, status, _)) = job.as_ref() else {
                return "pending";
            };
            if status == "COMPLETED" {
                return "done";
            }
            let Some(current_order) = stage_order else {
                return "pending";
            };
            if order < current_order {
                return "done";
            }
            if order > current_order {
                return "pending";
            }
            match status.as_str() {
                "FAILED" => "failed",
                "BLOCKED" | "CANCELLED" => "blocked",
                "PAUSED" | "WAITING_DECISION" | "WAITING_BUDGET" => "waiting",
                "RUNNING" | "WAITING_MODEL" => "active",
                _ => "pending",
            }
        };
        let timeline = stages
            .iter()
            .enumerate()
            .map(|(order, stage)| {
                json!({
                    "id": format!("b08:{stage}"), "order": order + 1, "title": stage,
                    "description": "B08 Chapter Production Runtime", "status": timeline_status(order)
                })
            })
            .collect::<Vec<_>>();
        let mut artifacts = connection.prepare(
            "SELECT artifact_id, artifact_type, artifact_status, payload_hash, version FROM artifacts WHERE project_id=?1 ORDER BY created_at DESC, artifact_id DESC LIMIT 20",
        )?;
        let artifact_items = artifacts
            .query_map([project_id], |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?, "title": row.get::<_, String>(1)?,
                    "summary": format!("v{} · {} · {}", row.get::<_, i64>(4)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?),
                    "status": if row.get::<_, String>(2)? == "COMMITTED" { "official" } else { "candidate" }
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let task = job
            .as_ref()
            .map(|(id, _, chapter, status, _)| {
                json!({"id":id,"title":"Chapter Production","description":format!("{} · {}", chapter.as_deref().unwrap_or(""), status),"status":if status=="FAILED" {"failed"} else if status=="COMPLETED" {"done"} else if matches!(status.as_str(), "RUNNING" | "WAITING_MODEL") {"active"} else {"waiting"},"progress":if status=="COMPLETED" {json!(1.0)} else {Value::Null}})
            })
            .into_iter()
            .collect::<Vec<_>>();
        let next_chapter: Option<(String, i64, String, String)> = connection
            .query_row(
                "SELECT c.chapter_id,c.chapter_no,c.title,c.volume_id FROM chapters c WHERE c.project_id=?1 AND c.status!='COMMITTED' ORDER BY c.chapter_no,c.chapter_id LIMIT 1",
                [project_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        // Batch 76: a completed job for an already committed chapter must not
        // keep the page pointing at that chapter's plan once the next chapter
        // is prepared and planned. Failures/running revisions still belong to
        // the chapter that job targeted.
        let active_chapter_id = job
            .as_ref()
            .filter(|(_, _, _, status, _)| status != "COMPLETED")
            .and_then(|(_, _, chapter, _, _)| chapter.clone())
            .or_else(|| next_chapter.as_ref().map(|row| row.0.clone()))
            .or_else(|| {
                job.as_ref()
                    .and_then(|(_, _, chapter, _, _)| chapter.clone())
            });
        let plan_row: Option<(String, i64, String, Value)> = if let Some(chapter_id) =
            active_chapter_id.as_ref()
        {
            connection
                .query_row(
                    "SELECT h.artifact_id,h.version,h.payload_hash,p.payload_json FROM canonical_heads h JOIN artifact_payloads p ON p.artifact_id=h.artifact_id AND p.version=h.version WHERE h.project_id=?1 AND h.artifact_type='ChapterPlan' AND h.scope_level='CHAPTER' AND h.scope_key=?2",
                    libsql_rusqlite::params![project_id, json!({"level":"CHAPTER","chapterId":chapter_id}).to_string()],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get::<_, String>(3)?)),
                )
                .optional()?
                .map(|(artifact_id, version, payload_hash, raw)| {
                    crate::repositories::narrative::parse_formal_payload("ChapterPlan", &raw)
                    .map(|payload| (artifact_id, version, payload_hash, payload))
                    .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))
                })
                .transpose()?
        } else {
            None
        };
        let plan_projection = plan_row.as_ref().map(|(id, version, hash, payload)| {
            json!({
                "ref":{"artifactId":id,"version":version,"payloadHash":hash},
                "chapterGoal":payload.get("chapterGoal"), "contextManifestRef":payload.get("contextManifestRef"),
                "activeTaskRefs":payload.get("activeTaskRefs").cloned().unwrap_or_else(|| json!([])),
                "continuityActions":payload.get("continuityActions").cloned().unwrap_or_else(|| json!([])),
                "compiledFromProjectRevision":payload.get("compiledFromProjectRevision"),
                "compiledFromStateDigest":payload.get("compiledFromStateDigest")
            })
        });
        let current_revision: i64 = connection.query_row(
            "SELECT revision FROM project_meta WHERE project_id=?1",
            [project_id],
            |row| row.get(0),
        )?;
        let stale_status = plan_projection
            .as_ref()
            .map(|plan| {
                if plan
                    .get("compiledFromProjectRevision")
                    .and_then(Value::as_i64)
                    .is_some_and(|revision| revision > current_revision)
                {
                    "PLAN_STALE"
                } else {
                    "VALID_OR_REQUIRES_RELEVANT_RECHECK"
                }
            })
            .unwrap_or("NO_PLAN");
        let scoped_ref = |chapter_id: Option<&str>,
                          artifact_type: &str,
                          canonical: bool|
         -> Option<Value> {
            let chapter_id = chapter_id?;
            let sql = if canonical {
                "SELECT json_object('artifactId',h.artifact_id,'version',h.version,'payloadHash',h.payload_hash) FROM canonical_heads h WHERE h.project_id=?1 AND h.artifact_type=?2 AND h.scope_level='CHAPTER' AND h.scope_key=?3"
            } else {
                "SELECT json_object('artifactId',a.artifact_id,'version',a.version,'payloadHash',a.payload_hash) FROM artifacts a WHERE a.project_id=?1 AND a.artifact_type=?2 AND a.scope_level='CHAPTER' AND a.scope_key=?3 ORDER BY a.created_at DESC,a.version DESC,a.rowid DESC LIMIT 1"
            };
            connection
                .query_row(
                    sql,
                    libsql_rusqlite::params![
                        project_id,
                        artifact_type,
                        json!({"level":"CHAPTER","chapterId":chapter_id}).to_string()
                    ],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str(&raw).ok())
        };
        let displayed_chapter_id = active_chapter_id.as_deref();
        let latest_job_chapter_id = job
            .as_ref()
            .and_then(|(_, _, chapter_id, _, _)| chapter_id.as_deref());
        let candidate_ref = scoped_ref(displayed_chapter_id, "ChapterCandidate", false);
        let final_ref = scoped_ref(
            latest_job_chapter_id.or(displayed_chapter_id),
            "FinalChapter",
            true,
        );
        let quality_ref = scoped_ref(displayed_chapter_id, "NarrativeQualityReport", false);
        let taste_profile_ref = scoped_ref(displayed_chapter_id, "NarrativeTasteProfile", false);
        let payload_for_ref = |reference: &Value| -> Option<Value> {
            let artifact_id = reference.get("artifactId").and_then(Value::as_str)?;
            let version = reference.get("version").and_then(Value::as_i64)?;
            connection
                .query_row(
                    "SELECT payload_json FROM artifact_payloads WHERE artifact_id=?1 AND version=?2",
                    libsql_rusqlite::params![artifact_id, version],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str(&raw).ok())
        };
        let creative_skills = candidate_ref
            .as_ref()
            .and_then(payload_for_ref)
            .and_then(|payload| payload.get("creativeEnrichment").cloned())
            .filter(|value| !value.is_null())
            .unwrap_or(Value::Null);
        let quality = quality_ref
            .as_ref()
            .and_then(payload_for_ref)
            .map(|mut payload| {
                payload["ref"] = quality_ref.clone().unwrap_or(Value::Null);
                payload
            })
            .unwrap_or(Value::Null);
        let repair_limit = creative_skills
            .pointer("/context/budget/repairRuns")
            .cloned()
            .unwrap_or_else(|| json!(0));
        let repair_scope = quality
            .get("repairableDimensions")
            .cloned()
            .unwrap_or_else(|| json!([]));
        let repair_projection = quality
            .get("repair")
            .cloned()
            .or_else(|| quality.get("repairEvidence").cloned())
            .unwrap_or_else(|| {
                json!({"status":"NO_REPAIR","run":0,"limit":repair_limit,"transportCalls":0,"scope":repair_scope,"escalation":Value::Null})
            });
        let mut quality = quality;
        if let Some(object) = quality.as_object_mut() {
            object.entry("repair").or_insert(repair_projection);
        }
        let taste_profile = taste_profile_ref
            .as_ref()
            .and_then(payload_for_ref)
            .map(|mut payload| {
                payload["ref"] = taste_profile_ref.clone().unwrap_or(Value::Null);
                payload
            })
            .unwrap_or(Value::Null);
        let model_runs = if let Some((job_id, _, _, _, _)) = &job {
            let mut statement = connection.prepare(
                "SELECT model_run_id,capability,provider,model,status FROM model_runs WHERE project_id=?1 AND job_id=?2 AND capability IN ('PLAN_STRATEGY','RENDER_CHAPTER','AUDIT_EXTRACT') ORDER BY created_at,model_run_id",
            )?;
            let rows = statement
                .query_map(libsql_rusqlite::params![project_id, job_id], |row| {
                    Ok(json!({"modelRunId":row.get::<_,String>(0)?,"capability":row.get::<_,String>(1)?,"provider":row.get::<_,String>(2)?,"model":row.get::<_,String>(3)?,"status":row.get::<_,String>(4)?}))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        } else {
            Vec::new()
        };
        let latest_receipt: Option<String> = active_chapter_id.as_ref().and_then(|chapter_id| connection.query_row(
            "SELECT p.payload_json FROM canonical_heads h JOIN artifact_payloads p ON p.artifact_id=h.artifact_id AND p.version=h.version WHERE h.project_id=?1 AND h.artifact_type='ProductionReceipt' AND h.scope_level='CHAPTER' AND h.scope_key=?2",
            libsql_rusqlite::params![project_id, json!({"level":"CHAPTER","chapterId":chapter_id}).to_string()], |row| row.get(0),
        ).optional().ok().flatten());
        let reconciliation = latest_receipt
            .as_deref()
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .and_then(|value| value.get("reconciliation").cloned())
            .unwrap_or(Value::Null);
        let repair: Option<Value> = connection.query_row(
            "SELECT rp.repair_plan_id,rp.based_on_project_revision,rp.diagnosis_json,rp.finding_refs_json,rp.target_authority_owner,rp.proposed_operations_json,rp.affected_artifacts_json,rp.affected_scopes_json,rp.risk_level,rp.requires_backup,rp.expected_postconditions_json,rp.operation_digest,rp.status,ra.authorization_id,ra.consumed_at,rr.receipt_ref,rr.status,rr.postconditions_json,rr.project_id,rr.repair_plan_id,rr.authorization_id,rr.before_revision,rr.after_revision,rr.operation_digest,rr.owner,rr.owner_receipt_ref,rr.executed_at FROM repair_plans rp LEFT JOIN repair_authorizations ra ON ra.project_id=rp.project_id AND ra.repair_plan_id=rp.repair_plan_id LEFT JOIN repair_execution_receipts rr ON rr.project_id=rp.project_id AND rr.repair_plan_id=rp.repair_plan_id WHERE rp.project_id=?1 ORDER BY rp.created_at DESC,ra.issued_at DESC LIMIT 1",
            [project_id],
            |row| {
                let receipt_ref = row.get::<_, Option<String>>(15)?;
                let receipt_status = row.get::<_, Option<String>>(16)?;
                let receipt_postconditions = row.get::<_, Option<String>>(17)?;
                let receipt_project_id = row.get::<_, Option<String>>(18)?;
                let receipt_plan_id = row.get::<_, Option<String>>(19)?;
                let receipt_authorization_id = row.get::<_, Option<String>>(20)?;
                let receipt_before_revision = row.get::<_, Option<i64>>(21)?;
                let receipt_after_revision = row.get::<_, Option<i64>>(22)?;
                let receipt_operation_digest = row.get::<_, Option<String>>(23)?;
                let receipt_owner = row.get::<_, Option<String>>(24)?;
                let owner_receipt_ref = row.get::<_, Option<String>>(25)?;
                let receipt_executed_at = row.get::<_, Option<String>>(26)?;
                let execution_receipt = receipt_ref.map(|receipt_ref| {
                    json!({
                        "receiptRef":receipt_ref,
                        "projectId":receipt_project_id,
                        "repairPlanId":receipt_plan_id,
                        "authorizationId":receipt_authorization_id,
                        "beforeRevision":receipt_before_revision,
                        "afterRevision":receipt_after_revision,
                        "operationDigest":receipt_operation_digest,
                        "owner":receipt_owner,
                        "ownerReceiptRef":owner_receipt_ref,
                        "executedAt":receipt_executed_at,
                        "status":receipt_status.unwrap_or_default(),
                        "postconditions":serde_json::from_str::<Value>(&receipt_postconditions.unwrap_or_else(|| "[]".into())).unwrap_or_else(|_| json!([]))
                    })
                });
                Ok(json!({"repairPlanId":row.get::<_,String>(0)?,"basedOnProjectRevision":row.get::<_,i64>(1)?,"diagnosis":serde_json::from_str::<Value>(&row.get::<_,String>(2)?).unwrap_or(Value::Null),"findingRefs":serde_json::from_str::<Value>(&row.get::<_,String>(3)?).unwrap_or_else(|_| json!([])),"targetAuthorityOwner":row.get::<_,String>(4)?,"proposedOperations":serde_json::from_str::<Value>(&row.get::<_,String>(5)?).unwrap_or_else(|_| json!([])),"affectedArtifacts":serde_json::from_str::<Value>(&row.get::<_,String>(6)?).unwrap_or_else(|_| json!([])),"affectedScopes":serde_json::from_str::<Value>(&row.get::<_,String>(7)?).unwrap_or_else(|_| json!([])),"riskLevel":row.get::<_,String>(8)?,"requiresBackup":row.get::<_,i64>(9)? != 0,"expectedPostconditions":serde_json::from_str::<Value>(&row.get::<_,String>(10)?).unwrap_or_else(|_| json!([])),"operationDigest":row.get::<_,String>(11)?,"status":row.get::<_,String>(12)?,"authorizationId":row.get::<_,Option<String>>(13)?,"consumedAt":row.get::<_,Option<String>>(14)?,"executionReceipt":execution_receipt}))
            },
        ).optional()?;
        let signing_ref =
            crate::repositories::narrative::NarrativeRepository::canonical_project_head_ref(
                connection,
                project_id,
                "SimulatedSigningReceipt",
            )
            .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
        let signing_payload = signing_ref.as_ref().and_then(|reference| {
            crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
                connection, project_id, reference,
            )
            .ok()
            .flatten()
        });
        let signing_operation = b02_operation.as_ref().filter(|(_, kind, _, _, _)| {
            kind == crate::repositories::runtime::B02_OPENING_EVALUATION_KIND
        });
        let signing_status = signing_operation
            .filter(|(_, _, _, status, _)| status == "RUNNING" || status == "WAITING_MODEL")
            .map(|_| "IN_REVIEW")
            .or_else(|| {
                signing_payload
                    .as_ref()
                    .and_then(|payload| payload.get("status").and_then(Value::as_str))
                    .or(Some(runtime.4.as_str()))
            })
            .unwrap_or("NOT_STARTED");
        let legacy_revise = signing_status == "REVISE";
        let signing_status = if legacy_revise {
            "FAIL"
        } else {
            signing_status
        };
        let signing_evaluation = if let Some((_, _, phase, status, _)) = signing_operation {
            json!({
                "status": if status == "FAILED" { "FAILED" } else if status == "COMPLETED" { "COMPLETED" } else { "IN_REVIEW" },
                "phase": phase,
                "steps": b02_phase_steps_with_labels(crate::repositories::runtime::B02_SIGNING_PHASES, Some(phase.as_str()), status),
                "summary": "后端正在按阶段读取并核验黄金三章。"
            })
        } else {
            signing_payload
            .as_ref()
            .and_then(|payload| payload.get("evaluation").cloned())
            .unwrap_or_else(|| {
                json!({
                    "status": if signing_status == "IN_REVIEW" { "IN_REVIEW" } else { "NOT_STARTED" },
                    "phase": "IDLE",
                    "steps": [],
                    "summary": "等待三章正式提交后开始开篇评估。"
                })
            })
        };
        let signing_receipt = signing_ref.as_ref().map(|reference| {
            let payload = signing_payload.as_ref();
            json!({
                "id":reference.artifact_id,
                "signedAt":payload.and_then(|value| value.get("evaluatedAt")).cloned().unwrap_or(Value::Null),
                "chapterHashes":payload.and_then(|value| value.get("chapterEvidence")).and_then(Value::as_array).map(|items| items.iter().filter_map(|item| item.pointer("/finalChapterRef/payloadHash").cloned()).collect::<Vec<_>>()).unwrap_or_default(),
                "reviewReportId":payload.and_then(|value| value.get("reviewReportRef")).cloned().unwrap_or(Value::Null),
                "platformPolicyVersion":payload.and_then(|value| value.get("evaluationRuleVersion")).cloned().unwrap_or(Value::Null),
                "ruleSetVersion":payload.and_then(|value| value.get("ruleSetVersion")).cloned().unwrap_or(Value::Null),
                "ruleSetDigest":payload.and_then(|value| value.get("ruleSetDigest")).cloned().unwrap_or(Value::Null),
                "openingContractVersion":payload.and_then(|value| value.pointer("/binding/openingContractRef/version")).cloned().unwrap_or(Value::Null),
                "confirmedPlatform":payload.and_then(|value| value.pointer("/confirmation/platformId")).cloned().unwrap_or(Value::Null),
                "receiptHash":payload.and_then(|value| value.get("receiptHash")).cloned().unwrap_or_else(|| json!(reference.payload_hash))
            })
        });
        // Whether the opening chapters changed after the receipt was evaluated.
        // A failed receipt is kept as it is; this flag only tells the author the
        // old conclusion no longer describes the text in hand.
        let opening_changed = signing_payload.as_ref().is_some_and(|payload| {
            !crate::repositories::narrative::NarrativeRepository::receipt_bound_opening_finals_are_current(
                connection, project_id, payload,
            )
            .unwrap_or(false)
        });
        let mut signing = json!({
            "status":signing_status,
            "openingChanged":opening_changed,
            "verdict":if legacy_revise {json!("历史签约评估未通过（旧版 REVISE）。")} else {signing_payload.as_ref().and_then(|payload| payload.get("verdict")).cloned().unwrap_or_else(|| json!("等待三章正式提交后开始开篇评估。"))},
            "summary":signing_payload.as_ref().and_then(|payload| payload.get("summary")).cloned().unwrap_or_else(|| json!({})),
            "coreStatus":signing_payload.as_ref().and_then(|payload| payload.get("coreStatus")).cloned().unwrap_or(Value::Null),
            "itemResults":signing_payload.as_ref().and_then(|payload| payload.get("itemResults")).cloned().unwrap_or_else(|| json!([])),
            "platformMatrix":signing_payload.as_ref().and_then(|payload| payload.get("platformMatrix")).cloned().unwrap_or_else(|| json!([])),
            "aiDetection":signing_payload.as_ref().and_then(|payload| payload.get("aiDetection")).cloned().unwrap_or(Value::Null),
            "confirmation":signing_payload.as_ref().and_then(|payload| payload.get("confirmation")).cloned().unwrap_or(Value::Null),
            "declarationPrompt":signing_payload.as_ref().and_then(|payload| payload.get("declarationPrompt")).cloned().unwrap_or(Value::Null),
            "evaluation":signing_evaluation,
            "openingChapterRefs":signing_payload.as_ref().and_then(|payload| payload.get("openingChapterRefs")).cloned().unwrap_or_else(|| json!([])),
            "openingCanonRefs":signing_payload.as_ref().and_then(|payload| payload.get("openingCanonRefs")).cloned().unwrap_or_else(|| json!([])),
            "signingEvidenceRefs":signing_payload.as_ref().and_then(|payload| payload.get("signingEvidenceRefs")).cloned().unwrap_or_else(|| json!([])),
            "receipt":signing_receipt,
            "receiptRef":signing_ref.as_ref().map(|reference| json!({"artifactId":reference.artifact_id,"version":reference.version,"payloadHash":reference.payload_hash}))
        });
        // Live submission checklist and production metrics: the signing
        // receipt only saw the opening three chapters, so the 20k-word
        // submission threshold and the cost/first-pass readings are computed
        // from the whole manuscript at read time.
        let (committed_chapters, committed_words) = connection
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(word_count),0) FROM chapters WHERE project_id=?1 AND status='COMMITTED'",
                [project_id],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?
            .unwrap_or((0, 0));
        let actual_cost_cents = connection
            .query_row(
                "SELECT COALESCE(SUM(cost_cents),0) FROM model_cost_ledger WHERE project_id=?1 AND cost_type='ACTUAL'",
                [project_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
            .unwrap_or(0);
        let (receipt_total, receipt_first_pass) = connection
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(CASE WHEN COALESCE(json_extract(p.payload_json,'$.craftSkills.proseReview.editsApplied'),0)=0 AND json_extract(p.payload_json,'$.craftSkills.proseReview.discarded') IS NULL AND COALESCE(json_array_length(json_extract(p.payload_json,'$.craftSkills.continuity.unresolved')),0)=0 THEN 1 ELSE 0 END),0)
                 FROM canonical_heads h JOIN artifact_payloads p ON p.artifact_id=h.artifact_id AND p.version=h.version
                 WHERE h.project_id=?1 AND h.artifact_type='ProductionReceipt' AND h.scope_level='CHAPTER'",
                [project_id],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?
            .unwrap_or((0, 0));
        let first_pass_rate = if receipt_total > 0 {
            round_ratio(receipt_first_pass, receipt_total)
        } else {
            0.0
        };
        signing["submissionChecklist"] =
            submission_checklist_for(&signing, committed_chapters, committed_words);
        let production_metrics = json!({
            "actualCostCents": actual_cost_cents,
            "committedChapters": committed_chapters,
            "committedWords": committed_words,
            "receiptChapters": receipt_total,
            "firstPassChapters": receipt_first_pass,
            "firstPassRate": first_pass_rate,
            "firstPassDefinition":"正式提交回执中未发生改写丢弃、且连续性未决项为 0 的章节占比",
            "advisory": true,
        });
        let book_plan_ref =
            crate::repositories::narrative::NarrativeRepository::canonical_project_head_ref(
                connection, project_id, "BookPlan",
            )
            .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
        let book_plan_payload = book_plan_ref.as_ref().and_then(|reference| {
            crate::repositories::narrative::NarrativeRepository::artifact_payload_by_ref(
                connection, project_id, reference,
            )
            .ok()
            .flatten()
        });
        let mut seed_count = 0_i64;
        let mut book_plans = connection.prepare(
            "SELECT p.payload_json FROM artifacts a JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version WHERE a.project_id=?1 AND a.artifact_type='BookPlan'",
        )?;
        for row in book_plans.query_map([project_id], |row| row.get::<_, String>(0))? {
            let payload =
                crate::repositories::narrative::parse_formal_payload("BookPlan", &row?)
                    .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
            if payload.get("planningMaturity").and_then(Value::as_str) == Some("SEED") {
                seed_count += 1;
            }
        }
        let book_plan_status = book_plan_payload
            .as_ref()
            .and_then(|payload| payload.get("planningMaturity").and_then(Value::as_str))
            .map(|maturity| {
                if maturity == "APPROVED" {
                    "APPROVED"
                } else {
                    "PENDING"
                }
            })
            .unwrap_or("PENDING");
        if book_plan_status == "APPROVED" && signing_ref.is_none() {
            signing["verdict"] = json!("需要先完成签约评估。");
            signing["evaluation"]["summary"] = json!("长篇规划与生产前需要先完成签约评估。");
        }
        let signing_is_current_and_confirmed = signing_ref
            .as_ref()
            .zip(signing_payload.as_ref())
            .is_some_and(|(reference, payload)| {
                payload.get("evaluationRuleVersion").and_then(Value::as_str)
                    == Some(crate::signing::SIGNING_RULESET_VERSION)
                    && payload.get("status").and_then(Value::as_str) == Some("PASS")
                    && payload
                        .pointer("/confirmation/confirmed")
                        .and_then(Value::as_bool)
                        == Some(true)
                    && crate::signing::signing_evaluation_is_current_in_project(
                        connection, project_id, reference,
                    )
                    .unwrap_or(false)
            });
        let book_plan_uses_current_signing = if let (Some(book_plan), Some(signing)) =
            (book_plan_ref.as_ref(), signing_ref.as_ref())
        {
            super::narrative::NarrativeRepository::book_plan_uses_signing(
                connection, project_id, book_plan, signing,
            )
            .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?
        } else {
            false
        };
        let book_plan_reapproval_required = book_plan_status == "APPROVED"
            && signing_is_current_and_confirmed
            && !book_plan_uses_current_signing;
        let first_volume_direction_missing = book_plan_status == "APPROVED"
            && book_plan_payload
                .as_ref()
                .is_some_and(|payload| !crate::book_direction::has_first_volume_direction(payload))
            && Self::expects_first_volume_direction(connection, project_id)?;
        let book_plan_operation = b02_operation
            .as_ref()
            .filter(|(_, kind, _, _, _)| kind == crate::repositories::runtime::B02_BOOK_PLAN_KIND);
        let book_plan_steps = if let Some((_, _, phase, status, _)) = book_plan_operation {
            b02_phase_steps_with_labels(
                crate::repositories::runtime::B02_BOOK_PLAN_PHASES,
                Some(phase.as_str()),
                status,
            )
        } else if book_plan_status == "APPROVED" {
            b02_phase_steps_with_labels(
                crate::repositories::runtime::B02_BOOK_PLAN_PHASES,
                Some("COMPLETED"),
                "COMPLETED",
            )
        } else {
            Vec::new()
        };
        let book_plan = json!({
            "status":book_plan_status,
            "ref":book_plan_ref.as_ref().map(|reference| json!({"artifactId":reference.artifact_id,"version":reference.version,"payloadHash":reference.payload_hash})),
            "seedPreserved":seed_count > 0,
            "reapprovalRequired":book_plan_reapproval_required,
            "firstVolumeDirectionMissing":first_volume_direction_missing,
            "steps":book_plan_steps
        });
        let next_chapter_projection = if let Some((id, number, title, volume_id)) = next_chapter {
            let execution_mode =
                crate::planning::resolve_chapter_execution_mode(connection, project_id, &id)
                    .map_err(ProductionRepositoryError::Narrative)?;
            let quota = Self::chapter_quota(connection, project_id, &id)?;
            let mut next = json!({"id":id,"number":number,"title":title,"volumeId":volume_id,"executionMode":execution_mode,"quota":quota});
            if execution_mode == "LONG_FORM" {
                let plan = super::narrative::NarrativeRepository::canonical_head_ref(
                    connection,
                    project_id,
                    "ChapterPlan",
                    &id,
                )
                .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
                next["planReady"] = json!(plan.is_some());
            }
            Some(next)
        } else {
            None
        };
        let job_status = job.as_ref().map(|(_, _, _, status, _)| status.clone());
        // Which chapter the latest job belonged to. A failed revision of an
        // earlier chapter must not read as the next chapter's failure.
        let active_chapter_id = job
            .as_ref()
            .and_then(|(_, _, chapter_id, _, _)| chapter_id.clone());
        let active_chapter_number = match active_chapter_id.as_deref() {
            Some(chapter_id) => connection
                .query_row(
                    "SELECT chapter_no FROM chapters WHERE project_id=?1 AND chapter_id=?2",
                    libsql_rusqlite::params![project_id, chapter_id],
                    |row| row.get::<_, i64>(0),
                )
                .optional()?,
            None => None,
        };
        let active_chapter_title = match active_chapter_id.as_deref() {
            Some(chapter_id) => connection
                .query_row(
                    "SELECT title FROM chapters WHERE project_id=?1 AND chapter_id=?2",
                    libsql_rusqlite::params![project_id, chapter_id],
                    |row| row.get::<_, String>(0),
                )
                .optional()?,
            None => None,
        };
        // A revision spends the allowance of the chapter it rewrites, so the
        // page must be able to offer that chapter's quota — not the next one's.
        let active_chapter_quota = match active_chapter_id.as_deref() {
            Some(chapter_id) => Self::chapter_quota(connection, project_id, chapter_id)?,
            None => None,
        };
        // A revision is started from the reading page with the author's note.
        // The note lives on the change request, so the production page can
        // retry the same revision instead of writing the next chapter.
        let mut active_revision = if let Some((id, _, _, _, _)) = job.as_ref() {
            super::runtime::DurableJobService::revision_event(
                connection, project_id, id, crate::production::REVISION_BOUND_EVENT,
            ).map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?
        } else {
            None
        };
        if active_revision.is_none() {
            if let Some(chapter_id) = active_chapter_id.as_deref() {
                active_revision = connection.query_row(
                    "SELECT change_request_id,COALESCE(json_extract(impact_seed_json,'$.requestedChange.description'),'') FROM change_requests WHERE project_id=?1 AND json_extract(impact_seed_json,'$.requestedChange.source')=?2 AND json_extract(impact_seed_json,'$.requestedChange.targetChapter.chapterId')=?3 ORDER BY created_at DESC,rowid DESC LIMIT 1",
                    libsql_rusqlite::params![project_id, REVISION_CHANGE_SOURCE, chapter_id],
                    |row| Ok(json!({"changeRequestId":row.get::<_,String>(0)?,"instruction":row.get::<_,String>(1)?})),
                ).optional()?;
            }
        }
        let job_error = job
            .as_ref()
            .and_then(|(_, _, _, _, error_code)| error_code.clone());
        let is_active = matches!(job_status.as_deref(), Some("RUNNING" | "WAITING_MODEL"));
        // Batch 71: a chapter is also held for a hard fact, an established
        // fact or corrupted output. The page reads whichever review stopped
        // this job; otherwise it reported a stopped job with no draft, no
        // findings and no way to continue.
        let continuity_hold = Self::active_continuity_hold(connection, project_id)?;
        let held_draft = match continuity_hold.as_ref() {
            Some((held_job, chapter_id)) => {
                Self::held_review_draft(connection, project_id, held_job, chapter_id)?
            }
            None => None,
        };
        // A hold without a readable draft still needs an exit: the previous
        // attempt can be retried even when its saved text cannot be shown.
        let review_held = !is_active && continuity_hold.is_some();
        // The page must send this job back as `retryOfJobId`, or the start is
        // refused with the same hold it is trying to clear.
        let held_review = continuity_hold
            .as_ref()
            .map(|(held_job, chapter_id)| json!({"jobId":held_job,"chapterId":chapter_id}));
        let can_retry = (matches!(job_status.as_deref(), Some("FAILED" | "PAUSED"))
            || review_held)
            && final_ref.is_none();
        let gate_status = if job_status.as_deref() == Some("FAILED") || review_held {
            "BLOCKED"
        } else if final_ref.is_some() {
            "PASS"
        } else if stale_status == "PLAN_STALE" {
            "BLOCKED"
        } else {
            "PENDING"
        };
        let cost_chapter_id = job
            .as_ref()
            .and_then(|(_, _, chapter_id, _, _)| chapter_id.as_deref())
            .or_else(|| {
                next_chapter_projection
                    .as_ref()
                    .and_then(|chapter| chapter.get("id").and_then(Value::as_str))
            });
        let cost_summary =
            production_cost_summary(connection, project_id, cost_chapter_id, runtime.2)?;
        let new_responsibilities = Self::latest_new_responsibilities(connection, project_id)?;
        let open_foreshadows = Self::open_foreshadows(connection, project_id)?;
        let mut projection = json!({
            "timeline":timeline,"tasks":task,"artifacts":{"items":artifact_items,"nextCursor":null,"total":artifact_items.len()},
            "signing":signing,"bookPlan":book_plan,"gatePolicy":gate_policy,"projectPhase":runtime.5,"activeWork":{"label":if job_status.as_deref()==Some("FAILED") { "FAILED" } else { &current_stage },"detail":active_detail},
            "runtimeOperation":b02_operation.as_ref().map(|(job_id,kind,phase,status,error_code)| json!({"jobId":job_id,"kind":kind,"phase":phase,"status":status,"errorCode":error_code,"active":matches!(status.as_str(),"RUNNING"|"WAITING_MODEL")})),
            "productionStage":current_stage,"jobStatus":job_status,"jobError":job_error,"isActive":is_active,"canRetry":can_retry,"lastStage":current_stage,"activeChapterId":active_chapter_id,"activeChapterNumber":active_chapter_number,"activeChapterTitle":active_chapter_title,"activeChapterQuota":active_chapter_quota,"activeRevision":active_revision,"nextChapter":next_chapter_projection,"chapterPlan":plan_projection,
            "triggeredContinuity":plan_projection.as_ref().and_then(|plan| plan.get("continuityActions")).cloned().unwrap_or_else(|| json!([])),
            "newResponsibilities":new_responsibilities,
            "openForeshadows":open_foreshadows,
            "gate":{"status":gate_status,"reason":if review_held {NARRATIVE_REVIEW_REQUIRED.into()} else if job_status.as_deref()==Some("FAILED") {job_error.clone().unwrap_or_else(|| "MODEL_TRANSPORT_FAILED".into())} else if stale_status=="PLAN_STALE" {"PLAN_STALE / RECOMPILE_REQUIRED".into()} else {"".into()}},
            "stale":{"status":stale_status,"reason":if stale_status=="PLAN_STALE" {"Relevant authority changed"} else {""}},"modelRuns":model_runs,"candidateRef":candidate_ref,"finalChapterRef":final_ref,"reconciliation":reconciliation,"repair":repair,
            "creativeSkills":creative_skills,"quality":quality,"tasteProfile":taste_profile,"heldDraft":held_draft,
            "readerDesire":quality.get("softAssessment").cloned().unwrap_or(Value::Null),
            "openingProgress":opening_progress,
            "costSummary":cost_summary,"committedChapters":runtime.1,"candidateChapters":runtime.3
        });
        // Set after the literal: the projection's key count is already at the
        // macro's recursion limit.
        projection["heldReview"] = json!(held_review);
        projection["productionMetrics"] = production_metrics;
        Ok(projection)
    }

    /// Batch 71: the candidate a review stopped, read from whichever review
    /// key stopped it. Only `continuityReview` used to be read, so a hard
    /// fact, an established fact or a corrupted body left the page with a
    /// stopped job, no draft, no findings and no way to continue. Batch 74:
    /// the plan gate and the text-integrity gate stop chapters too.
    fn held_review_draft(
        connection: &Connection,
        project_id: &str,
        held_job: &str,
        chapter_id: &str,
    ) -> Result<Option<Value>, ProductionRepositoryError> {
        let raw: Option<String> = connection
            .query_row(
                "SELECT p.payload_json FROM artifacts a JOIN artifact_payloads p USING(artifact_id,version) WHERE a.project_id=?1 AND a.artifact_type='ChapterCandidate' AND a.artifact_status='CANDIDATE' AND json_extract(a.provenance_json,'$.jobId')=?2 AND (json_extract(p.payload_json,'$.continuityReview.jobId')=?2 OR json_extract(p.payload_json,'$.hardFactReview.jobId')=?2 OR json_extract(p.payload_json,'$.establishedFactReview.jobId')=?2 OR json_extract(p.payload_json,'$.bodyIntegrity.jobId')=?2 OR json_extract(p.payload_json,'$.planReview.jobId')=?2 OR json_extract(p.payload_json,'$.textIntegrity.jobId')=?2 OR json_extract(p.payload_json,'$.qualityReview.jobId')=?2) ORDER BY a.created_at DESC,a.rowid DESC LIMIT 1",
                libsql_rusqlite::params![project_id, held_job],
                |row| row.get(0),
            )
            .optional()?;
        let Some(raw) = raw else { return Ok(None) };
        let Ok(draft) = serde_json::from_str::<Value>(&raw) else {
            return Ok(None);
        };
        let review = [
            "continuityReview",
            "hardFactReview",
            "establishedFactReview",
            "bodyIntegrity",
            "planReview",
            "textIntegrity",
            "qualityReview",
        ]
        .into_iter()
        .find(|key| draft.get(*key).is_some_and(|value| !value.is_null()));
        // A quality hold keeps its report under qualityReview.report; flatten
        // each finding's readable evidence so the held card shows why the
        // chapter did not pass instead of an empty list.
        let findings = if review == Some("qualityReview") {
            json!(draft
                .pointer("/qualityReview/report/findings")
                .and_then(Value::as_array)
                .map(|findings| {
                    findings
                        .iter()
                        .map(|finding| {
                            let problem = finding["evidence"]
                                .as_array()
                                .map(|evidence| {
                                    evidence
                                        .iter()
                                        .filter_map(Value::as_str)
                                        .collect::<Vec<_>>()
                                        .join("；")
                                })
                                .filter(|text| !text.is_empty())
                                .unwrap_or_else(|| "这一项没有通过自动核对。".into());
                            json!({
                                "findingId":finding["findingId"],
                                "dimension":finding["dimension"],
                                "problem":problem,
                                "quote":finding["quote"],
                                "blocking":finding["blocking"],
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default())
        } else {
            review
                .and_then(|key| draft.pointer(&format!("/{key}/findings")))
                .cloned()
                .unwrap_or_else(|| json!([]))
        };
        let quality_report = if review == Some("qualityReview") {
            draft
                .pointer("/qualityReview/report")
                .cloned()
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        Ok(Some(json!({
            "jobId":held_job,"chapterId":chapter_id,"review":review,
            "body":draft["body"],"findings":findings,
            "qualityReport":quality_report
        })))
    }

    /// Owner decision 2026-11-03: the foreshadows still open, newest first,
    /// for the owner to rewrite or abandon.
    fn open_foreshadows(
        connection: &Connection,
        project_id: &str,
    ) -> Result<Value, ProductionRepositoryError> {
        let mut statement = connection.prepare(
            "SELECT foreshadow_id,intent,secret_payload_ref,recover_window_end_chapter,status FROM foreshadows WHERE project_id=?1 AND status IN ('PLANTED','REINFORCED','STALE') ORDER BY updated_at DESC,foreshadow_id LIMIT 30",
        )?;
        let rows = statement.query_map([project_id], |row| {
            Ok(json!({
                "threadRef":format!("thread:{}", row.get::<_, String>(0)?),
                "intent":row.get::<_, String>(1)?,
                "payoff":row.get::<_, Option<String>>(2)?,
                "recoverWindowEndChapter":row.get::<_, Option<String>>(3)?,
                "status":row.get::<_, String>(4)?
            }))
        })?;
        Ok(json!(rows.collect::<Result<Vec<_>, _>>()?))
    }

    fn latest_new_responsibilities(
        connection: &Connection,
        project_id: &str,
    ) -> Result<Value, ProductionRepositoryError> {
        let raw: Option<String> = connection
            .query_row(
                "SELECT p.payload_json FROM canonical_heads h JOIN artifacts a ON a.project_id=h.project_id AND a.artifact_id=h.artifact_id AND a.version=h.version JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version LEFT JOIN chapters c ON c.project_id=h.project_id AND c.chapter_id=json_extract(p.payload_json,'$.chapterId') WHERE h.project_id=?1 AND h.artifact_type='ProductionReceipt' ORDER BY COALESCE(c.chapter_no,0) DESC,a.created_at DESC,a.artifact_id DESC LIMIT 1",
                [project_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(raw) = raw else {
            return Ok(json!([]));
        };
        let payload: Value = serde_json::from_str(&raw)
            .map_err(|error| ProductionRepositoryError::Serialization(error.to_string()))?;
        let items = payload
            .get("threadPromotionDecisions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|item| item.get("newResponsibility").and_then(Value::as_bool) == Some(true))
            .map(|item| {
                let thread_ref = item
                    .get("threadRef")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let obligation_id = thread_ref.strip_prefix("thread:").unwrap_or(thread_ref);
                let current = crate::repositories::narrative::NarrativeRepository::responsibility_adjustment_record(
                    connection,
                    project_id,
                    obligation_id,
                )
                .map_err(|error| ProductionRepositoryError::Narrative(error.to_string()))?;
                Ok(json!({
                    "threadRef":thread_ref,
                    "authorityLevel":current.as_ref().map(|record| record.authority_level.as_str()).or_else(|| item.get("authorityLevel").and_then(Value::as_str)).unwrap_or("C"),
                    "lifecycle":current.as_ref().map(|record| record.lifecycle.as_str()).unwrap_or("PROPOSED"),
                    "description":current.as_ref().map(|record| record.description.as_str()).or_else(|| item.get("description").and_then(Value::as_str)).unwrap_or_default(),
                    "fulfillmentObject":current.as_ref().and_then(|record| record.fulfillment_object.clone()).map(Value::String).or_else(|| item.get("fulfillmentObject").cloned()).unwrap_or(Value::Null),
                    "resumeCondition":current.as_ref().map(|record| record.resume_condition.clone()).or_else(|| item.get("resumeCondition").cloned()).unwrap_or(Value::Null),
                    "evidence":current.as_ref().and_then(|record| record.evidence_refs.iter().find(|evidence| evidence.quote.is_some()).map(|evidence| json!({"start":evidence.range_start,"end":evidence.range_end,"quote":evidence.quote}))).or_else(|| item.get("evidence").cloned()).unwrap_or(Value::Null),
                    "ruleVersion":item.get("ruleVersion").cloned().unwrap_or(Value::Null)
                }))
            })
            .collect::<Result<Vec<_>, ProductionRepositoryError>>()?;
        Ok(json!(items))
    }
}

fn round_ratio(part: i64, total: i64) -> f64 {
    if total == 0 {
        0.0
    } else {
        ((part as f64 / total as f64) * 1000.0).round() / 1000.0
    }
}

/// Per-platform submission checklist built from the signing verdict and the
/// whole-manuscript word count. Advisory: it tells the author what is left
/// before submitting to a platform, it does not block writing or signing.
fn submission_checklist_for(
    signing: &Value,
    committed_chapters: i64,
    committed_words: i64,
) -> Value {
    let core = signing
        .get("coreStatus")
        .and_then(Value::as_str)
        .unwrap_or("NOT_VERIFIED");
    let confirmed_platform = signing
        .pointer("/confirmation/platformId")
        .and_then(Value::as_str);
    let matrix = signing
        .get("platformMatrix")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut platforms = Vec::new();
    for platform in matrix {
        let platform_id = platform
            .get("platformId")
            .and_then(Value::as_str)
            .unwrap_or("");
        let mainstream = platform
            .get("mainstream")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !mainstream && confirmed_platform != Some(platform_id) {
            continue;
        }
        let fit = platform
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("NOT_VERIFIED");
        let minimum = platform
            .pointer("/submissionWords/minimum")
            .and_then(Value::as_i64);
        let mut items = Vec::new();
        items.push(json!({
            "id":"signing-core",
            "label":"开篇签约评估通过",
            "status":if core == "PASS" { "PASS" } else if core == "FAIL" { "FAIL" } else { "PENDING" },
            "detail":match core { "PASS" => "开篇核心评估通过。", "FAIL" => "开篇核心评估未通过，先按回执修订。", _ => "开篇核心评估尚未完成或仍有待核验项。" },
        }));
        items.push(json!({
            "id":"platform-fit",
            "label":"题材与平台读者向匹配",
            "status":if fit == "PASS" { "PASS" } else if fit == "FAIL" { "FAIL" } else { "PENDING" },
            "detail":"按平台读者定位与通用内容禁区核验，不把创作方式作为判断条件。",
        }));
        let words_status = match minimum {
            Some(limit) if committed_words < limit => "PENDING",
            _ => "PASS",
        };
        let words_detail = match minimum {
            Some(limit) if committed_words < limit => format!(
                "已提交 {} 章共 {} 字，距约 {} 字首投门槛还差 {} 字。",
                committed_chapters,
                committed_words,
                limit,
                limit - committed_words
            ),
            Some(limit) => format!(
                "已提交 {} 章共 {} 字，达到约 {} 字门槛。",
                committed_chapters, committed_words, limit
            ),
            None => format!(
                "已提交 {} 章共 {} 字；该平台档案没有硬性字数门槛。",
                committed_chapters, committed_words
            ),
        };
        items.push(json!({
            "id":"submission-words",
            "label":"达到平台首投字数",
            "status":words_status,
            "minimumWords":minimum,
            "currentWords":committed_words,
            "detail":words_detail,
        }));
        items.push(json!({
            "id":"chapters-committed",
            "label":"黄金三章已正式提交",
            "status":if committed_chapters >= 3 { "PASS" } else { "PENDING" },
            "detail":format!("已正式提交 {} 章。", committed_chapters),
        }));
        items.push(json!({
            "id":"ai-declaration",
            "label":"投稿前如实声明",
            "status":"NOTICE",
            "detail":"按平台要求如实声明创作工具使用情况；此提示不计入签约评分。",
        }));
        let ready = !items
            .iter()
            .any(|item| matches!(item["status"].as_str(), Some("PASS" | "NOTICE")) == false);
        platforms.push(json!({
            "platformId":platform_id,
            "displayName":platform.get("displayName").cloned().unwrap_or(Value::Null),
            "mainstream":mainstream,
            "ready":ready,
            "items":items,
        }));
    }
    json!({
        "advisory":true,
        "committedChapters":committed_chapters,
        "committedWords":committed_words,
        "platforms":platforms,
    })
}

#[cfg(test)]
mod held_review_tests {
    use super::*;

    fn connection() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE artifacts(project_id TEXT,artifact_id TEXT,version INTEGER,
                    artifact_type TEXT,artifact_status TEXT,provenance_json TEXT,created_at TEXT);
                 CREATE TABLE artifact_payloads(artifact_id TEXT,version INTEGER,payload_json TEXT);",
            )
            .unwrap();
        connection
    }

    fn candidate(connection: &Connection, review: &str, payload: Value) {
        let job_id = format!("job:{review}");
        connection
            .execute(
                "INSERT INTO artifacts VALUES('p',?1,1,'ChapterCandidate','CANDIDATE',?2,'2026-12-13T00:00:00Z')",
                libsql_rusqlite::params![format!("art:{review}"), json!({"jobId":job_id}).to_string()],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO artifact_payloads VALUES(?1,1,?2)",
                libsql_rusqlite::params![format!("art:{review}"), payload.to_string()],
            )
            .unwrap();
    }

    #[test]
    fn batch71_every_review_that_stopped_a_chapter_hands_its_draft_back() {
        let connection = connection();
        for review in [
            "continuityReview",
            "hardFactReview",
            "establishedFactReview",
            "bodyIntegrity",
            "planReview",
            "textIntegrity",
        ] {
            let job_id = format!("job:{review}");
            candidate(
                &connection,
                review,
                json!({
                    "body":"这一章的正文",
                    review:{"jobId":job_id,"findings":[{"quote":"原文","problem":"问题"}]}
                }),
            );
            let draft = ProductionRepository::held_review_draft(&connection, "p", &job_id, "chap:1")
                .unwrap()
                .unwrap_or_else(|| panic!("{review} must hand its draft back"));
            assert_eq!(draft["review"], json!(review));
            assert_eq!(draft["chapterId"], json!("chap:1"));
            assert_eq!(draft["body"], json!("这一章的正文"));
            assert_eq!(draft["findings"][0]["problem"], json!("问题"));
        }
    }

    #[test]
    fn batch71_a_draft_stopped_by_another_job_is_not_reported() {
        let connection = connection();
        candidate(
            &connection,
            "hardFactReview",
            json!({"body":"别的任务的正文","hardFactReview":{"jobId":"job:other","findings":[]}}),
        );
        assert!(ProductionRepository::held_review_draft(
            &connection,
            "p",
            "job:hardFactReview",
            "chap:1"
        )
        .unwrap()
        .is_none());
    }

    #[test]
    fn submission_checklist_tracks_the_full_manuscript_word_threshold() {
        let signing = json!({
            "coreStatus":"PASS",
            "platformMatrix":[
                {"platformId":"FANQIE","displayName":"番茄小说","mainstream":true,"status":"PASS","submissionWords":{"minimum":20000,"current":6000,"distance":14000}},
                {"platformId":"QIDIAN","displayName":"起点中文网","mainstream":true,"status":"PASS","submissionWords":{"minimum":null,"current":6000,"distance":null}},
                {"platformId":"JJWXC","displayName":"晋江文学城（参考）","mainstream":false,"status":"NOT_VERIFIED","submissionWords":{"minimum":null,"current":6000,"distance":null}}
            ]
        });
        let short = submission_checklist_for(&signing, 3, 6000);
        let fanqie = short["platforms"]
            .as_array()
            .unwrap()
            .iter()
            .find(|platform| platform["platformId"] == "FANQIE")
            .unwrap();
        assert_eq!(fanqie["ready"], false);
        let words = fanqie["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "submission-words")
            .unwrap();
        assert_eq!(words["status"], "PENDING");
        assert_eq!(words["currentWords"], 6000);
        assert!(words["detail"].as_str().unwrap().contains("还差 14000"));

        let ready = submission_checklist_for(&signing, 8, 24000);
        let fanqie = ready["platforms"]
            .as_array()
            .unwrap()
            .iter()
            .find(|platform| platform["platformId"] == "FANQIE")
            .unwrap();
        assert_eq!(fanqie["items"][2]["status"], "PASS");
        // Reference-only platforms stay out of the checklist.
        assert!(!ready["platforms"]
            .as_array()
            .unwrap()
            .iter()
            .any(|platform| platform["platformId"] == "JJWXC"));
        // QIDIAN has no word gate but still needs the three opening chapters.
        assert_eq!(ready["platforms"][1]["items"][2]["status"], "PASS");
    }
}
