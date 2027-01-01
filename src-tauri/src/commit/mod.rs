use crate::generated::schema_versions::CONTRACT_VERSION;
use crate::generated::types::{
    ArtifactEnvelope, ArtifactRef, CommitBundle, CommitReceipt, DomainReceipt, HeadChange,
    ProjectCommandReceipt, ProjectCommandReceiptControlResult, ReceiptDraft,
};
use crate::generated::types::{ArtifactScopeLevel, ArtifactType};
use crate::generated::validators::validate_commit_bundle;
use crate::hash::sha256_canonical;
use crate::repositories::artifacts::{enum_string, scope_key, ArtifactError, ArtifactRepository};
use libsql_rusqlite::{Connection, OptionalExtension};
use std::collections::BTreeMap;

mod deltas;
mod final_gate;

type StoredGateCertificateRow = (
    String,
    i64,
    String,
    String,
    i64,
    String,
    String,
    String,
    String,
    String,
);

#[derive(Debug, thiserror::Error)]
pub enum CommitError {
    #[error("project not found")]
    ProjectNotFound,
    #[error("REVISION_CONFLICT")]
    RevisionConflict,
    #[error("IDEMPOTENCY_CONFLICT")]
    IdempotencyConflict,
    #[error("candidate status required")]
    CandidateStatusRequired,
    #[error("budget hard limit")]
    BudgetHardLimit,
    #[error("gate certificate digest mismatch")]
    GateCertificateDigestMismatch,
    #[error("contract invalid: {0}")]
    ContractInvalid(String),
    #[error("commit rolled back")]
    RolledBack,
    #[error("receipt digest mismatch")]
    ReceiptDigestMismatch,
    #[error("PROJECT_COMMAND_RECEIPT_DIGEST_MISMATCH")]
    ProjectCommandReceiptDigestMismatch,
    #[error("project command apply failed: {0}")]
    ProjectCommandApply(String),
    #[error("artifact: {0}")]
    Artifact(#[from] ArtifactError),
    #[error("sqlite: {0}")]
    Sqlite(#[from] libsql_rusqlite::Error),
    /// A constraint a delta broke, with which delta it was (real run round
    /// 30: "FOREIGN KEY constraint failed" alone named nothing).
    #[error("sqlite: {0}")]
    DeltaConstraint(String),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

pub struct CommitService;

pub enum ProjectCommandOutcome<T> {
    Replayed(ProjectCommandReceipt),
    Committed {
        value: T,
        receipt: ProjectCommandReceipt,
    },
}

#[derive(Clone, Copy)]
pub struct ProjectCommandSpec<'a> {
    pub project_id: &'a str,
    pub result_project_id: &'a str,
    pub command_id: &'a str,
    pub idempotency_key: &'a str,
    pub command_type: &'a str,
    pub request_digest: &'a str,
    pub expected_revision: Option<i64>,
    pub now: &'a str,
    pub advance_revision: bool,
}

impl CommitService {
    pub fn commit_project_command<T>(
        connection: &Connection,
        spec: ProjectCommandSpec<'_>,
        apply: impl FnOnce(&Connection) -> Result<T, CommitError>,
    ) -> Result<ProjectCommandOutcome<T>, CommitError> {
        Self::commit_project_command_with_control_result(connection, spec, |connection| {
            apply(connection).map(|value| (value, None))
        })
    }

    pub fn commit_project_command_with_control_result<T>(
        connection: &Connection,
        spec: ProjectCommandSpec<'_>,
        apply: impl FnOnce(
            &Connection,
        )
            -> Result<(T, Option<ProjectCommandReceiptControlResult>), CommitError>,
    ) -> Result<ProjectCommandOutcome<T>, CommitError> {
        connection.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| {
            if let Some(previous) = Self::find_project_command_receipt(
                connection,
                spec.project_id,
                spec.idempotency_key,
            )? {
                if previous.request_digest == spec.request_digest {
                    return Ok(ProjectCommandOutcome::Replayed(previous));
                }
                return Err(CommitError::IdempotencyConflict);
            }

            let before: i64 = connection
                .query_row(
                    "SELECT revision FROM project_meta WHERE project_id = ?1 AND maintenance_state = 'READY'",
                    [spec.project_id],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or(CommitError::ProjectNotFound)?;
            if let Some(expected) = spec.expected_revision {
                if expected != before {
                    return Err(CommitError::RevisionConflict);
                }
            }

            let (value, control_result) = apply(connection)?;
            if control_result.is_some()
                && !matches!(spec.command_type, "production_pause" | "production_cancel")
            {
                return Err(CommitError::ContractInvalid(
                    "controlResult is only valid for production controls".into(),
                ));
            }
            let after = if spec.advance_revision {
                before + 1
            } else {
                before
            };
            if spec.advance_revision {
                let updated = connection.execute(
                    "UPDATE project_meta SET revision = ?1, updated_at = ?2 WHERE project_id = ?3 AND revision = ?4",
                    libsql_rusqlite::params![after, spec.now, spec.project_id, before],
                )?;
                if updated != 1 {
                    return Err(CommitError::RevisionConflict);
                }
            }
            crate::repositories::health::HealthRepository::flush_dirty(
                connection,
                spec.project_id,
                spec.now,
            )
            .map_err(|error| CommitError::ProjectCommandApply(error.to_string()))?;

            let mut receipt = ProjectCommandReceipt {
                receipt_id: format!("project-receipt:{}", spec.command_id),
                project_id: spec.project_id.to_string(),
                result_project_id: spec.result_project_id.to_string(),
                command_id: spec.command_id.to_string(),
                idempotency_key: spec.idempotency_key.to_string(),
                command_type: spec.command_type.to_string(),
                before_revision: before,
                after_revision: after,
                request_digest: spec.request_digest.to_string(),
                committed_at: spec.now.to_string(),
                receipt_digest: String::new(),
                control_result,
            };
            let mut digest_input = serde_json::to_value(&receipt)?;
            digest_input["receiptDigest"] = serde_json::json!("");
            receipt.receipt_digest = sha256_canonical(&digest_input)?;
            let receipt_json = serde_json::to_string(&receipt)?;
            connection.execute(
                "INSERT INTO project_command_receipts(receipt_id, project_id, result_project_id, command_id, idempotency_key, command_type, before_revision, after_revision, request_digest, receipt_json, receipt_digest, committed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                libsql_rusqlite::params![
                    receipt.receipt_id,
                    receipt.project_id,
                    receipt.result_project_id,
                    receipt.command_id,
                    receipt.idempotency_key,
                    receipt.command_type,
                    receipt.before_revision,
                    receipt.after_revision,
                    receipt.request_digest,
                    receipt_json,
                    receipt.receipt_digest,
                    receipt.committed_at,
                ],
            )?;
            Ok(ProjectCommandOutcome::Committed { value, receipt })
        })();

        match result {
            Ok(outcome) => {
                connection.execute_batch("COMMIT")?;
                Ok(outcome)
            }
            Err(error) => {
                let _ = connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    pub fn find_project_command_receipt(
        connection: &Connection,
        project_id: &str,
        idempotency_key: &str,
    ) -> Result<Option<ProjectCommandReceipt>, CommitError> {
        let row: Option<(String, String)> = connection
            .query_row(
                "SELECT receipt_json, receipt_digest FROM project_command_receipts WHERE project_id = ?1 AND idempotency_key = ?2",
                [project_id, idempotency_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        row.map(|(receipt_json, stored_digest)| {
            // Hash the stored object shape so v1 receipts stay byte-for-contract
            // compatible and explicit `controlResult: null` cannot be normalized
            // into the old field-absent digest.
            let mut digest_input: serde_json::Value = serde_json::from_str(&receipt_json)?;
            let receipt: ProjectCommandReceipt = serde_json::from_value(digest_input.clone())?;
            digest_input["receiptDigest"] = serde_json::json!("");
            let expected = sha256_canonical(&digest_input)?;
            if receipt.receipt_digest != expected || stored_digest != expected {
                return Err(CommitError::ProjectCommandReceiptDigestMismatch);
            }
            Ok(receipt)
        })
        .transpose()
    }

    pub fn commit(
        connection: &Connection,
        bundle: &CommitBundle,
        committed_at: &str,
    ) -> Result<CommitReceipt, CommitError> {
        Self::commit_with_revision_and_hook(
            connection,
            bundle,
            committed_at,
            true,
            true,
            |_connection, _receipt| Ok(()),
        )
    }

    /// Commits a B08 chapter while leaving its volume's Health projection dirty
    /// for the post-commit B09 owner rebuild. The dirty marker is part of the
    /// chapter transaction, so a crash or B09 failure cannot expose the old
    /// Health projection as current after the chapter revision advances.
    pub fn commit_b08_chapter_with_deferred_b09_projection(
        connection: &Connection,
        bundle: &CommitBundle,
        volume_id: &str,
        committed_at: &str,
    ) -> Result<CommitReceipt, CommitError> {
        if bundle
            .receipt_draft
            .as_ref()
            .is_none_or(|receipt| receipt.domain != "B08_CHAPTER_PRODUCTION")
        {
            return Err(CommitError::ContractInvalid(
                "deferred B09 refresh requires a B08 chapter receipt".into(),
            ));
        }
        let chapter_id = bundle
            .artifacts
            .iter()
            .find(|artifact| {
                artifact.artifact_type == ArtifactType::FinalChapter
                    && artifact
                        .payload
                        .get("payloadSchema")
                        .and_then(|value| value.as_str())
                        == Some("final-chapter.r1")
            })
            .and_then(|artifact| artifact.scope.chapter_id.as_deref())
            .ok_or_else(|| {
                CommitError::ContractInvalid(
                    "deferred B09 refresh requires a B08 FinalChapter".into(),
                )
            })?;
        let chapter_volume: Option<String> = connection
            .query_row(
                "SELECT volume_id FROM chapters WHERE project_id=?1 AND chapter_id=?2",
                libsql_rusqlite::params![bundle.project_id, chapter_id],
                |row| row.get(0),
            )
            .optional()?;
        if chapter_volume.as_deref() != Some(volume_id) {
            return Err(CommitError::ContractInvalid(
                "deferred B09 refresh volume does not match the committed chapter".into(),
            ));
        }
        Self::commit_with_revision_and_hook(
            connection,
            bundle,
            committed_at,
            true,
            false,
            |connection, _receipt| {
                crate::repositories::health::HealthRepository::mark_b09_rebuild_pending(
                    connection,
                    &bundle.project_id,
                    volume_id,
                    committed_at,
                )
                .map_err(|error| CommitError::ProjectCommandApply(error.to_string()))
            },
        )
    }

    /// Commits a non-authoritative project-entry bundle without advancing the
    /// project revision. This preserves the frozen project-create contract:
    /// creating a project remains revision 0 while its initial candidates and
    /// receipt are durably recorded. Later explicit user decisions advance the
    /// normal project revision through the same CommitService.
    pub fn commit_without_revision(
        connection: &Connection,
        bundle: &CommitBundle,
        committed_at: &str,
    ) -> Result<CommitReceipt, CommitError> {
        Self::commit_with_revision_and_hook(
            connection,
            bundle,
            committed_at,
            false,
            true,
            |_connection, _receipt| Ok(()),
        )
    }

    /// Runs a typed callback after the CommitBundle receipt has been assembled,
    /// but before the transaction is committed. B12 uses this narrow hook to
    /// atomically settle Change/Retcon lifecycle rows and stale propagation
    /// alongside the ordinary CommitService deltas. The callback cannot run
    /// outside the transaction and therefore cannot create a fresh inconsistent
    /// window.
    pub fn commit_with_post_apply(
        connection: &Connection,
        bundle: &CommitBundle,
        committed_at: &str,
        post_apply: impl FnOnce(&Connection, &CommitReceipt) -> Result<(), CommitError>,
    ) -> Result<CommitReceipt, CommitError> {
        Self::commit_with_revision_and_hook(
            connection,
            bundle,
            committed_at,
            true,
            true,
            post_apply,
        )
    }

    fn commit_with_revision_and_hook(
        connection: &Connection,
        bundle: &CommitBundle,
        committed_at: &str,
        advance_revision: bool,
        refresh_health: bool,
        post_apply: impl FnOnce(&Connection, &CommitReceipt) -> Result<(), CommitError>,
    ) -> Result<CommitReceipt, CommitError> {
        let bundle_value = serde_json::to_value(bundle)?;
        validate_commit_bundle(&bundle_value).map_err(CommitError::ContractInvalid)?;
        if bundle.contract_version != CONTRACT_VERSION {
            return Err(CommitError::ContractInvalid(
                "unsupported contractVersion".into(),
            ));
        }
        if bundle
            .artifacts
            .iter()
            .any(|artifact| artifact.provenance.command_id != bundle.command_id)
        {
            return Err(CommitError::ContractInvalid(
                "artifact provenance commandId mismatch".into(),
            ));
        }
        let bundle_digest = sha256_canonical(&bundle_value)?;
        if let Some(previous) =
            Self::find_receipt(connection, &bundle.project_id, &bundle.idempotency_key)?
        {
            if previous.bundle_digest == bundle_digest {
                return Ok(previous);
            }
            return Err(CommitError::IdempotencyConflict);
        }
        connection.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| {
            let before: i64 = connection
                .query_row(
                    "SELECT revision FROM project_meta WHERE project_id = ?1 AND maintenance_state = 'READY'",
                    [&bundle.project_id],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or(CommitError::ProjectNotFound)?;
            if let Some(expected) = bundle.expected_project_revision {
                if expected != before {
                    return Err(CommitError::RevisionConflict);
                }
            }
            let receipt = Self::apply(
                connection,
                bundle,
                bundle_digest,
                before,
                committed_at,
                advance_revision,
            )?;
            post_apply(connection, &receipt)?;
            if refresh_health {
                crate::repositories::health::HealthRepository::flush_dirty(
                    connection,
                    &bundle.project_id,
                    committed_at,
                )
                .map_err(|error| CommitError::ProjectCommandApply(error.to_string()))?;
            }
            Ok(receipt)
        })();
        match result {
            Ok(receipt) => {
                connection.execute_batch("COMMIT")?;
                Ok(receipt)
            }
            Err(error) => {
                let _ = connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    fn apply(
        connection: &Connection,
        bundle: &CommitBundle,
        bundle_digest: String,
        before: i64,
        committed_at: &str,
        advance_revision: bool,
    ) -> Result<CommitReceipt, CommitError> {
        final_gate::validate(connection, bundle)?;
        let mut replaced_finals = Vec::new();
        let artifacts_before: i64 = connection.query_row(
            "SELECT COUNT(*) FROM artifacts WHERE project_id = ?1",
            [&bundle.project_id],
            |row| row.get(0),
        )?;
        let heads_before: i64 = connection.query_row(
            "SELECT COUNT(*) FROM canonical_heads WHERE project_id = ?1",
            [&bundle.project_id],
            |row| row.get(0),
        )?;
        connection.execute("INSERT INTO commands(project_id, command_id, idempotency_key, request_digest, status, created_at) VALUES (?1, ?2, ?3, ?4, 'PREPARED', ?5)", libsql_rusqlite::params![bundle.project_id, bundle.command_id, bundle.idempotency_key, bundle_digest, bundle.created_at])?;
        let mut narrative_events = 0;
        // A revision commits its prose first and leaves the facts it changed
        // for the author to confirm. The evidence the new text quotes still
        // has to bind to the main event it recorded, so those pending facts
        // are read from the decision that carries them, not applied here.
        let mut evidence_deltas = bundle.canon_delta.clone().unwrap_or_default();
        evidence_deltas.extend(pending_revision_canon_deltas(bundle));
        let pending_revision_facts = has_pending_revision_fact_decision(bundle);
        for artifact in &bundle.artifacts {
            if !matches!(
                artifact.artifact_status,
                crate::generated::types::ArtifactStatus::Candidate
                    | crate::generated::types::ArtifactStatus::Validated
            ) {
                return Err(CommitError::CandidateStatusRequired);
            }
            // Production stable-id boundary (B01 修订): every scope binding that
            // carries a `kind:` prefix must be a well-formed opaque stable id. This
            // is where the unified Stable ID implementation enters the real creation
            // path — a malformed `vol:1`/`chap:3` display reference is rejected
            // before a row is persisted.
            validate_artifact_scope_bindings(artifact)?;
            ArtifactRepository::insert_candidate(connection, &bundle.project_id, artifact)?;
            connection.execute("UPDATE artifacts SET artifact_status = 'COMMITTED', committed_at = ?1 WHERE artifact_id = ?2 AND version = ?3", libsql_rusqlite::params![committed_at, artifact.artifact_id, artifact.version])?;
            // B08 owns the only production path that can materialize a final
            // chapter.  Keep this update in the same CommitBundle transaction
            // as the FinalChapter row, receipt and heads.  Older M0A--B07
            // fixtures use generic FinalChapter artifacts without a chapter
            // payload and therefore intentionally remain untouched here.
            if matches!(
                artifact.artifact_type,
                crate::generated::types::ArtifactType::FinalChapter
            ) && artifact
                .payload
                .get("payloadSchema")
                .and_then(|value| value.as_str())
                == Some("final-chapter.r1")
            {
                let chapter_id = artifact.scope.chapter_id.as_deref().ok_or_else(|| {
                    CommitError::ContractInvalid("B08 FinalChapter scope missing chapterId".into())
                })?;
                // Batch 11: a chapter enters the book named. The row is
                // created with a placeholder before its plan names it.
                // Batch 19/20: the rule belongs to CRAFT plans; a legacy
                // chapter-plan.r1 carries no chapterTitle and keeps the
                // placeholder name it was created with.
                let title =
                    crate::repositories::narrative::NarrativeRepository::chapter_title_any_status(
                        connection,
                        &bundle.project_id,
                        chapter_id,
                    )
                    .map_err(|error| CommitError::ContractInvalid(error.to_string()))?
                    .ok_or_else(|| {
                        CommitError::ContractInvalid(
                            "B08 FinalChapter chapter row not found".into(),
                        )
                    })?;
                let craft_plan =
                    crate::repositories::narrative::NarrativeRepository::artifact_payload(
                        connection,
                        &bundle.project_id,
                        "ChapterPlan",
                        chapter_id,
                    )
                    .map_err(|error| CommitError::ContractInvalid(error.to_string()))?
                    .is_some_and(|plan| crate::chapter_craft::is_craft_plan(&plan));
                if craft_plan && crate::chapter_craft::is_placeholder_chapter_title(&title) {
                    return Err(CommitError::ContractInvalid(
                        "B08_CHAPTER_TITLE_PLACEHOLDER".into(),
                    ));
                }
                let previous: Option<(String, i64)> = connection.query_row(
                    "SELECT final_artifact_id,final_version FROM chapters WHERE project_id=?1
                     AND chapter_id=?2 AND status='COMMITTED' AND final_artifact_id IS NOT NULL AND final_version IS NOT NULL",
                    libsql_rusqlite::params![bundle.project_id,chapter_id],
                    |row| Ok((row.get(0)?,row.get(1)?)),
                ).optional()?;
                let had_previous = previous.is_some();
                replaced_finals.extend(previous);
                if had_previous && !pending_revision_facts {
                    // RV-04: a revised final replaces the previous version's
                    // evidence and events; keeping them would leave quotes that
                    // no longer exist in the current official text. A pending
                    // revision keeps the old rows until the author decides, so
                    // DISCARD keeps canon exactly as it was.
                    connection.execute(
                        "DELETE FROM canon_evidence WHERE project_id=?1 AND final_chapter_id=?2",
                        libsql_rusqlite::params![bundle.project_id, chapter_id],
                    )?;
                    connection.execute(
                        "DELETE FROM canon_events WHERE project_id=?1 AND chapter_id=?2",
                        libsql_rusqlite::params![bundle.project_id, chapter_id],
                    )?;
                }
                let word_count = artifact
                    .payload
                    .get("wordCount")
                    .and_then(|value| value.as_i64())
                    .or_else(|| {
                        artifact
                            .payload
                            .get("body")
                            .and_then(|value| value.as_str())
                            .map(crate::chapter_length::character_count)
                    })
                    .unwrap_or(0);
                let updated = connection.execute(
                    "UPDATE chapters SET final_artifact_id=?1, final_version=?2, status='COMMITTED', word_count=?3, updated_at=?4 WHERE project_id=?5 AND chapter_id=?6",
                    libsql_rusqlite::params![artifact.artifact_id, artifact.version, word_count, committed_at, bundle.project_id, chapter_id],
                )?;
                if updated != 1 {
                    return Err(CommitError::ContractInvalid(
                        "B08 FinalChapter chapter row not found".into(),
                    ));
                }
                // RV-04: a revision's facts stay pending until the author
                // confirms them. Writing evidence or an event now would create
                // orphans if the decision is discarded; confirmation
                // materializes them in the same transaction as the facts.
                if !pending_revision_facts {
                    narrative_events += materialize_b08_evidence(
                        connection,
                        bundle,
                        artifact,
                        chapter_id,
                        committed_at,
                        &evidence_deltas,
                    )?;
                }
            }
        }
        if let Some(heads) = &bundle.head_updates {
            for head in heads {
                let artifact_type = enum_string(&head.artifact_type)?;
                let scope_level = enum_string(&head.scope.level)?;
                let scope_key = scope_key(&head.scope)?;
                ArtifactRepository::promote_head(
                    connection,
                    &bundle.project_id,
                    &ArtifactRef {
                        artifact_id: head.artifact_id.clone(),
                        version: head.version,
                        payload_hash: head.payload_hash.clone(),
                    },
                    &artifact_type,
                    &scope_level,
                    &scope_key,
                )?;
            }
        }
        let heads_after: i64 = connection.query_row(
            "SELECT COUNT(*) FROM canonical_heads WHERE project_id = ?1",
            [&bundle.project_id],
            |row| row.get(0),
        )?;
        let fallback_artifact = bundle
            .artifacts
            .first()
            .map(|artifact| (artifact.artifact_id.as_str(), artifact.version));
        let mut delta_counts = deltas::apply_all(
            connection,
            bundle.canon_delta.as_ref(),
            bundle.obligation_delta.as_ref(),
            bundle.foreshadow_delta.as_ref(),
            bundle.knowledge_delta.as_ref(),
            bundle.state_delta.as_ref(),
            bundle.dependency_edges.as_ref(),
            bundle.job_updates.as_ref(),
            bundle.decision_updates.as_ref(),
            bundle.reader_desire_delta.as_ref(),
            committed_at,
            fallback_artifact,
            bundle
                .receipt_draft
                .as_ref()
                .is_some_and(|draft| draft.domain == "B08_CHAPTER_PRODUCTION"),
        )?;
        *delta_counts.entry("canon".into()).or_default() += narrative_events;
        let (reopened, affected_volumes) = deltas::reopen_stage_steps_with_replaced_proof(
            connection,
            &bundle.project_id,
            &replaced_finals,
            committed_at,
        )?;
        if reopened > 0 {
            *delta_counts.entry("state".into()).or_default() += reopened;
        }
        crate::repositories::ops::SearchService::apply_commit_delta_in_transaction(
            connection,
            &bundle.artifacts,
            committed_at,
        )
        .map_err(|error| CommitError::ProjectCommandApply(error.to_string()))?;
        let after = if advance_revision { before + 1 } else { before };
        if advance_revision {
            let updated = connection.execute(
                "UPDATE project_meta SET revision = ?1, updated_at = ?2 WHERE project_id = ?3 AND revision = ?4",
                libsql_rusqlite::params![after, committed_at, bundle.project_id, before],
            )?;
            if updated != 1 {
                return Err(CommitError::RevisionConflict);
            }
        }
        for volume_id in affected_volumes {
            crate::repositories::health::HealthRepository::mark_b09_rebuild_pending(
                connection,
                &bundle.project_id,
                &volume_id,
                committed_at,
            )
            .map_err(|error| CommitError::ProjectCommandApply(error.to_string()))?;
        }
        connection.execute(
            "INSERT INTO project_settings(project_id, setting_key, setting_value, updated_at) VALUES (?1, 'fts.indexedSourceRevision', ?2, ?3) ON CONFLICT(project_id, setting_key) DO UPDATE SET setting_value=excluded.setting_value, updated_at=excluded.updated_at",
            libsql_rusqlite::params![bundle.project_id, after.to_string(), committed_at],
        )?;
        connection.execute(
            "INSERT INTO project_settings(project_id, setting_key, setting_value, updated_at) VALUES (?1, 'fts.projectionVersion', 'm0e.fts.v1', ?2) ON CONFLICT(project_id, setting_key) DO UPDATE SET setting_value=excluded.setting_value, updated_at=excluded.updated_at",
            libsql_rusqlite::params![bundle.project_id, committed_at],
        )?;
        let indexed_source_count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM search_documents WHERE project_id=?1 AND (doc_id LIKE 'chapter:%' OR doc_id LIKE 'artifact:%')",
            [&bundle.project_id],
            |row| row.get(0),
        )?;
        connection.execute(
            "INSERT INTO project_settings(project_id, setting_key, setting_value, updated_at) VALUES (?1, 'fts.indexedSourceCount', ?2, ?3) ON CONFLICT(project_id, setting_key) DO UPDATE SET setting_value=excluded.setting_value, updated_at=excluded.updated_at",
            libsql_rusqlite::params![bundle.project_id, indexed_source_count.to_string(), committed_at],
        )?;
        let refs: Vec<ArtifactRef> = bundle
            .artifacts
            .iter()
            .map(|artifact| ArtifactRef {
                artifact_id: artifact.artifact_id.clone(),
                version: artifact.version,
                payload_hash: artifact.payload_hash.clone(),
            })
            .collect();
        // head_updates are already HeadChange (shared contract type); the receipt's
        // headChanges is the same type, so a plain clone suffices (the bundle is
        // still borrowed later for the digest).
        let head_changes = read_head_changes(connection, bundle)?;
        let artifacts_after: i64 = connection.query_row(
            "SELECT COUNT(*) FROM artifacts WHERE project_id = ?1",
            [&bundle.project_id],
            |row| row.get(0),
        )?;
        let mut applied_delta_counts = BTreeMap::new();
        applied_delta_counts.insert("artifacts".into(), artifacts_after - artifacts_before);
        applied_delta_counts.insert("heads".into(), heads_after - heads_before);
        applied_delta_counts.extend(delta_counts);
        let gate_certificates_before: i64 = connection.query_row(
            "SELECT COUNT(*) FROM gate_certificates WHERE project_id = ?1",
            [&bundle.project_id],
            |row| row.get(0),
        )?;
        if let Some(certificates) = &bundle.gate_certificates {
            for certificate in certificates {
                let evidence_refs = serde_json::to_string(&certificate.evidence_refs)?;
                let existing: Option<StoredGateCertificateRow> =
                    connection
                        .query_row(
                            "SELECT gate_policy_artifact_id, gate_policy_version, gate_policy_payload_hash, subject_artifact_id, subject_version, subject_payload_hash, evidence_refs_json, source_digest, passed_at, certificate_digest FROM gate_certificates WHERE project_id = ?1 AND certificate_id = ?2",
                            [&bundle.project_id, &certificate.certificate_id],
                            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?, row.get(8)?, row.get(9)?)),
                        )
                        .optional()?;
                if let Some(existing) = existing {
                    let expected = (
                        certificate.gate_policy_ref.artifact_id.clone(),
                        certificate.gate_policy_ref.version,
                        certificate.gate_policy_ref.payload_hash.clone(),
                        certificate.subject_ref.artifact_id.clone(),
                        certificate.subject_ref.version,
                        certificate.subject_ref.payload_hash.clone(),
                        evidence_refs,
                        certificate.source_digest.clone(),
                        certificate.passed_at.clone(),
                        certificate.certificate_digest.clone(),
                    );
                    if existing != expected {
                        return Err(CommitError::ContractInvalid(
                            "GateCertificate id already exists with a different digest".into(),
                        ));
                    }
                } else {
                    connection.execute(
                        "INSERT INTO gate_certificates(certificate_id, project_id, gate_policy_artifact_id, gate_policy_version, gate_policy_payload_hash, subject_artifact_id, subject_version, subject_payload_hash, evidence_refs_json, source_digest, passed_at, certificate_digest) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                        libsql_rusqlite::params![certificate.certificate_id, certificate.project_id, certificate.gate_policy_ref.artifact_id, certificate.gate_policy_ref.version, certificate.gate_policy_ref.payload_hash, certificate.subject_ref.artifact_id, certificate.subject_ref.version, certificate.subject_ref.payload_hash, evidence_refs, certificate.source_digest, certificate.passed_at, certificate.certificate_digest],
                    )?;
                }
            }
        }
        let gate_certificates_after: i64 = connection.query_row(
            "SELECT COUNT(*) FROM gate_certificates WHERE project_id = ?1",
            [&bundle.project_id],
            |row| row.get(0),
        )?;
        applied_delta_counts.insert(
            "gateCertificates".into(),
            gate_certificates_after - gate_certificates_before,
        );
        let gate_certificate_refs = bundle
            .gate_certificates
            .as_ref()
            .map(|certificates| {
                certificates
                    .iter()
                    .map(|certificate| certificate.certificate_id.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut receipt = CommitReceipt {
            receipt_id: format!("receipt:{}", bundle.commit_id),
            commit_id: bundle.commit_id.clone(),
            project_id: bundle.project_id.clone(),
            command_id: bundle.command_id.clone(),
            idempotency_key: bundle.idempotency_key.clone(),
            before_revision: before,
            after_revision: after,
            bundle_digest,
            committed_artifact_refs: refs,
            head_changes,
            applied_delta_counts,
            gate_certificate_refs,
            committed_at: committed_at.to_string(),
            receipt_digest: String::new(),
        };
        receipt.receipt_digest = sha256_canonical(&serde_json::to_value(&receipt)?)?;
        let receipt_json = serde_json::to_string(&receipt)?;
        connection.execute("INSERT INTO commit_receipts(receipt_id, project_id, commit_id, command_id, idempotency_key, before_revision, after_revision, bundle_digest, receipt_json, receipt_digest, committed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)", libsql_rusqlite::params![receipt.receipt_id, receipt.project_id, receipt.commit_id, receipt.command_id, receipt.idempotency_key, receipt.before_revision, receipt.after_revision, receipt.bundle_digest, receipt_json, receipt.receipt_digest, receipt.committed_at])?;
        connection.execute(
            "UPDATE commands SET status = 'COMMITTED' WHERE project_id = ?1 AND command_id = ?2",
            [&bundle.project_id, &bundle.command_id],
        )?;
        if let Some(draft) = &bundle.receipt_draft {
            let receipt_id = draft
                .receipt_id
                .clone()
                .unwrap_or_else(|| format!("domain-receipt:{}:{}", bundle.commit_id, draft.domain));
            let mut domain_receipt = DomainReceipt {
                receipt_id,
                project_id: bundle.project_id.clone(),
                domain: draft.domain.clone(),
                command_id: bundle.command_id.clone(),
                commit_receipt_id: receipt.receipt_id.clone(),
                artifact_refs: draft.artifact_refs.clone().unwrap_or_default(),
                payload: draft.payload.clone().unwrap_or_default(),
                created_at: committed_at.to_string(),
                receipt_digest: String::new(),
            };
            let mut unsigned = serde_json::to_value(&domain_receipt)?;
            unsigned["receiptDigest"] = serde_json::json!("");
            domain_receipt.receipt_digest = sha256_canonical(&unsigned)?;
            let receipt_json = serde_json::to_string(&domain_receipt)?;
            let existing: Option<String> = connection
                .query_row(
                    "SELECT receipt_json FROM domain_receipts WHERE project_id = ?1 AND receipt_id = ?2",
                    [&bundle.project_id, &domain_receipt.receipt_id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(existing) = existing {
                if existing != receipt_json {
                    return Err(CommitError::ContractInvalid(
                        "DomainReceipt id already exists with a different payload".into(),
                    ));
                }
            } else {
                connection.execute(
                    "INSERT INTO domain_receipts(receipt_id, project_id, domain, command_id, commit_receipt_id, created_at, receipt_json, receipt_digest) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    libsql_rusqlite::params![domain_receipt.receipt_id, domain_receipt.project_id, domain_receipt.domain, domain_receipt.command_id, domain_receipt.commit_receipt_id, domain_receipt.created_at, receipt_json, domain_receipt.receipt_digest],
                )?;
            }
        }
        Ok(receipt)
    }

    pub fn find_receipt(
        connection: &Connection,
        project_id: &str,
        idempotency_key: &str,
    ) -> Result<Option<CommitReceipt>, CommitError> {
        let value: Option<(String, String)> = connection
            .query_row(
                "SELECT receipt_json, receipt_digest FROM commit_receipts WHERE project_id = ?1 AND idempotency_key = ?2",
                [project_id, idempotency_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        value
            .map(|(json, stored_digest)| {
                let receipt: CommitReceipt = serde_json::from_str(&json)?;
                let mut unsigned = receipt.clone();
                unsigned.receipt_digest.clear();
                let expected = sha256_canonical(&serde_json::to_value(&unsigned)?)?;
                if receipt.receipt_digest != expected || stored_digest != expected {
                    return Err(CommitError::ReceiptDigestMismatch);
                }
                Ok(receipt)
            })
            .transpose()
    }
}

/// The facts a revision recorded but left for the author. They are not part of
/// the bundle's canon delta, yet the evidence quoted in the new text names
/// them, so the main-event binding below must see them.
fn has_pending_revision_fact_decision(bundle: &CommitBundle) -> bool {
    bundle
        .decision_updates
        .as_deref()
        .unwrap_or_default()
        .iter()
        .any(|decision| {
            decision.decision_type == crate::repositories::production::REVISION_FACT_DECISION
                && decision.outcome == "PENDING"
        })
}

fn pending_revision_canon_deltas(
    bundle: &CommitBundle,
) -> Vec<crate::generated::types::CanonDelta> {
    bundle
        .decision_updates
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter(|decision| decision.outcome == "PENDING")
        .filter_map(|decision| decision.payload_json.as_ref())
        .filter_map(|payload| payload.get("deltas"))
        .filter_map(|deltas| deltas.get("canonDelta").cloned())
        .filter_map(|deltas| {
            serde_json::from_value::<Vec<crate::generated::types::CanonDelta>>(deltas).ok()
        })
        .flatten()
        .collect()
}

fn materialize_b08_evidence(
    connection: &Connection,
    bundle: &CommitBundle,
    final_chapter: &crate::generated::types::ArtifactEnvelope,
    chapter_id: &str,
    committed_at: &str,
    canon_deltas: &[crate::generated::types::CanonDelta],
) -> Result<i64, CommitError> {
    let records = final_chapter
        .payload
        .get("validatedEvidence")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let body_len = final_chapter
        .payload
        .get("body")
        .and_then(serde_json::Value::as_str)
        .map(|body| body.chars().count() as i64)
        .unwrap_or(0);
    let mut narrative_events = 0;
    for record in &records {
        let evidence_id = record
            .get("evidenceId")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| CommitError::ContractInvalid("B08 evidenceId required".into()))?;
        let range_start = record.get("rangeStart").and_then(serde_json::Value::as_i64);
        let range_end = record.get("rangeEnd").and_then(serde_json::Value::as_i64);
        if !matches!((range_start, range_end), (Some(start), Some(end)) if start >= 0 && start <= end && end <= body_len)
        {
            return Err(CommitError::ContractInvalid(
                "B08 exact evidence range invalid".into(),
            ));
        }
        if record.get("eventType").is_some() {
            materialize_main_event(
                connection,
                bundle,
                final_chapter,
                chapter_id,
                record,
                committed_at,
                canon_deltas,
            )?;
            narrative_events += 1;
        }
        connection.execute(
            "INSERT OR REPLACE INTO canon_evidence(evidence_id,project_id,fact_id,relation_id,event_id,final_chapter_id,source_artifact_id,source_version,evidence_type,quote,range_start,range_end,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            libsql_rusqlite::params![
                evidence_id,
                bundle.project_id,
                record.get("factId").and_then(serde_json::Value::as_str),
                record.get("relationId").and_then(serde_json::Value::as_str),
                record.get("eventId").and_then(serde_json::Value::as_str),
                chapter_id,
                final_chapter.artifact_id,
                final_chapter.version,
                record.get("evidenceType").and_then(serde_json::Value::as_str).unwrap_or("ACTUAL_NARRATIVE"),
                record.get("quote").and_then(serde_json::Value::as_str),
                range_start,
                range_end,
                committed_at,
            ],
        )?;
    }
    for record in final_chapter
        .payload
        .get("validatedObligationEvidence")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        let evidence_id = record
            .get("evidenceId")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                CommitError::ContractInvalid("B08 obligation evidenceId required".into())
            })?;
        let obligation_id = record
            .get("obligationId")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| CommitError::ContractInvalid("B08 obligationId required".into()))?;
        let range_start = record.get("rangeStart").and_then(serde_json::Value::as_i64);
        let range_end = record.get("rangeEnd").and_then(serde_json::Value::as_i64);
        if !matches!((range_start, range_end), (Some(start), Some(end)) if start >= 0 && start <= end && end <= body_len)
        {
            return Err(CommitError::ContractInvalid(
                "B08 obligation evidence range invalid".into(),
            ));
        }
        connection.execute(
            "INSERT OR REPLACE INTO obligation_evidence(evidence_id,project_id,obligation_id,evidence_type,artifact_id,version,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            libsql_rusqlite::params![
                evidence_id,bundle.project_id,obligation_id,
                record.get("evidenceType").and_then(serde_json::Value::as_str).unwrap_or("PROGRESS"),
                final_chapter.artifact_id,final_chapter.version,committed_at
            ],
        )?;
    }
    Ok(narrative_events)
}

/// G1: maps the name the selection used to the entity the work already knows,
/// either from this bundle's new entities or the committed entity table.
fn event_subject_entity(
    connection: &Connection,
    bundle: &CommitBundle,
    name: Option<&str>,
) -> Option<String> {
    let name = name?.trim();
    if name.is_empty() {
        return None;
    }
    if let Some(subject) = bundle
        .canon_delta
        .as_deref()
        .unwrap_or_default()
        .iter()
        .find_map(|delta| {
            let canonical = delta
                .payload_json
                .as_ref()
                .and_then(|payload| payload.get("canonicalName"))
                .and_then(serde_json::Value::as_str);
            (canonical == Some(name) || delta.subject_id.as_deref() == Some(name))
                .then(|| delta.subject_id.clone())
                .flatten()
        })
    {
        return Some(subject);
    }
    connection
        .query_row(
            "SELECT entity_id FROM canon_entities WHERE project_id=?1 AND (entity_id=?2 OR canonical_name=?2) LIMIT 1",
            libsql_rusqlite::params![bundle.project_id, name],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
}

fn materialize_main_event(
    connection: &Connection,
    bundle: &CommitBundle,
    chapter: &ArtifactEnvelope,
    chapter_id: &str,
    record: &serde_json::Value,
    committed_at: &str,
    canon_deltas: &[crate::generated::types::CanonDelta],
) -> Result<(), CommitError> {
    use serde_json::json;
    let invalid = || CommitError::ContractInvalid("B08 main event evidence invalid".into());
    let event_type = record["eventType"]
        .as_str()
        .filter(|value| crate::production::is_main_event_type(value))
        .ok_or_else(invalid)?;
    let run_id = record["modelRunId"].as_str().ok_or_else(invalid)?;
    let job_id = chapter.provenance.job_id.as_deref().ok_or_else(invalid)?;
    let quote = record["quote"].as_str().ok_or_else(invalid)?;
    let outcome = record["outcomeQuote"].as_str().ok_or_else(invalid)?;
    let body = chapter.payload["body"].as_str().ok_or_else(invalid)?;
    let (start, end) = (
        record["rangeStart"].as_u64().ok_or_else(invalid)?,
        record["rangeEnd"].as_u64().ok_or_else(invalid)?,
    );
    let binding = record["factId"]
        .as_str()
        .map(|fact_id| {
            canon_deltas
                .iter()
                .find(|delta| {
                    delta.fact_id == fact_id
                        && delta.valid_from_chapter_id.as_deref() == Some(chapter_id)
                        && delta.event_type.is_none()
                        && record["relationId"] == json!(delta.relation_id)
                        && delta.payload_json.as_ref().is_some_and(|payload| {
                            payload.get("eventId") == Some(&json!(format!("event:{fact_id}")))
                                && payload.get("evidenceRange").is_some_and(|span| {
                                    span["start"] == start
                                        && span["end"] == end
                                        && span["quote"] == quote
                                })
                        })
                })
                .ok_or_else(invalid)
        })
        .transpose()?;
    let event_id = binding.map_or_else(
        || format!("event:{}:main", chapter.artifact_id),
        |delta| format!("event:{}", delta.fact_id),
    );
    if record["eventId"] != event_id
        || (binding.is_none() && (!record["factId"].is_null() || !record["relationId"].is_null()))
        || !(4..=160).contains(&outcome.chars().count())
        || !quote.contains(outcome)
        || !(1..=400).contains(&end.saturating_sub(start))
        || body
            .chars()
            .skip(start as usize)
            .take((end - start) as usize)
            .collect::<String>()
            != quote
        || bundle
            .receipt_draft
            .as_ref()
            .is_none_or(|draft| draft.domain != "B08_CHAPTER_PRODUCTION")
    {
        return Err(invalid());
    }
    let mut selected = json!({"eventId":event_id,"eventType":event_type,"modelRunId":run_id,
        "outcomeQuote":outcome,"evidence":{"start":start,"end":end,"quote":quote},
        "subject":record.get("subject").cloned().unwrap_or(serde_json::Value::Null),
        "storyTime":record.get("storyTime").cloned().unwrap_or(serde_json::Value::Null)});
    if let Some(delta) = binding {
        selected["factId"] = json!(delta.fact_id);
    }
    let audit_ref = &chapter.payload["auditRef"];
    let bound = bundle.artifacts.iter().any(|audit| {
        audit.artifact_type == ArtifactType::ReviewReport
            && audit_ref["artifactId"] == audit.artifact_id
            && audit_ref["version"] == audit.version
            && audit_ref["payloadHash"] == audit.payload_hash
            && audit
                .payload
                .pointer("/audit/normalization/mainEventSelection")
                .is_some_and(|recorded| {
                    // G1 keys were added later; a bundle staged before them
                    // still matches on the original selection fields.
                    let strip = |value: &serde_json::Value| {
                        let mut value = value.clone();
                        if let Some(map) = value.as_object_mut() {
                            map.remove("subject");
                            map.remove("storyTime");
                        }
                        value
                    };
                    strip(recorded) == strip(&selected)
                })
    });
    let run_recorded: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM model_runs WHERE project_id=?1 AND model_run_id=?2 AND job_id=?3 AND capability='SELECT_MAIN_EVENT' AND status='COMPLETED')",
        libsql_rusqlite::params![bundle.project_id, run_id, job_id],
        |row| row.get(0),
    )?;
    if !bound || !run_recorded {
        return Err(invalid());
    }
    let staged_payload = binding.and_then(|delta| delta.payload_json.as_ref());
    let mut annotation = staged_payload
        .and_then(|payload| payload.get("event"))
        .and_then(serde_json::Value::as_object)
        .cloned()
        .unwrap_or_default();
    annotation.insert("eventTypeSource".into(), json!("model_selection"));
    annotation.insert("modelRunId".into(), json!(run_id));
    annotation.insert("outcomeQuote".into(), json!(outcome));
    let mut payload = staged_payload.map_or_else(|| json!({}), |staged| json!(staged));
    payload["event"] = json!(annotation);
    payload["evidenceRange"] = selected["evidence"].clone();
    let object = binding
        .and_then(|delta| delta.object_json.as_ref())
        .map(serde_json::to_string)
        .transpose()?
        .unwrap_or_else(|| "{}".into());
    // G1: the selected sentence's subject becomes the event's entity when the
    // work knows it; a fact-bound event keeps its fact's subject.
    let subject = event_subject_entity(
        connection,
        bundle,
        record.get("subject").and_then(serde_json::Value::as_str),
    )
    .or_else(|| binding.and_then(|delta| delta.subject_id.clone()));
    let story_time = record
        .get("storyTime")
        .and_then(serde_json::Value::as_str)
        .or_else(|| {
            staged_payload
                .and_then(|payload| payload.get("storyTime"))
                .and_then(serde_json::Value::as_str)
        });
    let story_time_end = staged_payload
        .and_then(|payload| payload.get("storyTimeEnd"))
        .and_then(serde_json::Value::as_str)
        .or(story_time);
    connection.execute(
        "INSERT INTO canon_events(event_id,project_id,chapter_id,event_type,subject_id,object_json,story_time,story_time_end,payload_json,source_artifact_id,source_version,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12) ON CONFLICT(event_id) DO UPDATE SET chapter_id=excluded.chapter_id,event_type=excluded.event_type,subject_id=excluded.subject_id,object_json=excluded.object_json,story_time=excluded.story_time,story_time_end=excluded.story_time_end,payload_json=excluded.payload_json,source_artifact_id=excluded.source_artifact_id,source_version=excluded.source_version",
        libsql_rusqlite::params![event_id, bundle.project_id, chapter_id, event_type, subject, object, story_time, story_time_end, payload.to_string(), chapter.artifact_id, chapter.version, committed_at],
    )?;
    Ok(())
}

fn load_artifact_envelope(
    connection: &Connection,
    project_id: &str,
    artifact_id: &str,
    version: i64,
) -> Result<ArtifactEnvelope, CommitError> {
    let row: Option<(
        String,
        String,
        String,
        String,
        i64,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        String,
        String,
        Option<String>,
    )> = connection
        .query_row(
            "SELECT artifact_id,project_id,artifact_type,scope_key,version,schema_version,artifact_status,semantic_lifecycle,authority_level,payload_hash,provenance_json,created_at,committed_at FROM artifacts WHERE project_id=?1 AND artifact_id=?2 AND version=?3",
            libsql_rusqlite::params![project_id, artifact_id, version],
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
        artifact_id,
        project_id,
        artifact_type,
        scope_key,
        version,
        schema_version,
        artifact_status,
        semantic_lifecycle,
        authority_level,
        payload_hash,
        provenance_json,
        created_at,
        committed_at,
    )) = row
    else {
        return Err(CommitError::ContractInvalid(
            "artifact not found for revision confirmation".into(),
        ));
    };
    let payload_json: Option<String> = connection
        .query_row(
            "SELECT payload_json FROM artifact_payloads WHERE artifact_id=?1 AND version=?2",
            libsql_rusqlite::params![artifact_id, version],
            |row| row.get(0),
        )
        .optional()?;
    let payload_json = payload_json.ok_or_else(|| {
        CommitError::ContractInvalid("artifact payload not found for revision confirmation".into())
    })?;
    let scope: serde_json::Value = serde_json::from_str(&scope_key)?;
    let payload: serde_json::Value = serde_json::from_str(&payload_json)?;
    let provenance: serde_json::Value = serde_json::from_str(&provenance_json)?;
    let envelope = serde_json::json!({
        "artifactId": artifact_id,
        "projectId": project_id,
        "artifactType": artifact_type,
        "scope": scope,
        "version": version,
        "schemaVersion": schema_version,
        "artifactStatus": artifact_status,
        "semanticLifecycle": semantic_lifecycle,
        "authorityLevel": authority_level,
        "payload": payload,
        "payloadHash": payload_hash,
        "dependencyRefs": [],
        "provenance": provenance,
        "createdAt": created_at,
        "committedAt": committed_at
    });
    serde_json::from_value(envelope).map_err(CommitError::from)
}

/// RV-04: after the author confirms a revision's pending facts, write the
/// evidence and main event for that revision in the same commit transaction.
/// Unconfirmed or discarded revisions never write either.
pub(crate) fn materialize_confirmed_revision_evidence(
    connection: &Connection,
    project_id: &str,
    final_ref: &serde_json::Value,
    canon_deltas: &[crate::generated::types::CanonDelta],
    committed_at: &str,
) -> Result<i64, CommitError> {
    let artifact_id = final_ref["artifactId"].as_str().ok_or_else(|| {
        CommitError::ContractInvalid("revision decision missing final artifact id".into())
    })?;
    let version = final_ref["version"].as_i64().ok_or_else(|| {
        CommitError::ContractInvalid("revision decision missing final artifact version".into())
    })?;
    let final_artifact = load_artifact_envelope(connection, project_id, artifact_id, version)?;
    let chapter_id = final_artifact
        .scope
        .chapter_id
        .clone()
        .ok_or_else(|| CommitError::ContractInvalid("final chapter scope missing".into()))?;
    // Legacy or synthetic final artifacts without an auditRef carry no
    // evidence to materialize; real B08 finals always carry one.
    let (Some(audit_id), Some(audit_version)) = (
        final_artifact.payload["auditRef"]["artifactId"].as_str(),
        final_artifact.payload["auditRef"]["version"].as_i64(),
    ) else {
        return Ok(0);
    };
    let audit_artifact =
        load_artifact_envelope(connection, project_id, audit_id, audit_version)?;
    let bundle = CommitBundle {
        commit_id: format!("commit:revision-evidence:{artifact_id}"),
        project_id: project_id.to_string(),
        command_id: format!("command:revision-evidence:{artifact_id}"),
        idempotency_key: format!("revision-evidence:{artifact_id}"),
        expected_project_revision: None,
        contract_version: "m0a.v1".into(),
        created_at: committed_at.to_string(),
        artifacts: vec![final_artifact.clone(), audit_artifact],
        head_updates: None,
        canon_delta: Some(canon_deltas.to_vec()),
        obligation_delta: None,
        foreshadow_delta: None,
        knowledge_delta: None,
        state_delta: None,
        dependency_edges: None,
        job_updates: None,
        decision_updates: None,
        reader_desire_delta: None,
        gate_certificates: None,
        receipt_draft: Some(ReceiptDraft {
            domain: "B08_CHAPTER_PRODUCTION".into(),
            receipt_id: None,
            artifact_refs: None,
            payload: None,
        }),
    };
    connection.execute(
        "DELETE FROM canon_evidence WHERE project_id=?1 AND final_chapter_id=?2",
        libsql_rusqlite::params![project_id, chapter_id],
    )?;
    let new_event_ids = canon_deltas
        .iter()
        .filter(|delta| delta.event_type.is_some())
        .map(|delta| {
            delta
                .payload_json
                .as_ref()
                .and_then(|payload| payload.get("eventId"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("event:{}", delta.fact_id))
        })
        .collect::<std::collections::HashSet<_>>();
    let existing_event_ids = {
        let mut statement = connection.prepare(
            "SELECT event_id FROM canon_events WHERE project_id=?1 AND chapter_id=?2",
        )?;
        let rows = statement.query_map(
            libsql_rusqlite::params![project_id, chapter_id],
            |row| row.get::<_, String>(0),
        )?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for event_id in existing_event_ids {
        if !new_event_ids.contains(&event_id) {
            connection.execute(
                "DELETE FROM canon_events WHERE project_id=?1 AND event_id=?2",
                libsql_rusqlite::params![project_id, event_id],
            )?;
        }
    }
    materialize_b08_evidence(
        connection,
        &bundle,
        &final_artifact,
        &chapter_id,
        committed_at,
        canon_deltas,
    )
}

/// RV-04 read-only diagnostic for historical rows written before chapter-order
/// guards existed. It never mutates the database.
pub fn diagnose_canon_temporal_anomalies(
    connection: &Connection,
    project_id: &str,
) -> Result<serde_json::Value, CommitError> {
    let mut inverted_facts = Vec::new();
    {
        let mut statement = connection.prepare(
            "SELECT f.fact_id, f.superseded_by,
                    (SELECT chapter_no FROM chapters WHERE project_id=f.project_id AND chapter_id=f.valid_from_chapter_id),
                    (SELECT chapter_no FROM chapters WHERE project_id=f.project_id AND chapter_id=s.valid_from_chapter_id)
             FROM canon_facts f JOIN canon_facts s ON s.project_id=f.project_id AND s.fact_id=f.superseded_by
             WHERE f.project_id=?1 AND f.superseded_by IS NOT NULL
               AND (SELECT chapter_no FROM chapters WHERE project_id=f.project_id AND chapter_id=f.valid_from_chapter_id)
                 > (SELECT chapter_no FROM chapters WHERE project_id=f.project_id AND chapter_id=s.valid_from_chapter_id)",
        )?;
        let rows = statement.query_map([project_id], |row| {
            Ok(serde_json::json!({
                "factId": row.get::<_, String>(0)?,
                "supersededBy": row.get::<_, String>(1)?,
                "factChapterNo": row.get::<_, Option<i64>>(2)?,
                "supersederChapterNo": row.get::<_, Option<i64>>(3)?
            }))
        })?;
        for row in rows {
            inverted_facts.push(row?);
        }
    }
    let mut current_relation_conflicts = Vec::new();
    {
        let mut statement = connection.prepare(
            "SELECT subject_id, predicate, object_id, COUNT(*) FROM canon_relations
             WHERE project_id=?1 AND superseded_by IS NULL GROUP BY subject_id, predicate, object_id HAVING COUNT(*) > 1",
        )?;
        let rows = statement.query_map([project_id], |row| {
            Ok(serde_json::json!({
                "subjectId": row.get::<_, String>(0)?,
                "predicate": row.get::<_, String>(1)?,
                "objectId": row.get::<_, String>(2)?,
                "currentCount": row.get::<_, i64>(3)?
            }))
        })?;
        for row in rows {
            current_relation_conflicts.push(row?);
        }
    }
    let orphan_evidence: i64 = connection.query_row(
        "SELECT COUNT(*) FROM canon_evidence e WHERE e.project_id=?1 AND (
            (e.fact_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM canon_facts f WHERE f.project_id=e.project_id AND f.fact_id=e.fact_id))
            OR (e.relation_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM canon_relations r WHERE r.project_id=e.project_id AND r.relation_id=e.relation_id))
            OR (e.event_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM canon_events v WHERE v.project_id=e.project_id AND v.event_id=e.event_id))
         )",
        [project_id],
        |row| row.get(0),
    )?;
    Ok(serde_json::json!({
        "projectId": project_id,
        "invertedSupersedeFacts": inverted_facts,
        "currentRelationConflicts": current_relation_conflicts,
        "orphanEvidenceCount": orphan_evidence
    }))
}

fn read_head_changes(
    connection: &Connection,
    bundle: &CommitBundle,
) -> Result<Vec<HeadChange>, CommitError> {
    bundle
        .head_updates
        .as_ref()
        .map(|heads| {
            heads
                .iter()
                .map(|head| {
                    let artifact_type = enum_string(&head.artifact_type)?;
                    let scope_level = enum_string(&head.scope.level)?;
                    let scope_key = scope_key(&head.scope)?;
                    let (artifact_id, version, payload_hash): (String, i64, String) = connection
                        .query_row(
                            "SELECT artifact_id, version, payload_hash FROM canonical_heads WHERE project_id = ?1 AND artifact_type = ?2 AND scope_level = ?3 AND scope_key = ?4",
                            libsql_rusqlite::params![bundle.project_id, artifact_type, scope_level, scope_key],
                            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                        )?;
                    let mut actual = head.clone();
                    actual.artifact_id = artifact_id;
                    actual.version = version;
                    actual.payload_hash = payload_hash;
                    Ok(actual)
                })
                .collect()
        })
        .unwrap_or_else(|| Ok(Vec::new()))
}

/// Runs the stable-id boundary check over every scope binding in an artifact.
/// Prefixed references are authoritative and must be well-formed opaque ids;
/// malformed prefixed references (`vol:1`-style) are rejected before persistence.
/// Bare legacy references are tolerated by `validate_scope_binding` (which owns
/// the strict-vs-legacy decision), so this simply delegates wholesale.
fn validate_artifact_scope_bindings(
    artifact: &crate::generated::types::ArtifactEnvelope,
) -> Result<(), CommitError> {
    let scope = &artifact.scope;
    let check = |scope_level: &ArtifactScopeLevel, id: &str| -> Result<(), CommitError> {
        crate::stable_id::validate_scope_binding(id).map_err(|_| {
            CommitError::ContractInvalid(format!(
                "scope {scope_level:?} id is not a well-formed opaque stable id: {id}"
            ))
        })?;
        Ok(())
    };
    for (scope_level, id) in [
        (&ArtifactScopeLevel::Book, scope.book_id.as_deref()),
        (&ArtifactScopeLevel::Volume, scope.volume_id.as_deref()),
        (&ArtifactScopeLevel::Arc, scope.arc_id.as_deref()),
        (&ArtifactScopeLevel::Chapter, scope.chapter_id.as_deref()),
        (&ArtifactScopeLevel::Entity, scope.entity_id.as_deref()),
    ] {
        if let Some(id) = id {
            check(scope_level, id)?;
        }
    }
    Ok(())
}
