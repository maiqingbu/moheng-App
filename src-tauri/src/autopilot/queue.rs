//! S3-1 local multi-book auto queue.
//!
//! The queue is a thin scheduler over the existing single-book AutoPilot
//! commands and projections. It adds no tables, migrations, engines, or error
//! codes: each round derives eligibility from the project library and each
//! project's AutoPilot status, then advances each eligible book by one existing
//! `autopilot_run` step. Queue pause/cancel flags are request-scoped, so
//! pausing or cancelling one book never stops the other books in the round.

use super::kernel::{query_autopilot_status_impl, run_autopilot_command_impl};
use crate::commands::{self, KernelState};
use serde_json::{json, Value};

pub const AUTOPILOT_QUEUE_SCHEMA: &str = "autopilot-queue.r1";
const MAX_QUEUE_ITEMS: usize = 20;
const DEFAULT_MAX_PROJECTS: usize = 4;

#[derive(Clone, Debug)]
pub struct QueueItemInput {
    pub project_id: String,
    pub priority: i64,
    pub target_chapters: Option<i64>,
    pub auto_handoff: Option<bool>,
    pub max_chapter_attempts: Option<i64>,
}

#[derive(Clone, Debug)]
pub enum QueueProbe {
    Ready {
        committed_chapters: i64,
        pending_decisions: i64,
        run_state: String,
    },
    Skip {
        status: String,
        reason: String,
        continue_run: bool,
        error_code: Option<String>,
    },
}

#[derive(Clone, Debug)]
struct QueueCandidate {
    input: QueueItemInput,
    title: String,
    library: Option<Value>,
}

fn parse_item(value: &Value) -> Result<QueueItemInput, String> {
    let project_id = value
        .get("projectId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "队列项缺少有效的作品编号。".to_string())?
        .to_owned();
    let priority = value.get("priority").and_then(Value::as_i64).unwrap_or(0);
    let target_chapters = value
        .get("targetChapters")
        .and_then(Value::as_i64)
        .filter(|value| *value > 0);
    let max_chapter_attempts = value
        .get("maxChapterAttempts")
        .and_then(Value::as_i64)
        .filter(|value| *value > 0);
    let auto_handoff = value.get("autoHandoff").and_then(Value::as_bool);
    Ok(QueueItemInput {
        project_id,
        priority,
        target_chapters,
        auto_handoff,
        max_chapter_attempts,
    })
}

fn parse_id_list(request: &Value, key: &str) -> Vec<String> {
    request
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Stable priority order with duplicate project ids collapsed to their first
/// (highest-priority) entry, so one book can never occupy two queue slots.
fn ordered_items(mut items: Vec<QueueItemInput>) -> Vec<QueueItemInput> {
    let mut seen = std::collections::HashSet::new();
    items.sort_by(|left, right| right.priority.cmp(&left.priority));
    items.retain(|item| seen.insert(item.project_id.clone()));
    items
}

fn execute_round(
    items: Vec<QueueCandidate>,
    paused: &[String],
    cancelled: &[String],
    max_projects: usize,
    probe: &mut dyn FnMut(&QueueCandidate) -> QueueProbe,
    step: &mut dyn FnMut(&QueueCandidate) -> Result<Value, String>,
) -> Vec<Value> {
    let mut results = Vec::new();
    let mut executed = 0usize;
    for candidate in items {
        let project_id = &candidate.input.project_id;
        if cancelled.iter().any(|id| id == project_id) {
            results.push(queue_result(
                &candidate,
                "CANCELLED",
                false,
                false,
                "作者已取消这部作品的队列项。",
                None,
                None,
                None,
                None,
            ));
            continue;
        }
        if paused.iter().any(|id| id == project_id) {
            results.push(queue_result(
                &candidate,
                "PAUSED",
                false,
                false,
                "作者已暂停这部作品的队列项。",
                None,
                None,
                None,
                None,
            ));
            continue;
        }
        let (committed, pending, run_state) = match probe(&candidate) {
            QueueProbe::Skip {
                status,
                reason,
                continue_run,
                error_code,
            } => {
                let mut result = queue_result(
                    &candidate,
                    &status,
                    false,
                    continue_run,
                    &reason,
                    None,
                    None,
                    None,
                    None,
                );
                if let Some(error_code) = error_code {
                    result["errorCode"] = json!(error_code);
                }
                results.push(result);
                continue;
            }
            QueueProbe::Ready {
                committed_chapters,
                pending_decisions,
                run_state,
            } => (committed_chapters, pending_decisions, run_state),
        };
        if executed >= max_projects {
            results.push(queue_result(
                &candidate,
                "DEFERRED",
                false,
                true,
                "本轮队列名额已满，下一轮继续推进这部作品。",
                None,
                Some(committed),
                Some(pending),
                Some(&run_state),
            ));
            continue;
        }
        executed += 1;
        match step(&candidate) {
            Ok(report) => {
                let status = report
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("UNKNOWN");
                let continue_run = status == "STEP_LIMIT";
                let failure_class = report.get("failureClass").and_then(Value::as_str);
                let reason = report
                    .get("reason")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| match status {
                        "STEP_LIMIT" => "已完成一步，队列保留这部作品继续推进。".to_string(),
                        "TARGET_REACHED" => "已达成目标章数。".to_string(),
                        "COMPLETED" => "作品已完成。".to_string(),
                        "WAITING" => "作品在等待作者处理。".to_string(),
                        "STOPPED" => "自动推进已停下，请到写作页查看原因。".to_string(),
                        _ => "自动推进已返回结果。".to_string(),
                    });
                let committed = report
                    .get("committedChapters")
                    .and_then(Value::as_i64)
                    .unwrap_or(committed);
                let pending = report
                    .get("pendingDecisions")
                    .and_then(Value::as_i64)
                    .unwrap_or(pending);
                let run_state = report
                    .get("runState")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or(run_state);
                results.push(queue_result(
                    &candidate,
                    status,
                    true,
                    continue_run,
                    &reason,
                    failure_class,
                    Some(committed),
                    Some(pending),
                    Some(&run_state),
                ));
            }
            Err(error) => {
                let mut result = queue_result(
                    &candidate,
                    "FAILED",
                    true,
                    false,
                    &format!("这一步未能完成（{error}），队列已跳过这部作品并继续下一部。"),
                    None,
                    Some(committed),
                    Some(pending),
                    Some(&run_state),
                );
                result["errorCode"] = json!(error);
                results.push(result);
            }
        }
    }
    results
}

#[allow(clippy::too_many_arguments)]
fn queue_result(
    candidate: &QueueCandidate,
    status: &str,
    executed: bool,
    continue_run: bool,
    reason: &str,
    failure_class: Option<&str>,
    committed_chapters: Option<i64>,
    pending_decisions: Option<i64>,
    run_state: Option<&str>,
) -> Value {
    json!({
        "projectId": candidate.input.project_id,
        "title": candidate.title,
        "priority": candidate.input.priority,
        "status": status,
        "executed": executed,
        "continue": continue_run,
        "reason": reason,
        "failureClass": failure_class,
        "committedChapters": committed_chapters,
        "pendingDecisions": pending_decisions,
        "runState": run_state,
    })
}

/// RV-06: PLAN_STALE is a system block (recompile path), not an author pause;
/// only real PAUSED/CANCELLED remove the book from the queue.
fn is_author_paused_for_queue(run_state: &str, block_reason: &str) -> bool {
    run_state == "CANCELLED"
        || (run_state == "PAUSED" && block_reason != "PLAN_STALE")
}

struct KernelProbe<'a> {
    state: &'a KernelState,
    requested_at: &'a str,
}

impl KernelProbe<'_> {
    fn probe(&mut self, candidate: &QueueCandidate) -> QueueProbe {
        let skip = |status: &str, reason: &str, continue_run: bool| QueueProbe::Skip {
            status: status.to_owned(),
            reason: reason.to_owned(),
            continue_run,
            error_code: None,
        };
        let Some(entry) = candidate.library.as_ref() else {
            return skip("SKIPPED", "作品不在当前作品库中。", false);
        };
        if entry.get("lifecycle").and_then(Value::as_str) != Some("ACTIVE") {
            return skip("SKIPPED", "作品已归档，不参与自动队列。", false);
        }
        if entry.get("operational").and_then(Value::as_bool) == Some(false) {
            return skip("SKIPPED", "作品当前无法读取，请先处理作品库提示。", false);
        }
        if entry.get("mode").and_then(Value::as_str) != Some("AUTO") {
            return skip("SKIPPED", "导演模式不会自动推进，请切换到全自动模式。", false);
        }
        let budget = self.state.manager.with_read_connection(
            &candidate.input.project_id,
            self.requested_at,
            |connection| crate::repositories::runtime::exhausted_monthly_budget(
                connection, &candidate.input.project_id, self.requested_at,
            ).map_err(|error| crate::project_db::ManagerError::ProjectCommand(error.to_string())),
        );
        match budget {
            Ok(Some((used, limit))) => return skip(
                "STOPPED",
                &format!("本月预算已用完（¥{:.2}/¥{:.2}），队列跳过这部作品。", used as f64 / 100.0, limit as f64 / 100.0),
                false,
            ),
            Err(error) => {
                return QueueProbe::Skip {
                    status: "FAILED".to_owned(),
                    reason: format!("读取作品本月预算失败（{error}），队列继续下一部。"),
                    continue_run: false,
                    error_code: Some(error.to_string()),
                };
            }
            Ok(None) => {}
        }
        let status = match query_autopilot_status_impl(
            self.state,
            json!({"projectId": candidate.input.project_id}),
        ) {
            Ok(status) => status,
            Err(error) => {
                return QueueProbe::Skip {
                    status: "FAILED".to_owned(),
                    reason: format!("读取作品自动进度失败（{error}），队列继续下一部。"),
                    continue_run: false,
                    error_code: Some(error),
                };
            }
        };
        if status.get("requiresAuthor").and_then(Value::as_bool) == Some(true) {
            return skip("WAITING", "有需要作者处理的待决定，队列先跳过这部作品。", false);
        }
        let run_state = status
            .get("runState")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let block_reason = status
            .get("blockReason")
            .and_then(Value::as_str)
            .unwrap_or("");
        if is_author_paused_for_queue(&run_state, block_reason) {
            return skip("SKIPPED", "作品当前已暂停或取消，先恢复后再加入队列。", false);
        }
        if status.get("waiting").and_then(Value::as_bool) == Some(true) {
            return skip("WAITING", "作品正在执行中的章节任务，先等待当前任务结束。", false);
        }
        QueueProbe::Ready {
            committed_chapters: status
                .get("committedChapters")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            pending_decisions: status
                .get("pendingDecisions")
                .and_then(Value::as_array)
                .map(|items| items.len() as i64)
                .unwrap_or(0),
            run_state,
        }
    }
}

pub(crate) fn current_utc_timestamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default();
    iso8601_utc_from_unix_seconds(seconds)
}

fn iso8601_utc_from_unix_seconds(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let daytime = seconds.rem_euclid(86_400);
    let hour = daytime / 3_600;
    let minute = (daytime % 3_600) / 60;
    let second = daytime % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn step_project(
    state: &KernelState,
    candidate: &QueueCandidate,
    requested_at: &str,
) -> Result<Value, String> {
    let mut payload = json!({
        "projectId": candidate.input.project_id,
        "maxSteps": 1,
        "requestedAt": requested_at,
    });
    if let Some(target) = candidate.input.target_chapters {
        payload["targetChapters"] = json!(target);
    }
    if let Some(auto_handoff) = candidate.input.auto_handoff {
        payload["autoHandoff"] = json!(auto_handoff);
    }
    if let Some(attempts) = candidate.input.max_chapter_attempts {
        payload["maxChapterAttempts"] = json!(attempts);
    }
    let request = json!({"type": "autopilot_run", "payload": payload});
    let mut report = run_autopilot_command_impl(
        state,
        &request,
        Some(&candidate.input.project_id),
        requested_at,
    )?;
    if let Ok(status) =
        query_autopilot_status_impl(state, json!({"projectId": candidate.input.project_id}))
    {
        if let Some(committed) = status.get("committedChapters").and_then(Value::as_i64) {
            report["committedChapters"] = json!(committed);
        }
        if let Some(run_state) = status.get("runState").and_then(Value::as_str) {
            report["runState"] = json!(run_state);
        }
        if let Some(pending) = status.get("pendingDecisions").and_then(Value::as_array) {
            report["pendingDecisions"] = json!(pending.len());
        }
    }
    Ok(report)
}

pub fn run_autopilot_queue_impl(state: &KernelState, request: &Value) -> Result<Value, String> {
    let items = request
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| "队列请求缺少作品列表。".to_string())?;
    if items.is_empty() {
        return Err("至少选择一部作品加入队列。".to_string());
    }
    if items.len() > MAX_QUEUE_ITEMS {
        return Err(format!("一次最多排队 {MAX_QUEUE_ITEMS} 部作品。"));
    }
    let parsed = items
        .iter()
        .map(parse_item)
        .collect::<Result<Vec<_>, String>>()?;
    let ordered = ordered_items(parsed);
    let requested_at = request
        .get("requestedAt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(current_utc_timestamp);
    let paused = parse_id_list(request, "pausedProjectIds");
    let cancelled = parse_id_list(request, "cancelledProjectIds");
    let max_projects = request
        .get("maxProjects")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(DEFAULT_MAX_PROJECTS)
        .clamp(1, MAX_QUEUE_ITEMS);

    let library = commands::query_project_library_impl(state)
        .map_err(|error| format!("自动推进队列无法读取作品库：{error}"))?;
    let entries: Vec<Value> = library
        .get("projects")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut candidates = Vec::new();
    for input in ordered {
        let entry = entries.iter().find(|entry| {
            entry.get("id").and_then(Value::as_str) == Some(input.project_id.as_str())
        });
        let title = entry
            .and_then(|entry| entry.get("title").and_then(Value::as_str))
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .unwrap_or("未命名作品")
            .to_owned();
        candidates.push(QueueCandidate {
            input,
            title,
            library: entry.cloned(),
        });
    }
    let mut probe = KernelProbe { state, requested_at: &requested_at };
    let results = execute_round(
        candidates,
        &paused,
        &cancelled,
        max_projects,
        &mut |candidate| probe.probe(candidate),
        &mut |candidate| step_project(state, candidate, &requested_at),
    );
    let executed = results
        .iter()
        .filter(|result| result.get("executed").and_then(Value::as_bool) == Some(true))
        .count();
    let has_more = results
        .iter()
        .any(|result| result.get("continue").and_then(Value::as_bool) == Some(true));
    Ok(json!({
        "schema": AUTOPILOT_QUEUE_SCHEMA,
        "source": "EXISTING_PROJECTIONS",
        "requestedAt": requested_at,
        "items": results,
        "hasMore": has_more,
        "executed": executed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(id: &str, priority: i64) -> QueueCandidate {
        QueueCandidate {
            input: QueueItemInput {
                project_id: id.to_owned(),
                priority,
                target_chapters: Some(3),
                auto_handoff: None,
                max_chapter_attempts: None,
            },
            title: format!("作品{id}"),
            library: None,
        }
    }

    fn ready() -> QueueProbe {
        QueueProbe::Ready {
            committed_chapters: 1,
            pending_decisions: 0,
            run_state: "IDLE".to_owned(),
        }
    }

    #[test]
    fn s3_queue_round_orders_by_priority_and_isolates_pause_cancel() {
        let items = vec![
            candidate("low", 1),
            candidate("high", 10),
            candidate("paused", 20),
            candidate("cancelled", 30),
            candidate("high", 5),
        ];
        let ordered = ordered_items(items.into_iter().map(|item| item.input).collect());
        let ids: Vec<&str> = ordered.iter().map(|item| item.project_id.as_str()).collect();
        assert_eq!(ids, vec!["cancelled", "paused", "high", "low"]);
        let candidates = ordered
            .into_iter()
            .map(|input| {
                let id = input.project_id.clone();
                QueueCandidate {
                    input,
                    title: id.clone(),
                    library: None,
                }
            })
            .collect();
        let mut steps = Vec::new();
        let results = execute_round(
            candidates,
            &["paused".to_owned()],
            &["cancelled".to_owned()],
            4,
            &mut |_candidate| ready(),
            &mut |candidate| {
                steps.push(candidate.input.project_id.clone());
                Ok(json!({"status": "STEP_LIMIT", "reason": "推进一步"}))
            },
        );
        assert_eq!(steps, vec!["high", "low"]);
        assert_eq!(results[0]["status"], "CANCELLED");
        assert_eq!(results[0]["executed"], false);
        assert_eq!(results[1]["status"], "PAUSED");
        assert_eq!(results[2]["status"], "STEP_LIMIT");
        assert_eq!(results[2]["executed"], true);
        assert_eq!(results[2]["continue"], true);
        assert_eq!(results[3]["status"], "STEP_LIMIT");
    }

    #[test]
    fn s3_queue_round_isolates_stop_and_failure_while_other_books_continue() {
        let candidates = vec![candidate("stopped", 3), candidate("failed", 2), candidate("ok", 1)];
        let mut steps = Vec::new();
        let results = execute_round(
            candidates,
            &[],
            &[],
            4,
            &mut |_candidate| ready(),
            &mut |candidate| {
                let id = candidate.input.project_id.as_str();
                steps.push(id.to_owned());
                match id {
                    "stopped" => Ok(json!({
                        "status": "STOPPED",
                        "failureClass": "BUDGET_OR_QUOTA_EXHAUSTED",
                        "reason": "预算已用完"
                    })),
                    "failed" => Err("IPC_FAILED".to_owned()),
                    _ => Ok(json!({"status": "STEP_LIMIT"})),
                }
            },
        );
        assert_eq!(steps, vec!["stopped", "failed", "ok"]);
        assert_eq!(results[0]["status"], "STOPPED");
        assert_eq!(results[0]["continue"], false);
        assert_eq!(results[0]["failureClass"], "BUDGET_OR_QUOTA_EXHAUSTED");
        assert_eq!(results[1]["status"], "FAILED");
        assert_eq!(results[1]["continue"], false);
        assert_eq!(results[1]["errorCode"], "IPC_FAILED");
        assert_eq!(results[2]["status"], "STEP_LIMIT");
        assert_eq!(results[2]["continue"], true);
    }

    #[test]
    fn s3_queue_round_defers_over_capacity_and_keeps_waiting_books_visible() {
        let candidates = vec![candidate("first", 2), candidate("second", 1)];
        let mut steps = 0;
        let results = execute_round(
            candidates,
            &[],
            &[],
            1,
            &mut |candidate| {
                if candidate.input.project_id == "second" {
                    QueueProbe::Skip {
                        status: "WAITING".to_owned(),
                        reason: "需要作者先处理待决定".to_owned(),
                        continue_run: false,
                        error_code: None,
                    }
                } else {
                    ready()
                }
            },
            &mut |_candidate| {
                steps += 1;
                Ok(json!({"status": "STEP_LIMIT"}))
            },
        );
        assert_eq!(steps, 1);
        assert_eq!(results[0]["status"], "STEP_LIMIT");
        assert_eq!(results[0]["executed"], true);
        assert_eq!(results[1]["status"], "WAITING");
        assert_eq!(results[1]["continue"], false);
        let deferred = execute_round(
            vec![candidate("a", 2), candidate("b", 1)],
            &[],
            &[],
            1,
            &mut |_candidate| ready(),
            &mut |_candidate| Ok(json!({"status": "STEP_LIMIT"})),
        );
        assert_eq!(deferred[1]["status"], "DEFERRED");
        assert_eq!(deferred[1]["executed"], false);
        assert_eq!(deferred[1]["continue"], true);
    }

    #[test]
    fn rv06_plan_stale_never_removes_a_book_from_the_queue() {
        assert!(!is_author_paused_for_queue("BLOCKED", "PLAN_STALE"));
        assert!(!is_author_paused_for_queue("PAUSED", "PLAN_STALE"));
        assert!(!is_author_paused_for_queue("ACTIVE", ""));
        assert!(is_author_paused_for_queue("PAUSED", ""));
        assert!(is_author_paused_for_queue("CANCELLED", ""));
    }

    #[test]
    fn rv13_queue_default_time_uses_current_utc_month() {
        assert_eq!(iso8601_utc_from_unix_seconds(0), "1970-01-01T00:00:00Z");
        assert_eq!(
            iso8601_utc_from_unix_seconds(1_704_067_200),
            "2024-01-01T00:00:00Z"
        );
        let now = current_utc_timestamp();
        assert_eq!(now.len(), 20);
        assert!(now.ends_with('Z'));
        assert_ne!(now, "2026-12-28T00:00:00Z");
    }

    #[test]
    fn rv14e_queue_surfaces_library_error_without_skipping_books() {
        use crate::commands::KernelState;
        use crate::project_db::paths::AppPaths;

        let temp = tempfile::tempdir().unwrap();
        let broken_root = temp.path().join("not-a-directory");
        std::fs::write(&broken_root, b"file").unwrap();
        let state = KernelState::new(AppPaths::new(broken_root));
        let error = run_autopilot_queue_impl(
            &state,
            &json!({
                "items":[{"projectId":"project:one"}],
                "requestedAt":"2027-01-02T00:00:00Z"
            }),
        )
        .unwrap_err();
        assert!(error.contains("自动推进队列无法读取作品库"), "{error}");
    }
}
