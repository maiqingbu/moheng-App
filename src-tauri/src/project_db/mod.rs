pub mod connection;
pub mod paths;
pub mod read_pool;

pub use read_pool::ReadPool;

use crate::catalog::CatalogRepository;
use crate::commit::{CommitError, CommitService};
pub use crate::commit::{ProjectCommandOutcome, ProjectCommandSpec};
use crate::generated::types::{ProjectCommandReceipt, ProjectCommandReceiptControlResult};
use crate::hash::sha256_canonical;
use crate::repositories::ops::record_runtime_profile;
pub use connection::DatabaseError;
use connection::{migrate_project, open_connection, project_needs_migration, quick_check};
use libsql_rusqlite::{Connection, OptionalExtension};
use paths::{AppPaths, PathError};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// Fixed read-time timestamp used when a read does not carry a caller-supplied
/// wall-clock value. Reading the catalog's authoritative `project_path` does not
/// depend on the wall clock, so a constant is safe and keeps reads deterministic.
const DEFAULT_NOW: &str = "1970-01-01T00:00:00Z";

/// Canonical project title used by every project-creation path.
///
/// A blank title is valid user input at the launch step, but it must never
/// become a blank identity in either the project database or the catalog.
pub fn normalize_project_title(title: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        "未命名作品".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Rebuildable runtime-state projection read back from a project's own DB.
/// Derived from project_runtime_state; never a second authority.
pub struct LibraryRuntimeProjection {
    pub current_phase: String,
    pub run_state: String,
    pub block_reason: Option<String>,
    pub signing_status: String,
    /// Persisted creation mode: AUTHOR DIRECTOR (default) or AUTO.
    pub mode: String,
    pub committed_chapters: i64,
    pub candidate_chapters: i64,
    pub total_words: i64,
    pub total_cost_cents: i64,
    pub progress: f64,
    pub generated_revision: i64,
}

impl Default for LibraryRuntimeProjection {
    fn default() -> Self {
        Self {
            current_phase: "SETUP".to_string(),
            run_state: "IDLE".to_string(),
            block_reason: None,
            signing_status: "NOT_STARTED".to_string(),
            mode: "DIRECTOR".to_string(),
            committed_chapters: 0,
            candidate_chapters: 0,
            total_words: 0,
            total_cost_cents: 0,
            progress: 0.0,
            generated_revision: 0,
        }
    }
}

/// Normalizes a persisted project mode. Unknown or legacy values fall back to DIRECTOR.
pub fn normalized_project_mode(raw: Option<&str>) -> String {
    let value = raw.unwrap_or("").trim();
    let parsed = serde_json::from_str::<String>(value).unwrap_or_else(|_| value.to_string());
    if parsed.trim().eq_ignore_ascii_case("AUTO") {
        "AUTO".to_string()
    } else {
        "DIRECTOR".to_string()
    }
}

/// Controlled, non-catalog-derived projection that backs the project library.
/// `revision` is the project's authoritative revision; `runtime` is None when the
/// project has not yet produced a runtime-state row (fresh M0B project).
#[derive(Default)]
pub struct LibraryProjection {
    pub revision: i64,
    pub runtime: Option<LibraryRuntimeProjection>,
}

pub struct ProjectHandle {
    connection: Connection,
    project_id: String,
    writers: Arc<WriterRegistry>,
    /// ADR-033 pause marker owned by this handle (A-01): only the handle that
    /// paused its writer may clear that marker.
    pause_token: Mutex<Option<u64>>,
}

impl Deref for ProjectHandle {
    type Target = Connection;

    fn deref(&self) -> &Self::Target {
        &self.connection
    }
}

impl Drop for ProjectHandle {
    fn drop(&mut self) {
        let token = self
            .pause_token
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        self.writers.release_owned(&self.project_id, token);
    }
}

impl ProjectHandle {
    /// ADR-033：模型发送期间释放项目写入权，让用户的保存可以立即完成。
    /// 连接本身保持打开；`paused` 标记让 FX-15 的暂停/取消仍能识别出
    /// “本章生产仍在运行”。
    pub fn pause_writer(&self) {
        let token = self.writers.pause(&self.project_id);
        if let Ok(mut slot) = self.pause_token.lock() {
            if let Some(previous) = slot.replace(token) {
                self.writers.unpause(&self.project_id, previous);
            }
        } else {
            // The handle's own slot is poisoned; do not leak this pause marker.
            self.writers.unpause(&self.project_id, token);
        }
    }

    /// 发送结束后按 ADR-032 有界等待重新取得写入权。调用方必须在本方法返回
    /// `Ok` 之后才能继续使用连接写库。
    pub fn resume_writer(&self) -> Result<(), ManagerError> {
        let result = self.writers.acquire(&self.project_id, true);
        if result.is_ok() {
            self.clear_pause_marker();
        }
        result
    }

    /// 一次非阻塞的写入权尝试：暂存回复后的退避重试使用它，避免每次重试都
    /// 再等满 [`WRITER_WAIT_TIMEOUT`]。
    pub fn try_resume_writer(&self) -> Result<(), ManagerError> {
        let result = self.writers.acquire(&self.project_id, false);
        if result.is_ok() {
            self.clear_pause_marker();
        }
        result
    }

    fn clear_pause_marker(&self) {
        if let Ok(mut slot) = self.pause_token.lock() {
            if let Some(token) = slot.take() {
                self.writers.unpause(&self.project_id, token);
            }
        }
    }
}

/// One writer per project. A request for a held project waits (bounded by
/// [`WRITER_WAIT_TIMEOUT`]) for the holder to release; see ADR-032.
#[derive(Default)]
struct WriterRegistry {
    holders: Mutex<HashMap<String, ThreadId>>,
    /// Projects with handles that released the writer for a model call (ADR-033).
    /// Each pause marker is keyed by a per-handle token (A-01): `acquire` ignores
    /// the map so another writer may enter, `is_held` reports it so FX-15 control
    /// still sees a running chapter production, and only the pause owner (or a
    /// dropped owner handle) can clear its own marker.
    paused: Mutex<HashMap<String, HashSet<u64>>>,
    next_pause_token: AtomicU64,
    released: Condvar,
}

impl WriterRegistry {
    fn acquire(&self, project_id: &str, wait: bool) -> Result<(), ManagerError> {
        let current = std::thread::current().id();
        let deadline = Instant::now() + WRITER_WAIT_TIMEOUT;
        let mut holders = self
            .holders
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)?;
        loop {
            match holders.get(project_id) {
                None => {
                    holders.insert(project_id.to_string(), current);
                    return Ok(());
                }
                // Waiting on our own lease could never succeed.
                Some(holder) if wait && *holder == current => {
                    return Err(ManagerError::AlreadyOpen)
                }
                Some(_) => {}
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if !wait || remaining.is_zero() {
                return Err(ManagerError::ProjectBusy);
            }
            holders = self
                .released
                .wait_timeout(holders, remaining)
                .map_err(|_| ManagerError::WriterLockPoisoned)?
                .0;
        }
    }

    fn release(&self, project_id: &str) {
        if let Ok(mut holders) = self.holders.lock() {
            if holders.get(project_id) == Some(&std::thread::current().id()) {
                holders.remove(project_id);
            }
        }
        // `release` is only used by paths that acquired the writer themselves
        // and never paused; a failed open on another thread must not clear a
        // production handle's pause marker (A-01).
        self.released.notify_all();
    }

    /// Release only if this thread actually holds the project. A handle that
    /// paused its writer before sending must not release a writer another
    /// thread acquired in the meantime (ADR-033), nor clear a pause marker it
    /// does not own (A-01).
    fn release_owned(&self, project_id: &str, pause_token: Option<u64>) {
        if let Ok(mut holders) = self.holders.lock() {
            if holders.get(project_id) == Some(&std::thread::current().id()) {
                holders.remove(project_id);
            }
        }
        if let Some(token) = pause_token {
            self.unpause(project_id, token);
        }
        self.released.notify_all();
    }

    /// ADR-033: drop the writer for a model call but keep the project marked as
    /// in use for the FX-15 control channel. Returns this pause marker's token.
    fn pause(&self, project_id: &str) -> u64 {
        let token = self.next_pause_token.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut paused) = self.paused.lock() {
            paused
                .entry(project_id.to_string())
                .or_default()
                .insert(token);
        }
        if let Ok(mut holders) = self.holders.lock() {
            if holders.get(project_id) == Some(&std::thread::current().id()) {
                holders.remove(project_id);
            }
        }
        self.released.notify_all();
        token
    }

    fn unpause(&self, project_id: &str, token: u64) {
        if let Ok(mut paused) = self.paused.lock() {
            if let Some(tokens) = paused.get_mut(project_id) {
                tokens.remove(&token);
                if tokens.is_empty() {
                    paused.remove(project_id);
                }
            }
        }
    }

    fn is_held(&self, project_id: &str) -> Result<bool, ManagerError> {
        let held = self
            .holders
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)?
            .contains_key(project_id);
        if held {
            return Ok(true);
        }
        Ok(self
            .paused
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)?
            .get(project_id)
            .is_some_and(|tokens| !tokens.is_empty()))
    }
}

/// RAII guard over a pooled read-only connection. Obtained from
/// [`ProjectManager::read_lease`]; the connection is returned to the pool when
/// the guard is dropped, so a production caller that forgets an explicit release
/// can never leak a live handle and drive the pool to `Exhausted`.
pub struct ReadLease {
    project_id: String,
    connection: Option<Connection>,
    pool: Arc<Mutex<read_pool::ReadPool>>,
}

impl std::ops::Deref for ReadLease {
    type Target = Connection;
    fn deref(&self) -> &Self::Target {
        self.connection.as_ref().expect("lease connection present")
    }
}

impl Drop for ReadLease {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            if let Ok(mut pool) = self.pool.lock() {
                pool.release(&self.project_id, connection);
            }
        }
    }
}

#[derive(Clone)]
pub struct ProjectManager {
    paths: AppPaths,
    writers: Arc<WriterRegistry>,
    production_control_lock: Arc<ProductionControlLockRegistry>,
    read_pool: Arc<Mutex<read_pool::ReadPool>>,
    maintenance: Arc<Mutex<HashSet<String>>>,
    restore_test_hook: Arc<Mutex<Option<RestoreTestHook>>>,
    production_control_commit_test_hook: Arc<Mutex<Option<ProductionControlCommitTestHook>>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionControlRequestOutcome {
    Requested {
        job_id: String,
    },
    NotRunning,
    Replayed {
        accepted: bool,
        job_id: Option<String>,
    },
    Conflict,
    Pending,
}

pub struct ProductionControlCommand<'a> {
    pub project_id: &'a str,
    pub action: &'a str,
    pub job_id: &'a str,
    pub command_id: &'a str,
    pub idempotency_key: &'a str,
    pub request_digest: &'a str,
    pub requested_at: &'a str,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProductionControlRequest {
    pub action: String,
    pub command_id: String,
    pub idempotency_key: String,
    pub request_digest: String,
    pub job_id: String,
    pub requested_at: String,
    #[serde(default = "default_production_control_accepted")]
    pub accepted: bool,
}

fn default_production_control_accepted() -> bool {
    true
}

pub fn production_control_result(
    action: &str,
    job_id: &str,
    applied: bool,
) -> ProjectCommandReceiptControlResult {
    let cancelled = action == "CANCEL";
    ProjectCommandReceiptControlResult {
        job_id: job_id.into(),
        control: action.into(),
        applied,
        action_status: if !applied {
            "PRODUCTION_CONTROL_NOT_ACCEPTED".into()
        } else if cancelled {
            "PRODUCTION_CANCELLED".into()
        } else {
            "PRODUCTION_PAUSED".into()
        },
        message: if !applied {
            if cancelled {
                "本章正文已提交或作业已结束，取消未生效。".into()
            } else {
                "本章作业已结束，暂停未生效。".into()
            }
        } else if cancelled {
            "本章生成已取消，未提交任何正文。".into()
        } else {
            "本章生成已暂停，可以稍后继续。".into()
        },
    }
}

#[derive(Default, Serialize, Deserialize)]
struct ProductionControlFile {
    #[serde(default)]
    pending: Option<ProductionControlRequest>,
}

/// Holds the short per-process serialization boundary shared by control
/// requests and the final production commit.
pub struct ProductionControlGuard {
    registry: Arc<ProductionControlLockRegistry>,
    project_id: String,
}

#[derive(Default)]
struct ProductionControlLockRegistry {
    held: Mutex<HashSet<String>>,
    released: Condvar,
}

impl ProductionControlLockRegistry {
    fn acquire(self: &Arc<Self>, project_id: &str) -> Result<ProductionControlGuard, ManagerError> {
        let mut held = self
            .held
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)?;
        while held.contains(project_id) {
            held = self
                .released
                .wait(held)
                .map_err(|_| ManagerError::WriterLockPoisoned)?;
        }
        held.insert(project_id.to_string());
        Ok(ProductionControlGuard {
            registry: Arc::clone(self),
            project_id: project_id.to_string(),
        })
    }
}

impl Drop for ProductionControlGuard {
    fn drop(&mut self) {
        if let Ok(mut held) = self.registry.held.lock() {
            held.remove(&self.project_id);
        }
        self.registry.released.notify_all();
    }
}

/// Upper bound a writer request waits for another holder to release the
/// project before failing with [`ManagerError::ProjectBusy`] (ADR-032).
pub const WRITER_WAIT_TIMEOUT: Duration = Duration::from_secs(3);

pub type RestoreTestHook = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;
pub type ProductionControlCommitTestHook = Box<dyn FnOnce() + Send>;

pub struct ProjectMaintenanceGuard {
    maintenance: Arc<Mutex<HashSet<String>>>,
    project_id: String,
}

impl Drop for ProjectMaintenanceGuard {
    fn drop(&mut self) {
        if let Ok(mut projects) = self.maintenance.lock() {
            projects.remove(&self.project_id);
        }
    }
}

impl ProjectManager {
    pub fn begin_maintenance(
        &self,
        project_id: &str,
    ) -> Result<ProjectMaintenanceGuard, ManagerError> {
        let mut maintenance = self
            .maintenance
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)?;
        if !maintenance.insert(project_id.to_string()) {
            return Err(ManagerError::ProjectCommand(
                "RESTORE_ALREADY_IN_PROGRESS".into(),
            ));
        }
        Ok(ProjectMaintenanceGuard {
            maintenance: Arc::clone(&self.maintenance),
            project_id: project_id.to_string(),
        })
    }
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths,
            writers: Arc::new(WriterRegistry::default()),
            production_control_lock: Arc::new(ProductionControlLockRegistry::default()),
            read_pool: Arc::new(Mutex::new(read_pool::ReadPool::new(16, 4))),
            maintenance: Arc::new(Mutex::new(HashSet::new())),
            restore_test_hook: Arc::new(Mutex::new(None)),
            production_control_commit_test_hook: Arc::new(Mutex::new(None)),
        }
    }

    #[doc(hidden)]
    pub fn set_restore_test_hook(&self, hook: Option<RestoreTestHook>) -> Result<(), ManagerError> {
        *self
            .restore_test_hook
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)? = hook;
        Ok(())
    }

    #[doc(hidden)]
    pub fn set_production_control_commit_test_hook(
        &self,
        hook: Option<ProductionControlCommitTestHook>,
    ) -> Result<(), ManagerError> {
        *self
            .production_control_commit_test_hook
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)? = hook;
        Ok(())
    }

    #[doc(hidden)]
    pub fn run_production_control_commit_test_hook(&self) -> Result<(), ManagerError> {
        let hook = self
            .production_control_commit_test_hook
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)?
            .take();
        if let Some(hook) = hook {
            hook();
        }
        Ok(())
    }

    /// Whether some command currently holds this project's writer.
    pub fn writer_is_held(&self, project_id: &str) -> Result<bool, ManagerError> {
        self.writers.is_held(project_id)
    }

    /// ADR-033: a chapter production releases the project writer while a model
    /// reply is in flight, so "running" is read from the writer registry, which
    /// keeps the `paused` marker for exactly that window.
    pub fn production_is_running(
        &self,
        project_id: &str,
        _now: &str,
    ) -> Result<bool, ManagerError> {
        self.writers.is_held(project_id)
    }

    pub fn lock_production_control(
        &self,
        project_id: &str,
    ) -> Result<ProductionControlGuard, ManagerError> {
        self.production_control_lock.acquire(project_id)
    }

    fn production_control_path(
        &self,
        project_id: &str,
    ) -> Result<std::path::PathBuf, ManagerError> {
        Ok(self
            .resolve_registered_project_path(project_id)?
            .join("control")
            .join("production-control.json"))
    }

    /// FX-15: records one pause/cancel signal for the exact chapter job that
    /// currently holds the writer. A different request cannot replace a
    /// pending signal before its CommitService receipt is durable.
    pub fn request_production_control(
        &self,
        guard: &ProductionControlGuard,
        request: ProductionControlCommand<'_>,
    ) -> Result<ProductionControlRequestOutcome, ManagerError> {
        let ProductionControlCommand {
            project_id,
            action,
            job_id,
            command_id,
            idempotency_key,
            request_digest,
            requested_at,
        } = request;
        if guard.project_id != project_id {
            return Err(ManagerError::ProjectCommand(
                "PRODUCTION_CONTROL_PROJECT_MISMATCH".into(),
            ));
        }
        let path = self.production_control_path(project_id)?;
        let mut control_file = Self::read_production_control_file(&path)?;
        if let Some(pending) = control_file.pending.as_ref() {
            if pending.command_id == command_id || pending.idempotency_key == idempotency_key {
                if pending.command_id == command_id
                    && pending.idempotency_key == idempotency_key
                    && pending.request_digest == request_digest
                    && pending.action == action
                    && pending.job_id == job_id
                {
                    return Ok(ProductionControlRequestOutcome::Replayed {
                        accepted: pending.accepted,
                        job_id: Some(pending.job_id.clone()),
                    });
                }
                return Ok(ProductionControlRequestOutcome::Conflict);
            }
            return Ok(ProductionControlRequestOutcome::Pending);
        }

        // FX-15 keys the control channel to the live production holder; ADR-033
        // keeps a `paused` marker while the writer is released for a model
        // call, so this stays true during the whole chapter run.
        let latest_job = if self.writers.is_held(project_id)? {
            self.with_read_connection(project_id, requested_at, |connection| {
                crate::repositories::runtime::DurableJobService::latest_job(connection, project_id)
                    .map_err(|error| ManagerError::ProjectCommand(error.to_string()))
            })?
        } else {
            None
        };
        let active_job_id = latest_job
            .as_ref()
            .and_then(|(latest_id, job_type, status)| {
                (latest_id == job_id
                    && job_type == "CHAPTER"
                    && matches!(status.as_str(), "RUNNING" | "WAITING_MODEL"))
                .then_some(latest_id.clone())
            });
        let accepted = active_job_id.is_some();
        control_file.pending = Some(ProductionControlRequest {
            action: action.into(),
            command_id: command_id.into(),
            idempotency_key: idempotency_key.into(),
            request_digest: request_digest.into(),
            job_id: job_id.into(),
            requested_at: requested_at.into(),
            accepted,
        });
        Self::write_production_control_file(&path, &control_file)?;
        if accepted {
            Ok(ProductionControlRequestOutcome::Requested {
                job_id: job_id.into(),
            })
        } else {
            Ok(ProductionControlRequestOutcome::NotRunning)
        }
    }

    pub fn replay_production_control(
        &self,
        guard: &ProductionControlGuard,
        project_id: &str,
        command_id: &str,
        idempotency_key: &str,
        request_digest: &str,
    ) -> Result<Option<ProductionControlRequestOutcome>, ManagerError> {
        if guard.project_id != project_id {
            return Err(ManagerError::ProjectCommand(
                "PRODUCTION_CONTROL_PROJECT_MISMATCH".into(),
            ));
        }
        let path = self.production_control_path(project_id)?;
        let control_file = Self::read_production_control_file(&path)?;
        Ok(control_file.pending.as_ref().and_then(|pending| {
            if pending.command_id != command_id && pending.idempotency_key != idempotency_key {
                return None;
            }
            if pending.command_id == command_id
                && pending.idempotency_key == idempotency_key
                && pending.request_digest == request_digest
            {
                Some(ProductionControlRequestOutcome::Replayed {
                    accepted: pending.accepted,
                    job_id: Some(pending.job_id.clone()),
                })
            } else {
                Some(ProductionControlRequestOutcome::Conflict)
            }
        }))
    }

    /// Reads the single temporary production control signal without consuming it.
    pub fn peek_production_control(
        &self,
        guard: &ProductionControlGuard,
        project_id: &str,
    ) -> Result<Option<ProductionControlRequest>, ManagerError> {
        if guard.project_id != project_id {
            return Err(ManagerError::ProjectCommand(
                "PRODUCTION_CONTROL_PROJECT_MISMATCH".into(),
            ));
        }
        let path = self.production_control_path(project_id)?;
        Ok(Self::read_production_control_file(&path)?.pending)
    }

    /// Clears a signal only after its authoritative command receipt has committed.
    pub fn clear_production_control(
        &self,
        guard: &ProductionControlGuard,
        project_id: &str,
        idempotency_key: &str,
    ) -> Result<(), ManagerError> {
        if guard.project_id != project_id {
            return Err(ManagerError::ProjectCommand(
                "PRODUCTION_CONTROL_PROJECT_MISMATCH".into(),
            ));
        }
        let path = self.production_control_path(project_id)?;
        let mut control_file = Self::read_production_control_file(&path)?;
        if control_file
            .pending
            .as_ref()
            .is_some_and(|request| request.idempotency_key == idempotency_key)
        {
            control_file.pending = None;
            Self::write_production_control_file(&path, &control_file)?;
        }
        Ok(())
    }

    fn read_production_control_file(path: &Path) -> Result<ProductionControlFile, ManagerError> {
        match std::fs::read_to_string(path) {
            Ok(raw) => {
                let value: serde_json::Value = serde_json::from_str(&raw)
                    .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?;
                if value.get("pending").is_some() {
                    serde_json::from_value(value)
                        .map_err(|error| ManagerError::ProjectCommand(error.to_string()))
                } else if value.get("action").is_some() {
                    Ok(ProductionControlFile {
                        pending: serde_json::from_value(value)
                            .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?,
                    })
                } else {
                    Ok(ProductionControlFile::default())
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(ProductionControlFile::default())
            }
            Err(error) => Err(error.into()),
        }
    }

    fn write_production_control_file(
        path: &Path,
        control_file: &ProductionControlFile,
    ) -> Result<(), ManagerError> {
        let directory = path.parent().ok_or(ManagerError::ProjectNotFound)?;
        std::fs::create_dir_all(directory)?;
        let staging = directory.join("production-control.json.tmp");
        let contents = serde_json::to_vec(control_file)
            .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?;
        {
            let mut file = std::fs::File::create(&staging)?;
            std::io::Write::write_all(&mut file, &contents)?;
            file.sync_all()?;
        }
        std::fs::rename(&staging, path)?;
        Ok(())
    }

    fn acquire_writer(&self, project_id: &str) -> Result<(), ManagerError> {
        self.writers.acquire(project_id, true)
    }

    fn release_writer(&self, project_id: &str) {
        self.writers.release(project_id);
    }

    /// Creates a project using a frozen, atomic staging flow.
    ///
    /// ```text
    /// validate -> temp staging dir -> open/create/migrate/seed project.db
    ///          -> quick_check -> fsync/close -> atomic rename temp -> final
    ///          -> catalog transaction register
    /// ```
    ///
    /// - Catalog registration failure removes the just-finalized directory
    ///   (or leaves a recoverable orphan if removal fails).
    /// - A crash at any point before the atomic rename leaves only a `.staging`
    ///   directory, which [`reconcile`](Self::reconcile) can clean up; a crash
    ///   right after the rename but before register is detectable as a
    ///   catalog-missing create orphan.
    pub fn create(
        &self,
        project_id: &str,
        title: &str,
        now: &str,
    ) -> Result<ProjectHandle, ManagerError> {
        let normalized_title = normalize_project_title(title);
        self.acquire_writer(project_id)?;
        let result = (|| {
            let final_dir = self.paths.project_dir(project_id)?;
            let staging_root = self.paths.staging_dir();
            std::fs::create_dir_all(&staging_root)?;
            // Ensure the projects root exists so the final rename has a parent dir.
            if let Some(parent) = final_dir.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let staging_dir =
                staging_root.join(format!("{project_id}.tmp-{}", now.replace(':', "-")));
            if staging_dir.exists() {
                // A stale staging dir from an interrupted run: remove it before retry.
                std::fs::remove_dir_all(&staging_dir)?;
            }
            std::fs::create_dir_all(&staging_dir)?;
            let database = staging_dir.join("project.db");
            // Build the authoritative DB fully inside staging first. Any failure
            // here (open/create, migrate, quick_check) must abort the create
            // BEFORE the atomic rename, so no partial project dir is ever exposed
            // under its final name.
            (|| -> Result<(), ManagerError> {
                let connection = open_connection(&database, false)?;
                migrate_project(&connection, project_id, &normalized_title, now)?;
                crate::repositories::health::HealthRepository::ensure_current(
                    &connection,
                    project_id,
                    now,
                )
                .map_err(|error| DatabaseError::Integrity(error.to_string()))?;
                record_runtime_profile(&connection, project_id, now)
                    .map_err(|error| DatabaseError::Integrity(error.to_string()))?;
                crate::repositories::ops::SearchService::ensure_projection(
                    &connection,
                    project_id,
                    now,
                )
                .map_err(|error| DatabaseError::Integrity(error.to_string()))?;
                quick_check(&connection)?;
                // Flush WAL into the main DB and close so rename yields a
                // self-contained DB snapshot (no lingering -wal to migrate).
                let _ = connection
                    .execute_batch("PRAGMA wal_checkpoint(FULL); PRAGMA journal_mode = DELETE;");
                drop(connection);
                Ok(())
            })()?;
            // Atomic rename of the fully-initialized directory to its final location.
            std::fs::rename(&staging_dir, &final_dir)?;
            // Register in the catalog inside a guard: if the catalog open/insert
            // fails after the rename, the final dir would otherwise be an orphan.
            // Remove it so no unregistered final project leaks; if removal also
            // fails, reconcile() detects and re-adopts the create orphan.
            if let Err(error) = (|| -> Result<(), ManagerError> {
                let catalog = CatalogRepository::open(&self.paths, now)?;
                CatalogRepository::register_project(
                    &catalog,
                    project_id,
                    &final_dir.to_string_lossy(),
                    &normalized_title,
                    now,
                )?;
                Ok(())
            })() {
                let _ = std::fs::remove_dir_all(&final_dir);
                return Err(error);
            }
            let connection = open_connection(&final_dir.join("project.db"), false)?;
            Ok(ProjectHandle {
                connection,
                project_id: project_id.to_string(),
                writers: Arc::clone(&self.writers),
                pause_token: Mutex::new(None),
            })
        })();
        if result.is_err() {
            self.release_writer(project_id);
        }
        result
    }

    /// Writes only local author instructions. SQLite serializes the short
    /// transaction, while the maintenance gate keeps file moves out of it.
    pub(crate) fn with_owner_correction_write<T>(
        &self,
        project_id: &str,
        apply: impl FnOnce(&Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let result = (|| -> Result<T, ManagerError> {
            let _maintenance = self.begin_maintenance(project_id)?;
            let catalog = open_connection(&self.paths.catalog_db(), true)?;
            if !matches!(CatalogRepository::lifecycle(&catalog, project_id)?.as_deref(), Some("ACTIVE" | "ARCHIVED")) {
                return Err(ManagerError::ProjectNotFound);
            }
            let path = self.resolve_registered_project_path(project_id)?.join("project.db");
            let connection = open_connection(&path, false)?;
            connection.execute_batch("BEGIN IMMEDIATE")?;
            let result = (|| {
                let ready: bool = connection.query_row(
                    "SELECT maintenance_state='READY' FROM project_meta WHERE project_id=?1",
                    [project_id],
                    |row| row.get(0),
                )?;
                if !ready {
                    return Err(ManagerError::ProjectBusy);
                }
                apply(&connection).map_err(ManagerError::ProjectCommand)
            })();
            match result {
                Ok(value) => {
                    connection.execute_batch("COMMIT")?;
                    Ok(value)
                }
                Err(error) => {
                    let _ = connection.execute_batch("ROLLBACK");
                    Err(error)
                }
            }
        })();
        result.map_err(|error| match error {
            ManagerError::ProjectCommand(message) => message,
            other => other.to_string(),
        })
    }

    pub fn open(
        &self,
        project_id: &str,
        title: &str,
        now: &str,
    ) -> Result<ProjectHandle, ManagerError> {
        self.open_internal(project_id, title, now, true)
    }

    fn open_internal(
        &self,
        project_id: &str,
        title: &str,
        now: &str,
        ensure_projection: bool,
    ) -> Result<ProjectHandle, ManagerError> {
        self.acquire_writer(project_id)?;
        let result = (|| {
            // Open-policy gate (M0-03): a DELETING project is no longer
            // producible, so it may be read (UI shows the trashed state) but
            // cannot be opened for writing/migration. ACTIVE and ARCHIVED remain
            // openable. Read-only queries go through read_connection and are not
            // gated here.
            let catalog_path = self.paths.catalog_db();
            if !catalog_path.is_file() {
                return Err(ManagerError::ProjectNotFound);
            }
            let catalog = open_connection(&catalog_path, true)?;
            match CatalogRepository::lifecycle(&catalog, project_id)?.as_deref() {
                Some("ACTIVE") | Some("ARCHIVED") => {}
                _ => return Err(ManagerError::ProjectNotFound),
            }
            drop(catalog);
            // Resolve the authoritative directory from the catalog so the open
            // path can never diverge from what is registered (e.g. after a
            // delete-to-trash relocation or an interrupted duplicate).
            let directory = self.resolve_registered_project_path(project_id)?;
            let database = directory.join("project.db");
            if !database.is_file() {
                return Err(ManagerError::ProjectNotFound);
            }
            let connection = open_connection(&database, false)?;
            // Normal open is a metadata/projection-health path. A full
            // quick_check belongs to explicit recovery/integrity commands; doing
            // it here would scan a 10M-word project on every UI reopen.
            if project_needs_migration(&connection)? {
                connection.execute_batch("PRAGMA wal_checkpoint(FULL)")?;
                let backups = directory.join("backups");
                std::fs::create_dir_all(&backups)?;
                let safe_now: String = now
                    .chars()
                    .map(|character| {
                        if character.is_ascii_alphanumeric() {
                            character
                        } else {
                            '-'
                        }
                    })
                    .collect();
                std::fs::copy(&database, backups.join(format!("migration-{safe_now}.db")))?;
            }
            if let Err(error) = migrate_project(&connection, project_id, title, now) {
                if let Ok(catalog) = CatalogRepository::open(&self.paths, now) {
                    let _ =
                        CatalogRepository::set_compatibility(&catalog, project_id, "RECOVERY", now);
                }
                return Err(error.into());
            }
            crate::repositories::health::HealthRepository::ensure_current(
                &connection,
                project_id,
                now,
            )
            .map_err(|error| DatabaseError::Integrity(error.to_string()))?;
            if ensure_projection {
                record_runtime_profile(&connection, project_id, now).map_err(|error| {
                    ManagerError::Database(DatabaseError::Integrity(error.to_string()))
                })?;
                crate::repositories::ops::SearchService::ensure_projection(
                    &connection,
                    project_id,
                    now,
                )
                .map_err(|error| {
                    ManagerError::Database(DatabaseError::Integrity(error.to_string()))
                })?;
                let catalog = CatalogRepository::open(&self.paths, now)?;
                CatalogRepository::touch_opened(&catalog, project_id, now)?;
                CatalogRepository::set_compatibility(&catalog, project_id, "COMPATIBLE", now)?;
            }
            Ok(ProjectHandle {
                connection,
                project_id: project_id.to_string(),
                writers: Arc::clone(&self.writers),
                pause_token: Mutex::new(None),
            })
        })();
        if result.is_err() {
            self.release_writer(project_id);
        }
        result
    }

    /// The authoritative project directory registered in the catalog.
    /// ADR-033 uses it to place the local `pending-model-responses` staging
    /// directory beside `project.db`.
    pub fn project_directory(
        &self,
        project_id: &str,
    ) -> Result<std::path::PathBuf, ManagerError> {
        self.resolve_registered_project_path(project_id)
    }

    fn resolve_registered_project_path(
        &self,
        project_id: &str,
    ) -> Result<std::path::PathBuf, ManagerError> {
        // Resolve from the catalog using a read-only connection that does NOT
        // run the catalog migration. Path resolution is a read-only lookup, so
        // re-migrating the catalog (a write transaction + full schema replay) on
        // every read would put a write on the hot query path — the very cost the
        // bounded read pool is meant to avoid. A cleanly-initialized catalog has
        // its tables already; an absent catalog (never created) simply has no
        // registered project, which is reported as ProjectNotFound and — being a
        // read-only open — never materializes a catalog db on disk.
        let catalog_path = self.paths.catalog_db();
        if !catalog_path.is_file() {
            return Err(ManagerError::ProjectNotFound);
        }
        let catalog = open_connection(&catalog_path, true)?;
        let registered = CatalogRepository::project_path(&catalog, project_id)?
            .ok_or(ManagerError::ProjectNotFound)?;
        let allowed_roots = [self.paths.projects_dir(), self.paths.trash_dir()];
        let path = Path::new(&registered);
        if allowed_roots
            .iter()
            .any(|root| path.starts_with(root) && path.join("project.db").is_file())
        {
            return Ok(path.to_path_buf());
        }
        // 2026-12-27 S0-B (A-04): copying or migrating a data directory leaves
        // catalog paths pointing under the old root. Rebase only the app's own
        // layout (`<root>/projects/<id>` or `<root>/trash/<id>`) onto the
        // canonical directory of this data root; any other outside path stays
        // rejected.
        let app_layout = path.file_name().and_then(|name| name.to_str()) == Some(project_id)
            && matches!(
                path.parent()
                    .and_then(|parent| parent.file_name())
                    .and_then(|name| name.to_str()),
                Some("projects") | Some("trash")
            );
        if app_layout {
            let canonical = self.paths.project_dir(project_id)?;
            for candidate in [canonical, self.paths.trash_dir().join(project_id)] {
                if allowed_roots.iter().any(|root| candidate.starts_with(root))
                    && candidate.join("project.db").is_file()
                {
                    return Ok(candidate);
                }
            }
        }
        Err(ManagerError::PathOutsideRoot)
    }

    /// Lends a pooled read-only connection behind a RAII guard. The guard returns
    /// the connection to the pool on drop, so production reads never leak a live
    /// handle. This is the pool read entry; use the ergonomic
    /// [`with_read_connection`](Self::with_read_connection) for a closure form.
    pub fn read_connection(&self, project_id: &str, _now: &str) -> Result<ReadLease, ManagerError> {
        self.read_lease(project_id, _now)
    }

    /// Releases a pooled read connection back to the project's idle bucket.
    pub fn release_read(&self, project_id: &str, connection: Connection) {
        if let Ok(mut pool) = self.read_pool.lock() {
            pool.release(project_id, connection);
        }
    }

    /// Lends a pooled read-only connection behind a RAII guard. The guard returns
    /// the connection to the pool on drop, so production reads never leak a live
    /// handle. Prefer this over [`read_connection`](Self::read_connection) for any
    /// code path the Kernel drives.
    pub fn read_lease(&self, project_id: &str, _now: &str) -> Result<ReadLease, ManagerError> {
        let directory = self.resolve_registered_project_path(project_id)?;
        let database = directory.join("project.db");
        let maintenance = self
            .maintenance
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)?;
        if maintenance.contains(project_id) {
            return Err(ManagerError::ProjectCommand(
                "RETRYABLE_MAINTENANCE_ERROR: project reader gate is closed".into(),
            ));
        }
        let mut pool = self
            .read_pool
            .lock()
            .map_err(|_| ManagerError::WriterLockPoisoned)?;
        let connection = pool.acquire(project_id, &database)?;
        let maintenance_state: String = connection
            .query_row(
                "SELECT maintenance_state FROM project_meta WHERE project_id=?1",
                [project_id],
                |row| row.get(0),
            )
            .map_err(ManagerError::Sqlite)?;
        if maintenance_state != "READY" {
            pool.release(project_id, connection);
            return Err(ManagerError::ProjectCommand(
                "RETRYABLE_MAINTENANCE_ERROR: project database is not ready".into(),
            ));
        }
        drop(maintenance);
        Ok(ReadLease {
            project_id: project_id.to_string(),
            connection: Some(connection),
            pool: Arc::clone(&self.read_pool),
        })
    }

    /// Live read connections across the whole pool (idle + checked out). Exposed
    /// so callers/tests can observe that the production query path reuses a
    /// bounded pool instead of growing without bound.
    pub fn read_pool_live_len(&self) -> usize {
        self.read_pool
            .lock()
            .map(|pool| pool.live_len())
            .unwrap_or(0)
    }

    /// Idle pooled read connections available for reuse for a given project.
    pub fn read_pool_idle_len(&self, project_id: &str) -> usize {
        self.read_pool
            .lock()
            .map(|pool| pool.idle_len(project_id))
            .unwrap_or(0)
    }

    /// Runs `op` with a pooled read-only connection, releasing it back to the
    /// bounded pool regardless of whether `op` succeeds. This is the RAII form
    /// of [`read_lease`](Self::read_lease) so production query paths never leak a
    /// read handle, and is the single entry point the Kernel read queries use.
    pub fn with_read_connection<T>(
        &self,
        project_id: &str,
        now: &str,
        op: impl FnOnce(&Connection) -> Result<T, ManagerError>,
    ) -> Result<T, ManagerError> {
        let lease = self.read_lease(project_id, now)?;
        op(&lease)
    }

    /// Reads the authoritative receipt for a project lifecycle command without
    /// opening a writer. This also works for a project already moved to trash,
    /// which is required for safe retries of delete commands.
    pub fn find_project_command_receipt(
        &self,
        project_id: &str,
        idempotency_key: &str,
    ) -> Result<Option<ProjectCommandReceipt>, ManagerError> {
        let directory = match self.resolve_registered_project_path(project_id) {
            Ok(directory) => directory,
            Err(ManagerError::ProjectNotFound) => return Ok(None),
            Err(error) => return Err(error),
        };
        let connection = open_connection(&directory.join("project.db"), true)?;
        CommitService::find_project_command_receipt(&connection, project_id, idempotency_key)
            .map_err(manager_error_from_commit)
    }

    /// Runs a project command mutation and its receipt write in one project DB
    /// transaction. Catalog projection updates are performed by the caller only
    /// after this authoritative transaction succeeds.
    pub fn commit_project_command<T>(
        &self,
        spec: ProjectCommandSpec<'_>,
        apply: impl FnOnce(&Connection) -> Result<T, ManagerError>,
    ) -> Result<ProjectCommandOutcome<T>, ManagerError> {
        let handle = if matches!(
            spec.command_type,
            "change_request_create"
                | "impact_preflight"
                | "impact_expand"
                | "impact_resume"
                | "impact_cancel"
                | "change_request_decide"
                | "retcon_plan_create"
                | "retcon_apply"
                | "dependency_summary_bootstrap"
        ) {
            self.open_internal(spec.project_id, "", spec.now, false)?
        } else {
            self.open(spec.project_id, "", spec.now)?
        };
        let connection: &Connection = &handle;
        CommitService::commit_project_command(connection, spec, |connection| {
            apply(connection).map_err(|error| CommitError::ProjectCommandApply(error.to_string()))
        })
        .map_err(manager_error_from_commit)
    }

    pub fn commit_project_command_with_control_result<T>(
        &self,
        spec: ProjectCommandSpec<'_>,
        apply: impl FnOnce(
            &Connection,
        )
            -> Result<(T, Option<ProjectCommandReceiptControlResult>), ManagerError>,
    ) -> Result<ProjectCommandOutcome<T>, ManagerError> {
        let handle = self.open(spec.project_id, "", spec.now)?;
        let connection: &Connection = &handle;
        CommitService::commit_project_command_with_control_result(connection, spec, |connection| {
            apply(connection).map_err(|error| CommitError::ProjectCommandApply(error.to_string()))
        })
        .map_err(manager_error_from_commit)
    }

    pub fn commit_project_rename(
        &self,
        spec: ProjectCommandSpec<'_>,
        title: &str,
    ) -> Result<ProjectCommandOutcome<()>, ManagerError> {
        if title.trim().is_empty() {
            return Err(ManagerError::InvalidTitle);
        }
        self.commit_project_command(spec, |connection| {
            connection.execute(
                "UPDATE project_meta SET title = ?1 WHERE project_id = ?2",
                libsql_rusqlite::params![title, spec.project_id],
            )?;
            Ok(())
        })
    }

    pub fn commit_project_integrity(
        &self,
        spec: ProjectCommandSpec<'_>,
    ) -> Result<ProjectCommandOutcome<()>, ManagerError> {
        self.commit_project_command(spec, |connection| {
            let report = crate::repositories::ops::deep_integrity_check(
                connection,
                spec.project_id,
                spec.now,
            )
            .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?;
            if !report.ok {
                return Err(ManagerError::ProjectCommand(report.failures.join(",")));
            }
            Ok(())
        })
    }

    pub fn commit_backup(
        &self,
        spec: ProjectCommandSpec<'_>,
        backup_path: &Path,
    ) -> Result<ProjectCommandOutcome<()>, ManagerError> {
        let handle = self.open(spec.project_id, "", spec.now)?;
        let manifest = crate::repositories::ops::BackupService::create_snapshot(
            &handle,
            backup_path,
            spec.project_id,
            spec.now,
        )
        .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?;
        let result = CommitService::commit_project_command(&handle, spec, |connection| {
            crate::repositories::ops::BackupService::persist_manifest(connection, &manifest)
                .map_err(|error| CommitError::ProjectCommandApply(error.to_string()))?;
            Ok(())
        })
        .map_err(manager_error_from_commit);
        drop(handle);
        result
    }

    /// Recover only registered restore operations before the desktop serves reads.
    pub fn recover_interrupted_restores(&self) -> Result<Vec<String>, ManagerError> {
        if !self.paths.catalog_db().is_file() {
            return Ok(Vec::new());
        }
        let catalog = CatalogRepository::open(&self.paths, DEFAULT_NOW)?;
        let now = crate::repositories::support::backend_utc_now(&catalog)
            .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?;
        let mut recovered = Vec::new();
        for row in CatalogRepository::list_projects(&catalog)? {
            let directory = Path::new(&row.project_path);
            if !matches!(row.lifecycle.as_str(), "ACTIVE" | "ARCHIVED")
                || !directory.starts_with(self.paths.projects_dir())
                || !(directory.join("project.db.restore-in-progress").is_file()
                    || directory.join("project.db.pre-restore").is_file()
                    || directory.join("project.db.restore.tmp").is_file())
            {
                continue;
            }
            if self.writers.acquire(&row.project_id, false).is_err() {
                continue;
            }
            let result = (|| {
                let _maintenance = self.begin_maintenance(&row.project_id)?;
                {
                    let mut pool = self
                        .read_pool
                        .lock()
                        .map_err(|_| ManagerError::WriterLockPoisoned)?;
                    if pool.checked_out_len(&row.project_id) != 0 {
                        return Err(ManagerError::ProjectCommand("READ_POOL_BUSY".into()));
                    }
                    pool.invalidate_project(&row.project_id);
                }
                Self::recover_restore_files(directory, &row.project_id, &now)
            })();
            self.release_writer(&row.project_id);
            match result {
                Ok(()) => recovered.push(format!("{}:restore-recovered", row.project_id)),
                Err(error) => eprintln!("PROJECT_RESTORE_RECOVERY:{}:{error}", row.project_id),
            }
        }
        Ok(recovered)
    }

    /// Called before opening the desktop workspace, under the desktop data-root lock.
    pub fn recover_interrupted_production(&self) -> Result<(), ManagerError> {
        use crate::repositories::runtime::DurableJobService;
        if !self.paths.catalog_db().is_file() {
            return Ok(());
        }
        let catalog = CatalogRepository::open(&self.paths, DEFAULT_NOW)?;
        let now = crate::repositories::support::backend_utc_now(&catalog)
            .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?;
        for row in CatalogRepository::list_projects(&catalog)? {
            if row.lifecycle != "ACTIVE" {
                continue;
            }
            let project_id = &row.project_id;
            let result = (|| {
                let needs_recovery = self.with_read_connection(project_id, &now, |connection| {
                    DurableJobService::needs_restart_recovery(connection, project_id)
                        .map_err(|error| ManagerError::ProjectCommand(error.to_string()))
                })?;
                // ADR-033: a reply staged because phase C could not take the
                // writer is imported before the restart makes the run UNKNOWN.
                let pending_dir = crate::repositories::runtime::DurableModelRunner::pending_response_dir(
                    Path::new(&row.project_path),
                );
                let has_pending = pending_dir.is_dir();
                if needs_recovery || has_pending {
                    let connection = self.open(project_id, "", &now)?;
                    if has_pending {
                        crate::repositories::runtime::DurableModelRunner::import_pending_responses(
                            &connection,
                            Path::new(&row.project_path),
                            project_id,
                            &now,
                        )
                        .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?;
                    }
                    if needs_recovery {
                        DurableJobService::recover_after_restart(&connection, project_id, &now)
                            .map_err(|error| ManagerError::ProjectCommand(error.to_string()))?;
                    }
                }
                Ok::<_, ManagerError>(())
            })();
            if let Err(error) = result {
                eprintln!("PRODUCTION_RESTART_RECOVERY:{project_id}:{error}");
            }
        }
        Ok(())
    }

    fn restore_sidecar(path: &Path, suffix: &str) -> std::path::PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        name.into()
    }

    fn recover_restore_files(
        directory: &Path,
        project_id: &str,
        now: &str,
    ) -> Result<(), ManagerError> {
        let database = directory.join("project.db");
        let previous = database.with_extension("db.pre-restore");
        if !database.is_file() {
            if !previous.is_file() {
                return Err(ManagerError::ProjectNotFound);
            }
            // If the primary rename was interrupted, old sidecars may still
            // have their original names. Move back only the ones already parked.
            for suffix in ["-wal", "-shm"] {
                let parked = Self::restore_sidecar(&previous, suffix);
                let live = Self::restore_sidecar(&database, suffix);
                if parked.exists() {
                    if live.exists() {
                        return Err(ManagerError::ProjectCommand(
                            "RESTORE_SIDECAR_CONFLICT".into(),
                        ));
                    }
                    std::fs::rename(parked, live)?;
                }
            }
            std::fs::rename(&previous, &database)?;
        }
        let connection = open_connection(&database, false)?;
        quick_check(&connection)?;
        let changed = connection.execute(
            "UPDATE project_meta SET maintenance_state='READY', updated_at=?1 WHERE project_id=?2 AND maintenance_state IN ('MAINTENANCE','READY')",
            libsql_rusqlite::params![now, project_id],
        )?;
        if changed != 1 {
            return Err(ManagerError::ProjectCommand(
                "RESTORE_PROJECT_IDENTITY_INVALID".into(),
            ));
        }
        drop(connection);
        let staging = directory.join("project.db.restore.tmp");
        for path in [staging, previous] {
            let _ = std::fs::remove_file(&path);
            for suffix in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(Self::restore_sidecar(&path, suffix));
            }
        }
        let _ = std::fs::remove_file(directory.join("project.db.restore-in-progress"));
        Ok(())
    }

    /// Performs a formal, checksum-gated project restore. The project enters
    /// MAINTENANCE before the old writer is closed, the staged database must
    /// pass quick/FK/deep integrity plus identity checks, and only then is the
    /// staged file atomically promoted and stamped with a project receipt.
    pub fn restore_backup(
        &self,
        spec: ProjectCommandSpec<'_>,
        backup_path: &Path,
        expected_checksum: &str,
    ) -> Result<ProjectCommandOutcome<crate::repositories::ops::RestoreReport>, ManagerError> {
        // Structural operation: fail fast instead of queueing behind a writer.
        self.writers.acquire(spec.project_id, false)?;
        let result = (|| {
            let _maintenance_guard = self.begin_maintenance(spec.project_id)?;
            let directory = self.resolve_registered_project_path(spec.project_id)?;
            let database = directory.join("project.db");
            let staging = directory.join("project.db.restore.tmp");
            let marker = directory.join("project.db.restore-in-progress");
            let mark_ready = || -> Result<(), ManagerError> {
                let connection = open_connection(&database, false)?;
                connection.execute(
                    "UPDATE project_meta SET maintenance_state='READY', updated_at=?1 WHERE project_id=?2",
                    libsql_rusqlite::params![spec.now, spec.project_id],
                )?;
                std::fs::remove_file(&marker)?;
                Ok(())
            };
            {
                let connection = open_connection(&database, false)?;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&marker)?
                    .sync_all()?;
                connection.execute(
                    "UPDATE project_meta SET maintenance_state='MAINTENANCE', updated_at=?1 WHERE project_id=?2",
                    libsql_rusqlite::params![spec.now, spec.project_id],
                )?;
            }
            let restore_test_hook = self
                .restore_test_hook
                .lock()
                .map_err(|_| ManagerError::WriterLockPoisoned)?
                .clone();
            if let Some(hook) = restore_test_hook {
                if let Err(error) = hook() {
                    let _ = mark_ready();
                    return Err(ManagerError::ProjectCommand(format!(
                        "RESTORE_TEST_HOOK: {error}"
                    )));
                }
            }
            {
                let pool = self
                    .read_pool
                    .lock()
                    .map_err(|_| ManagerError::WriterLockPoisoned)?;
                if pool.checked_out_len(spec.project_id) != 0 {
                    let _ = mark_ready();
                    return Err(ManagerError::ProjectCommand(
                        "READ_POOL_BUSY: restore requires all read leases to drain".into(),
                    ));
                }
            }
            self.read_pool
                .lock()
                .map_err(|_| ManagerError::WriterLockPoisoned)?
                .invalidate_project(spec.project_id);
            if staging.exists() {
                std::fs::remove_file(&staging)?;
            }
            let report = match crate::repositories::ops::BackupService::restore_verified(
                backup_path,
                &staging,
                expected_checksum,
                spec.project_id,
                spec.now,
            ) {
                Ok(report) => report,
                Err(error) => {
                    let _ = mark_ready();
                    let _ = std::fs::remove_file(&staging);
                    return Err(ManagerError::ProjectCommand(error.to_string()));
                }
            };
            let outcome = (|| -> Result<_, ManagerError> {
                let connection = open_connection(&staging, false)?;
                connection.execute(
                    "UPDATE project_meta SET maintenance_state='READY', updated_at=?1 WHERE project_id=?2",
                    libsql_rusqlite::params![spec.now, spec.project_id],
                )?;
                let outcome =
                    CommitService::commit_project_command(
                        &connection,
                        spec,
                        |_| Ok(report.clone()),
                    )
                    .map_err(manager_error_from_commit)?;
                connection
                    .execute_batch("PRAGMA wal_checkpoint(FULL); PRAGMA journal_mode = DELETE;")?;
                drop(connection);
                // FX-19: the replaced database's WAL/SHM must leave with it;
                // left behind, SQLite replays them into the restored file.
                let previous = database.with_extension("db.pre-restore");
                if previous.exists() {
                    return Err(ManagerError::ProjectCommand(
                        "RESTORE_RECOVERY_REQUIRED".into(),
                    ));
                }
                let live = open_connection(&database, false)?;
                live.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
                drop(live);
                std::fs::rename(&database, &previous)?;
                for suffix in ["-wal", "-shm"] {
                    let file = Self::restore_sidecar(&database, suffix);
                    if file.exists() {
                        std::fs::rename(&file, Self::restore_sidecar(&previous, suffix))?;
                    }
                }
                std::fs::rename(&staging, &database)?;
                Self::recover_restore_files(&directory, spec.project_id, spec.now)?;
                Ok(outcome)
            })();
            if outcome.is_err() {
                let _ = Self::recover_restore_files(&directory, spec.project_id, spec.now);
            }
            outcome
        })();
        self.release_writer(spec.project_id);
        result
    }

    pub fn overview(&self, project_id: &str) -> Result<(String, i64, String), ManagerError> {
        // Route the production Overview query through the bounded reusable read
        // pool instead of opening a fresh read-only connection each call, so a
        // busy UI maintains a flat live handle count rather than unbounded growth.
        self.with_read_connection(project_id, DEFAULT_NOW, |connection| {
            connection
                .query_row(
                    "SELECT title, revision, updated_at FROM project_meta WHERE project_id = ?1",
                    [project_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(ManagerError::Sqlite)
        })
    }

    pub fn project_revision(&self, project_id: &str) -> Result<i64, ManagerError> {
        self.with_read_connection(project_id, DEFAULT_NOW, |connection| {
            connection
                .query_row(
                    "SELECT revision FROM project_meta WHERE project_id = ?1",
                    [project_id],
                    |row| row.get(0),
                )
                .map_err(ManagerError::Sqlite)
        })
    }

    /// Reads the authoritative revision plus the rebuildable runtime-state summary
    /// for a single project, through the bounded read-only pool. This is the
    /// controlled, non-catalog-derived projection that backs the project library
    /// (B01-T07), so a library row carries the project's *actual* revision instead
    /// of a hard-coded 0. The runtime_state table is a derived projection; when it
    /// has no row yet the caller receives conservative defaults rather than a
    /// fabricated value.
    pub fn library_projection(&self, project_id: &str) -> Result<LibraryProjection, ManagerError> {
        self.with_read_connection(project_id, DEFAULT_NOW, |connection| {
            let revision: i64 = connection
                .query_row(
                    "SELECT revision FROM project_meta WHERE project_id = ?1",
                    [project_id],
                    |row| row.get(0),
                )
                .map_err(ManagerError::Sqlite)?;
            // runtime_state is optional (a fresh M0B project may not have one yet).
            let runtime = connection
                .query_row(
                    "SELECT current_phase, run_state, block_reason, signing_status, committed_chapters, candidate_chapters, total_words, total_cost_cents, progress, generated_revision
                     FROM project_runtime_state WHERE project_id = ?1",
                    [project_id],
                    |row| {
                        Ok(LibraryRuntimeProjection {
                            mode: String::new(),
                            current_phase: row.get(0)?,
                            run_state: row.get(1)?,
                            block_reason: row.get(2)?,
                            signing_status: row.get(3)?,
                            committed_chapters: row.get(4)?,
                            candidate_chapters: row.get(5)?,
                            total_words: row.get(6)?,
                            total_cost_cents: row.get(7)?,
                            progress: row.get(8)?,
                            generated_revision: row.get(9)?,
                        })
                    },
                )
                .optional()
                .map_err(ManagerError::Sqlite)?;
            let mode_raw: Option<String> = connection
                .query_row(
                    "SELECT setting_value FROM project_settings WHERE project_id=?1 AND setting_key='mode'",
                    [project_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(ManagerError::Sqlite)?;
            let mode = normalized_project_mode(mode_raw.as_deref());
            let actual: (i64, i64, i64) = connection
                .query_row(
                    "SELECT COALESCE(SUM(CASE WHEN status='COMMITTED' THEN 1 ELSE 0 END),0), COALESCE(SUM(CASE WHEN status='COMMITTED' THEN word_count ELSE 0 END),0), COALESCE((SELECT SUM(target_words) FROM volumes WHERE project_id=?1),0) FROM chapters WHERE project_id=?1",
                    [project_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(ManagerError::Sqlite)?;
            let mut runtime = runtime.unwrap_or_default();
            runtime.mode = mode;
            runtime.committed_chapters = actual.0;
            runtime.total_words = actual.1;
            runtime.progress = if actual.2 > 0 {
                (actual.1 as f64 / actual.2 as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            Ok(LibraryProjection {
                revision,
                runtime: Some(runtime),
            })
        })
    }

    pub fn has_valid_copy_receipt(
        &self,
        source_id: &str,
        target_id: &str,
    ) -> Result<bool, ManagerError> {
        let directory = match self.resolve_registered_project_path(target_id) {
            Ok(directory) => directory,
            Err(ManagerError::ProjectNotFound) => return Ok(false),
            Err(error) => return Err(error),
        };
        let connection = open_connection(&directory.join("project.db"), true)?;
        let row: Option<(String, String)> = connection
            .query_row(
                "SELECT receipt_json, receipt_digest FROM copy_receipts WHERE source_project_id = ?1 AND target_project_id = ?2",
                [source_id, target_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((receipt_json, stored_digest)) = row else {
            return Ok(false);
        };
        let receipt: serde_json::Value = serde_json::from_str(&receipt_json)?;
        let expected = copy_receipt_digest(
            receipt["receiptId"].as_str().unwrap_or_default(),
            receipt["sourceProjectId"].as_str().unwrap_or_default(),
            receipt["targetProjectId"].as_str().unwrap_or_default(),
            receipt["copiedAt"].as_str().unwrap_or_default(),
        )?;
        Ok(receipt["sourceProjectId"] == source_id
            && receipt["targetProjectId"] == target_id
            && receipt["receiptDigest"] == expected
            && stored_digest == expected)
    }

    pub fn rename(&self, project_id: &str, title: &str, now: &str) -> Result<(), ManagerError> {
        if title.trim().is_empty() {
            return Err(ManagerError::InvalidTitle);
        }
        let handle = self.open(project_id, title, now)?;
        handle.execute(
            "UPDATE project_meta SET title = ?1, revision = revision + 1, updated_at = ?2 WHERE project_id = ?3",
            libsql_rusqlite::params![title, now, project_id],
        )?;
        let catalog = CatalogRepository::open(&self.paths, now)?;
        CatalogRepository::rename(&catalog, project_id, title, now)?;
        Ok(())
    }

    pub fn set_lifecycle(
        &self,
        project_id: &str,
        lifecycle: &str,
        now: &str,
    ) -> Result<(), ManagerError> {
        if !matches!(lifecycle, "ACTIVE" | "ARCHIVED" | "DELETING") {
            return Err(ManagerError::InvalidLifecycle);
        }
        let catalog = CatalogRepository::open(&self.paths, now)?;
        CatalogRepository::set_lifecycle(&catalog, project_id, lifecycle, now)?;
        Ok(())
    }

    /// Copies an existing project's authoritative data to a fresh project id.
    ///
    /// - generates a new `project_id`;
    /// - copies the project database (authoritative rows);
    /// - does **not** copy an active writer lease/runtime job;
    /// - points the catalog at the new project directory.
    pub fn duplicate(&self, source_id: &str, new_id: &str, now: &str) -> Result<(), ManagerError> {
        if new_id.is_empty() {
            return Err(ManagerError::InvalidProjectId);
        }
        if new_id == source_id {
            return Err(ManagerError::InvalidProjectId);
        }
        if self.writers.is_held(source_id)? {
            return Err(ManagerError::ProjectBusy);
        }
        let source_dir = self.resolve_registered_project_path(source_id)?;
        let source_db = source_dir.join("project.db");
        if !source_db.is_file() {
            return Err(ManagerError::ProjectNotFound);
        }
        let target_dir = self.paths.project_dir(new_id)?;
        let staging_root = self.paths.staging_dir();
        std::fs::create_dir_all(&staging_root)?;
        if let Some(parent) = target_dir.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let staging_dir = staging_root.join(format!("{new_id}.dupe-{}", now.replace(':', "-")));
        if staging_dir.exists() {
            std::fs::remove_dir_all(&staging_dir)?;
        }
        std::fs::create_dir_all(&staging_dir)?;
        let staging_db = staging_dir.join("project.db");

        // Use SQLite Online Backup so a WAL-mode source with un-checkpointed
        // pages yields a consistent snapshot (never assume a checkpoint ran).
        let source_connection = open_connection(&source_db, true)?;
        source_connection
            .backup(libsql_rusqlite::DatabaseName::Main, &staging_db, None)
            .map_err(ManagerError::Sqlite)?;

        let connection = open_connection(&staging_db, false)?;
        // Authoritative identity remap for the Copy Project contract (P0-02).
        // The source DB is a full Online Backup snapshot, so every authoritative
        // table carrying `project_id` must be rewritten to the new project, while
        // the source's runtime/audit artifacts (commands, commit receipts, gc
        // receipts) are NOT copied — they are immutable, belong to the source
        // identity, and instead we write a CopyReceipt to record this duplication.
        Self::remap_copy(&connection, source_id, new_id, now)?;
        // Reset the WAL checkpoint so the relocated duplicate is self-contained.
        let _ =
            connection.execute_batch("PRAGMA wal_checkpoint(FULL); PRAGMA journal_mode = DELETE;");
        quick_check(&connection)?;
        drop(connection);

        // Atomic finalize: rename the fully-built staging dir into place.
        std::fs::rename(&staging_dir, &target_dir)?;
        let catalog = CatalogRepository::open(&self.paths, now)?;
        if let Err(error) = CatalogRepository::register_project(
            &catalog,
            new_id,
            &target_dir.to_string_lossy(),
            &format!("{source_id} 副本"),
            now,
        ) {
            let _ = std::fs::remove_dir_all(&target_dir);
            return Err(error.into());
        }
        CatalogRepository::set_lifecycle(&catalog, new_id, "ACTIVE", now)?;
        Ok(())
    }

    /// Moves a project to a recoverable trash directory instead of irreversibly
    /// deleting it, and refuses to run when the project is actively written.
    ///
    /// - lifecycle transitions to `DELETING` first;
    /// - refuses when a writer lease or active writer is present;
    /// - relocates the directory under a controlled trash root;
    /// - deleting A never mutates B.
    pub fn delete_to_trash(&self, project_id: &str, now: &str) -> Result<(), ManagerError> {
        let _maintenance = self.begin_maintenance(project_id)?;
        let catalog = CatalogRepository::open(&self.paths, now)?;
        let lifecycle = CatalogRepository::lifecycle(&catalog, project_id)?;
        match lifecycle.as_deref() {
            Some("ACTIVE") | Some("ARCHIVED") | Some("DELETING") => {}
            _ => return Err(ManagerError::ProjectNotFound),
        }
        if lifecycle.as_deref() == Some("DELETING") {
            if let Ok(path) = self.resolve_registered_project_path(project_id) {
                if path.starts_with(self.paths.trash_dir()) && path.join("project.db").is_file() {
                    return Ok(());
                }
            }
        }
        if self.writers.is_held(project_id)? {
            return Err(ManagerError::ProjectBusy);
        }
        let source_dir = self.paths.project_dir(project_id)?;
        if !source_dir.join("project.db").is_file() {
            return Err(ManagerError::ProjectNotFound);
        }
        let trash_dir = self.paths.trash_dir();
        let target_dir = trash_dir.join(project_id);
        // Checked before DELETING is recorded so a refused delete leaves the
        // project usable.
        if target_dir.exists() {
            return Err(ManagerError::TrashTargetExists);
        }
        CatalogRepository::set_lifecycle(&catalog, project_id, "DELETING", now)?;
        std::fs::create_dir_all(&trash_dir)?;
        std::fs::rename(&source_dir, &target_dir)?;
        CatalogRepository::set_project_path(
            &catalog,
            project_id,
            &target_dir.to_string_lossy(),
            now,
        )?;
        Ok(())
    }

    /// Registry-owned lifecycle cleanup used when a project database cannot be
    /// opened. The project remains governed by catalog metadata and is moved to
    /// the recoverable trash location when its directory still exists.
    pub fn delete_registered_to_trash(
        &self,
        project_id: &str,
        now: &str,
    ) -> Result<(), ManagerError> {
        let _maintenance = self.begin_maintenance(project_id)?;
        let catalog = CatalogRepository::open(&self.paths, now)?;
        let lifecycle = CatalogRepository::lifecycle(&catalog, project_id)?;
        if !matches!(
            lifecycle.as_deref(),
            Some("ACTIVE") | Some("ARCHIVED") | Some("DELETING")
        ) {
            return Err(ManagerError::ProjectNotFound);
        }
        if self.writers.is_held(project_id)? {
            return Err(ManagerError::ProjectBusy);
        }
        if lifecycle.as_deref() == Some("DELETING") {
            return Ok(());
        }
        CatalogRepository::set_lifecycle(&catalog, project_id, "DELETING", now)?;
        let source = CatalogRepository::project_path(&catalog, project_id)?
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                self.paths
                    .project_dir(project_id)
                    .unwrap_or_else(|_| self.paths.projects_dir().join(project_id))
            });
        let trash = self.paths.trash_dir();
        std::fs::create_dir_all(&trash)?;
        let target = trash.join(project_id);
        if source.exists() && !target.exists() {
            std::fs::rename(&source, &target)?;
        }
        CatalogRepository::set_project_path(&catalog, project_id, &target.to_string_lossy(), now)?;
        Ok(())
    }

    /// Reconciles the catalog against the on-disk project/trash directories after
    /// an interrupted duplicate/delete, restoring path consistency.
    pub fn reconcile(&self, now: &str) -> Result<Vec<String>, ManagerError> {
        let mut repaired = self.recover_interrupted_restores()?;
        let catalog = CatalogRepository::open(&self.paths, now)?;
        let rows = CatalogRepository::list_projects(&catalog)?;
        let allowed_roots = [self.paths.projects_dir(), self.paths.trash_dir()];
        for row in &rows {
            let canonical = self.paths.project_dir(&row.project_id)?;
            let trash = self.paths.trash_dir().join(&row.project_id);
            let recorded = Path::new(&row.project_path);
            // 2026-12-27 S0-B (A-04): a copied data directory can still see the
            // old root's project.db, which is not a valid path inside this data
            // directory. Treat an out-of-root record as gone and repoint it to
            // the authoritative copy in this root.
            let recorded_exists = allowed_roots.iter().any(|root| recorded.starts_with(root))
                && recorded.join("project.db").is_file();
            let canonical_exists = canonical.join("project.db").is_file();
            let trash_exists = trash.join("project.db").is_file();
            if recorded_exists {
                continue;
            }
            // Recorded path is gone; repoint to whichever authoritative copy
            // actually survived the interrupted operation.
            if canonical_exists {
                CatalogRepository::set_project_path(
                    &catalog,
                    &row.project_id,
                    &canonical.to_string_lossy(),
                    now,
                )?;
                repaired.push(format!("{}:path-restored", row.project_id));
            } else if trash_exists {
                CatalogRepository::set_project_path(
                    &catalog,
                    &row.project_id,
                    &trash.to_string_lossy(),
                    now,
                )?;
                CatalogRepository::set_lifecycle(&catalog, &row.project_id, "DELETING", now)?;
                repaired.push(format!("{}:trash-restored", row.project_id));
            }
        }
        // Detect create orphans: a final project directory that exists on disk
        // but has no catalog entry (crash between atomic rename and register),
        // and stale `.staging` directories from an interrupted create.
        let projects_root = self.paths.projects_dir();
        if projects_root.is_dir() {
            for entry in std::fs::read_dir(&projects_root)? {
                let entry = entry?;
                if !entry.file_type()?.is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                let dir = entry.path();
                let db = dir.join("project.db");
                let in_catalog = rows.iter().any(|row| row.project_id == name);
                if !in_catalog && db.is_file() {
                    // Catalog-missing create orphan: adopt it back into the
                    // catalog so its authoritative data is not lost.
                    let title = project_meta_title(&db, &name)?;
                    CatalogRepository::register_project(
                        &catalog,
                        &name,
                        &dir.to_string_lossy(),
                        &title,
                        now,
                    )?;
                    repaired.push(format!("{name}:create-orphan-restored"));
                }
            }
        }
        // Remove stale staging directories left by a crash before atomic rename.
        let staging_root = self.paths.staging_dir();
        if staging_root.is_dir() {
            for entry in std::fs::read_dir(&staging_root)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    let _ = std::fs::remove_dir_all(entry.path());
                    repaired.push(format!(
                        "staging:{}:cleaned",
                        entry.file_name().to_string_lossy()
                    ));
                }
            }
        }
        Ok(repaired)
    }

    pub fn close(&self, handle: ProjectHandle) {
        drop(handle);
    }

    /// Rewrites a source project's authoritative rows to a new project id inside a
    /// copy staging DB, applying the frozen Copy Project identity-remap contract
    /// (P0-02). It:
    ///
    /// - clears the source's runtime/audit artifacts (commands, commit receipts,
    ///   gc receipts, leases, jobs, model telemetry, audit ledgers) rather than
    ///   copying immutable receipts that belong to the source identity;
    /// - rewrites `project_id` on every authoritative long-term table
    ///   (project_meta, artifacts, canonical_heads, books, volumes, arcs,
    ///   chapters, canon, obligations, foreshadows, reader desires, typed
    ///   dependency edges, change/retcon, model budget, projections) to `new_id`;
    /// - resets derived/runtime state (project_runtime_state, leases, checkpoints,
    ///   jobs, model runs) rather than copying a live run that belongs to the
    ///   source identity;
    /// - re-points the CATALOG-independent `provenance_json.refs` only for
    ///   mutable/candidate rows; committed provenance remains immutable source
    ///   evidence;
    /// - writes a `copy_receipts` row to record the duplication;
    /// - validates `foreign_key_check` is empty and `quick_check = ok`.
    ///
    /// The caller (duplicate) owns the surrounding staging DB; this runs as part
    /// of that staging transaction.
    fn remap_copy(
        connection: &Connection,
        source_id: &str,
        new_id: &str,
        now: &str,
    ) -> Result<(), ManagerError> {
        // Re-map under a relaxed-FK window: artifacts/canonical_heads reference
        // project_meta, so we rewrite them before re-enabling FK checking.
        connection.execute_batch("PRAGMA foreign_keys = OFF;")?;
        let result = (|| -> Result<(), ManagerError> {
            // 1. Drop the source's runtime/audit artifacts, which are identity-
            //    bound and never copied. (Leases/jobs/model telemetry are runtime
            //    state that must not be carried into a copy.)
            connection.execute("DELETE FROM commands WHERE project_id = ?1", [source_id])?;
            connection.execute(
                "DELETE FROM commit_receipts WHERE project_id = ?1",
                [source_id],
            )?;
            connection.execute("DELETE FROM gc_receipts WHERE project_id = ?1", [source_id])?;
            connection.execute(
                "DELETE FROM project_command_receipts WHERE project_id = ?1",
                [source_id],
            )?;
            connection.execute("DELETE FROM copy_receipts", [])?;
            // 2. Apply the Copy-Project policy for every registered table from the
            //    single-authority copy_policy_registry: REMAP rewrites the copy's
            //    project_id to the new id; CLEAR deletes the source's rows (runtime,
            //    lease, telemetry, and derived projections that must be rebuilt).
            //    Tables the registry does not cover (M0A audit tables) are either
            //    handled explicitly above or carry no project_id, so they are skipped.
            let mut stmt = connection.prepare(
                "SELECT table_name, copy_policy FROM copy_policy_registry ORDER BY table_name",
            )?;
            let policy_rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);
            for (table, policy) in policy_rows {
                match policy.as_str() {
                    "COPY_REMAP" => {
                        connection.execute(
                            &format!("UPDATE {table} SET project_id = ?1 WHERE project_id = ?2"),
                            [new_id, source_id],
                        )?;
                    }
                    "COPY_CLEAR" => {
                        connection.execute(
                            &format!("DELETE FROM {table} WHERE project_id = ?1"),
                            [source_id],
                        )?;
                    }
                    _ => {}
                }
            }
            connection.execute("UPDATE project_meta SET project_id = ?1, title = ?2, revision = 0, maintenance_state = 'READY', updated_at = ?3 WHERE project_id = ?4", libsql_rusqlite::params![new_id, format!("{source_id} 副本"), now, source_id])?;
            // 3. Re-point inner project references inside serialized provenance.
            rewrite_provenance_project(connection, source_id, new_id)?;
            // 4. Record the copy action.
            write_copy_receipt(connection, source_id, new_id, now)?;
            Ok::<_, ManagerError>(())
        })();
        connection.execute_batch("PRAGMA foreign_keys = ON;")?;
        result?;
        // 5. Validate: the copy must be FK-clean and intact before finalizing.
        let mut statement = connection.prepare("PRAGMA foreign_key_check")?;
        let fk_rows = statement.query_map([], |_row| Ok(()))?.count();
        if fk_rows != 0 {
            return Err(ManagerError::Io(std::io::Error::other(format!(
                "copy project left {fk_rows} foreign-key violations"
            ))));
        }
        quick_check(connection)?;
        Ok(())
    }
}

/// Reads the authoritative `title` for `project_id` from its on-disk database,
/// used when re-adopting a catalog-missing create orphan during reconcile.
/// The id is passed in directly because the orphan is not yet registered, so
/// there is no catalog row to resolve it from.
fn project_meta_title(database: &Path, project_id: &str) -> Result<String, ManagerError> {
    let connection = open_connection(database, true)?;
    connection
        .query_row(
            "SELECT title FROM project_meta WHERE project_id = ?1",
            [project_id],
            |row| row.get(0),
        )
        .map_err(ManagerError::Sqlite)
}

/// Rewrites any in-string reference to the source project id inside mutable
/// artifact provenance values. Committed artifact metadata is immutable and its
/// source provenance must remain unchanged in a copy.
fn rewrite_provenance_project(
    connection: &Connection,
    source_id: &str,
    new_id: &str,
) -> Result<(), ManagerError> {
    let mut statement = connection.prepare(
        "SELECT artifact_id, version, provenance_json FROM artifacts WHERE project_id = ?1 AND artifact_status <> 'COMMITTED'",
    )?;
    let rows: Vec<(String, i64, String)> = statement
        .query_map([new_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    drop(statement);
    for (artifact_id, version, provenance) in rows {
        if provenance.contains(source_id) {
            let rewritten = provenance.replace(source_id, new_id);
            connection.execute(
                "UPDATE artifacts SET provenance_json = ?1 WHERE artifact_id = ?2 AND version = ?3",
                libsql_rusqlite::params![rewritten, artifact_id, version],
            )?;
        }
    }
    Ok(())
}

/// Computes the canonical digest over a copy receipt's stable fields. Both the
/// producer (`write_copy_receipt`) and the verifier (`has_valid_copy_receipt`)
/// must agree on this field set; centralizing it prevents the two sides drifting
/// if the receipt gains a field.
fn copy_receipt_digest(
    receipt_id: &str,
    source_id: &str,
    target_id: &str,
    now: &str,
) -> Result<String, ManagerError> {
    Ok(sha256_canonical(&serde_json::json!({
        "receiptId": receipt_id,
        "sourceProjectId": source_id,
        "targetProjectId": target_id,
        "copiedAt": now,
    }))?)
}

/// Writes a CopyReceipt recording that `source_id` was duplicated into `new_id`.
///
/// The receipt's digest is computed over the stable copy fields and validated by
/// the same digest-verification helper used for project-command receipts.
fn write_copy_receipt(
    connection: &Connection,
    source_id: &str,
    new_id: &str,
    now: &str,
) -> Result<(), ManagerError> {
    let receipt_id = format!("copy:{source_id}:{now}");
    let receipt_digest = copy_receipt_digest(&receipt_id, source_id, new_id, now)?;
    let receipt_json = serde_json::to_string(&serde_json::json!({
        "receiptId": receipt_id,
        "sourceProjectId": source_id,
        "targetProjectId": new_id,
        "copiedAt": now,
        "receiptDigest": receipt_digest,
    }))?;
    connection.execute("INSERT OR IGNORE INTO copy_receipts(receipt_id, source_project_id, target_project_id, copied_at, receipt_json, receipt_digest) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", libsql_rusqlite::params![receipt_id, source_id, new_id, now, receipt_json, receipt_digest])?;
    Ok(())
}

fn manager_error_from_commit(error: CommitError) -> ManagerError {
    match error {
        CommitError::ProjectNotFound => ManagerError::ProjectNotFound,
        CommitError::RevisionConflict => ManagerError::RevisionConflict,
        CommitError::IdempotencyConflict => ManagerError::IdempotencyConflict,
        CommitError::ProjectCommandReceiptDigestMismatch => {
            ManagerError::ProjectCommandReceiptDigestMismatch
        }
        CommitError::Sqlite(error) => ManagerError::Sqlite(error),
        CommitError::Json(error) => ManagerError::Json(error),
        other => ManagerError::ProjectCommand(other.to_string()),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ManagerError {
    #[error("path: {0}")]
    Path(#[from] PathError),
    #[error("project not found")]
    ProjectNotFound,
    #[error("path outside allowed root")]
    PathOutsideRoot,
    #[error("invalid project id")]
    InvalidProjectId,
    #[error("project writer already open")]
    AlreadyOpen,
    #[error("PROJECT_BUSY")]
    ProjectBusy,
    #[error("PROJECT_TRASH_TARGET_EXISTS")]
    TrashTargetExists,
    #[error("writer lock poisoned")]
    WriterLockPoisoned,
    #[error("invalid project title")]
    InvalidTitle,
    #[error("invalid project lifecycle")]
    InvalidLifecycle,
    #[error("REVISION_CONFLICT")]
    RevisionConflict,
    #[error("IDEMPOTENCY_CONFLICT")]
    IdempotencyConflict,
    #[error("PROJECT_COMMAND_RECEIPT_DIGEST_MISMATCH")]
    ProjectCommandReceiptDigestMismatch,
    #[error("project command: {0}")]
    ProjectCommand(String),
    #[error("database: {0}")]
    Database(#[from] DatabaseError),
    #[error("read pool: {0}")]
    ReadPool(#[from] read_pool::PoolError),
    #[error("sqlite: {0}")]
    Sqlite(#[from] libsql_rusqlite::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}
