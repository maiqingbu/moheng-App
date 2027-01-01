use crate::model_cost::ModelCostSnapshot;
use crate::stable_id::{validate_stable_id, StableIdKind, StableIdentityFactory};
use libsql_rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(target_os = "macos")]
use security_framework::item::{ItemClass, ItemSearchOptions};
#[cfg(target_os = "macos")]
use security_framework::passwords::{
    delete_generic_password, generic_password, set_generic_password, PasswordOptions,
};

#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("runtime project not found")]
    ProjectNotFound,
    #[error("job not found")]
    JobNotFound,
    #[error("retry job not found")]
    RetryJobNotFound,
    #[error("retry job invalid")]
    RetryJobInvalid,
    #[error("invalid job transition: {0} -> {1}")]
    InvalidTransition(String, String),
    #[error("job lease already held")]
    LeaseHeld,
    #[error("UNKNOWN_REMOTE_OUTCOME requires explicit decision")]
    UnknownRemoteOutcome,
    #[error("AUDIT_REMINDER_NOT_OPEN")]
    AuditReminderNotOpen,
    #[error("BUDGET_EXCEEDED")]
    BudgetHardLimit,
    #[error("MODEL_PRICE_REQUIRED:请先填写该模型价格")]
    ModelPriceRequired,
    #[error("stable id rejected")]
    StableIdRejected,
    #[error("model retry must keep the original budget binding")]
    BudgetBindingMismatch,
    #[error("raw response persistence failed")]
    RawResponsePersistenceFailed,
    #[error("secret unavailable")]
    SecretUnavailable,
    #[error("transport: {0}")]
    Transport(#[from] TransportFailure),
    #[error("sqlite: {0}")]
    Sqlite(#[from] libsql_rusqlite::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("project writer: {0}")]
    ProjectWriter(String),
    #[error("project busy")]
    ProjectBusy,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum TransportFailure {
    #[error("timeout")]
    Timeout,
    #[error("unknown remote outcome")]
    UnknownRemoteOutcome,
    #[error("unavailable")]
    Unavailable,
}

#[derive(Debug, Clone)]
pub struct JobSpec {
    pub job_id: String,
    pub job_type: String,
    pub parent_job_id: Option<String>,
    pub book_id: Option<String>,
    pub volume_id: Option<String>,
    pub chapter_id: Option<String>,
    pub stages: Vec<String>,
}

pub const DEPENDENCY_SUMMARY_BOOTSTRAP_STAGE: &str = "DEPENDENCY_SUMMARY_BOOTSTRAP";
pub const DEPENDENCY_SUMMARY_WORKER: &str = "b12-dependency-summary-worker";
pub const B02_OPENING_EVALUATION_KIND: &str = "B02::OPENING_EVALUATION";
pub const B02_BOOK_PLAN_KIND: &str = "B02::BOOK_PLAN";
pub const B02_SIGNING_PHASES: &[&str] = &[
    "READ_OPENING_CANON",
    "SUMMARIZE_OPENING",
    "EVALUATE_SIGNING",
    "COMMIT_RECEIPT",
    "COMPLETED",
];
pub const B02_BOOK_PLAN_PHASES: &[&str] = &[
    "READ_OPENING_CANON",
    "SUMMARIZE_OPENING",
    "GENERATE_BOOK_PLAN",
    "VALIDATE_CONSTRAINTS",
    "COMMIT_BOOK_PLAN",
    "COMPLETED",
];
pub const B03_VOLUME_INTENT_KIND: &str = "B03::VOLUME_INTENT";
pub const B03_VOLUME_PLAN_KIND: &str = "B03::VOLUME_PLAN";
pub const B03_VOLUME_INTENT_PHASES: &[&str] = &[
    "READ_BOOK_PLAN",
    "READ_CURRENT_STATE",
    "BUILD_VOLUME_GOAL",
    "VALIDATE_VOLUME_GOAL",
    "COMMIT_VOLUME_INTENT",
    "COMPLETED",
];
pub const B03_VOLUME_PLAN_PHASES: &[&str] = &[
    "READ_VOLUME_INTENT",
    "BUILD_TASK_ROUTE",
    "VALIDATE_DEPENDENCIES",
    "CALCULATE_CAPACITY",
    "VALIDATE_ROUTE",
    "COMMIT_VOLUME_PLAN",
    "COMPLETED",
];

#[derive(Debug, Clone, Default)]
pub struct RecoverySummary {
    pub recovered_jobs: i64,
}

pub struct DurableJobService;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownDecisionResolution {
    pub source_ref: String,
    pub capability: String,
}

/// Round 13: the plan problems committed as a chapter's plan reminder
/// (LD-1 step 2), open or read, newest reminder first.
pub fn plan_reminder_items(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
) -> Result<Vec<String>, RuntimeError> {
    let mut statement = connection.prepare(
        "SELECT payload_json FROM decisions WHERE project_id=?1 AND source_ref=?2 AND decision_type='AUDIT_REMINDER' ORDER BY created_at DESC, rowid DESC",
    )?;
    let payloads = statement
        .query_map(libsql_rusqlite::params![project_id, chapter_id], |row| {
            row.get::<_, String>(0)
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(payloads
        .iter()
        .filter_map(|payload| serde_json::from_str::<serde_json::Value>(payload).ok())
        .filter(|payload| payload["category"] == "计划提醒")
        .flat_map(|payload| {
            payload["heldBack"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|held| held["item"].as_str().map(ToOwned::to_owned))
                .collect::<Vec<_>>()
        })
        .collect())
}

/// Closes an open audit reminder (LD-1 step 2) once the user has read it.
pub fn acknowledge_audit_reminder(
    connection: &Connection,
    project_id: &str,
    decision_id: &str,
    now: &str,
) -> Result<(), RuntimeError> {
    let changed = connection.execute(
        "UPDATE decisions SET outcome='ACKNOWLEDGED', updated_at=?3 WHERE project_id=?1 AND decision_id=?2 AND decision_type='AUDIT_REMINDER' AND outcome='OPEN'",
        libsql_rusqlite::params![project_id, decision_id, now],
    )?;
    if changed == 1 {
        Ok(())
    } else {
        Err(RuntimeError::AuditReminderNotOpen)
    }
}

pub fn resolve_unknown_decision(
    connection: &Connection,
    project_id: &str,
    decision_id: &str,
    action: &str,
    now: &str,
) -> Result<UnknownDecisionResolution, RuntimeError> {
    let row: Option<(String, String, String)> = connection
        .query_row(
            "SELECT decision_type,outcome,COALESCE(source_ref,'') FROM decisions WHERE project_id=?1 AND decision_id=?2",
            libsql_rusqlite::params![project_id, decision_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let (decision_type, outcome, source_ref) = row.ok_or(RuntimeError::JobNotFound)?;
    if decision_type != "UNKNOWN_REMOTE_OUTCOME"
        || !matches!(outcome.as_str(), "OPEN" | "PENDING")
        || decision_id != format!("decision:model-run:{source_ref}")
    {
        return Err(RuntimeError::UnknownRemoteOutcome);
    }
    let capability: String = connection
        .query_row(
            "SELECT capability FROM model_runs WHERE project_id=?1 AND model_run_id=?2",
            libsql_rusqlite::params![project_id, source_ref],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(RuntimeError::JobNotFound)?;
    if action == "RETRY_REMOTE" && capability != "GENERATE_STORY_DIRECTIONS" {
        return Err(RuntimeError::UnknownRemoteOutcome);
    }
    let terminal_action = if action == "RETRY_REMOTE" {
        "MARK_FAILED"
    } else {
        action
    };
    DurableModelRunner::resolve_unknown_terminal(connection, &source_ref, terminal_action, now)?;
    if action == "RETRY_REMOTE" {
        connection.execute(
            "UPDATE decisions SET outcome='RETRY_REMOTE', updated_at=?1 WHERE project_id=?2 AND decision_id=?3",
            libsql_rusqlite::params![now, project_id, decision_id],
        )?;
    }
    Ok(UnknownDecisionResolution {
        source_ref,
        capability,
    })
}

pub fn pending_decision_count(
    connection: &Connection,
    project_id: &str,
) -> Result<i64, RuntimeError> {
    Ok(connection.query_row(
        &format!(
            "SELECT COUNT(*) FROM decisions WHERE project_id=?1 AND outcome IN ('OPEN','PENDING')
             AND NOT ({})",
            crate::repositories::production::OUTDATED_REVISION_DECISION,
        ),
        [project_id],
        |row| row.get(0),
    )?)
}

pub fn lease_expiry(now: &str) -> String {
    let Some(prefix) = now.get(..19) else {
        return now.to_string();
    };
    let parse = |start: usize, end: usize| -> Option<i32> { prefix.get(start..end)?.parse().ok() };
    let (mut year, mut month, mut day, mut hour, mut minute, mut second) = match (
        parse(0, 4),
        parse(5, 7),
        parse(8, 10),
        parse(11, 13),
        parse(14, 16),
        parse(17, 19),
    ) {
        (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) => {
            (year, month, day, hour, minute, second + 60)
        }
        _ => return now.to_string(),
    };
    if second >= 60 {
        second -= 60;
        minute += 1;
    }
    if minute >= 60 {
        minute -= 60;
        hour += 1;
    }
    if hour >= 24 {
        hour -= 24;
        day += 1;
    }
    while day > days_in_month(year, month) {
        day -= days_in_month(year, month);
        month += 1;
        if month > 12 {
            month = 1;
            year += 1;
        }
    }
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 400 == 0 || (year % 4 == 0 && year % 100 != 0) => 29,
        2 => 28,
        _ => 31,
    }
}

impl DurableJobService {
    #[allow(clippy::too_many_arguments)]
    pub fn start_b03_phase_job(
        connection: &Connection,
        project_id: &str,
        volume_id: &str,
        job_id: &str,
        kind: &str,
        phases: &[&str],
        worker_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        if phases.is_empty() || !matches!(kind, B03_VOLUME_INTENT_KIND | B03_VOLUME_PLAN_KIND) {
            return Err(RuntimeError::InvalidTransition(
                "B03".into(),
                "phase_job".into(),
            ));
        }
        Self::start_job(
            connection,
            &JobSpec {
                job_id: job_id.into(),
                job_type: "VOLUME".into(),
                parent_job_id: None,
                book_id: Some(kind.into()),
                volume_id: Some(volume_id.into()),
                chapter_id: None,
                stages: phases.iter().map(|phase| (*phase).into()).collect(),
            },
            now,
        )?;
        Self::acquire_lease(
            connection,
            project_id,
            job_id,
            worker_id,
            &lease_expiry(now),
            now,
        )?;
        Self::transition_for_worker(connection, project_id, job_id, "RUNNING", worker_id, now)
    }

    pub fn complete_b03_phase_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        worker_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::update_stage(connection, project_id, job_id, "COMPLETED", now)?;
        Self::transition_for_worker(connection, project_id, job_id, "COMPLETED", worker_id, now)?;
        Self::release_lease_for_holder(connection, project_id, job_id, worker_id, now)
    }

    pub fn fail_b03_phase_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        error_code: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::fail_job(connection, project_id, job_id, error_code, now)
    }

    pub fn b03_volume_operation(
        connection: &Connection,
        project_id: &str,
        volume_id: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let row: Option<(String, String, String, String, Option<String>)> = connection
            .query_row(
                "SELECT job_id,book_id,current_stage,status,error_code FROM jobs WHERE project_id=?1 AND volume_id=?2 AND book_id IN (?3,?4) ORDER BY updated_at DESC,job_id DESC LIMIT 1",
                libsql_rusqlite::params![project_id, volume_id, B03_VOLUME_INTENT_KIND, B03_VOLUME_PLAN_KIND],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .optional()?;
        Ok(row.map(|(job_id, kind, phase, status, error_code)| {
            serde_json::json!({
                "jobId":job_id,
                "kind":kind,
                "phase":phase,
                "status":status,
                "errorCode":error_code,
                "active":matches!(status.as_str(), "RUNNING" | "WAITING_MODEL"),
            })
        }))
    }

    pub fn start_b02_phase_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        kind: &str,
        phases: &[&str],
        worker_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        if phases.is_empty() || !matches!(kind, B02_OPENING_EVALUATION_KIND | B02_BOOK_PLAN_KIND) {
            return Err(RuntimeError::InvalidTransition(
                "B02".into(),
                "phase_job".into(),
            ));
        }
        Self::start_job(
            connection,
            &JobSpec {
                job_id: job_id.into(),
                job_type: "BOOK".into(),
                parent_job_id: None,
                book_id: Some(kind.into()),
                volume_id: None,
                chapter_id: None,
                stages: phases.iter().map(|phase| (*phase).into()).collect(),
            },
            now,
        )?;
        Self::acquire_lease(
            connection,
            project_id,
            job_id,
            worker_id,
            &lease_expiry(now),
            now,
        )?;
        Self::transition_for_worker(connection, project_id, job_id, "RUNNING", worker_id, now)
    }

    pub fn update_b02_phase(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        phase: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::update_stage(connection, project_id, job_id, phase, now)
    }

    pub fn complete_b02_phase_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        worker_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::update_stage(connection, project_id, job_id, "COMPLETED", now)?;
        Self::transition_for_worker(connection, project_id, job_id, "COMPLETED", worker_id, now)?;
        Self::release_lease_for_holder(connection, project_id, job_id, worker_id, now)
    }

    /// A B02 phase job whose model reply was not JSON is failed by the parse
    /// record; it runs again for the one resend (FX-19).
    pub fn reopen_b02_phase_job_for_resend(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        worker_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "UPDATE jobs SET status='RUNNING',error_code=NULL,updated_at=?1 WHERE project_id=?2 AND job_id=?3 AND status='FAILED'",
            libsql_rusqlite::params![now, project_id, job_id],
        )?;
        Self::acquire_lease(
            connection,
            project_id,
            job_id,
            worker_id,
            &lease_expiry(now),
            now,
        )
    }

    pub fn fail_b02_phase_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        error_code: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::fail_job(connection, project_id, job_id, error_code, now)
    }

    pub fn dependency_summary_job_id(project_id: &str) -> Result<String, RuntimeError> {
        StableIdentityFactory::from_command(
            StableIdKind::Job,
            &format!("b12:dependency-summary:{project_id}"),
        )
        .map_err(|_| RuntimeError::StableIdRejected)
    }

    pub fn ensure_dependency_summary_job(
        connection: &Connection,
        project_id: &str,
        now: &str,
    ) -> Result<String, RuntimeError> {
        let job_id = Self::dependency_summary_job_id(project_id)?;
        Self::start_job(
            connection,
            &JobSpec {
                job_id: job_id.clone(),
                job_type: "BOOK".into(),
                parent_job_id: None,
                book_id: None,
                volume_id: None,
                chapter_id: None,
                stages: vec![DEPENDENCY_SUMMARY_BOOTSTRAP_STAGE.into()],
            },
            now,
        )?;
        let job_status: Option<String> = connection
            .query_row(
                "SELECT status FROM jobs WHERE project_id=?1 AND job_id=?2",
                libsql_rusqlite::params![project_id, job_id],
                |row| row.get(0),
            )
            .optional()?;
        let summary_ready = connection
            .query_row(
                "SELECT COALESCE(json_extract(setting_value,'$.summaryStatus'),'NOT_READY')='READY' AND COALESCE(json_extract(setting_value,'$.mutationEpoch'),0)=COALESCE(json_extract(setting_value,'$.computedEpoch'),-1) FROM project_settings WHERE project_id=?1 AND setting_key='b12.dependencySummary.global'",
                [project_id],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(false);
        if job_status.as_deref() == Some("COMPLETED") && !summary_ready {
            connection.execute(
                "UPDATE jobs SET status='QUEUED',error_code=NULL,updated_at=?1 WHERE project_id=?2 AND job_id=?3",
                libsql_rusqlite::params![now, project_id, job_id],
            )?;
        }
        Ok(job_id)
    }

    /// Claims the single project-scoped bootstrap job.  The caller must hold
    /// the project command transaction, so the status transition and lease
    /// acquisition are serialized with competing UI/worker requests.
    pub fn claim_dependency_summary_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        worker_id: &str,
        now: &str,
    ) -> Result<bool, RuntimeError> {
        let current: Option<String> = connection
            .query_row(
                "SELECT status FROM jobs WHERE project_id=?1 AND job_id=?2 AND current_stage=?3",
                libsql_rusqlite::params![project_id, job_id, DEPENDENCY_SUMMARY_BOOTSTRAP_STAGE],
                |row| row.get(0),
            )
            .optional()?;
        let Some(current) = current else {
            return Err(RuntimeError::JobNotFound);
        };
        // A slow local worker may outlive the short lease TTL.  A normal UI
        // bootstrap request is not restart recovery, so it must never steal a
        // live RUNNING job merely because that TTL elapsed.
        if matches!(current.as_str(), "COMPLETED" | "RUNNING") {
            return Ok(false);
        }
        let active_holder: Option<(String, String)> = connection
            .query_row(
                "SELECT holder,expires_at FROM job_leases WHERE project_id=?1 AND job_id=?2 AND released_at IS NULL",
                libsql_rusqlite::params![project_id, job_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if active_holder
            .as_ref()
            .is_some_and(|(_, expires_at)| expires_at.as_str() > now)
        {
            return Ok(false);
        }
        if !matches!(current.as_str(), "QUEUED" | "PAUSED" | "FAILED") {
            return Ok(false);
        }
        let updated = connection.execute(
            "UPDATE jobs SET status='RUNNING',error_code=NULL,updated_at=?1 WHERE project_id=?2 AND job_id=?3 AND current_stage=?4 AND status IN ('QUEUED','PAUSED','FAILED')",
            libsql_rusqlite::params![now, project_id, job_id, DEPENDENCY_SUMMARY_BOOTSTRAP_STAGE],
        )?;
        if updated != 1 {
            return Ok(false);
        }
        Self::acquire_lease(
            connection,
            project_id,
            job_id,
            worker_id,
            &lease_expiry(now),
            now,
        )?;
        Ok(true)
    }

    pub fn complete_dependency_summary_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        worker_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::transition_for_worker(connection, project_id, job_id, "COMPLETED", worker_id, now)?;
        Self::release_lease_for_holder(connection, project_id, job_id, worker_id, now)
    }

    pub fn pause_dependency_summary_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        worker_id: &str,
        error_code: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        ensure_active_lease_for_holder(connection, project_id, job_id, worker_id, now)?;
        let updated = connection.execute(
            "UPDATE jobs SET status='PAUSED',error_code=?1,updated_at=?2 WHERE project_id=?3 AND job_id=?4 AND status='RUNNING'",
            libsql_rusqlite::params![error_code, now, project_id, job_id],
        )?;
        if updated != 1 {
            return Err(RuntimeError::InvalidTransition(
                "NOT_RUNNING".into(),
                "PAUSED".into(),
            ));
        }
        Self::release_lease_for_holder(connection, project_id, job_id, worker_id, now)
    }

    pub fn dependency_summary_job_status(
        connection: &Connection,
        project_id: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let job_id = Self::dependency_summary_job_id(project_id)?;
        let job: Option<(String, Option<String>, Option<String>, i64)> = connection
            .query_row(
                "SELECT status,current_stage,error_code,attempt_no FROM jobs WHERE project_id=?1 AND job_id=?2",
                libsql_rusqlite::params![project_id, job_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let Some((status, stage, error_code, attempt_no)) = job else {
            return Ok(None);
        };
        let checkpoint: Option<(i64, String)> = connection
            .query_row(
                "SELECT offset,boundary_json FROM job_checkpoints WHERE project_id=?1 AND job_id=?2 AND stage=?3",
                libsql_rusqlite::params![project_id, job_id, DEPENDENCY_SUMMARY_BOOTSTRAP_STAGE],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(Some(serde_json::json!({
            "jobId":job_id,
            "status":status,
            "stage":stage,
            "errorCode":error_code,
            "attemptNo":attempt_no,
            "checkpointOffset":checkpoint.as_ref().map(|item| item.0).unwrap_or(0),
            "checkpoint":checkpoint.and_then(|item| serde_json::from_str::<Value>(&item.1).ok()).unwrap_or_else(|| serde_json::json!({}))
        })))
    }

    pub fn runtime_projection_updated_at(
        connection: &Connection,
        project_id: &str,
    ) -> Result<String, RuntimeError> {
        Ok(connection.query_row(
            "SELECT updated_at FROM project_runtime_state WHERE project_id=?1",
            [project_id],
            |row| row.get(0),
        )?)
    }
    pub fn update_stage(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        stage: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "UPDATE jobs SET current_stage=?1, updated_at=?2 WHERE project_id=?3 AND job_id=?4",
            libsql_rusqlite::params![stage, now, project_id, job_id],
        )?;
        // G5: the plan row and the execution row are the same step. Every
        // finished stage closes and the current stage starts, so a completed
        // job never shows queued steps.
        connection.execute(
            "UPDATE job_steps SET status='COMPLETED', finished_at=COALESCE(finished_at,?1), \
             started_at=COALESCE(started_at,?1) \
             WHERE project_id=?2 AND job_id=?3 AND status<>'COMPLETED' AND step_no < \
             (SELECT step_no FROM job_steps WHERE project_id=?2 AND job_id=?3 AND step_type=?4 LIMIT 1)",
            libsql_rusqlite::params![now, project_id, job_id, stage],
        )?;
        if stage == "COMPLETED" {
            connection.execute(
                "UPDATE job_steps SET status='COMPLETED', finished_at=COALESCE(finished_at,?1), \
                 started_at=COALESCE(started_at,?1) WHERE project_id=?2 AND job_id=?3 AND status<>'COMPLETED'",
                libsql_rusqlite::params![now, project_id, job_id],
            )?;
        }
        connection.execute(
            "UPDATE job_steps SET status=CASE WHEN status='QUEUED' THEN 'RUNNING' ELSE status END, \
             started_at=COALESCE(started_at,?1) \
             WHERE project_id=?2 AND job_id=?3 AND step_type=?4",
            libsql_rusqlite::params![now, project_id, job_id, stage],
        )?;
        Ok(())
    }

    pub fn block_for_plan_stale(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "UPDATE jobs SET status='BLOCKED',current_stage='PLAN',error_code='PLAN_STALE',updated_at=?1 WHERE project_id=?2 AND job_id=?3",
            libsql_rusqlite::params![now, project_id, job_id],
        )?;
        Self::release_lease(connection, project_id, job_id, now)?;
        // RV-06: PLAN_STALE is a system block, not an author pause. Keep it
        // distinguishable so autopilot/queue can auto-recompile instead of
        // treating the book as manually paused and removing it.
        Self::set_runtime_state(connection, project_id, "BLOCKED", Some("PLAN_STALE"), now)?;
        Ok(())
    }

    pub fn latest_failed_job_for_capability(
        connection: &Connection,
        project_id: &str,
        capability: &str,
    ) -> Result<Option<String>, RuntimeError> {
        let latest: Option<(String, String)> = connection
            .query_row(
                "SELECT j.job_id, j.status FROM jobs j JOIN model_runs r ON r.project_id=j.project_id AND r.job_id=j.job_id WHERE j.project_id=?1 AND r.capability=?2 ORDER BY j.created_at DESC, j.job_id DESC LIMIT 1",
                libsql_rusqlite::params![project_id, capability],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(latest.and_then(|(job_id, status)| (status == "FAILED").then_some(job_id)))
    }

    pub fn start_job(
        connection: &Connection,
        spec: &JobSpec,
        now: &str,
    ) -> Result<(), RuntimeError> {
        if !matches!(spec.job_type.as_str(), "BOOK" | "VOLUME" | "CHAPTER") {
            return Err(RuntimeError::InvalidTransition(
                "UNKNOWN".into(),
                "job_type".into(),
            ));
        }
        validate_stable_id(&spec.job_id, StableIdKind::Job)
            .map_err(|_| RuntimeError::StableIdRejected)?;
        let project_id: String =
            connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
                row.get(0)
            })?;
        if let Some(parent_job_id) = &spec.parent_job_id {
            let parent_type: Option<String> = connection
                .query_row(
                    "SELECT job_type FROM jobs WHERE project_id=?1 AND job_id=?2",
                    libsql_rusqlite::params![project_id, parent_job_id],
                    |row| row.get(0),
                )
                .optional()?;
            let valid_parent = matches!(
                (spec.job_type.as_str(), parent_type.as_deref()),
                ("VOLUME", Some("BOOK")) | ("CHAPTER", Some("VOLUME"))
            );
            if !valid_parent {
                return Err(RuntimeError::InvalidTransition(
                    parent_type.unwrap_or_else(|| "MISSING".into()),
                    spec.job_type.clone(),
                ));
            }
        }
        connection.execute(
            "INSERT INTO jobs(job_id, project_id, job_type, book_id, volume_id, chapter_id, status, current_stage, attempt_no, repair_round, parent_job_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'QUEUED', ?7, 0, 0, ?8, ?9, ?9) ON CONFLICT(job_id) DO UPDATE SET updated_at=excluded.updated_at",
            libsql_rusqlite::params![spec.job_id, project_id, spec.job_type, spec.book_id, spec.volume_id, spec.chapter_id, spec.stages.first(), spec.parent_job_id, now],
        )?;
        for (index, stage) in spec.stages.iter().enumerate() {
            connection.execute(
                "INSERT INTO job_steps(job_step_id, project_id, job_id, step_no, step_type, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'QUEUED', ?6) ON CONFLICT(project_id, job_id, step_no) DO UPDATE SET step_type=excluded.step_type",
                libsql_rusqlite::params![format!("{}:step:{}", spec.job_id, index + 1), project_id, spec.job_id, index as i64 + 1, stage, now],
            )?;
        }
        Ok(())
    }

    pub fn validate_retry_source(
        connection: &Connection,
        project_id: &str,
        previous_job_id: &str,
        chapter_id: &str,
    ) -> Result<(), RuntimeError> {
        let previous: Option<(String, Option<String>, Option<String>)> = connection
            .query_row(
                "SELECT status, chapter_id, error_code FROM jobs WHERE project_id=?1 AND job_id=?2",
                libsql_rusqlite::params![project_id, previous_job_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((status, previous_chapter_id, error_code)) = previous else {
            return Err(RuntimeError::RetryJobNotFound);
        };
        // FX-15: a user-paused job resumes as a retry that reuses its completed steps.
        let review_retry = status == "BLOCKED"
            && error_code.as_deref() == Some(super::production::NARRATIVE_REVIEW_REQUIRED);
        if (!matches!(status.as_str(), "FAILED" | "PAUSED") && !review_retry)
            || previous_chapter_id.as_deref() != Some(chapter_id)
        {
            return Err(RuntimeError::RetryJobInvalid);
        }
        Ok(())
    }

    pub(crate) fn failed_candidate_error(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
    ) -> Result<Option<String>, RuntimeError> {
        Ok(connection.query_row(
            "SELECT (SELECT error_code FROM jobs WHERE project_id=?1 AND job_id=?2 AND status='FAILED' AND current_stage='CANDIDATE')",
            [project_id, job_id],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn record_revision_event(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        event_type: &str,
        payload: &Value,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "INSERT INTO production_events(event_id,project_id,job_id,event_type,payload_json,created_at) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(event_id) DO NOTHING",
            libsql_rusqlite::params![format!("event:{event_type}:{job_id}"), project_id, job_id, event_type, payload.to_string(), now],
        )?;
        Ok(())
    }

    pub(crate) fn revision_event(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        event_type: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let raw: Option<String> = connection.query_row(
            "SELECT payload_json FROM production_events WHERE project_id=?1 AND job_id=?2 AND event_type=?3",
            libsql_rusqlite::params![project_id,job_id,event_type],
            |row| row.get(0),
        ).optional()?;
        raw.map(|payload| serde_json::from_str(&payload).map_err(RuntimeError::from)).transpose()
    }

    pub fn record_retry_lineage(
        connection: &Connection,
        project_id: &str,
        new_job_id: &str,
        previous_job_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "INSERT INTO production_events(event_id, project_id, job_id, event_type, payload_json, created_at) VALUES (?1, ?2, ?3, 'JOB_RETRY_CREATED', ?4, ?5)",
            libsql_rusqlite::params![
                format!("event:retry:{new_job_id}"),
                project_id,
                new_job_id,
                serde_json::json!({"retryOfJobId":previous_job_id,"lineage":"RETRY"}).to_string(),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn record_reconciliation_action(
        connection: &Connection,
        project_id: &str,
        action_id: &str,
        action: &str,
        payload: &serde_json::Value,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "INSERT OR REPLACE INTO production_events(event_id,project_id,event_type,payload_json,created_at) VALUES (?1,?2,'RECONCILIATION_ACTION_EXECUTED',?3,?4)",
            libsql_rusqlite::params![
                format!("event:reconciliation:{action_id}"),
                project_id,
                serde_json::json!({"action":action,"actionId":action_id,"payload":payload}).to_string(),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn fail_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        error_code: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "UPDATE jobs SET status='FAILED', error_code=?1, updated_at=?2 WHERE project_id=?3 AND job_id=?4 AND status NOT IN ('COMPLETED','CANCELLED')",
            libsql_rusqlite::params![error_code, now, project_id, job_id],
        )?;
        Self::release_lease(connection, project_id, job_id, now)?;
        Self::reconcile_runtime_projection(connection, project_id, now)?;
        Ok(())
    }

    pub fn fail_active_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        error_code: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        let updated = connection.execute(
            "UPDATE jobs SET status='FAILED',error_code=?1,updated_at=?2
             WHERE project_id=?3 AND job_id=?4
             AND status IN ('QUEUED','RUNNING','PAUSING','PAUSED','WAITING_MODEL','WAITING_DECISION','WAITING_BUDGET')
             AND (status<>'WAITING_DECISION' OR error_code IS NOT 'UNKNOWN_REMOTE_OUTCOME')",
            libsql_rusqlite::params![error_code, now, project_id, job_id],
        )?;
        if updated != 0 {
            Self::release_lease(connection, project_id, job_id, now)?;
            Self::reconcile_runtime_projection(connection, project_id, now)?;
        }
        Ok(())
    }

    pub fn transition(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        next: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::transition_for_worker(connection, project_id, job_id, next, "runtime-worker", now)
    }

    pub fn transition_for_worker(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        next: &str,
        worker_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        let current: String = connection
            .query_row(
                "SELECT status FROM jobs WHERE project_id = ?1 AND job_id = ?2",
                [project_id, job_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(RuntimeError::JobNotFound)?;
        if !transition_allowed(&current, next) {
            return Err(RuntimeError::InvalidTransition(current, next.to_string()));
        }
        if next == "RUNNING" {
            ensure_active_lease_for_holder(connection, project_id, job_id, worker_id, now)?;
        }
        connection.execute(
            "UPDATE jobs SET status = ?1, updated_at = ?2 WHERE project_id = ?3 AND job_id = ?4",
            libsql_rusqlite::params![next, now, project_id, job_id],
        )?;
        Ok(())
    }

    pub fn acquire_lease(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        holder: &str,
        expires_at: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        if expires_at.starts_with("9999-") || expires_at <= now {
            return Err(RuntimeError::InvalidTransition(
                "LEASE".into(),
                "FINITE_TTL_REQUIRED".into(),
            ));
        }
        let existing: Option<(String, Option<String>)> = connection
            .query_row(
                "SELECT expires_at, released_at FROM job_leases WHERE project_id = ?1 AND job_id = ?2",
                [project_id, job_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((existing_expiry, released_at)) = existing {
            if released_at.is_none() && existing_expiry.as_str() > now {
                return Err(RuntimeError::LeaseHeld);
            }
        }
        let updated = connection.execute(
            "INSERT INTO job_leases(lease_id, project_id, job_id, holder, expires_at, acquired_at, released_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL) ON CONFLICT(project_id, job_id) DO UPDATE SET holder=excluded.holder, expires_at=excluded.expires_at, acquired_at=excluded.acquired_at, released_at=NULL WHERE job_leases.released_at IS NOT NULL OR job_leases.expires_at <= excluded.acquired_at",
            libsql_rusqlite::params![format!("lease:{}", job_id), project_id, job_id, holder, expires_at, now],
        )?;
        if updated == 0 {
            return Err(RuntimeError::LeaseHeld);
        }
        Ok(())
    }

    pub fn renew_lease(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        holder: &str,
        expires_at: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        let updated = connection.execute(
            "UPDATE job_leases SET expires_at=?1, acquired_at=?2 WHERE project_id=?3 AND job_id=?4 AND holder=?5 AND released_at IS NULL AND expires_at>?2",
            libsql_rusqlite::params![expires_at, now, project_id, job_id, holder],
        )?;
        if updated == 0 {
            return Err(RuntimeError::LeaseHeld);
        }
        Ok(())
    }

    pub fn release_lease(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "UPDATE job_leases SET released_at=?1 WHERE project_id=?2 AND job_id=?3 AND released_at IS NULL",
            libsql_rusqlite::params![now, project_id, job_id],
        )?;
        Ok(())
    }

    pub fn release_lease_for_holder(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        holder: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        let updated = connection.execute(
            "UPDATE job_leases SET released_at=?1 WHERE project_id=?2 AND job_id=?3 AND holder=?4 AND released_at IS NULL",
            libsql_rusqlite::params![now, project_id, job_id, holder],
        )?;
        if updated != 1 {
            return Err(RuntimeError::LeaseHeld);
        }
        Ok(())
    }

    pub(crate) fn checkpoint_boundary(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        stage: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let boundary: Option<String> = connection.query_row(
            "SELECT boundary_json FROM job_checkpoints WHERE project_id=?1 AND job_id=?2 AND stage=?3",
            libsql_rusqlite::params![project_id, job_id, stage],
            |row| row.get(0),
        ).optional()?;
        boundary
            .map(|raw| serde_json::from_str(&raw).map_err(Into::into))
            .transpose()
    }

    pub fn save_checkpoint(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        stage: &str,
        offset: i64,
        boundary: &Value,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "INSERT INTO job_checkpoints(checkpoint_id, project_id, job_id, stage, offset, boundary_json, saved_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT(project_id, job_id, stage) DO UPDATE SET offset=excluded.offset, boundary_json=excluded.boundary_json, saved_at=excluded.saved_at",
            libsql_rusqlite::params![format!("checkpoint:{}:{}", job_id, stage), project_id, job_id, stage, offset, serde_json::to_string(boundary)?, now],
        )?;
        Ok(())
    }

    pub fn pause(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::transition(connection, project_id, job_id, "PAUSED", now)?;
        Self::release_lease(connection, project_id, job_id, now)
    }

    pub fn resume(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        worker_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::transition_for_worker(connection, project_id, job_id, "RUNNING", worker_id, now)
    }

    pub fn cancel(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        Self::transition(connection, project_id, job_id, "CANCELLED", now)?;
        Self::release_lease(connection, project_id, job_id, now)
    }

    /// Identity, type, and status of the most recently updated job, if any.
    pub fn latest_job(
        connection: &Connection,
        project_id: &str,
    ) -> Result<Option<(String, String, String)>, RuntimeError> {
        connection
            .query_row(
                "SELECT job_id, job_type, status FROM jobs WHERE project_id = ?1 ORDER BY updated_at DESC, job_id DESC LIMIT 1",
                [project_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn latest_job_id(
        connection: &Connection,
        project_id: &str,
    ) -> Result<String, RuntimeError> {
        connection
            .query_row(
                "SELECT job_id FROM jobs WHERE project_id = ?1 ORDER BY updated_at DESC, job_id DESC LIMIT 1",
                [project_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(RuntimeError::JobNotFound)
    }

    pub fn set_runtime_state(
        connection: &Connection,
        project_id: &str,
        run_state: &str,
        block_reason: Option<&str>,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "INSERT INTO project_runtime_state(project_id, run_state, block_reason, updated_at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(project_id) DO UPDATE SET run_state=excluded.run_state, block_reason=excluded.block_reason, updated_at=excluded.updated_at",
            libsql_rusqlite::params![project_id, run_state, block_reason, now],
        )?;
        Ok(())
    }

    /// Updates the rebuildable phase projection without touching any
    /// narrative authority.  Fresh projects are inserted with conservative
    /// defaults; existing counters and receipts remain untouched.
    pub fn set_project_phase(
        connection: &Connection,
        project_id: &str,
        phase: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "INSERT INTO project_runtime_state(project_id,current_phase,updated_at) VALUES (?1,?2,?3) ON CONFLICT(project_id) DO UPDATE SET current_phase=excluded.current_phase,updated_at=excluded.updated_at",
            libsql_rusqlite::params![project_id, phase, now],
        )?;
        Ok(())
    }

    /// Atomically updates the signing/phase projection from a formal B02
    /// command.  The SimulatedSigningReceipt remains the artifact authority;
    /// this row is only the bounded UI/library projection of that artifact.
    pub fn set_signing_projection(
        connection: &Connection,
        project_id: &str,
        phase: &str,
        signing_status: &str,
        run_state: &str,
        block_reason: Option<&str>,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "INSERT INTO project_runtime_state(project_id,current_phase,signing_status,run_state,block_reason,updated_at) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(project_id) DO UPDATE SET current_phase=excluded.current_phase,signing_status=excluded.signing_status,run_state=excluded.run_state,block_reason=excluded.block_reason,updated_at=excluded.updated_at",
            libsql_rusqlite::params![project_id, phase, signing_status, run_state, block_reason, now],
        )?;
        Ok(())
    }

    /// Recompute the rebuildable project runtime projection from the latest
    /// relevant chapter Job. The Job is the authority; this helper exists so
    /// terminal transport failures cannot leave a stale ACTIVE projection.
    pub fn reconcile_runtime_projection(
        connection: &Connection,
        project_id: &str,
        now: &str,
    ) -> Result<String, RuntimeError> {
        let job: Option<(String, Option<String>)> = connection
            .query_row(
                "SELECT status, error_code FROM jobs WHERE project_id=?1 ORDER BY CASE WHEN job_type='CHAPTER' THEN 0 ELSE 1 END, updated_at DESC, job_id DESC LIMIT 1",
                [project_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (run_state, block_reason) = match job {
            Some((status, error_code)) => match status.as_str() {
                "RUNNING" | "WAITING_MODEL" => ("ACTIVE", None),
                "WAITING_DECISION" => ("WAITING_DECISION", error_code),
                "PAUSED" => ("PAUSED", error_code),
                "BLOCKED" => ("BLOCKED", error_code),
                "FAILED" => ("FAILED", error_code),
                "COMPLETED" => ("COMPLETED", None),
                "CANCELLED" => (
                    "IDLE",
                    error_code.filter(|reason| !reason.starts_with("UNKNOWN_REMOTE_OUTCOME")),
                ),
                _ => ("IDLE", error_code),
            },
            None => ("IDLE", None),
        };
        Self::set_runtime_state(
            connection,
            project_id,
            run_state,
            block_reason.as_deref(),
            now,
        )?;
        Ok(run_state.into())
    }

    pub fn needs_restart_recovery(
        connection: &Connection,
        project_id: &str,
    ) -> Result<bool, RuntimeError> {
        Ok(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE project_id=?1 AND status IN ('RUNNING','WAITING_MODEL'))
               OR EXISTS(SELECT 1 FROM model_runs WHERE project_id=?1 AND status='RUNNING'
                         AND job_id IS NULL AND capability='PLAN_CHAPTER_CRAFT')",
            [project_id],
            |row| row.get(0),
        )?)
    }

    pub fn recover_after_restart(
        connection: &Connection,
        project_id: &str,
        now: &str,
    ) -> Result<RecoverySummary, RuntimeError> {
        connection.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| {
            connection.execute(
                "UPDATE job_leases SET released_at=?1 WHERE project_id=?2 AND released_at IS NULL",
                libsql_rusqlite::params![now, project_id],
            )?;
            let mut statement = connection.prepare(
                "SELECT m.model_run_id,m.job_id,m.capability,
                  EXISTS(SELECT 1 FROM model_responses r WHERE r.project_id=m.project_id AND r.model_run_id=m.model_run_id)
                 FROM model_runs m
                 WHERE m.project_id=?1 AND m.status='RUNNING' AND (
                   (m.job_id IS NULL AND m.capability='PLAN_CHAPTER_CRAFT')
                   OR EXISTS(SELECT 1 FROM jobs j WHERE j.project_id=m.project_id AND j.job_id=m.job_id
                             AND j.status IN ('RUNNING','WAITING_MODEL'))
                 )",
            )?;
            let interrupted = statement.query_map([project_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?, row.get::<_, bool>(3)?))
            })?.collect::<Result<Vec<_>, _>>()?;
            let mut waiting = std::collections::HashSet::new();
            for (run_id, job_id, capability, response_saved) in &interrupted {
                connection.execute(
                    "UPDATE model_runs SET status='UNKNOWN_REMOTE_OUTCOME',updated_at=?1 WHERE project_id=?2 AND model_run_id=?3",
                    libsql_rusqlite::params![now, project_id, run_id],
                )?;
                connection.execute(
                    "UPDATE budget_reservations SET status='OVER_LIMIT',settled_at=?1
                     WHERE project_id=?2 AND model_run_id=?3 AND status='RESERVED'",
                    libsql_rusqlite::params![now, project_id, run_id],
                )?;
                let actions = if capability == "GENERATE_STORY_DIRECTIONS" && !response_saved {
                    vec!["RETRY_REMOTE", "MARK_FAILED", "CANCEL_JOB"]
                } else if job_id.is_some() {
                    vec!["MARK_FAILED", "CANCEL_JOB"]
                } else {
                    vec!["MARK_FAILED"]
                };
                let detail = serde_json::json!({
                    "allowedActions":actions,"responsePersisted":response_saved
                });
                connection.execute(
                    "INSERT OR IGNORE INTO decisions(decision_id,project_id,decision_type,outcome,reason,source_ref,payload_json,created_at,updated_at)
                     VALUES (?1,?2,'UNKNOWN_REMOTE_OUTCOME','OPEN','restart found unfinished model run',?3,?4,?5,?5)",
                    libsql_rusqlite::params![format!("decision:model-run:{run_id}"),project_id,run_id,detail.to_string(),now],
                )?;
                if let Some(job_id) = job_id {
                    waiting.insert(job_id.as_str());
                }
            }
            let mut statement=connection.prepare(
                "SELECT job_id FROM jobs WHERE project_id=?1 AND status IN ('RUNNING','WAITING_MODEL')",
            )?;
            let jobs=statement.query_map([project_id],|row| row.get::<_,String>(0))?
                .collect::<Result<Vec<_>,_>>()?;
            for job_id in &jobs {
                let (status, reason) = if waiting.contains(job_id.as_str()) {
                    ("WAITING_DECISION", "UNKNOWN_REMOTE_OUTCOME")
                } else {
                    ("PAUSED", "RECOVERED_AFTER_RESTART")
                };
                connection.execute(
                    "UPDATE jobs SET status=?1,error_code=?2,updated_at=?3 WHERE project_id=?4 AND job_id=?5",
                    libsql_rusqlite::params![status,reason,now,project_id,job_id],
                )?;
                if status == "PAUSED" {
                    connection.execute(
                        "INSERT OR IGNORE INTO production_events(event_id,project_id,job_id,event_type,payload_json,created_at)
                         VALUES (?1,?2,?3,'JOB_RECOVERED_AFTER_RESTART','{}',?4)",
                        libsql_rusqlite::params![format!("recovery:{job_id}:{now}"),project_id,job_id,now],
                    )?;
                }
            }
            if !interrupted.is_empty() {
                Self::set_runtime_state(connection, project_id, "WAITING_DECISION", Some("UNKNOWN_REMOTE_OUTCOME"), now)?;
            } else if !jobs.is_empty() {
                Self::reconcile_runtime_projection(connection, project_id, now)?;
            }
            Ok(RecoverySummary { recovered_jobs: jobs.len() as i64 })
        })();
        match result {
            Ok(summary) => {
                connection.execute_batch("COMMIT")?;
                Ok(summary)
            }
            Err(error) => {
                let _ = connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }
}

fn ensure_active_lease_for_holder(
    connection: &Connection,
    project_id: &str,
    job_id: &str,
    worker_id: &str,
    now: &str,
) -> Result<(), RuntimeError> {
    let active: Option<(String, String)> = connection
        .query_row(
            "SELECT lease_id, holder FROM job_leases WHERE project_id=?1 AND job_id=?2 AND released_at IS NULL AND expires_at>?3",
            libsql_rusqlite::params![project_id, job_id, now],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match active {
        Some((_, holder)) if holder != worker_id => return Err(RuntimeError::LeaseHeld),
        Some(_) => {}
        None => {
            DurableJobService::acquire_lease(
                connection,
                project_id,
                job_id,
                worker_id,
                &lease_expiry(now),
                now,
            )?;
        }
    }
    Ok(())
}

fn transition_allowed(current: &str, next: &str) -> bool {
    matches!(
        (current, next),
        ("QUEUED", "RUNNING" | "PAUSED" | "CANCELLED")
            | (
                "RUNNING",
                "WAITING_MODEL" | "PAUSING" | "PAUSED" | "FAILED" | "CANCELLED" | "COMPLETED"
            )
            | (
                "WAITING_MODEL",
                "RUNNING" | "PAUSED" | "FAILED" | "CANCELLED"
            )
            | ("PAUSING", "PAUSED" | "CANCELLED")
            | ("PAUSED", "RUNNING" | "CANCELLED")
            | ("WAITING_DECISION", "RUNNING" | "PAUSED" | "CANCELLED")
            | ("WAITING_BUDGET", "RUNNING" | "PAUSED" | "CANCELLED")
    )
}

#[derive(Debug, Clone)]
pub struct ModelRunSpec {
    pub model_run_id: String,
    pub job_id: Option<String>,
    pub step_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub idempotency_key: String,
    pub capability: String,
    pub prompt_ref: Option<String>,
    pub context_manifest_ref: Option<String>,
    pub budget_id: Option<String>,
    pub predicted_cost_cents: i64,
    pub cost_snapshot: Option<ModelCostSnapshot>,
    pub attempt_no: i64,
    pub repair_round: i64,
}

#[derive(Debug, Clone)]
pub struct ModelRunOutcome {
    pub status: String,
    pub parsed: Option<Value>,
    pub replayed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransportUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_tokens: Option<i64>,
    pub provider_reported_cost_cents: Option<i64>,
    pub latency_ms: i64,
    pub provider_request_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelTransportDiagnostic {
    pub provider_send_started_at_unix_ms: Option<u64>,
    pub elapsed_ms: Option<u64>,
    pub timeout_ms: Option<u64>,
    pub client_timeout_ms: Option<u64>,
    pub phase: String,
    pub provider_error_code: Option<String>,
    pub http_status: Option<u16>,
    pub response_read: String,
    pub response_bytes: Option<u64>,
    pub provider_request_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TransportResponse {
    pub raw_response: String,
    pub usage: TransportUsage,
}

pub trait ModelTransport {
    /// Configured transports opt into best-effort, redacted lifecycle events.
    fn diagnostics_enabled(&self) -> bool {
        false
    }

    fn diagnostic_timeout_ms(&self) -> Option<u64> {
        None
    }

    /// Returns provider metadata without changing the transport outcome.
    fn take_diagnostic(&mut self) -> Option<ModelTransportDiagnostic> {
        None
    }

    /// Test transports may inspect the database at the exact send boundary.
    /// Production transports keep the default no-op implementation.
    fn before_send(
        &mut self,
        _connection: &Connection,
        _spec: &ModelRunSpec,
    ) -> Result<(), RuntimeError> {
        Ok(())
    }

    /// Fault-injection hook for proving that parse/commit do not run when the
    /// raw response cannot be durably persisted.
    fn before_raw_persist(
        &mut self,
        _connection: &Connection,
        _spec: &ModelRunSpec,
    ) -> Result<(), RuntimeError> {
        Ok(())
    }

    /// Provider metadata may be authoritative only after the exact raw body
    /// has been persisted.  Legacy transports keep the historical behavior;
    /// the configured production transport opts into this post-persist path.
    fn defer_usage_until_raw_persist(&self) -> bool {
        false
    }

    fn usage_after_raw_persist(
        &mut self,
        _connection: &Connection,
        _spec: &ModelRunSpec,
        _raw_response: &str,
        usage: &TransportUsage,
    ) -> Result<TransportUsage, RuntimeError> {
        Ok(usage.clone())
    }

    fn credential(&self) -> &str {
        ""
    }

    fn send(
        &mut self,
        spec: &ModelRunSpec,
        credential: &str,
    ) -> Result<TransportResponse, TransportFailure>;
}

pub struct FakeModelTransport {
    response: Result<TransportResponse, TransportFailure>,
    calls: usize,
}

impl FakeModelTransport {
    pub fn success(value: Value) -> Self {
        Self::success_with_usage(
            value,
            TransportUsage {
                input_tokens: 10,
                output_tokens: 10,
                cached_tokens: None,
                provider_reported_cost_cents: Some(1),
                latency_ms: 1,
                provider_request_id: Some("fake-request-1".into()),
            },
        )
    }

    pub fn success_with_usage(value: Value, usage: TransportUsage) -> Self {
        Self {
            response: Ok(TransportResponse {
                raw_response: value.to_string(),
                usage,
            }),
            calls: 0,
        }
    }

    pub fn failure(error: TransportFailure) -> Self {
        Self {
            response: Err(error),
            calls: 0,
        }
    }

    pub fn raw_success(raw: impl Into<String>) -> Self {
        Self {
            response: Ok(TransportResponse {
                raw_response: raw.into(),
                usage: TransportUsage {
                    input_tokens: 10,
                    output_tokens: 10,
                    cached_tokens: None,
                    provider_reported_cost_cents: Some(1),
                    latency_ms: 1,
                    provider_request_id: Some("fake-request-1".into()),
                },
            }),
            calls: 0,
        }
    }

    pub fn send_calls(&self) -> usize {
        self.calls
    }
}

impl ModelTransport for FakeModelTransport {
    fn send(
        &mut self,
        _spec: &ModelRunSpec,
        _credential: &str,
    ) -> Result<TransportResponse, TransportFailure> {
        self.calls += 1;
        self.response.clone()
    }
}

/// ADR-033 阶段 A 的结果：要么这次调用已由幂等重放完成，要么已经持久化
/// `RUNNING` 并准备好发送。拿到 [`ModelRunStart::Ready`] 后，调用方可以释放
/// 项目写入权；阶段 B 不得接触数据库连接。
pub enum ModelRunStart {
    Completed(ModelRunOutcome),
    Ready(ModelRunSendPlan),
}

/// 阶段 A 登记的发送计划，供阶段 B 发送与阶段 C 落库使用。
pub struct ModelRunSendPlan {
    credential: String,
    diagnostics_enabled: bool,
    transport_started_at: Option<String>,
}

impl ModelRunSendPlan {
    pub fn diagnostics_enabled(&self) -> bool {
        self.diagnostics_enabled
    }
}

pub struct DurableModelRunner;

impl DurableModelRunner {
    pub(crate) fn is_recorded(
        connection: &Connection,
        project_id: &str,
        model_run_id: &str,
    ) -> Result<bool, RuntimeError> {
        Ok(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM model_runs WHERE project_id=?1 AND model_run_id=?2)",
            libsql_rusqlite::params![project_id, model_run_id],
            |row| row.get(0),
        )?)
    }

    pub fn project_budget_id(project_id: &str) -> String {
        format!("budget:project:{project_id}")
    }

    /// RV-10: actual spend already booked against the chapter's budget line,
    /// used to fall back to the default model before a quality-mode call
    /// would cross the configured chapter cost limit.
    pub fn budget_actual_cost_cents(
        connection: &Connection,
        budget_id: &str,
    ) -> Result<i64, RuntimeError> {
        connection
            .query_row(
                "SELECT COALESCE(SUM(cost_cents), 0) FROM model_cost_ledger WHERE budget_id=?1 AND cost_type='ACTUAL'",
                [budget_id],
                |row| row.get(0),
            )
            .map_err(Into::into)
    }

    pub fn has_unknown_remote_run(
        connection: &Connection,
        project_id: &str,
        capability: &str,
    ) -> Result<bool, RuntimeError> {
        let count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM model_runs WHERE project_id=?1 AND capability=?2 AND status='UNKNOWN_REMOTE_OUTCOME'",
            libsql_rusqlite::params![project_id, capability],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn persisted_raw_response(
        connection: &Connection,
        model_run_id: &str,
    ) -> Result<Option<String>, RuntimeError> {
        connection
            .query_row(
                "SELECT raw_response FROM model_responses WHERE model_run_id=?1",
                [model_run_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn persisted_parsed_response(
        connection: &Connection,
        model_run_id: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let raw: Option<String> = connection
            .query_row(
                "SELECT parsed_json FROM model_parse_results WHERE project_id=(SELECT project_id FROM project_meta LIMIT 1) AND model_run_id=?1 AND status='OK' AND parsed_json IS NOT NULL",
                [model_run_id],
                |row| row.get(0),
            )
            .optional()?;
        raw.map(|value| serde_json::from_str(&value).map_err(RuntimeError::Json))
            .transpose()
    }

    pub fn completed_result_for_job(
        connection: &Connection,
        project_id: &str,
        job_id: &str,
        capability: &str,
    ) -> Result<Option<(String, Value)>, RuntimeError> {
        let row: Option<(String, String)> = connection
            .query_row(
                "SELECT run.model_run_id, parsed.parsed_json FROM model_runs run JOIN model_parse_results parsed ON parsed.project_id=run.project_id AND parsed.model_run_id=run.model_run_id WHERE run.project_id=?1 AND run.job_id=?2 AND run.capability=?3 AND run.status='COMPLETED' AND parsed.status='OK' AND parsed.parsed_json IS NOT NULL ORDER BY run.attempt_no DESC,run.created_at DESC,run.model_run_id DESC LIMIT 1",
                libsql_rusqlite::params![project_id, job_id, capability],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        row.map(|(model_run_id, parsed)| {
            serde_json::from_str(&parsed)
                .map(|value| (model_run_id, value))
                .map_err(RuntimeError::Json)
        })
        .transpose()
    }

    /// Resolve the chapter's existing Budget Authority binding.  Production
    /// model stages must use this lookup rather than creating an unscoped
    /// reservation or accepting a caller-provided budget id.
    pub fn chapter_budget_id(
        connection: &Connection,
        project_id: &str,
        chapter_id: &str,
    ) -> Result<String, RuntimeError> {
        connection
            .query_row(
                "SELECT budget_id FROM chapter_production_budgets WHERE project_id=?1 AND chapter_id=?2",
                libsql_rusqlite::params![project_id, chapter_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(RuntimeError::BudgetHardLimit)
    }

    pub fn prepare(
        connection: &Connection,
        spec: &ModelRunSpec,
        now: &str,
    ) -> Result<(), RuntimeError> {
        validate_model_run_id(spec)?;
        if existing_model_status(connection, spec)?.is_none() {
            connection.execute_batch("BEGIN IMMEDIATE")?;
            if existing_model_status(connection, spec)?.is_some() {
                connection.execute_batch("COMMIT")?;
                return Ok(());
            }
            match enforce_budget(connection, spec, false, now) {
                Ok(()) => {}
                Err(error @ (RuntimeError::BudgetHardLimit | RuntimeError::ModelPriceRequired)) => {
                    connection.execute_batch("COMMIT")?;
                    return Err(error);
                }
                Err(error) => {
                    let _ = connection.execute_batch("ROLLBACK");
                    return Err(error);
                }
            }
            match persist_before_send(connection, spec, now) {
                Ok(()) => connection.execute_batch("COMMIT")?,
                Err(error) => {
                    let _ = connection.execute_batch("ROLLBACK");
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    pub fn execute<T: ModelTransport>(
        connection: &Connection,
        transport: &mut T,
        spec: &ModelRunSpec,
        now: &str,
    ) -> Result<ModelRunOutcome, RuntimeError> {
        Self::execute_with_budget_mode(connection, transport, spec, now, false)
    }

    /// Record a failure discovered while parsing a provider envelope's model
    /// payload.  The raw response has already been durably stored at this
    /// point, so replay/audit remains possible while the failed payload cannot
    /// be mistaken for an authority-ready result.
    pub fn mark_model_payload_parse_failure(
        connection: &Connection,
        spec: &ModelRunSpec,
        error_message: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        connection.execute(
            "UPDATE model_parse_results SET status='SCHEMA_INVALID', parsed_json=NULL, error_message=?1, created_at=?2 WHERE model_run_id=?3",
            libsql_rusqlite::params![error_message, now, spec.model_run_id],
        )?;
        connection.execute(
            "UPDATE model_runs SET status='FAILED', updated_at=?1 WHERE model_run_id=?2",
            libsql_rusqlite::params![now, spec.model_run_id],
        )?;
        let job_error_code = error_message
            .strip_prefix("P01_")
            .and_then(|value| value.split(':').next())
            .unwrap_or("MODEL_PAYLOAD_INVALID");
        if let Some(job_id) = &spec.job_id {
            let project_id: String =
                connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
                    row.get(0)
                })?;
            // Chapter production owns the terminal decision after its
            // bounded resend or optional review step. A rejected model
            // payload must not revoke its lease mid-attempt.
            let ended = connection.execute(
                "UPDATE jobs SET status='FAILED', error_code=?1, updated_at=?2 WHERE project_id=?3 AND job_id=?4 AND job_type<>'CHAPTER' AND status NOT IN ('COMPLETED','CANCELLED')",
                libsql_rusqlite::params![job_error_code, now, project_id, job_id],
            )?;
            if ended != 0 {
                DurableJobService::release_lease(connection, &project_id, job_id, now)?;
                DurableJobService::reconcile_runtime_projection(connection, &project_id, now)?;
            }
        }
        Ok(())
    }

    /// ADR-033 阶段 A：幂等检查、预算校验与占用、持久化 `RUNNING`。返回后调用
    /// 方即可释放项目写入权；发送期间不得使用数据库连接。
    pub fn register<T: ModelTransport>(
        connection: &Connection,
        transport: &mut T,
        spec: &ModelRunSpec,
        now: &str,
    ) -> Result<ModelRunStart, RuntimeError> {
        Self::register_with_budget_mode(connection, transport, spec, now, false)
    }

    /// ADR-033 阶段 B：只做网络发送，不接触数据库连接。
    pub fn send<T: ModelTransport>(
        transport: &mut T,
        spec: &ModelRunSpec,
        plan: &ModelRunSendPlan,
    ) -> Result<TransportResponse, TransportFailure> {
        transport.send(spec, &plan.credential)
    }

    /// ADR-033 阶段 C：短暂持有写入权，持久化原始回复、结算用量并解析。失败
    /// 语义与 [`Self::execute`] 完全一致。
    pub fn record<T: ModelTransport>(
        connection: &Connection,
        transport: &mut T,
        spec: &ModelRunSpec,
        plan: &ModelRunSendPlan,
        response: Result<TransportResponse, TransportFailure>,
        now: &str,
    ) -> Result<ModelRunOutcome, RuntimeError> {
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                let diagnostic = transport.take_diagnostic();
                let transport_failure = error.to_string();
                if plan.diagnostics_enabled {
                    record_model_transport_result(
                        connection,
                        spec,
                        ModelTransportResultEvent {
                            transport_started_at: plan.transport_started_at.as_deref(),
                            configured_timeout_ms: transport.diagnostic_timeout_ms(),
                            diagnostic: diagnostic.as_ref(),
                            raw_response_persisted: false,
                            transport_failure: Some(&transport_failure),
                            persistence_failure_code: None,
                            fallback_created_at: now,
                        },
                    );
                }
                match error {
                    TransportFailure::Timeout | TransportFailure::UnknownRemoteOutcome => {
                        mark_unknown_remote_outcome(connection, spec, now)?;
                        return Err(RuntimeError::UnknownRemoteOutcome);
                    }
                    TransportFailure::Unavailable => {
                        mark_confirmed_failure(connection, spec, now)?;
                        return Err(RuntimeError::Transport(TransportFailure::Unavailable));
                    }
                }
            }
        };
        let diagnostic = transport.take_diagnostic();
        let defer_usage_until_raw_persist = transport.defer_usage_until_raw_persist();
        if !defer_usage_until_raw_persist {
            settle_remote_usage(connection, spec, &response.usage, now)?;
        }
        if let Err(error) = transport.before_raw_persist(connection, spec) {
            if plan.diagnostics_enabled {
                record_model_transport_result(
                    connection,
                    spec,
                    ModelTransportResultEvent {
                        transport_started_at: plan.transport_started_at.as_deref(),
                        configured_timeout_ms: transport.diagnostic_timeout_ms(),
                        diagnostic: diagnostic.as_ref(),
                        raw_response_persisted: false,
                        transport_failure: None,
                        persistence_failure_code: Some("RAW_RESPONSE_PERSIST_FAILED"),
                        fallback_created_at: now,
                    },
                );
            }
            mark_raw_persistence_failure(connection, spec, now)?;
            return Err(error);
        }
        if persist_raw_response(connection, spec, &response.raw_response, now).is_err() {
            if plan.diagnostics_enabled {
                record_model_transport_result(
                    connection,
                    spec,
                    ModelTransportResultEvent {
                        transport_started_at: plan.transport_started_at.as_deref(),
                        configured_timeout_ms: transport.diagnostic_timeout_ms(),
                        diagnostic: diagnostic.as_ref(),
                        raw_response_persisted: false,
                        transport_failure: None,
                        persistence_failure_code: Some("RAW_RESPONSE_PERSIST_FAILED"),
                        fallback_created_at: now,
                    },
                );
            }
            mark_raw_persistence_failure(connection, spec, now)?;
            return Err(RuntimeError::RawResponsePersistenceFailed);
        }
        if plan.diagnostics_enabled {
            record_model_transport_result(
                connection,
                spec,
                ModelTransportResultEvent {
                    transport_started_at: plan.transport_started_at.as_deref(),
                    configured_timeout_ms: transport.diagnostic_timeout_ms(),
                    diagnostic: diagnostic.as_ref(),
                    raw_response_persisted: true,
                    transport_failure: None,
                    persistence_failure_code: None,
                    fallback_created_at: now,
                },
            );
        }
        if defer_usage_until_raw_persist {
            let usage = transport.usage_after_raw_persist(
                connection,
                spec,
                &response.raw_response,
                &response.usage,
            )?;
            settle_remote_usage(connection, spec, &usage, now)?;
        }
        finish_parse(connection, spec, &response.raw_response, now)
    }

    /// [`Self::register`] 的预算模式变体：`UNKNOWN_REMOTE_OUTCOME` 的显式重试
    /// 继续沿用 `allow_unknown_hold` 语义。
    pub(crate) fn register_with_budget_mode<T: ModelTransport>(
        connection: &Connection,
        transport: &mut T,
        spec: &ModelRunSpec,
        now: &str,
        allow_unknown_hold: bool,
    ) -> Result<ModelRunStart, RuntimeError> {
        validate_model_run_id(spec)?;
        if let Some(status) = existing_model_status(connection, spec)? {
            if status == "COMPLETED" {
                return Ok(ModelRunStart::Completed(ModelRunOutcome {
                    status,
                    parsed: None,
                    replayed: true,
                }));
            }
            if status == "UNKNOWN_REMOTE_OUTCOME" {
                return Err(RuntimeError::UnknownRemoteOutcome);
            }
            if status == "RUNNING" {
                mark_unknown_remote_outcome(connection, spec, now)?;
                return Err(RuntimeError::UnknownRemoteOutcome);
            }
            if status == "FAILED" {
                return Err(RuntimeError::InvalidTransition(
                    "FAILED".into(),
                    "retry-with-new-attempt".into(),
                ));
            }
        } else {
            enforce_budget(connection, spec, allow_unknown_hold, now)?;
            persist_before_send(connection, spec, now)?;
        }
        mark_sending(connection, spec, now)?;
        if let Err(error) = transport.before_send(connection, spec) {
            mark_confirmed_failure(connection, spec, now)?;
            return Err(error);
        }
        let credential = transport.credential().to_owned();
        let diagnostics_enabled = transport.diagnostics_enabled();
        let transport_started_at = diagnostics_enabled.then(|| diagnostic_utc_now(connection, now));
        if let Some(transport_started_at) = transport_started_at.as_deref() {
            record_model_request_started(
                connection,
                spec,
                transport_started_at,
                transport.diagnostic_timeout_ms(),
            );
        }
        Ok(ModelRunStart::Ready(ModelRunSendPlan {
            credential,
            diagnostics_enabled,
            transport_started_at,
        }))
    }

    fn execute_with_budget_mode<T: ModelTransport>(
        connection: &Connection,
        transport: &mut T,
        spec: &ModelRunSpec,
        now: &str,
        allow_unknown_hold: bool,
    ) -> Result<ModelRunOutcome, RuntimeError> {
        match Self::register_with_budget_mode(
            connection,
            transport,
            spec,
            now,
            allow_unknown_hold,
        )? {
            ModelRunStart::Completed(outcome) => Ok(outcome),
            ModelRunStart::Ready(plan) => {
                let response = Self::send(transport, spec, &plan);
                Self::record(connection, transport, spec, &plan, response, now)
            }
        }
    }

    pub fn retry<T: ModelTransport>(
        connection: &Connection,
        transport: &mut T,
        spec: &ModelRunSpec,
        now: &str,
    ) -> Result<ModelRunOutcome, RuntimeError> {
        validate_model_run_id(spec)?;
        let status = existing_model_status(connection, spec)?;
        let raw: Option<String> = connection
            .query_row(
                "SELECT raw_response FROM model_responses WHERE project_id=(SELECT project_id FROM project_meta LIMIT 1) AND model_run_id=?1",
                [&spec.model_run_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(raw) = raw {
            return finish_parse(connection, spec, &raw, now);
        }
        if status.as_deref() == Some("UNKNOWN_REMOTE_OUTCOME") {
            return Err(RuntimeError::UnknownRemoteOutcome);
        }
        if status.as_deref() == Some("FAILED") {
            return Err(RuntimeError::InvalidTransition(
                "FAILED".into(),
                "retry-with-new-attempt".into(),
            ));
        }
        Self::execute(connection, transport, spec, now)
    }

    pub fn resolve_unknown_terminal(
        connection: &Connection,
        model_run_id: &str,
        action: &str,
        now: &str,
    ) -> Result<(), RuntimeError> {
        if !matches!(action, "MARK_FAILED" | "CANCEL_JOB") {
            return Err(RuntimeError::UnknownRemoteOutcome);
        }
        let status: String = connection
            .query_row(
                "SELECT status FROM model_runs WHERE model_run_id=?1",
                [model_run_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(RuntimeError::JobNotFound)?;
        if status != "UNKNOWN_REMOTE_OUTCOME" {
            return Err(RuntimeError::InvalidTransition(
                status,
                "explicit-unknown-decision".into(),
            ));
        }
        let project_id: String = connection.query_row(
            "SELECT project_id FROM model_runs WHERE model_run_id=?1",
            [model_run_id],
            |row| row.get(0),
        )?;
        let job_status = if action == "CANCEL_JOB" {
            "CANCELLED"
        } else {
            "FAILED"
        };
        resolve_unknown_responsibility(connection, model_run_id, now)?;
        connection.execute(
            "UPDATE model_runs SET status='FAILED', updated_at=?1 WHERE model_run_id=?2",
            libsql_rusqlite::params![now, model_run_id],
        )?;
        connection.execute(
            "UPDATE decisions SET outcome=?1, updated_at=?2 WHERE decision_id=?3",
            libsql_rusqlite::params![action, now, format!("decision:model-run:{model_run_id}")],
        )?;
        connection.execute(
            "UPDATE jobs SET status=?1, updated_at=?2 WHERE project_id=?3 AND job_id=(SELECT job_id FROM model_runs WHERE model_run_id=?4)",
            libsql_rusqlite::params![job_status, now, project_id, model_run_id],
        )?;
        if let Some(job_id) = connection.query_row(
            "SELECT job_id FROM model_runs WHERE model_run_id=?1",
            [model_run_id],
            |row| row.get::<_, Option<String>>(0),
        )? {
            DurableJobService::release_lease(connection, &project_id, &job_id, now)?;
        }
        DurableJobService::reconcile_runtime_projection(connection, &project_id, now)?;
        Ok(())
    }

    pub fn resolve_unknown<T: ModelTransport>(
        connection: &Connection,
        model_run_id: &str,
        action: &str,
        transport: &mut T,
        next_spec: &ModelRunSpec,
        now: &str,
    ) -> Result<ModelRunOutcome, RuntimeError> {
        let status: String = connection
            .query_row(
                "SELECT status FROM model_runs WHERE model_run_id=?1",
                [model_run_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(RuntimeError::JobNotFound)?;
        if status != "UNKNOWN_REMOTE_OUTCOME" {
            return Err(RuntimeError::InvalidTransition(
                status,
                "explicit-unknown-decision".into(),
            ));
        }
        let decision_id = format!("decision:model-run:{model_run_id}");
        match action {
            "RETRY_REMOTE" => {
                validate_model_run_id(next_spec)?;
                if next_spec.model_run_id == model_run_id {
                    return Err(RuntimeError::StableIdRejected);
                }
                let old_budget: String = connection.query_row(
                    "SELECT budget_ref FROM budget_reservations WHERE model_run_id=?1 ORDER BY created_at DESC LIMIT 1",
                    [model_run_id],
                    |row| row.get(0),
                )?;
                if next_spec.budget_id.as_deref().unwrap_or("UNSCOPED") != old_budget {
                    return Err(RuntimeError::BudgetBindingMismatch);
                }
                resolve_unknown_responsibility(connection, model_run_id, now)?;
                if let Some(job_id) = &next_spec.job_id {
                    let project_id: String = connection.query_row(
                        "SELECT project_id FROM project_meta LIMIT 1",
                        [],
                        |row| row.get(0),
                    )?;
                    DurableJobService::transition_for_worker(
                        connection,
                        &project_id,
                        job_id,
                        "RUNNING",
                        "runtime-worker",
                        now,
                    )?;
                    connection.execute(
                        "UPDATE jobs SET error_code=NULL WHERE project_id=?1 AND job_id=?2",
                        libsql_rusqlite::params![project_id, job_id],
                    )?;
                }
                let result =
                    Self::execute_with_budget_mode(connection, transport, next_spec, now, true);
                let decision_outcome = if matches!(&result, Err(RuntimeError::BudgetHardLimit)) {
                    "BUDGET_BLOCKED"
                } else {
                    "RETRY_REMOTE"
                };
                connection.execute(
                    "UPDATE decisions SET outcome=?1, updated_at=?2 WHERE decision_id=?3 AND outcome IN ('OPEN','PENDING')",
                    libsql_rusqlite::params![decision_outcome, now, decision_id],
                )?;
                result
            }
            "MARK_FAILED" | "CANCEL_JOB" => {
                Self::resolve_unknown_terminal(connection, model_run_id, action, now)?;
                Ok(ModelRunOutcome {
                    status: "FAILED".into(),
                    parsed: None,
                    replayed: false,
                })
            }
            _ => Err(RuntimeError::UnknownRemoteOutcome),
        }
    }
}

/// ADR-033：阶段 C 拿不到写入权时，付费回复先落到项目目录下的暂存子目录。
pub const PENDING_MODEL_RESPONSES_DIR: &str = "pending-model-responses";

/// 暂存文件的载荷。只保存回放恢复所需的最小事实：模型运行、原始回复、
/// 用量与价格快照；其余字段以项目数据库为准。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingModelResponse {
    pub model_run_id: String,
    pub raw_response: String,
    pub usage: TransportUsage,
    #[serde(default)]
    pub cost_snapshot: Option<ModelCostSnapshot>,
    pub staged_at: String,
}

impl DurableModelRunner {
    pub fn pending_response_dir(project_dir: &Path) -> PathBuf {
        project_dir.join(PENDING_MODEL_RESPONSES_DIR)
    }

    pub fn pending_response_path(project_dir: &Path, model_run_id: &str) -> PathBuf {
        Self::pending_response_dir(project_dir).join(format!("{model_run_id}.json"))
    }

    /// 阶段 C 的兜底：把原始回复写入项目目录并 fsync，随后才能安全地重试落库。
    pub fn stage_pending_response(
        project_dir: &Path,
        spec: &ModelRunSpec,
        response: &TransportResponse,
        now: &str,
    ) -> Result<PathBuf, RuntimeError> {
        let directory = Self::pending_response_dir(project_dir);
        std::fs::create_dir_all(&directory)?;
        let pending = PendingModelResponse {
            model_run_id: spec.model_run_id.clone(),
            raw_response: response.raw_response.clone(),
            usage: response.usage.clone(),
            cost_snapshot: spec.cost_snapshot.clone(),
            staged_at: now.to_string(),
        };
        let path = Self::pending_response_path(project_dir, &spec.model_run_id);
        let temporary = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut file = std::fs::File::create(&temporary)?;
            file.write_all(&serde_json::to_vec(&pending)?)?;
            file.sync_all()?;
        }
        std::fs::rename(&temporary, &path)?;
        if let Ok(directory) = std::fs::File::open(&directory) {
            let _ = directory.sync_all();
        }
        Ok(path)
    }

    pub fn read_pending_response(
        project_dir: &Path,
        model_run_id: &str,
    ) -> Result<Option<PendingModelResponse>, RuntimeError> {
        match std::fs::read(Self::pending_response_path(project_dir, model_run_id)) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub fn discard_pending_response(
        project_dir: &Path,
        model_run_id: &str,
    ) -> Result<(), RuntimeError> {
        match std::fs::remove_file(Self::pending_response_path(project_dir, model_run_id)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// 补做阶段 C：持久化原始回复、结算用量并解析。`model_usage` 的幂等
    /// 插入保证费用只结算一次。
    pub fn record_pending_response(
        connection: &Connection,
        pending: &PendingModelResponse,
        now: &str,
    ) -> Result<ModelRunOutcome, RuntimeError> {
        #[allow(clippy::type_complexity)]
        let row: Option<(
            String,
            Option<String>,
            Option<String>,
            String,
            String,
            String,
            String,
            Option<String>,
            Option<String>,
            i64,
            i64,
            i64,
            String,
        )> = connection
            .query_row(
                "SELECT project_id, job_id, step_id, provider, model, idempotency_key, capability, prompt_ref, context_manifest_ref, predicted_cost_cents, attempt_no, repair_round, status \
                 FROM model_runs WHERE model_run_id=?1",
                [&pending.model_run_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                    ))
                },
            )
            .optional()?;
        let Some((
            project_id,
            job_id,
            step_id,
            provider,
            model,
            idempotency_key,
            capability,
            prompt_ref,
            context_manifest_ref,
            predicted_cost_cents,
            attempt_no,
            repair_round,
            status,
        )) = row
        else {
            return Err(RuntimeError::JobNotFound);
        };
        // 已完成的运行不再改写；暂存文件由导入循环清理。
        if status == "COMPLETED" {
            return Ok(ModelRunOutcome {
                status,
                parsed: None,
                replayed: true,
            });
        }
        if status != "RUNNING" {
            return Err(RuntimeError::InvalidTransition(
                status,
                "pending-response-import".into(),
            ));
        }
        let budget_ref: Option<String> = connection
            .query_row(
                "SELECT budget_ref FROM budget_reservations WHERE project_id=?1 AND model_run_id=?2 ORDER BY created_at DESC LIMIT 1",
                libsql_rusqlite::params![project_id, pending.model_run_id],
                |row| row.get(0),
            )
            .optional()?;
        let spec = ModelRunSpec {
            model_run_id: pending.model_run_id.clone(),
            job_id,
            step_id,
            provider,
            model,
            idempotency_key,
            capability,
            prompt_ref,
            context_manifest_ref,
            budget_id: budget_ref.filter(|budget| budget != "UNSCOPED"),
            predicted_cost_cents,
            cost_snapshot: pending.cost_snapshot.clone(),
            attempt_no,
            repair_round,
        };
        match Self::persisted_raw_response(connection, &spec.model_run_id)? {
            Some(existing) if existing != pending.raw_response => {
                return Err(RuntimeError::RawResponsePersistenceFailed);
            }
            Some(_) => {}
            None => persist_raw_response(connection, &spec, &pending.raw_response, now)?,
        }
        settle_remote_usage(connection, &spec, &pending.usage, now)?;
        finish_parse(connection, &spec, &pending.raw_response, now)
    }

    /// 同会话重试（A-05）：阶段 C 已把付费回复暂存到项目目录但还没落库时，
    /// 重试同一 `model_run_id` 先把暂存回复补做落库，而不是把运行判成
    /// `UNKNOWN_REMOTE_OUTCOME`。没有暂存文件或运行已不在 `RUNNING` 时返回
    /// `None`，由既有 `register` 流程处理。
    pub fn complete_staged_response(
        connection: &Connection,
        project_dir: &Path,
        spec: &ModelRunSpec,
        now: &str,
    ) -> Result<Option<ModelRunOutcome>, RuntimeError> {
        let Some(pending) = Self::read_pending_response(project_dir, &spec.model_run_id)? else {
            return Ok(None);
        };
        if pending.model_run_id != spec.model_run_id {
            return Err(RuntimeError::StableIdRejected);
        }
        match Self::record_pending_response(connection, &pending, now) {
            Ok(outcome) => {
                if let Err(error) =
                    Self::discard_pending_response(project_dir, &spec.model_run_id)
                {
                    eprintln!(
                        "PENDING_MODEL_RESPONSE_DISCARD_FAILED:{}:{error}",
                        spec.model_run_id
                    );
                }
                Ok(Some(ModelRunOutcome {
                    status: outcome.status,
                    parsed: None,
                    replayed: true,
                }))
            }
            Err(RuntimeError::InvalidTransition(_, _)) => {
                // The run is no longer RUNNING; this staged reply cannot be
                // applied any more, so do not leave it behind (A-06).
                let _ = Self::discard_pending_response(project_dir, &spec.model_run_id);
                Ok(None)
            }
            Err(error) => {
                // Parsing a malformed reply marks the run FAILED; the staged
                // file can no longer be replayed and must not linger.
                let status: Option<String> = connection
                    .query_row(
                        "SELECT status FROM model_runs WHERE model_run_id=?1",
                        [&spec.model_run_id],
                        |row| row.get(0),
                    )
                    .optional()?;
                if status.as_deref() != Some("RUNNING") {
                    let _ =
                        Self::discard_pending_response(project_dir, &spec.model_run_id);
                }
                Err(error)
            }
        }
    }

    /// 重启恢复：`RUNNING` 且有暂存回复 → 先导入再进入既有恢复流程；
    /// 已落库的残留暂存文件直接清理。没有暂存文件的运行仍转
    /// `UNKNOWN_REMOTE_OUTCOME`（由 [`DurableJobService::recover_after_restart`]
    /// 负责）。
    pub fn import_pending_responses(
        connection: &Connection,
        project_dir: &Path,
        project_id: &str,
        now: &str,
    ) -> Result<usize, RuntimeError> {
        let directory = Self::pending_response_dir(project_dir);
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error.into()),
        };
        let mut imported = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            let pending: PendingModelResponse = match std::fs::read(&path)
                .map_err(RuntimeError::from)
                .and_then(|bytes| serde_json::from_slice(&bytes).map_err(RuntimeError::from))
            {
                Ok(pending) => pending,
                Err(error) => {
                    eprintln!("PENDING_MODEL_RESPONSE_INVALID:{}:{error}", path.display());
                    continue;
                }
            };
            let owned_by_project: Option<String> = connection
                .query_row(
                    "SELECT project_id FROM model_runs WHERE model_run_id=?1",
                    [&pending.model_run_id],
                    |row| row.get(0),
                )
                .optional()?;
            if owned_by_project.as_deref() != Some(project_id) {
                continue;
            }
            match Self::record_pending_response(connection, &pending, now) {
                Ok(_) => {
                    if let Err(error) = Self::discard_pending_response(project_dir, &pending.model_run_id) {
                        eprintln!(
                            "PENDING_MODEL_RESPONSE_DISCARD_FAILED:{}:{error}",
                            pending.model_run_id
                        );
                    }
                    imported += 1;
                }
                Err(RuntimeError::InvalidTransition(status, _)) => {
                    // 运行已不在 RUNNING：暂存回复不可能再被结算，清理残留
                    // 避免每次启动重复告警与文件堆积（A-06）。
                    match Self::discard_pending_response(project_dir, &pending.model_run_id) {
                        Ok(()) => eprintln!(
                            "PENDING_MODEL_RESPONSE_STALE_DISCARDED:{}:{status}",
                            pending.model_run_id
                        ),
                        Err(error) => eprintln!(
                            "PENDING_MODEL_RESPONSE_DISCARD_FAILED:{}:{error}",
                            pending.model_run_id
                        ),
                    }
                }
                Err(error) => {
                    eprintln!(
                        "PENDING_MODEL_RESPONSE_IMPORT_FAILED:{}:{error}",
                        pending.model_run_id
                    );
                }
            }
        }
        Ok(imported)
    }
}

fn resolve_unknown_responsibility(
    connection: &Connection,
    model_run_id: &str,
    now: &str,
) -> Result<(), RuntimeError> {
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    let reserved_cents: Option<i64> = connection
        .query_row(
            "SELECT reserved_cents FROM budget_reservations WHERE project_id=?1 AND model_run_id=?2 AND status='OVER_LIMIT'",
            libsql_rusqlite::params![project_id, model_run_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(reserved_cents) = reserved_cents else {
        return Ok(());
    };
    connection.execute(
        "UPDATE budget_reservations SET status='SETTLED', settled_cents=reserved_cents, settled_at=?1 WHERE project_id=?2 AND model_run_id=?3 AND status='OVER_LIMIT'",
        libsql_rusqlite::params![now, project_id, model_run_id],
    )?;
    connection.execute(
        "INSERT INTO project_runtime_state(project_id, total_cost_cents, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(project_id) DO UPDATE SET total_cost_cents=project_runtime_state.total_cost_cents + excluded.total_cost_cents, updated_at=excluded.updated_at",
        libsql_rusqlite::params![project_id, reserved_cents, now],
    )?;
    connection.execute(
        "INSERT OR IGNORE INTO production_events(event_id, project_id, event_type, payload_json, created_at) VALUES (?1, ?2, 'UNKNOWN_COST_SETTLED_ESTIMATE', ?3, ?4)",
        libsql_rusqlite::params![format!("event:unknown-settled:{model_run_id}"), project_id, serde_json::json!({"modelRunId":model_run_id,"settledCents":reserved_cents,"costStatus":"ESTIMATED"}).to_string(), now],
    )?;
    Ok(())
}

fn validate_model_run_id(spec: &ModelRunSpec) -> Result<(), RuntimeError> {
    validate_stable_id(&spec.model_run_id, StableIdKind::ModelRun)
        .map_err(|_| RuntimeError::StableIdRejected)
}

fn existing_model_status(
    connection: &Connection,
    spec: &ModelRunSpec,
) -> Result<Option<String>, RuntimeError> {
    Ok(connection
        .query_row(
            "SELECT status FROM model_runs WHERE project_id=(SELECT project_id FROM project_meta LIMIT 1) AND (model_run_id=?1 OR idempotency_key=?2)",
            [&spec.model_run_id, &spec.idempotency_key],
            |row| row.get(0),
        )
        .optional()?)
}

/// Model runs a chapter budget has used: the larger of the runs of the
/// chapter's jobs and the runs that reserved against the budget. The runtime
/// budget, the commit gate and the production projection all count with it.
pub fn chapter_model_runs_used(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    budget_id: &str,
) -> Result<i64, libsql_rusqlite::Error> {
    let runs: i64 = connection.query_row(
        "SELECT COUNT(*) FROM model_runs AS model_run JOIN jobs ON jobs.job_id=model_run.job_id WHERE model_run.project_id=?1 AND jobs.chapter_id=?2",
        libsql_rusqlite::params![project_id, chapter_id],
        |row| row.get(0),
    )?;
    let reserved: i64 = connection.query_row(
        "SELECT COUNT(DISTINCT model_run_id) FROM budget_reservations WHERE project_id=?1 AND budget_ref=?2 AND status IN ('RESERVED','SETTLED','OVER_LIMIT')",
        libsql_rusqlite::params![project_id, budget_id],
        |row| row.get(0),
    )?;
    Ok(runs.max(reserved))
}

fn enforce_budget(
    connection: &Connection,
    spec: &ModelRunSpec,
    allow_unknown_hold: bool,
    now: &str,
) -> Result<(), RuntimeError> {
    let Some(budget_id) = &spec.budget_id else {
        if spec.cost_snapshot.is_some() {
            return Err(RuntimeError::BudgetBindingMismatch);
        }
        return Ok(());
    };
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    let budget_row: Option<(String, i64, i64, i64)> = connection
        .query_row(
            "SELECT chapter_id, hard_max_model_runs, soft_max_model_runs, cost_budget_cents FROM chapter_production_budgets WHERE project_id=?1 AND budget_id=?2",
            libsql_rusqlite::params![project_id, budget_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    if budget_row.is_none() && !budget_id.starts_with("budget:project:") {
        return Err(RuntimeError::BudgetHardLimit);
    }
    let (chapter_id, hard_max, soft_max, legacy_cost_budget) = budget_row
        .map(|(chapter_id, hard_max, soft_max, cost_budget)| {
            (Some(chapter_id), hard_max, soft_max, cost_budget)
        })
        .unwrap_or((None, 0, 0, 0));
    let (chapter_cost_budget, monthly_cost_budget) = if spec.cost_snapshot.is_some() {
        (
            if chapter_id.is_some() {
                project_budget_cents(connection, &project_id, "chapterBudget")?
            } else {
                None
            },
            project_budget_cents(connection, &project_id, "monthlyBudget")?,
        )
    } else {
        ((legacy_cost_budget > 0).then_some(legacy_cost_budget), None)
    };
    if spec.cost_snapshot.as_ref().is_some_and(|snapshot| {
        snapshot.price_status != "PRICED"
            && (chapter_cost_budget.is_some() || monthly_cost_budget.is_some())
    }) {
        record_budget_decision(
            connection,
            budget_id,
            "MODEL_PRICE_REQUIRED",
            "REPLAN_REQUIRED",
            "请先填写该模型价格",
        )?;
        mark_budget_blocked(connection, spec, now)?;
        return Err(RuntimeError::ModelPriceRequired);
    }
    let over_limit: i64 = connection.query_row(
        "SELECT COUNT(*) FROM budget_reservations WHERE project_id=(SELECT project_id FROM project_meta LIMIT 1) AND budget_ref=?1 AND status='OVER_LIMIT'",
        [budget_id],
        |row| row.get(0),
    )?;
    if over_limit > 0 && !allow_unknown_hold {
        record_budget_decision(
            connection,
            budget_id,
            "BUDGET_REPLAN",
            "REPLAN_REQUIRED",
            "held reservation requires explicit decision",
        )?;
        mark_budget_blocked(connection, spec, now)?;
        return Err(RuntimeError::BudgetHardLimit);
    }
    let used = match &chapter_id {
        Some(chapter_id) => chapter_model_runs_used(connection, &project_id, chapter_id, budget_id)?,
        None => connection.query_row(
            "SELECT COUNT(DISTINCT model_run_id) FROM budget_reservations WHERE project_id=?1 AND budget_ref=?2 AND status IN ('RESERVED','SETTLED','OVER_LIMIT')",
            libsql_rusqlite::params![project_id, budget_id],
            |row| row.get(0),
        )?,
    };
    let active_reserved_cost: i64 = connection.query_row(
        "SELECT COALESCE(SUM(reserved_cents), 0) FROM budget_reservations WHERE project_id=?1 AND budget_ref=?2 AND status IN ('RESERVED','OVER_LIMIT')",
        libsql_rusqlite::params![project_id, budget_id],
        |row| row.get(0),
    )?;
    let actual_spent: i64 = connection.query_row(
        "SELECT COALESCE(SUM(cost_cents), 0) FROM model_cost_ledger WHERE project_id=?1 AND budget_id=?2 AND cost_type='ACTUAL'",
        libsql_rusqlite::params![project_id, budget_id],
        |row| row.get(0),
    )?;
    let estimated_unknown_spent: i64 = connection.query_row(
        "SELECT COALESCE(SUM(reservation.settled_cents), 0) FROM budget_reservations AS reservation LEFT JOIN model_usage AS usage ON usage.project_id=reservation.project_id AND usage.model_run_id=reservation.model_run_id WHERE reservation.project_id=?1 AND reservation.budget_ref=?2 AND reservation.status='SETTLED' AND usage.model_run_id IS NULL",
        libsql_rusqlite::params![project_id, budget_id],
        |row| row.get(0),
    )?;
    let actual_spent = actual_spent + estimated_unknown_spent;
    let next_runs = 1_i64;
    if hard_max > 0 && used + next_runs > hard_max {
        record_budget_decision(
            connection,
            budget_id,
            if allow_unknown_hold {
                "BUDGET_BLOCKED"
            } else {
                "BUDGET_REPLAN"
            },
            "REPLAN_REQUIRED",
            "hard model-run limit reached",
        )?;
        mark_budget_blocked(connection, spec, now)?;
        return Err(RuntimeError::BudgetHardLimit);
    }
    if chapter_cost_budget.is_some_and(|cost_budget| {
        actual_spent + active_reserved_cost + spec.predicted_cost_cents > cost_budget
    }) {
        record_budget_decision(
            connection,
            budget_id,
            if allow_unknown_hold {
                "BUDGET_BLOCKED"
            } else {
                "BUDGET_REPLAN"
            },
            "REPLAN_REQUIRED",
            "hard cost limit reached",
        )?;
        mark_budget_blocked(connection, spec, now)?;
        return Err(RuntimeError::BudgetHardLimit);
    }
    if soft_max > 0 && used + next_runs >= soft_max {
        record_budget_decision(
            connection,
            budget_id,
            "BUDGET_PRESSURE",
            "OPEN",
            "soft model-run limit reached",
        )?;
        let project_id: String =
            connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
                row.get(0)
            })?;
        connection.execute(
            "INSERT INTO project_runtime_state(project_id, run_state, block_reason, updated_at) VALUES (?1, 'ACTIVE', 'BUDGET_PRESSURE', datetime('now')) ON CONFLICT(project_id) DO UPDATE SET block_reason='BUDGET_PRESSURE', updated_at=excluded.updated_at",
            [project_id],
        )?;
    }
    if let Some(monthly_budget) = monthly_cost_budget {
        let (month_spent, month_reserved) = monthly_cost_totals(connection, &project_id, now)?;
        if month_spent + month_reserved + spec.predicted_cost_cents > monthly_budget {
            record_budget_decision(
                connection,
                budget_id,
                "MONTHLY_BUDGET_BLOCKED",
                "REPLAN_REQUIRED",
                "hard monthly cost limit reached",
            )?;
            mark_budget_blocked(connection, spec, now)?;
            return Err(RuntimeError::BudgetHardLimit);
        }
    }
    Ok(())
}

pub(crate) fn exhausted_monthly_budget(
    connection: &Connection,
    project_id: &str,
    now: &str,
) -> Result<Option<(i64, i64)>, RuntimeError> {
    let Some(limit) = project_budget_cents(connection, project_id, "monthlyBudget")? else {
        return Ok(None);
    };
    let (spent, reserved) = monthly_cost_totals(connection, project_id, now)?;
    let used = spent + reserved;
    Ok((used >= limit).then_some((used, limit)))
}

fn project_budget_cents(
    connection: &Connection,
    project_id: &str,
    setting_key: &str,
) -> Result<Option<i64>, RuntimeError> {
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
    let value: Value = serde_json::from_str(&raw)?;
    if value.is_null() {
        return Ok(None);
    }
    let amount = value
        .as_f64()
        .filter(|amount| amount.is_finite() && *amount >= 0.0)
        .ok_or(RuntimeError::BudgetHardLimit)?;
    Ok(Some((amount * 100.0).ceil() as i64))
}

fn monthly_cost_totals(
    connection: &Connection,
    project_id: &str,
    now: &str,
) -> Result<(i64, i64), RuntimeError> {
    let actual: i64 = connection.query_row(
        "SELECT COALESCE(SUM(cost_cents),0) FROM model_cost_ledger WHERE project_id=?1 AND cost_type='ACTUAL' AND strftime('%Y-%m',datetime(created_at,'localtime'))=strftime('%Y-%m',datetime(?2,'localtime'))",
        libsql_rusqlite::params![project_id, now],
        |row| row.get(0),
    )?;
    let unresolved_settled: i64 = connection.query_row(
        "SELECT COALESCE(SUM(reservation.settled_cents),0) FROM budget_reservations reservation LEFT JOIN model_usage usage ON usage.project_id=reservation.project_id AND usage.model_run_id=reservation.model_run_id WHERE reservation.project_id=?1 AND reservation.status='SETTLED' AND usage.model_run_id IS NULL AND strftime('%Y-%m',datetime(reservation.created_at,'localtime'))=strftime('%Y-%m',datetime(?2,'localtime'))",
        libsql_rusqlite::params![project_id, now],
        |row| row.get(0),
    )?;
    let active_reserved: i64 = connection.query_row(
        "SELECT COALESCE(SUM(reserved_cents),0) FROM budget_reservations WHERE project_id=?1 AND status IN ('RESERVED','OVER_LIMIT') AND strftime('%Y-%m',datetime(created_at,'localtime'))=strftime('%Y-%m',datetime(?2,'localtime'))",
        libsql_rusqlite::params![project_id, now],
        |row| row.get(0),
    )?;
    Ok((actual + unresolved_settled, active_reserved))
}

fn record_budget_decision(
    connection: &Connection,
    budget_id: &str,
    decision_type: &str,
    outcome: &str,
    reason: &str,
) -> Result<(), RuntimeError> {
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    connection.execute(
        "INSERT INTO decisions(decision_id, project_id, decision_type, outcome, reason, payload_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, datetime('now'), datetime('now')) ON CONFLICT(decision_id) DO NOTHING",
        libsql_rusqlite::params![format!("decision:budget:{budget_id}:{decision_type}"), project_id, decision_type, outcome, reason, serde_json::json!({"budgetId":budget_id}).to_string()],
    )?;
    Ok(())
}

fn mark_budget_blocked(
    connection: &Connection,
    spec: &ModelRunSpec,
    now: &str,
) -> Result<(), RuntimeError> {
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    connection.execute(
        "INSERT INTO project_runtime_state(project_id, run_state, block_reason, updated_at) VALUES (?1, 'WAITING_BUDGET', 'BUDGET_BLOCKED', datetime('now')) ON CONFLICT(project_id) DO UPDATE SET run_state='WAITING_BUDGET', block_reason='BUDGET_BLOCKED', updated_at=excluded.updated_at",
        [&project_id],
    )?;
    if let Some(job_id) = &spec.job_id {
        connection.execute(
            "UPDATE jobs SET status='WAITING_BUDGET', error_code='BUDGET_BLOCKED', updated_at=datetime('now') WHERE project_id=?1 AND job_id=?2 AND status NOT IN ('COMPLETED','CANCELLED')",
            libsql_rusqlite::params![project_id, job_id],
        )?;
        DurableJobService::release_lease(connection, &project_id, job_id, now)?;
    }
    Ok(())
}

fn persist_before_send(
    connection: &Connection,
    spec: &ModelRunSpec,
    now: &str,
) -> Result<(), RuntimeError> {
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    let step_id = match spec.step_id.as_ref().filter(|step_id| {
        connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM job_steps WHERE project_id=?1 AND job_step_id=?2)",
                [&project_id, step_id],
                |row| row.get(0),
            )
            .unwrap_or(false)
    }) {
        Some(step_id) => Some(step_id.clone()),
        // G5: a call made with no explicit step runs in the job's current
        // stage; recording that step makes every model run traceable to it.
        None => spec.job_id.as_ref().and_then(|job_id| {
            connection
                .query_row(
                    "SELECT s.job_step_id FROM job_steps s JOIN jobs j ON j.project_id=s.project_id AND j.job_id=s.job_id \
                     WHERE s.project_id=?1 AND s.job_id=?2 AND s.step_type=j.current_stage LIMIT 1",
                    [&project_id, job_id],
                    |row| row.get(0),
                )
                .optional()
                .ok()
                .flatten()
        }),
    };
    connection.execute(
            "INSERT INTO model_runs(model_run_id, project_id, step_id, job_id, prompt_ref, context_manifest_ref, provider, model, idempotency_key, capability, attempt_no, repair_round, predicted_cost_cents, reserved_cost_cents, budget_reservation_id, status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13, ?14, 'PREPARED', ?15, ?15)",
            libsql_rusqlite::params![spec.model_run_id, project_id, step_id, spec.job_id, spec.prompt_ref, spec.context_manifest_ref, spec.provider, spec.model, spec.idempotency_key, spec.capability, spec.attempt_no, spec.repair_round, spec.predicted_cost_cents, format!("reservation:{}", spec.model_run_id), now],
        )?;
    connection.execute(
            "INSERT INTO budget_reservations(reservation_id, project_id, model_run_id, budget_ref, reserved_cents, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'RESERVED', ?6)",
            libsql_rusqlite::params![format!("reservation:{}", spec.model_run_id), project_id, spec.model_run_id, spec.budget_id.as_deref().unwrap_or("UNSCOPED"), spec.predicted_cost_cents, now],
        )?;
    if let Some(snapshot) = &spec.cost_snapshot {
        let mut budget_settings = serde_json::Map::from_iter([
            ("monthlyBudget".into(), Value::Null),
            ("chapterBudget".into(), Value::Null),
        ]);
        let mut statement = connection.prepare(
            "SELECT setting_key,setting_value FROM project_settings WHERE project_id=?1 AND setting_key IN ('chapterBudget','monthlyBudget') ORDER BY setting_key",
        )?;
        let rows = statement.query_map([&project_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (key, value) = row?;
            budget_settings.insert(key, serde_json::from_str(&value).unwrap_or(Value::Null));
        }
        drop(statement);
        connection.execute(
                "INSERT INTO production_events(event_id,project_id,job_id,event_type,payload_json,created_at) VALUES (?1,?2,?3,'MODEL_COST_SNAPSHOT_RECORDED',?4,?5)",
                libsql_rusqlite::params![
                    format!("event:cost-snapshot:{}", spec.model_run_id),
                    project_id,
                    spec.job_id,
                    json!({
                        "modelRunId":spec.model_run_id,
                        "budgetId":spec.budget_id,
                        "predictedCostCents":spec.predicted_cost_cents,
                        "reservedCents":spec.predicted_cost_cents,
                        "budgetSettings":Value::Object(budget_settings),
                        "costSnapshot":snapshot
                    }).to_string(),
                    now
                ],
            )?;
    }
    Ok(())
}

fn mark_sending(
    connection: &Connection,
    spec: &ModelRunSpec,
    now: &str,
) -> Result<(), RuntimeError> {
    connection.execute(
        "UPDATE model_runs SET status='RUNNING', updated_at=?1 WHERE project_id=(SELECT project_id FROM project_meta LIMIT 1) AND model_run_id=?2 AND status='PREPARED'",
        libsql_rusqlite::params![now, spec.model_run_id],
    )?;
    Ok(())
}

fn mark_confirmed_failure(
    connection: &Connection,
    spec: &ModelRunSpec,
    now: &str,
) -> Result<(), RuntimeError> {
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    connection.execute(
        "UPDATE model_runs SET status='FAILED', updated_at=?1 WHERE project_id=?2 AND model_run_id=?3",
        libsql_rusqlite::params![now, project_id, spec.model_run_id],
    )?;
    connection.execute(
        "UPDATE budget_reservations SET status='RELEASED', settled_cents=0, settled_at=?1 WHERE project_id=?2 AND model_run_id=?3 AND status='RESERVED'",
        libsql_rusqlite::params![now, project_id, spec.model_run_id],
    )?;
    if let Some(job_id) = &spec.job_id {
        connection.execute(
            "UPDATE jobs SET status='FAILED', error_code='MODEL_TRANSPORT_FAILED', updated_at=?1 WHERE project_id=?2 AND job_id=?3 AND status NOT IN ('COMPLETED','CANCELLED')",
            libsql_rusqlite::params![now, project_id, job_id],
        )?;
        DurableJobService::release_lease(connection, &project_id, job_id, now)?;
    }
    DurableJobService::reconcile_runtime_projection(connection, &project_id, now)?;
    Ok(())
}

fn diagnostic_utc_now(connection: &Connection, fallback: &str) -> String {
    connection
        .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
            row.get(0)
        })
        .unwrap_or_else(|_| fallback.to_string())
}

/// P2: the skills a model run's input carried (`craftGuidance`), recorded
/// with the run so each step's choice of skills can be read back.
pub fn record_model_craft_skills(
    connection: &Connection,
    spec: &ModelRunSpec,
    stage: &str,
    skill_ids: &[String],
    now: &str,
) -> Result<(), RuntimeError> {
    connection.execute(
        "INSERT OR IGNORE INTO production_events(event_id, project_id, job_id, event_type, payload_json, created_at) SELECT ?1, project_id, ?2, 'MODEL_CRAFT_SKILLS', ?3, ?4 FROM model_runs WHERE model_run_id=?5",
        libsql_rusqlite::params![
            format!("event:craft-skills:{}", spec.model_run_id),
            spec.job_id,
            serde_json::json!({"modelRunId":spec.model_run_id,"capability":spec.capability,"stage":stage,"skillIds":skill_ids}).to_string(),
            now,
            spec.model_run_id
        ],
    )?;
    Ok(())
}

fn record_model_request_started(
    connection: &Connection,
    spec: &ModelRunSpec,
    transport_started_at: &str,
    timeout_ms: Option<u64>,
) {
    let payload = json!({
        "modelRunId": spec.model_run_id,
        "jobId": spec.job_id,
        "provider": spec.provider,
        "model": spec.model,
        "capability": spec.capability,
        "attempt": spec.attempt_no,
        "configuredTimeoutMs": timeout_ms,
        "transportStartedAt": transport_started_at,
    });
    persist_model_diagnostic_event(
        connection,
        spec,
        &format!(
            "event:model-request-started:{}:{}",
            spec.model_run_id, spec.attempt_no
        ),
        "MODEL_REQUEST_STARTED",
        &payload,
        transport_started_at,
    );
}

struct ModelTransportResultEvent<'a> {
    transport_started_at: Option<&'a str>,
    configured_timeout_ms: Option<u64>,
    diagnostic: Option<&'a ModelTransportDiagnostic>,
    raw_response_persisted: bool,
    transport_failure: Option<&'a str>,
    persistence_failure_code: Option<&'a str>,
    fallback_created_at: &'a str,
}

fn record_model_transport_result(
    connection: &Connection,
    spec: &ModelRunSpec,
    event: ModelTransportResultEvent<'_>,
) {
    let diagnostic = event
        .diagnostic
        .cloned()
        .unwrap_or_else(|| ModelTransportDiagnostic {
            provider_send_started_at_unix_ms: None,
            elapsed_ms: None,
            timeout_ms: None,
            client_timeout_ms: None,
            phase: "unreported".into(),
            provider_error_code: None,
            http_status: None,
            response_read: "not_reported".into(),
            response_bytes: None,
            provider_request_id: None,
        });
    let created_at = diagnostic_utc_now(connection, event.fallback_created_at);
    let payload = json!({
        "modelRunId": spec.model_run_id,
        "jobId": spec.job_id,
        "provider": spec.provider,
        "model": spec.model,
        "capability": spec.capability,
        "attempt": spec.attempt_no,
        "transportStartedAt": event.transport_started_at,
        "diagnostic": {
            "providerSendStartedAtUnixMs": diagnostic.provider_send_started_at_unix_ms,
            "elapsedMs": diagnostic.elapsed_ms,
            "timeoutMs": diagnostic.timeout_ms.or(event.configured_timeout_ms),
            "httpClientTimeoutMs": diagnostic.client_timeout_ms,
            "phase": diagnostic.phase,
            "providerErrorCode": diagnostic.provider_error_code,
            "httpStatus": diagnostic.http_status,
            "responseRead": diagnostic.response_read,
            "responseBytes": diagnostic.response_bytes,
            "providerRequestId": diagnostic.provider_request_id,
            "rawResponsePersisted": event.raw_response_persisted,
            "transportFailure": event.transport_failure,
            "persistenceFailureCode": event.persistence_failure_code,
        }
    });
    persist_model_diagnostic_event(
        connection,
        spec,
        &format!(
            "event:model-transport-result:{}:{}",
            spec.model_run_id, spec.attempt_no
        ),
        "MODEL_TRANSPORT_RESULT",
        &payload,
        &created_at,
    );
}

pub(crate) fn persist_model_diagnostic_event(
    connection: &Connection,
    spec: &ModelRunSpec,
    event_id: &str,
    event_type: &str,
    payload: &Value,
    created_at: &str,
) {
    let project_id =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get::<_, String>(0)
        });
    let Ok(project_id) = project_id else {
        eprintln!(
            "P01_DIAGNOSTIC_PERSIST_FAILED event_type={} model_run_id={}",
            event_type, spec.model_run_id
        );
        return;
    };
    let payload = match serde_json::to_string(payload) {
        Ok(payload) => payload,
        Err(_) => {
            eprintln!(
                "P01_DIAGNOSTIC_PERSIST_FAILED event_type={} model_run_id={}",
                event_type, spec.model_run_id
            );
            return;
        }
    };
    if connection
        .execute(
            "INSERT OR IGNORE INTO production_events(event_id, project_id, job_id, event_type, payload_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            libsql_rusqlite::params![
                event_id,
                project_id,
                spec.job_id,
                event_type,
                payload,
                created_at,
            ],
        )
        .is_err()
    {
        eprintln!(
            "P01_DIAGNOSTIC_PERSIST_FAILED event_type={} model_run_id={}",
            event_type, spec.model_run_id
        );
    }
}

/// Author explicitly identifies a stopped, standalone chapter-planning request.
pub fn confirm_interrupted_chapter_plan(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    model_run_id: &str,
    now: &str,
) -> Result<(), RuntimeError> {
    let changed = connection.execute(
        "UPDATE model_runs SET status='UNKNOWN_REMOTE_OUTCOME', updated_at=?1
         WHERE project_id=?2 AND model_run_id=?3 AND job_id IS NULL AND capability='PLAN_CHAPTER_CRAFT' AND status='RUNNING'
         AND NOT EXISTS (SELECT 1 FROM model_responses r WHERE r.project_id=?2 AND r.model_run_id=?3)
         AND EXISTS (SELECT 1 FROM artifacts a WHERE a.project_id=?2 AND a.artifact_id=model_runs.context_manifest_ref
             AND a.artifact_type='ContextManifest' AND json_extract(a.scope_key,'$.chapterId')=?4)",
        libsql_rusqlite::params![now, project_id, model_run_id, chapter_id],
    )?;
    if changed != 1 {
        return Err(RuntimeError::UnknownRemoteOutcome);
    }
    connection.execute(
        "UPDATE budget_reservations SET status='OVER_LIMIT',settled_at=?1 WHERE project_id=?2 AND model_run_id=?3 AND status='RESERVED'",
        libsql_rusqlite::params![now, project_id, model_run_id],
    )?;
    connection.execute(
        "INSERT INTO decisions(decision_id,project_id,decision_type,outcome,reason,source_ref,payload_json,created_at,updated_at) VALUES (?1,?2,'UNKNOWN_REMOTE_OUTCOME','OPEN','author confirmed interrupted chapter plan',?3,?4,?5,?5)",
        libsql_rusqlite::params![format!("decision:model-run:{model_run_id}"),project_id,model_run_id,serde_json::json!({"category":"章纲","title":"章纲生成结果待确认","allowedActions":["MARK_FAILED"]}).to_string(),now],
    )?;
    Ok(())
}

/// Read unfinished standalone planning runs whose context belongs to this volume.
pub fn unfinished_chapter_plans(
    connection: &Connection,
    project_id: &str,
    volume_id: &str,
    chapter_id: Option<&str>,
) -> Result<Vec<serde_json::Value>, RuntimeError> {
    let mut statement = connection.prepare(
        "SELECT DISTINCT m.model_run_id,c.chapter_id,c.chapter_no,m.status FROM model_runs m
         JOIN artifacts a ON a.project_id=m.project_id AND a.artifact_id=m.context_manifest_ref AND a.artifact_type='ContextManifest'
         JOIN chapters c ON c.project_id=m.project_id AND c.chapter_id=json_extract(a.scope_key,'$.chapterId')
         WHERE m.project_id=?1 AND c.volume_id=?2 AND c.status<>'COMMITTED' AND (?3 IS NULL OR c.chapter_id=?3) AND m.job_id IS NULL AND m.capability='PLAN_CHAPTER_CRAFT' AND m.status IN ('RUNNING','UNKNOWN_REMOTE_OUTCOME')
         ORDER BY c.chapter_no,m.model_run_id LIMIT 100",
    )?;
    let rows = statement.query_map(libsql_rusqlite::params![project_id, volume_id, chapter_id], |row| {
        Ok(serde_json::json!({"modelRunId":row.get::<_,String>(0)?,"chapterId":row.get::<_,String>(1)?,"chapterNumber":row.get::<_,i64>(2)?,"status":row.get::<_,String>(3)?}))
    })?.collect::<Result<Vec<_>,_>>()?;
    Ok(rows)
}

fn mark_unknown_remote_outcome(
    connection: &Connection,
    spec: &ModelRunSpec,
    now: &str,
) -> Result<(), RuntimeError> {
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    connection.execute(
        "UPDATE model_runs SET status='UNKNOWN_REMOTE_OUTCOME', updated_at=?1 WHERE project_id=?2 AND model_run_id=?3",
        libsql_rusqlite::params![now, project_id, spec.model_run_id],
    )?;
    connection.execute(
        "UPDATE budget_reservations SET status='OVER_LIMIT', settled_at=?1 WHERE project_id=?2 AND model_run_id=?3 AND status='RESERVED'",
        libsql_rusqlite::params![now, project_id, spec.model_run_id],
    )?;
    connection.execute(
        "INSERT INTO decisions(decision_id, project_id, decision_type, outcome, reason, source_ref, payload_json, created_at, updated_at) VALUES (?1, ?2, 'UNKNOWN_REMOTE_OUTCOME', 'OPEN', 'remote result is unknown', ?3, ?4, ?5, ?5) ON CONFLICT(decision_id) DO NOTHING",
        libsql_rusqlite::params![
            format!("decision:model-run:{}", spec.model_run_id),
            project_id,
            spec.model_run_id,
            serde_json::json!({"allowedActions":["RETRY_REMOTE","MARK_FAILED","CANCEL_JOB"]}).to_string(),
            now,
        ],
    )?;
    if let Some(job_id) = &spec.job_id {
        connection.execute(
            "UPDATE jobs SET status='WAITING_DECISION', error_code='UNKNOWN_REMOTE_OUTCOME', updated_at=?1 WHERE project_id=?2 AND job_id=?3 AND status NOT IN ('COMPLETED','CANCELLED')",
            libsql_rusqlite::params![now, project_id, job_id],
        )?;
        DurableJobService::release_lease(connection, &project_id, job_id, now)?;
    }
    connection.execute(
        "INSERT INTO project_runtime_state(project_id, run_state, block_reason, updated_at) VALUES (?1, 'WAITING_DECISION', 'UNKNOWN_REMOTE_OUTCOME', ?2) ON CONFLICT(project_id) DO UPDATE SET run_state='WAITING_DECISION', block_reason='UNKNOWN_REMOTE_OUTCOME', updated_at=excluded.updated_at",
        libsql_rusqlite::params![project_id, now],
    )?;
    Ok(())
}

fn mark_raw_persistence_failure(
    connection: &Connection,
    spec: &ModelRunSpec,
    now: &str,
) -> Result<(), RuntimeError> {
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    connection.execute(
        "UPDATE model_runs SET status='FAILED', updated_at=?1 WHERE project_id=?2 AND model_run_id=?3",
        libsql_rusqlite::params![now, project_id, spec.model_run_id],
    )?;
    connection.execute(
        "INSERT OR IGNORE INTO production_events(event_id, project_id, job_id, event_type, payload_json, created_at) VALUES (?1, ?2, ?3, 'MODEL_RAW_PERSIST_FAILED', ?4, ?5)",
        libsql_rusqlite::params![
            format!("event:raw-persist-failed:{}", spec.model_run_id),
            project_id,
            spec.job_id,
            serde_json::json!({"modelRunId":spec.model_run_id,"status":"FAILED"}).to_string(),
            now,
        ],
    )?;
    if let Some(job_id) = &spec.job_id {
        connection.execute(
        "UPDATE jobs SET status='FAILED', error_code='RAW_RESPONSE_PERSIST_FAILED', updated_at=?1 WHERE project_id=?2 AND job_id=?3",
        libsql_rusqlite::params![now, project_id, job_id],
    )?;
        DurableJobService::release_lease(connection, &project_id, job_id, now)?;
    }
    DurableJobService::reconcile_runtime_projection(connection, &project_id, now)?;
    Ok(())
}

fn settle_remote_usage(
    connection: &Connection,
    spec: &ModelRunSpec,
    usage: &TransportUsage,
    now: &str,
) -> Result<(), RuntimeError> {
    let project_id: String =
        connection.query_row("SELECT project_id FROM project_meta LIMIT 1", [], |row| {
            row.get(0)
        })?;
    let (actual_cost, cost_status) = match spec.cost_snapshot.as_ref() {
        Some(snapshot) if snapshot.price_status != "PRICED" => (0, "UNPRICED"),
        Some(snapshot) if usage.input_tokens > 0 || usage.output_tokens > 0 => (
            snapshot
                .actual_cost_cents(usage.input_tokens, usage.output_tokens, usage.cached_tokens)
                .unwrap_or(0),
            "ACTUAL",
        ),
        Some(snapshot) => (snapshot.predicted_cost_cents.max(0), "ESTIMATED"),
        None => match usage.provider_reported_cost_cents.filter(|cost| *cost >= 0) {
            Some(cost) => (cost, "ACTUAL"),
            None => (spec.predicted_cost_cents.max(0), "ESTIMATED"),
        },
    };
    let total_tokens = usage.input_tokens.max(0) + usage.output_tokens.max(0);
    connection.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| {
        let inserted = connection.execute(
            "INSERT OR IGNORE INTO model_usage(usage_id, project_id, model_run_id, input_tokens, output_tokens, total_tokens, latency_ms, cost_cents, recorded_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            libsql_rusqlite::params![format!("usage:{}", spec.model_run_id), project_id, spec.model_run_id, usage.input_tokens.max(0), usage.output_tokens.max(0), total_tokens, usage.latency_ms.max(0), actual_cost, now],
        )?;
        connection.execute(
            "INSERT OR IGNORE INTO model_cost_ledger(ledger_id, project_id, model_run_id, budget_id, cost_cents, token_total, cost_type, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ACTUAL', ?7)",
            libsql_rusqlite::params![format!("ledger:actual:{}", spec.model_run_id), project_id, spec.model_run_id, spec.budget_id, actual_cost, total_tokens, now],
        )?;
        if inserted > 0 {
            connection.execute(
                "INSERT INTO project_runtime_state(project_id, total_cost_cents, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(project_id) DO UPDATE SET total_cost_cents=project_runtime_state.total_cost_cents + excluded.total_cost_cents, updated_at=excluded.updated_at",
                libsql_rusqlite::params![project_id, actual_cost, now],
            )?;
        }
        connection.execute(
            "UPDATE budget_reservations SET status='SETTLED', settled_cents=?1, settled_at=?2 WHERE project_id=?3 AND model_run_id=?4 AND status IN ('RESERVED','OVER_LIMIT')",
            libsql_rusqlite::params![actual_cost, now, project_id, spec.model_run_id],
        )?;
        connection.execute(
            "INSERT OR IGNORE INTO production_events(event_id, project_id, job_id, event_type, payload_json, created_at) VALUES (?1, ?2, ?3, 'MODEL_USAGE_RECORDED', ?4, ?5)",
            libsql_rusqlite::params![format!("event:usage:{}", spec.model_run_id), project_id, spec.job_id, serde_json::json!({"modelRunId":spec.model_run_id,"provider":spec.provider,"model":spec.model,"attempt":spec.attempt_no,"latencyMs":usage.latency_ms.max(0),"inputTokens":usage.input_tokens.max(0),"outputTokens":usage.output_tokens.max(0),"cachedTokens":usage.cached_tokens,"costCents":actual_cost,"providerRequestId":usage.provider_request_id,"actualCostStatus":cost_status}).to_string(), now],
        )?;
        Ok::<_, RuntimeError>(())
    })();
    match result {
        Ok(()) => connection.execute_batch("COMMIT")?,
        Err(error) => {
            let _ = connection.execute_batch("ROLLBACK");
            return Err(error);
        }
    }
    Ok(())
}

fn persist_raw_response(
    connection: &Connection,
    spec: &ModelRunSpec,
    raw: &str,
    now: &str,
) -> Result<(), RuntimeError> {
    let digest = hex::encode(Sha256::digest(raw.as_bytes()));
    connection.execute_batch("BEGIN IMMEDIATE")?;
    let result = connection.execute(
        "INSERT INTO model_responses(response_id, project_id, model_run_id, raw_response, response_digest, received_at) VALUES (?1, (SELECT project_id FROM project_meta LIMIT 1), ?2, ?3, ?4, ?5)",
        libsql_rusqlite::params![format!("response:{}", spec.model_run_id), spec.model_run_id, raw, digest, now],
    );
    match result {
        Ok(_) => connection.execute_batch("COMMIT")?,
        Err(error) => {
            let _ = connection.execute_batch("ROLLBACK");
            return Err(RuntimeError::Sqlite(error));
        }
    }
    Ok(())
}

fn finish_parse(
    connection: &Connection,
    spec: &ModelRunSpec,
    raw: &str,
    now: &str,
) -> Result<ModelRunOutcome, RuntimeError> {
    let standalone_chapter_plan = spec.job_id.is_none() && spec.capability == "PLAN_CHAPTER_CRAFT";
    if standalone_chapter_plan {
        let status: String = connection.query_row(
            "SELECT status FROM model_runs WHERE model_run_id=?1",
            [&spec.model_run_id], |row| row.get(0),
        )?;
        if status == "UNKNOWN_REMOTE_OUTCOME" || status == "FAILED" {
            return Err(RuntimeError::UnknownRemoteOutcome);
        }
    }
    let parsed = match serde_json::from_str::<Value>(raw) {
        Ok(value) => value,
        Err(error) => {
            connection.execute(
                "INSERT INTO model_parse_results(parse_id, project_id, model_run_id, status, error_message, created_at) VALUES (?1, (SELECT project_id FROM project_meta LIMIT 1), ?2, 'SCHEMA_INVALID', ?3, ?4) ON CONFLICT(parse_id) DO UPDATE SET status='SCHEMA_INVALID', error_message=excluded.error_message, created_at=excluded.created_at",
                libsql_rusqlite::params![format!("parse:{}", spec.model_run_id), spec.model_run_id, error.to_string(), now],
            )?;
            connection.execute(
                "UPDATE model_runs SET status='FAILED', updated_at=?1 WHERE model_run_id=?2",
                libsql_rusqlite::params![now, spec.model_run_id],
            )?;
            let provider_error_code = if raw.trim().is_empty() {
                "PROVIDER_EMPTY_BODY"
            } else {
                "PROVIDER_MALFORMED_ENVELOPE"
            };
            if let Some(job_id) = &spec.job_id {
                let project_id: String = connection.query_row(
                    "SELECT project_id FROM project_meta LIMIT 1",
                    [],
                    |row| row.get(0),
                )?;
                connection.execute(
                    "UPDATE jobs SET status='FAILED', error_code=?1, updated_at=?2 WHERE project_id=?3 AND job_id=?4 AND status NOT IN ('COMPLETED','CANCELLED')",
                    libsql_rusqlite::params![provider_error_code, now, project_id, job_id],
                )?;
                DurableJobService::release_lease(connection, &project_id, job_id, now)?;
                DurableJobService::reconcile_runtime_projection(connection, &project_id, now)?;
            }
            return Err(RuntimeError::Json(error));
        }
    };
    connection.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| {
        connection.execute(
            "INSERT INTO model_parse_results(parse_id, project_id, model_run_id, status, parsed_json, created_at) VALUES (?1, (SELECT project_id FROM project_meta LIMIT 1), ?2, 'OK', ?3, ?4) ON CONFLICT(parse_id) DO NOTHING",
            libsql_rusqlite::params![format!("parse:{}", spec.model_run_id), spec.model_run_id, parsed.to_string(), now],
        )?;
        let updated = connection.execute(
            "UPDATE model_runs SET status='COMPLETED', updated_at=?1 WHERE model_run_id=?2 AND (?3=0 OR status IN ('RUNNING','COMPLETED'))",
            libsql_rusqlite::params![now, spec.model_run_id, standalone_chapter_plan],
        )?;
        if updated != 1 {
            return Err(RuntimeError::UnknownRemoteOutcome);
        }
        // G5: the run keeps the step it executed; the step stays running until
        // its stage closes.
        connection.execute(
            "UPDATE job_steps SET status=CASE WHEN status IN ('QUEUED','WAITING_MODEL') THEN 'RUNNING' ELSE status END, \
             started_at=COALESCE(started_at,?1), model_run_id=?2 \
             WHERE project_id=(SELECT project_id FROM project_meta LIMIT 1) AND job_step_id=\
             (SELECT step_id FROM model_runs WHERE model_run_id=?2 AND step_id IS NOT NULL)",
            libsql_rusqlite::params![now, spec.model_run_id],
        )?;
        Ok::<_, RuntimeError>(())
    })();
    match result {
        Ok(()) => connection.execute_batch("COMMIT")?,
        Err(error) => {
            let _ = connection.execute_batch("ROLLBACK");
            return Err(error);
        }
    }
    Ok(ModelRunOutcome {
        status: "COMPLETED".into(),
        parsed: Some(parsed),
        replayed: false,
    })
}

pub trait SecretStore: Send + Sync {
    fn get(&self, provider: &str) -> Result<String, RuntimeError>;
    fn contains(&self, provider: &str) -> bool;
}

pub struct SecretBackedTransport<T, S> {
    inner: T,
    store: S,
    provider: String,
    credential: Option<String>,
}

impl<T, S> SecretBackedTransport<T, S> {
    pub fn new(inner: T, store: S, provider: impl Into<String>) -> Self {
        Self {
            inner,
            store,
            provider: provider.into(),
            credential: None,
        }
    }
}

impl<T: ModelTransport, S: SecretStore> ModelTransport for SecretBackedTransport<T, S> {
    fn diagnostics_enabled(&self) -> bool {
        self.inner.diagnostics_enabled()
    }

    fn diagnostic_timeout_ms(&self) -> Option<u64> {
        self.inner.diagnostic_timeout_ms()
    }

    fn take_diagnostic(&mut self) -> Option<ModelTransportDiagnostic> {
        self.inner.take_diagnostic()
    }

    fn before_send(
        &mut self,
        connection: &Connection,
        spec: &ModelRunSpec,
    ) -> Result<(), RuntimeError> {
        self.credential = Some(self.store.get(&self.provider)?);
        self.inner.before_send(connection, spec)
    }

    fn before_raw_persist(
        &mut self,
        connection: &Connection,
        spec: &ModelRunSpec,
    ) -> Result<(), RuntimeError> {
        self.inner.before_raw_persist(connection, spec)
    }

    fn defer_usage_until_raw_persist(&self) -> bool {
        self.inner.defer_usage_until_raw_persist()
    }

    fn usage_after_raw_persist(
        &mut self,
        connection: &Connection,
        spec: &ModelRunSpec,
        raw_response: &str,
        usage: &TransportUsage,
    ) -> Result<TransportUsage, RuntimeError> {
        self.inner
            .usage_after_raw_persist(connection, spec, raw_response, usage)
    }

    fn credential(&self) -> &str {
        self.credential.as_deref().unwrap_or("")
    }

    fn send(
        &mut self,
        spec: &ModelRunSpec,
        credential: &str,
    ) -> Result<TransportResponse, TransportFailure> {
        self.inner.send(spec, credential)
    }
}

pub fn redact_secret(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        text.to_string()
    } else {
        text.replace(secret, "[REDACTED]")
    }
}

#[derive(Clone, Default)]
pub struct MemorySecretStore {
    values: Arc<Mutex<HashMap<String, String>>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put(&self, provider: &str, secret: &str) -> Result<(), RuntimeError> {
        self.values
            .lock()
            .map_err(|_| RuntimeError::SecretUnavailable)?
            .insert(provider.into(), secret.into());
        Ok(())
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, provider: &str) -> Result<String, RuntimeError> {
        self.values
            .lock()
            .map_err(|_| RuntimeError::SecretUnavailable)?
            .get(provider)
            .cloned()
            .ok_or(RuntimeError::SecretUnavailable)
    }

    fn contains(&self, provider: &str) -> bool {
        self.values
            .lock()
            .map(|values| values.contains_key(provider))
            .unwrap_or(false)
    }
}

pub struct OsKeychainSecretStore {
    service: String,
    account: String,
}

impl OsKeychainSecretStore {
    pub fn new(service: impl Into<String>, account: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            account: account.into(),
        }
    }

    #[cfg(target_os = "macos")]
    pub fn set(&self, provider: &str, secret: &str) -> Result<(), RuntimeError> {
        if secret.trim().is_empty() {
            return Err(RuntimeError::SecretUnavailable);
        }
        let account = format!("{}:{}", self.account, provider);
        set_generic_password(&self.service, &account, secret.as_bytes())
            .map_err(|_| RuntimeError::SecretUnavailable)
    }

    #[cfg(not(target_os = "macos"))]
    pub fn set(&self, _provider: &str, _secret: &str) -> Result<(), RuntimeError> {
        Err(RuntimeError::SecretUnavailable)
    }

    #[cfg(target_os = "macos")]
    pub fn delete(&self, provider: &str) -> Result<(), RuntimeError> {
        let account = format!("{}:{}", self.account, provider);
        delete_generic_password(&self.service, &account)
            .map_err(|_| RuntimeError::SecretUnavailable)
    }

    #[cfg(target_os = "macos")]
    pub fn contains(&self, provider: &str) -> bool {
        let account = format!("{}:{}", self.account, provider);
        generic_password_exists(&self.service, &account)
    }

    #[cfg(not(target_os = "macos"))]
    pub fn delete(&self, _provider: &str) -> Result<(), RuntimeError> {
        Err(RuntimeError::SecretUnavailable)
    }

    #[cfg(not(target_os = "macos"))]
    pub fn contains(&self, _provider: &str) -> bool {
        false
    }
}

#[cfg(target_os = "macos")]
fn generic_password_exists(service: &str, account: &str) -> bool {
    let mut options = ItemSearchOptions::new();
    options
        .class(ItemClass::generic_password())
        .service(service)
        .account(account)
        .limit(1)
        .load_attributes(true)
        .load_data(false);
    options.search().is_ok_and(|items| !items.is_empty())
}

#[cfg(target_os = "macos")]
impl SecretStore for OsKeychainSecretStore {
    fn get(&self, provider: &str) -> Result<String, RuntimeError> {
        let account = format!("{}:{}", self.account, provider);
        let secret = generic_password(PasswordOptions::new_generic_password(
            &self.service,
            &account,
        ))
        .map_err(|_| RuntimeError::SecretUnavailable)?;
        String::from_utf8(secret)
            .map(|secret| secret.trim_end().to_string())
            .map_err(|_| RuntimeError::SecretUnavailable)
    }

    fn contains(&self, provider: &str) -> bool {
        Self::contains(self, provider)
    }
}

#[cfg(not(target_os = "macos"))]
impl SecretStore for OsKeychainSecretStore {
    fn get(&self, _provider: &str) -> Result<String, RuntimeError> {
        let _ = (&self.service, &self.account);
        Err(RuntimeError::SecretUnavailable)
    }

    fn contains(&self, _provider: &str) -> bool {
        false
    }
}

/// Persists one AutoPilot orchestration audit event into the existing
/// `production_events` table (S1-A; no new table).
pub fn persist_autopilot_event(
    connection: &Connection,
    project_id: &str,
    event_id: &str,
    event_type: &str,
    payload: &Value,
    created_at: &str,
) -> Result<(), String> {
    connection
        .execute(
            "INSERT OR IGNORE INTO production_events(event_id,project_id,job_id,event_type,payload_json,created_at) VALUES (?1,?2,NULL,?3,?4,?5)",
            libsql_rusqlite::params![
                event_id,
                project_id,
                event_type,
                payload.to_string(),
                created_at
            ],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Loads AutoPilot action/stop/completion/failure audit payloads in order.
pub fn load_autopilot_events(
    connection: &Connection,
    project_id: &str,
) -> Result<Vec<Value>, String> {
    let mut statement = connection
        .prepare(
            "SELECT payload_json FROM production_events WHERE project_id=?1 AND event_type IN ('AUTOPILOT_ACTION','AUTOPILOT_STOPPED','AUTOPILOT_COMPLETED','AUTOPILOT_FAILURE') ORDER BY created_at ASC, rowid ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([project_id], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    let mut events = Vec::new();
    for row in rows {
        let raw = row.map_err(|error| error.to_string())?;
        if let Ok(value) = serde_json::from_str::<Value>(&raw) {
            events.push(value);
        }
    }
    Ok(events)
}
