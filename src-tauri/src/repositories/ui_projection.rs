//! B11 formal UI read projections.
//!
//! These queries are deliberately bounded and read-only.  They are the
//! repository owner for the projections exposed by the Tauri FrontendPort;
//! commands only validate the request and open the project read connection.

use super::ops::{chapter_page, ProjectionPage};
use super::production::{
    OUTDATED_REVISION_DECISION, REVISION_DECISION_STALE_REASON, REVISION_FACT_DECISION,
};
use libsql_rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

#[derive(Debug, thiserror::Error)]
pub enum UiProjectionError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] libsql_rusqlite::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("operations: {0}")]
    Operations(#[from] super::ops::OpsError),
    #[error("runtime: {0}")]
    Runtime(String),
    #[error("projection not found")]
    NotFound,
}

fn bound(limit: u64, default: u64) -> usize {
    (if limit == 0 { default } else { limit }).clamp(1, 100) as usize
}

fn offset(cursor: Option<&str>) -> i64 {
    cursor
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0)
        .max(0)
}

fn b03_phase_label(phase: &str) -> &'static str {
    match phase {
        "READ_BOOK_PLAN" => "读取正式总纲",
        "READ_CURRENT_STATE" => "读取当前事实",
        "BUILD_VOLUME_GOAL" => "建立当前卷目标",
        "VALIDATE_VOLUME_GOAL" => "校验卷目标",
        "COMMIT_VOLUME_INTENT" => "提交卷目标",
        "READ_VOLUME_INTENT" => "读取卷目标",
        "BUILD_TASK_ROUTE" => "规划任务路线",
        "VALIDATE_DEPENDENCIES" => "检查任务依赖",
        "CALCULATE_CAPACITY" => "计算创作容量",
        "VALIDATE_ROUTE" => "校验路线约束",
        "COMMIT_VOLUME_PLAN" => "提交任务路线",
        "COMPLETED" => "已完成",
        _ => "处理中",
    }
}

fn b03_phase_steps(kind: &str, current: &str, status: &str) -> Vec<Value> {
    let phases = if kind == crate::repositories::runtime::B03_VOLUME_INTENT_KIND {
        crate::repositories::runtime::B03_VOLUME_INTENT_PHASES
    } else {
        crate::repositories::runtime::B03_VOLUME_PLAN_PHASES
    };
    let current_index = phases.iter().position(|phase| *phase == current);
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
                    if status == "FAILED" {
                        "failed"
                    } else {
                        "active"
                    }
                } else {
                    "pending"
                }
            } else {
                "pending"
            };
            json!({"id":phase,"label":b03_phase_label(phase),"status":step_status})
        })
        .collect()
}

fn page(mut items: Vec<Value>, total: i64, start: i64, limit: usize) -> ProjectionPage {
    let next_cursor = (items.len() > limit).then(|| (start + limit as i64).to_string());
    items.truncate(limit);
    ProjectionPage {
        items,
        next_cursor,
        total,
    }
}

pub fn current_volume_summary(
    connection: &Connection,
    project_id: &str,
) -> Result<Option<Value>, UiProjectionError> {
    connection
        .query_row(
            "SELECT v.volume_id,v.volume_no,v.title,v.chapter_start,v.chapter_end,
                    (SELECT COUNT(*) FROM chapters c
                     WHERE c.project_id=v.project_id AND c.volume_id=v.volume_id
                           AND c.status='COMMITTED')
             FROM volumes v WHERE v.project_id=?1
             ORDER BY CASE WHEN v.status='CLOSED' THEN 1 ELSE 0 END,v.volume_no LIMIT 1",
            [project_id],
            |row| {
                let start: i64 = row.get(3)?;
                let end: i64 = row.get(4)?;
                let committed: i64 = row.get(5)?;
                let progress = (committed as f64 / (end - start + 1).max(1) as f64).clamp(0.0, 1.0);
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "number": row.get::<_, i64>(1)?,
                    "title": row.get::<_, String>(2)?,
                    "progress": progress,
                }))
            },
        )
        .optional()
        .map_err(Into::into)
}

pub fn volume_detail(
    connection: &Connection,
    project_id: &str,
    volume_id: &str,
    cursor: Option<&str>,
    limit: u64,
) -> Result<Value, UiProjectionError> {
    let row: Option<(i64, String, String, i64, i64, i64, String)> = connection
        .query_row(
            "SELECT volume_no,title,status,chapter_start,chapter_end,target_words,updated_at FROM volumes WHERE project_id=?1 AND volume_id=?2",
            libsql_rusqlite::params![project_id, volume_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
        )
        .optional()?;
    let Some((number, title, status, chapter_start, chapter_end, target_words, updated_at)) = row
    else {
        return Err(UiProjectionError::NotFound);
    };
    let runtime_operation = crate::repositories::runtime::DurableJobService::b03_volume_operation(
        connection, project_id, volume_id,
    )
    .map_err(|error| UiProjectionError::Runtime(error.to_string()))?
    .map(|mut operation| {
        let kind = operation
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let phase = operation
            .get("phase")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let operation_status = operation
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        operation["steps"] = json!(b03_phase_steps(&kind, &phase, &operation_status));
        operation
    });
    let committed: i64 = connection.query_row(
        "SELECT COUNT(*) FROM chapters WHERE project_id=?1 AND volume_id=?2 AND status='COMMITTED'",
        libsql_rusqlite::params![project_id, volume_id],
        |row| row.get(0),
    )?;
    let words: i64 = connection.query_row(
        "SELECT COALESCE(SUM(word_count),0) FROM chapters WHERE project_id=?1 AND volume_id=?2",
        libsql_rusqlite::params![project_id, volume_id],
        |row| row.get(0),
    )?;
    let planned = (chapter_end - chapter_start + 1).max(0);
    let chapter_limit = bound(limit, 30);
    let chapters = chapter_page(connection, project_id, volume_id, cursor, chapter_limit)?;
    let volume_plan_version: Option<String> = connection
        .query_row(
            "SELECT 'v'||plan_version FROM volume_plan_index WHERE project_id=?1 AND volume_id=?2",
            libsql_rusqlite::params![project_id, volume_id],
            |row| row.get(0),
        )
        .optional()?;
    let ledger_version: Option<String> = connection
        .query_row(
            "SELECT updated_at FROM planning_state_ledger_index WHERE project_id=?1 AND volume_id=?2",
            libsql_rusqlite::params![project_id, volume_id],
            |row| row.get(0),
        )
        .optional()?;
    let open_obligations: i64 = connection.query_row(
        "SELECT COUNT(*) FROM narrative_obligations o WHERE o.project_id=?1 AND o.lifecycle IN ('PROPOSED','APPROVED','PLANTED','PROGRESSING') AND (EXISTS (SELECT 1 FROM chapters c WHERE c.project_id=o.project_id AND c.volume_id=?2 AND c.chapter_id=o.last_touched_chapter_id) OR EXISTS (SELECT 1 FROM artifacts a WHERE a.project_id=o.project_id AND a.artifact_id=o.source_artifact_id AND a.scope_level='VOLUME' AND a.scope_key=?2))",
        libsql_rusqlite::params![project_id, volume_id],
        |row| row.get(0),
    )?;
    let overdue_foreshadows: i64 = connection.query_row(
        "SELECT COUNT(*) FROM foreshadows f JOIN chapters c ON c.project_id=f.project_id AND c.chapter_id=f.plant_chapter_id WHERE f.project_id=?1 AND c.volume_id=?2 AND f.status NOT IN ('RECOVERED','ABANDONED') AND f.recover_window_end_chapter IS NOT NULL AND CAST(f.recover_window_end_chapter AS INTEGER) < c.chapter_no",
        libsql_rusqlite::params![project_id, volume_id],
        |row| row.get(0),
    )?;
    let ready = status == "CLOSED" && open_obligations == 0 && overdue_foreshadows == 0;
    Ok(json!({
        "volume": {
            "id":volume_id,"number":number,"title":title,"status":status,
            "chapterStart":chapter_start,"chapterEnd":chapter_end,"committedChapters":committed,
            "plannedChapters":planned,"wordCount":words,"targetWords":target_words,
            "progress":if planned == 0 { 0.0 } else { committed as f64 / planned as f64 },
            "goal":"","health":if open_obligations > 0 || overdue_foreshadows > 0 { "attention" } else { "healthy" },"updatedAt":updated_at
        },
        "planVersion":volume_plan_version.unwrap_or_else(|| "未生成".into()),
        "contractVersion":"VolumeContract",
        "stateLedgerVersion":ledger_version.unwrap_or_else(|| "未生成".into()),
        "arcs":[],"chapters":chapters,"openObligations":open_obligations,"overdueForeshadows":overdue_foreshadows,
        "runtimeOperation":runtime_operation,
        "exitEligibility":{"ready":ready,"blockers":if ready { Vec::<String>::new() } else { vec!["本卷退出条件尚未全部满足".to_string()] }},
        "nextVolumeEligibility":if ready { "已解锁下一卷规划" } else { "完成本卷退出条件后解锁" }
    }))
}

/// A plan reminder written before 2026-12-11 named the planner's own fields
/// (`openingThreat`, `deadline`, `onPage`). Rewrite that sentence for the
/// author while keeping any other reminder in the same record.
fn author_reminder_text(reason: &str) -> String {
    reason
        .split('；')
        .map(|part| {
            if let Some(rest) = part.strip_prefix("计划：") {
                format!("计划：{}", crate::production::author_plan_reminder(rest))
            } else {
                part.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("；")
}

pub fn decisions(
    connection: &Connection,
    project_id: &str,
    status: Option<&str>,
    cursor: Option<&str>,
    limit: u64,
) -> Result<Value, UiProjectionError> {
    let start = offset(cursor);
    let limit = bound(limit, 50);
    let pending_only = status == Some("pending");
    let resolved_only = status == Some("resolved");
    // Owner decision 2026-12-10: an already-handled reminder about internal
    // audit bookkeeping (an unbound fact, knowledge item or evidence quote)
    // tells the author nothing, so it stays out of the resolved list.
    let internal_filter = if pending_only {
        ""
    } else {
        " AND NOT (decision_type='AUDIT_REMINDER' AND outcome NOT IN ('OPEN','PENDING') AND NOT EXISTS (SELECT 1 FROM json_each(decisions.payload_json,'$.heldBack') held WHERE json_extract(held.value,'$.field') IN ('plan','continuity') OR (json_extract(held.value,'$.field')='chapterGoalReview' AND COALESCE(json_extract(held.value,'$.missing'),'')<>'')))"
    };
    let pending = format!("outcome IN ('OPEN','PENDING') AND NOT ({OUTDATED_REVISION_DECISION})");
    let mut filter = String::from("WHERE project_id=?1");
    if pending_only {
        filter.push_str(&format!(" AND ({pending})"));
    }
    if resolved_only {
        filter.push_str(&format!(" AND NOT ({pending})"));
    }
    filter.push_str(internal_filter);
    let total: i64 = connection.query_row(
        &format!("SELECT COUNT(*) FROM decisions {filter}"),
        [project_id],
        |row| row.get(0),
    )?;
    let sql = format!(
        "SELECT decision_id,decision_type,outcome,COALESCE(reason,''),
         COALESCE(payload_json,'{{}}'),created_at,({OUTDATED_REVISION_DECISION})
         FROM decisions {filter} ORDER BY created_at DESC, decision_id DESC LIMIT ?2 OFFSET ?3"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(
        libsql_rusqlite::params![project_id, (limit + 1) as i64, start],
        |row| {
            let payload: String = row.get(4)?;
            let payload: Value = serde_json::from_str(&payload).unwrap_or_else(|_| json!({}));
            let outcome: String = row.get(2)?;
            let decision_type: String = row.get(1)?;
            let reason: String = row.get(3)?;
            let superseded = decision_type == REVISION_FACT_DECISION
                && (row.get::<_, bool>(6)? || payload["supersededByRevision"] == true);
            let is_unknown = decision_type == "UNKNOWN_REMOTE_OUTCOME";
            let default_category = if is_unknown { "模型调用" } else { "项目事项" };
            let category = payload.get("category").and_then(Value::as_str).unwrap_or(default_category);
            let (title, summary) = if is_unknown {
                let (title, summary) = match outcome.as_str() {
                    "OPEN" | "PENDING" if payload["responsePersisted"] == true => (
                        "已收到模型回复，生成未提交",
                        "回复已保存，但上一次生成没有提交。请处理这次调用，再从原入口继续。",
                    ),
                    "OPEN" | "PENDING" => (
                        "模型调用结果待确认",
                        "上次模型调用的结果无法确认，请决定如何继续。",
                    ),
                    "MARK_FAILED" => (
                        "模型调用已标记失败",
                        "这次结果未确认的模型调用已标记失败。",
                    ),
                    "CANCEL_JOB" => (
                        "作业已取消",
                        "这次结果未确认的模型调用所属作业已取消。",
                    ),
                    "RETRY_REMOTE" => (
                        "已选择重新尝试模型调用",
                        "已处理这次结果未确认的调用，并选择重新尝试。",
                    ),
                    _ => (
                        "模型调用结果已处理",
                        "这次结果未确认的模型调用已有处理记录。",
                    ),
                };
                (title, summary.to_owned())
            } else if superseded {
                (category, REVISION_DECISION_STALE_REASON.to_owned())
            } else {
                let summary = if decision_type == "AUDIT_REMINDER" {
                    author_reminder_text(&reason)
                } else {
                    reason
                };
                (category, summary)
            };
            let priority = payload.get("priority").and_then(Value::as_str).unwrap_or("normal");
            // WM-2a (owner decision 2026-11-02): plan and continuity reminders
            // may be remembered as an owner correction.
            let rememberable = payload
                .get("heldBack")
                .and_then(Value::as_array)
                .is_some_and(|held| {
                    held.iter()
                        .any(|item| matches!(item["field"].as_str(), Some("plan" | "continuity")))
                });
            let mut item = json!({"rememberable":rememberable,
                "id":row.get::<_,String>(0)?,"decisionType":&decision_type,"title":payload.get("title").and_then(Value::as_str).unwrap_or(title),
                "summary":summary,"category":category,"priority":priority,
                "status":if !superseded && (outcome == "OPEN" || outcome == "PENDING") { "pending" } else { "resolved" },
                "createdAt":row.get::<_,String>(5)?,"recommendation":payload.get("recommendation"),"evidence":payload.get("evidence"),"allowedActions":payload.get("allowedActions"),
                "impacts":payload.get("impacts"),"impactSummary":payload.get("impactSummary")
            });
            if let Some(chapter_id) = payload["chapterId"].as_str() {
                item["chapterId"] = json!(chapter_id);
            }
            if decision_type == REVISION_FACT_DECISION {
                item["supersededByRevision"] = json!(superseded);
                if superseded {
                    item["allowedActions"] = json!([]);
                }
            }
            Ok(item)
        },
    )?;
    let items = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(serde_json::to_value(page(items, total, start, limit))?)
}

#[derive(Clone)]
struct ChapterVersionRow {
    id: String,
    version: i64,
    created_at: String,
    excerpt: String,
    revised: bool,
    based_on: Option<(String, i64)>,
}

fn ordered_chapter_versions(
    connection: &Connection,
    project_id: &str,
    scope: &str,
) -> Result<Vec<ChapterVersionRow>, UiProjectionError> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut statement = connection.prepare(
        "SELECT a.artifact_id,a.version,a.created_at,
                COALESCE(substr(json_extract(p.payload_json,'$.body'),1,120),''),
                json_type(p.payload_json,'$.revision') IS NOT NULL,
                json_extract(p.payload_json,'$.revision.basedOn.artifactId'),
                json_extract(p.payload_json,'$.revision.basedOn.version'),
                json_extract(p.payload_json,'$.revision.fromVersionId')
         FROM artifacts a LEFT JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version
         WHERE a.project_id=?1 AND a.scope_level='CHAPTER' AND a.scope_key=?2 AND a.artifact_type='FinalChapter'
         ORDER BY a.created_at,a.rowid",
    )?;
    let rows = statement.query_map([project_id, scope], |row| {
        let parent: Option<String> = row.get(5)?;
        let parent_version: Option<i64> = row.get(6)?;
        let legacy_parent: Option<String> = row.get(7)?;
        let based_on = parent.zip(parent_version).or_else(|| {
            let (id, version) = legacy_parent.as_deref()?.rsplit_once(":v")?;
            Some((id.to_owned(), version.parse().ok()?))
        });
        Ok(ChapterVersionRow {
            id: row.get(0)?, version: row.get(1)?, created_at: row.get(2)?,
            excerpt: row.get(3)?, revised: row.get(4)?,
            based_on,
        })
    })?.collect::<Result<Vec<_>, _>>()?;
    // Tied timestamps and imported ordering are secondary to explicit
    // revision links. Legacy rows without a link keep chronological order.
    let indices: BTreeMap<_, _> = rows.iter().enumerate()
        .map(|(index, version)| ((version.id.as_str(), version.version), index)).collect();
    let mut ready = BTreeSet::new();
    let mut children = vec![Vec::new(); rows.len()];
    for (index, version) in rows.iter().enumerate() {
        let parent = version.based_on.as_ref().and_then(|(id, version)| indices.get(&(id.as_str(), *version)));
        if let Some(&parent) = parent.filter(|&&parent| parent != index) {
            children[parent].push(index);
        } else {
            ready.insert(index);
        }
    }
    let mut ordered = Vec::with_capacity(rows.len());
    let mut visited = vec![false; rows.len()];
    while let Some(index) = ready.pop_first() {
        visited[index] = true;
        ordered.push(rows[index].clone());
        ready.extend(children[index].iter().copied());
    }
    // Keep malformed legacy history readable without following cyclic links.
    ordered.extend(rows.into_iter().zip(visited).filter_map(|(row, seen)| (!seen).then_some(row)));
    Ok(ordered)
}

fn current_chapter_version(
    connection: &Connection,
    project_id: &str,
    scope: &str,
) -> Result<Option<(String, i64)>, UiProjectionError> {
    Ok(connection.query_row(
        "SELECT artifact_id,version FROM canonical_heads WHERE project_id=?1 AND scope_level='CHAPTER' AND scope_key=?2 AND artifact_type='FinalChapter'",
        [project_id, scope], |row| Ok((row.get(0)?,row.get(1)?)),
    ).optional()?)
}

fn version_label(row: &ChapterVersionRow, ordinal: i64) -> Value {
    json!({
        "id":format!("{}:v{}",row.id,row.version),
        "label":format!("v{ordinal}"),
        "version":ordinal,
        "reason":if row.revised { "REVISION" } else { "FIRST_VERSION" },
    })
}

pub fn chapter_versions(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    cursor: Option<&str>,
    limit: u64,
) -> Result<Value, UiProjectionError> {
    let start = offset(cursor);
    let limit = bound(limit, 30);
    let scope = serde_json::to_string(&json!({"level":"CHAPTER","chapterId":chapter_id}))?;
    let rows = ordered_chapter_versions(connection, project_id, &scope)?;
    let current = current_chapter_version(connection, project_id, &scope)?;
    let items = rows.iter().enumerate().skip(start as usize).take(limit as usize + 1)
        .map(|(index, row)| {
            let mut item = version_label(row, index as i64 + 1);
            item["chapterId"] = json!(chapter_id);
            item["createdAt"] = json!(row.created_at);
            item["excerpt"] = json!(row.excerpt);
            item["current"] = json!(current.as_ref().is_some_and(|(id, version)| id == &row.id && *version == row.version));
            item
        }).collect();
    Ok(serde_json::to_value(page(items, rows.len() as i64, start, limit))?)
}

/// Load one official text and its immediate predecessor for the author's diff.
pub fn chapter_version_detail(
    connection: &Connection,
    project_id: &str,
    chapter_id: &str,
    version_id: &str,
) -> Result<Value, UiProjectionError> {
    let scope = serde_json::to_string(&json!({"level":"CHAPTER","chapterId":chapter_id}))?;
    let rows = ordered_chapter_versions(connection, project_id, &scope)?;
    let (artifact_id, wanted_version) = version_id.rsplit_once(":v")
        .and_then(|(id, version)| version.parse::<i64>().ok().map(|version| (id, Some(version))))
        .unwrap_or((version_id, None));
    let index = rows.iter().position(|row|
        row.id == artifact_id && wanted_version.is_none_or(|version| version == row.version)
    ).ok_or(UiProjectionError::NotFound)?;
    let row = &rows[index];
    let body_for = |version: &ChapterVersionRow| -> Result<String, UiProjectionError> {
        Ok(connection.query_row(
            "SELECT COALESCE(json_extract(payload_json,'$.body'),'') FROM artifact_payloads WHERE artifact_id=?1 AND version=?2",
            libsql_rusqlite::params![version.id, version.version],
            |row| row.get(0),
        ).optional()?.unwrap_or_default())
    };
    let body = body_for(row)?;
    let current = current_chapter_version(connection, project_id, &scope)?;
    let (chapter_number, chapter_title): (i64, String) = connection.query_row(
        "SELECT chapter_no,title FROM chapters WHERE project_id=?1 AND chapter_id=?2",
        [project_id, chapter_id], |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?.unwrap_or_default();
    let previous_index = row.based_on.as_ref().and_then(|(id, version)| rows[..index].iter()
        .position(|row| &row.id == id && row.version == *version)).or_else(|| index.checked_sub(1));
    let previous = previous_index.map(|index| -> Result<Value, UiProjectionError> {
        let row = &rows[index];
        let mut previous = version_label(row, index as i64 + 1);
        previous["body"] = json!(body_for(row)?);
        Ok(previous)
    }).transpose()?;
    let mut result = version_label(row, index as i64 + 1);
    result["chapterId"] = json!(chapter_id);
    result["chapterNumber"] = json!(chapter_number);
    result["chapterTitle"] = json!(chapter_title);
    result["createdAt"] = json!(row.created_at);
    result["wordCount"] = json!(crate::chapter_length::character_count(&body));
    result["body"] = json!(body);
    result["current"] = json!(current.as_ref().is_some_and(|(id, version)| id == &row.id && *version == row.version));
    result["previous"] = json!(previous);
    if result["current"] == true {
        result["zhuque"] = json!(super::zhuque::current_result(connection, project_id, chapter_id)
            .map_err(UiProjectionError::Runtime)?);
    }
    Ok(result)
}

/// Canon rows store English type codes; the graph is read by the author.
fn entity_type_label(raw: &str) -> &'static str {
    match raw {
        "PERSON" | "CHARACTER" => "人物",
        "ORGANIZATION" | "FACTION" | "GROUP" => "势力",
        "LOCATION" | "PLACE" => "地点",
        "ITEM" | "OBJECT" => "物件",
        _ => "设定",
    }
}

fn event_type_label(raw: &str) -> &'static str {
    match raw {
        "GAIN" => "获得",
        "LOSS" => "损失",
        "SITUATION_CHANGE" => "局势变化",
        "DISCOVERY" => "发现",
        "DECISION" => "决定",
        "CONFLICT" => "冲突",
        "REVELATION" => "揭示",
        "MEETING" => "会面",
        _ => "事件",
    }
}

fn relation_label(raw: &str) -> String {
    match raw {
        "KNOWS" => "认识".into(),
        "OWNS" | "POSSESSES" => "拥有".into(),
        "LOCATED_AT" | "LOCATION" => "所在".into(),
        "ALLY_OF" | "ALLY" => "盟友".into(),
        "MEMBER_OF" => "属于".into(),
        "FAMILY" | "RELATIVE" => "亲属".into(),
        "FRIEND" => "朋友".into(),
        "ENEMY" | "RIVAL" => "敌对".into(),
        "MENTOR" | "TEACHER" => "师徒".into(),
        "SUBORDINATE" => "上下级".into(),
        "LOVES" => "爱慕".into(),
        "SERVES" => "效忠".into(),
        _ => {
            if raw.is_ascii() {
                "关系".into()
            } else {
                raw.to_string()
            }
        }
    }
}

pub fn canon(
    connection: &Connection,
    project_id: &str,
    limit: u64,
) -> Result<Value, UiProjectionError> {
    let limit = bound(limit, 60) as i64;
    let characters = {
        let mut statement = connection.prepare("SELECT entity_id,canonical_name,entity_type,COALESCE(first_chapter_id,'') FROM canon_entities WHERE project_id=?1 ORDER BY entity_id LIMIT ?2")?;
        let rows = statement.query_map(libsql_rusqlite::params![project_id,limit], |row| {
            let entity_type: String = row.get(2)?;
            Ok(json!({"id":row.get::<_,String>(0)?,"name":row.get::<_,String>(1)?,"role":entity_type_label(&entity_type),"status":"正式","location":"未记录","note":""}))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let relations = {
        let mut statement = connection.prepare("SELECT subject_id,object_id,predicate FROM canon_relations WHERE project_id=?1 AND superseded_by IS NULL ORDER BY relation_id LIMIT ?2")?;
        let rows = statement.query_map(libsql_rusqlite::params![project_id,limit], |row| {
            let predicate: String = row.get(2)?;
            Ok(json!({"from":row.get::<_,String>(0)?,"to":row.get::<_,String>(1)?,"label":relation_label(&predicate),"tone":"neutral"}))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let timeline = {
        let mut statement = connection.prepare("SELECT e.event_id,e.chapter_id,e.event_type,COALESCE(c.title,''),COALESCE(e.story_time,''),c.chapter_no FROM canon_events e JOIN chapters c ON c.project_id=e.project_id AND c.chapter_id=e.chapter_id WHERE e.project_id=?1 ORDER BY c.chapter_no,e.event_ordinal,e.event_id LIMIT ?2")?;
        let rows = statement.query_map(libsql_rusqlite::params![project_id,limit], |row| {
            let event_type: String = row.get(2)?;
            let chapter_no: i64 = row.get(5)?;
            Ok(json!({"chapter":format!("第{chapter_no}章"),"title":row.get::<_,String>(3)?,"detail":event_type_label(&event_type),"status":"official"}))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let foreshadows = {
        let mut statement = connection.prepare("SELECT f.foreshadow_id,f.intent,f.status,COALESCE((SELECT '第'||c.chapter_no||'章' FROM chapters c WHERE c.project_id=f.project_id AND c.chapter_id=f.plant_chapter_id),''),COALESCE((SELECT '第'||c.chapter_no||'章' FROM chapters c WHERE c.project_id=f.project_id AND c.chapter_id=f.recover_window_end_chapter),'') FROM foreshadows f WHERE f.project_id=?1 ORDER BY f.foreshadow_id LIMIT ?2")?;
        let rows = statement.query_map(libsql_rusqlite::params![project_id,limit], |row| Ok(json!({"id":row.get::<_,String>(0)?,"title":row.get::<_,String>(1)?,"planted":row.get::<_,String>(3)?,"planned":row.get::<_,String>(4)?,"status":if row.get::<_,String>(2)? == "RECOVERED" { "resolved" } else { "open" },"detail":"当前伏笔记录"})))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    // P9 (2026-12-24): works produced before plan hooks were persisted still
    // carry their real foreshadows inside committed ChapterPlan artifacts
    // (`craft.openLoops` / `craft.closedLoopIds`). Read them as a derived
    // projection for display when no formal row has the same question, so
    // "伏笔与谜团" never shows an empty ledger for a work whose plans planted
    // hooks. New chapters also write formal foreshadows on commit.
    let mut foreshadows = foreshadows;
    let formal_intents = foreshadows
        .iter()
        .filter_map(|item| item["title"].as_str().map(ToOwned::to_owned))
        .collect::<std::collections::BTreeSet<_>>();
    let plan_rows = {
        let mut statement = connection.prepare(
            "SELECT c.volume_id,c.chapter_no,p.payload_json FROM artifacts a \
             JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version \
             JOIN chapters c ON c.project_id=a.project_id AND c.chapter_id=json_extract(p.payload_json,'$.chapterId') \
             WHERE a.project_id=?1 AND a.artifact_type='ChapterPlan' AND a.artifact_status='COMMITTED' \
             AND a.version=(SELECT MAX(a2.version) FROM artifacts a2 WHERE a2.project_id=a.project_id AND a2.artifact_id=a.artifact_id AND a2.artifact_status='COMMITTED') \
             ORDER BY c.chapter_no ASC",
        )?;
        let rows = statement.query_map(libsql_rusqlite::params![project_id], |row| {
            Ok((row.get::<_,String>(0)?, row.get::<_,i64>(1)?, row.get::<_,String>(2)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let mut plan_loops: std::collections::BTreeMap<String, (String, i64, Option<i64>, bool)> =
        std::collections::BTreeMap::new();
    for (volume_id, chapter_no, raw) in plan_rows {
        let Ok(payload) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let craft = payload.get("craft");
        if let Some(loops) = craft.and_then(|craft| craft.get("openLoops")).and_then(Value::as_array) {
            for item in loops {
                let Some(loop_id) = item.get("id").and_then(Value::as_str).map(str::trim).filter(|id| !id.is_empty()) else {
                    continue;
                };
                let Some(question) = item.get("question").and_then(Value::as_str).map(str::trim).filter(|question| !question.is_empty()) else {
                    continue;
                };
                let key = format!("{volume_id}:{loop_id}");
                if plan_loops.contains_key(&key) || formal_intents.contains(question) {
                    continue;
                }
                let opened = item.get("openedChapter").and_then(Value::as_i64).unwrap_or(chapter_no);
                let due = item.get("dueChapter").and_then(Value::as_i64).filter(|due| *due > 0);
                plan_loops.insert(key, (question.to_owned(), opened, due, false));
            }
        }
        if let Some(closed) = craft.and_then(|craft| craft.get("closedLoopIds")).and_then(Value::as_array) {
            for item in closed {
                if let Some(loop_id) = item.as_str().map(str::trim).filter(|id| !id.is_empty()) {
                    if let Some(entry) = plan_loops.get_mut(&format!("{volume_id}:{loop_id}")) {
                        entry.3 = true;
                    }
                }
            }
        }
    }
    for (loop_id, (question, opened, due, resolved)) in plan_loops {
        if foreshadows.len() as i64 >= limit {
            break;
        }
        foreshadows.push(json!({
            "id": format!("plan:{loop_id}"),
            "title": question,
            "planted": format!("第{opened}章"),
            "planned": due.map(|due| format!("第{due}章")).unwrap_or_default(),
            "status": if resolved { "resolved" } else { "open" },
            "detail": "来自已确认章纲的伏笔钩子"
        }));
    }
    let knowledge = {
        let mut statement = connection.prepare("SELECT k.knower_id,k.epistemic_state,COUNT(*) FROM canon_knowledge k WHERE k.project_id=?1 GROUP BY k.knower_id,k.epistemic_state ORDER BY k.knower_id LIMIT ?2")?;
        let rows = statement.query_map(libsql_rusqlite::params![project_id,limit], |row| {
            let state: String = row.get(1)?;
            let count: i64 = row.get(2)?;
            let knower: String = row.get(0)?;
            let topic = if count > 1 { format!("共 {count} 条相关事实") } else { "相关事实".to_string() };
            Ok(json!({"id":format!("{knower}:{state}"),"character":knower,"topic":topic,"state":match state.as_str() { "KNOWS" => "knows", "BELIEVES_TRUE"|"BELIEVES_FALSE"|"SUSPECTS" => "believes", "CONCEALS" => "conceals", _ => "unknown" },"detail":""}))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let wrap = |items: Vec<Value>| {
        let total = items.len();
        json!({"items":items,"nextCursor":Value::Null,"total":total})
    };
    Ok(
        json!({"characters":wrap(characters),"relations":wrap(relations),"timeline":wrap(timeline),"foreshadows":wrap(foreshadows),"knowledge":wrap(knowledge)}),
    )
}

pub fn history(
    connection: &Connection,
    project_id: &str,
    kind: Option<&str>,
    cursor: Option<&str>,
    limit: u64,
) -> Result<Value, UiProjectionError> {
    let start = offset(cursor);
    let limit = bound(limit, 40);
    let mut entries = Vec::new();
    let requested_kind = kind.unwrap_or("all");
    let mut statement = connection.prepare(
        "WITH history_rows AS (
            SELECT 'VERSION' AS entry_kind,receipt_id AS entry_id,committed_at AS created_at,NULL AS request_status,NULL AS summary,NULL AS impact_seed_json
            FROM commit_receipts WHERE project_id=?1
            UNION ALL
            SELECT CASE WHEN upper(change_type) LIKE '%RETCON%' THEN 'RETCON' ELSE 'CHANGE_REQUEST' END,
                change_request_id,created_at,status,summary,impact_seed_json
            FROM change_requests WHERE project_id=?1
            UNION ALL
            SELECT 'AUTOPILOT' AS entry_kind,event_id,created_at,'AUTO',event_type,payload_json
            FROM production_events WHERE project_id=?1 AND event_type IN ('AUTOPILOT_ACTION','AUTOPILOT_STOPPED','AUTOPILOT_COMPLETED')
        )
        SELECT entry_kind,entry_id,created_at,request_status,summary,impact_seed_json
        FROM history_rows
        WHERE ?2='all' OR entry_kind=?2
        ORDER BY created_at DESC,entry_id DESC,entry_kind DESC
        LIMIT ?3 OFFSET ?4",
    )?;
    let rows = statement.query_map(
        libsql_rusqlite::params![project_id, requested_kind, (limit + 1) as i64, start],
        |row| {
            let entry_kind: String = row.get(0)?;
            let entry_id: String = row.get(1)?;
            let created_at: String = row.get(2)?;
            if entry_kind == "VERSION" {
                return Ok(json!({"id":entry_id,"kind":"VERSION","title":"正式提交记录","status":"applied","createdAt":created_at,"summary":"一次正式项目提交已记录。","impact":"以提交结果记录为准。","scope":"当前作品","receipt":entry_id}));
            }
            if entry_kind == "AUTOPILOT" {
                let event_type: String = row.get(4)?;
                let raw: String = row.get(5)?;
                let payload: serde_json::Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                let action = payload["action"].as_str().unwrap_or("AUTOPILOT");
                let title = match action {
                    "CREATE_PROJECT" => "自动驾驶：新建作品",
                    "GENERATE_DIRECTIONS" => "自动驾驶：生成故事方向",
                    "SELECT_PITCH" => "自动驾驶：选择故事方向",
                    "SAVE_STORY_SETUP" => "自动驾驶：保存故事设定",
                    "OPENING_READY" => "自动驾驶：确认开篇方案",
                    "OPENING_START_CREATING" => "自动驾驶：开始创建开篇",
                    "PRODUCE_OPENING_CHAPTER" => "自动驾驶：生产开篇章节",
                    "OPENING_EVALUATE" => "自动驾驶：执行开篇评估",
                    "CONFIRM_SIGNING_PLATFORM" => "自动驾驶：确认签约平台",
                    "REVISE_BOOK_PLAN" => "自动驾驶：修订书籍规划",
                    "CREATE_VOLUME_INTENT" => "自动驾驶：创建分卷意图",
                    "CREATE_VOLUME_PLAN" => "自动驾驶：创建分卷规划",
                    "PREPARE_NEXT_CHAPTER" => "自动驾驶：准备下一章",
                    "COMPILE_CHAPTER_PLAN" => "自动驾驶：编译章纲",
                    "RECOMPILE_CHAPTER_PLAN" => "自动驾驶：重编译章纲",
                    "PRODUCE_CHAPTER" => "自动驾驶：生产章节",
                    "RETRY_CHAPTER" => "自动驾驶：重试章节",
                    "REGENERATE_CHAPTER" => "自动驾驶：重新生成章节",
                    "CLOSE_VOLUME" => "自动驾驶：卷末收束",
                    "ENDGAME_CONTRACT_CREATE" => "自动驾驶：记录作者结局确认",
                    "COMPLETE_BOOK" => "自动驾驶：完结作品",
                    "EXPORT_FINAL" => "自动驾驶：导出作品",
                    "ACKNOWLEDGE_AUDIT_REMINDER" => "自动驾驶：确认常规提醒",
                    "STOP" => "自动驾驶：停下交作者",
                    _ => "自动驾驶动作",
                };
                let summary = payload["reason"]
                    .as_str()
                    .or_else(|| payload["error"].as_str())
                    .or_else(|| payload["commandType"].as_str())
                    .unwrap_or("自动驾驶记录了一次受控动作。");
                let status = if event_type == "AUTOPILOT_STOPPED" { "stopped" } else { "applied" };
                return Ok(json!({
                    "id":entry_id,
                    "kind":"AUTOPILOT",
                    "title":title,
                    "status":status,
                    "createdAt":created_at,
                    "summary":summary,
                    "impact":"仅通过既有命令推进，并记录到项目审计事件。",
                    "scope":"当前作品",
                    "autoAction":action,
                    "failureClass":payload["failureClass"],
                    "commandType":payload["commandType"]
                }));
            }

            let request_status: String = row.get(3)?;
            let summary: String = row.get(4)?;
            let seed: String = row.get(5)?;
            let seed: serde_json::Value = serde_json::from_str(&seed).unwrap_or_else(|_| json!({}));
            let source = seed.pointer("/requestedChange/source").and_then(|value| value.as_str());
            // The apply result is materialized in the committed ChangeRequest artifact.
            // Read its target class instead of inferring authority mutation from status.
            let applied_payload: Option<String> = if request_status == "APPLIED" {
                connection.query_row(
                    "SELECT p.payload_json FROM artifacts a JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version WHERE a.project_id=?1 AND a.artifact_id=?2 AND a.artifact_type='ChangeRequest' AND a.artifact_status='COMMITTED' AND json_extract(p.payload_json,'$.changeRequestId')=?2 ORDER BY a.version DESC LIMIT 1",
                    libsql_rusqlite::params![project_id, entry_id],
                    |artifact| artifact.get(0),
                ).optional()?
            } else {
                None
            };
            let applied_payload = applied_payload
                .and_then(|value| serde_json::from_str::<serde_json::Value>(&value).ok());
            let target_class = applied_payload.as_ref().and_then(|value| value.get("targetClass")).and_then(|value| value.as_str());
            let authority_type = applied_payload.as_ref().and_then(|value| value.get("authorityType")).and_then(|value| value.as_str());
            let scope = seed.pointer("/preflight/scopeClass").and_then(|value| value.as_str()).unwrap_or("LOCAL");
            let impact = match scope { "GLOBAL" => "预计影响全局内容。", "WIDE" => "预计影响较多关联内容。", _ => "预计影响当前相关内容。" };
            let status = match request_status.as_str() { "APPLIED" => "applied", "APPROVED" => "approved", "IMPACT_READY" | "PENDING_APPROVAL" => "impact_ready", "REJECTED" => "rejected", _ => "draft" };
            Ok(json!({"id":entry_id,"kind":entry_kind,"source":source,"targetClass":target_class,"authorityType":authority_type,"title":if entry_kind == "RETCON" {"事实修订计划"} else {"作品修改请求"},"status":status,"createdAt":created_at,"summary":summary,"impact":impact,"scope":match scope { "GLOBAL" => "全局", "WIDE" => "较广", _ => "局部" }}))
        },
    )?;
    entries.extend(rows.collect::<Result<Vec<_>, _>>()?);
    let versions = connection.query_row(
        "SELECT COUNT(*) FROM commit_receipts WHERE project_id=?1",
        [project_id],
        |row| row.get::<_, i64>(0),
    )?;
    let changes = connection.query_row("SELECT COUNT(*) FROM change_requests WHERE project_id=?1 AND upper(change_type) NOT LIKE '%RETCON%'", [project_id], |row| row.get::<_,i64>(0))?;
    let retcons = connection.query_row(
        "SELECT COUNT(*) FROM change_requests WHERE project_id=?1 AND upper(change_type) LIKE '%RETCON%'",
        [project_id],
        |row| row.get::<_, i64>(0),
    )?;
    let pending = connection.query_row("SELECT COUNT(*) FROM change_requests WHERE project_id=?1 AND status IN ('DRAFT','IMPACT_READY','PENDING_APPROVAL')", [project_id], |row| row.get::<_,i64>(0))?;
    let autopilot = connection.query_row(
        "SELECT COUNT(*) FROM production_events WHERE project_id=?1 AND event_type IN ('AUTOPILOT_ACTION','AUTOPILOT_STOPPED','AUTOPILOT_COMPLETED')",
        [project_id],
        |row| row.get::<_, i64>(0),
    )?;
    let total = match requested_kind {
        "VERSION" => versions,
        "CHANGE_REQUEST" => changes,
        "RETCON" => retcons,
        "AUTOPILOT" => autopilot,
        "all" => versions + changes + retcons + autopilot,
        _ => 0,
    };
    Ok(
        json!({"entries":page(entries,total,start,limit),"stats":{"versions":versions,"changes":changes,"retcons":retcons,"pending":pending,"autopilot":autopilot}}),
    )
}

#[cfg(test)]
mod reminder_text_tests {
    use super::author_reminder_text;

    #[test]
    fn historical_plan_reminders_speak_to_the_author() {
        let text = author_reminder_text("计划：第一章需要开篇压力：openingThreat 写明 event（外面发生）、deadline（今晚十二点前）、onPage（一则通知）；计划：第 1 场的事件写成了细节（53 字）");
        assert!(!text.contains("openingThreat"));
        assert!(!text.contains("onPage"));
        assert!(text.contains("第一章开头还没交代"));
        assert!(text.contains("第 1 场的事件写得太细"));
    }
}

#[cfg(test)]
mod canon_foreshadow_plan_tests {
    use super::canon;
    use serde_json::json;

    fn connection_with_plan_loops() -> libsql_rusqlite::Connection {
        let connection = libsql_rusqlite::Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE chapters(chapter_id TEXT, project_id TEXT, volume_id TEXT, chapter_no INTEGER, title TEXT);
                 CREATE TABLE canon_entities(entity_id TEXT, project_id TEXT, canonical_name TEXT, entity_type TEXT, first_chapter_id TEXT);
                 CREATE TABLE canon_relations(relation_id TEXT, project_id TEXT, subject_id TEXT, predicate TEXT, object_id TEXT, superseded_by TEXT);
                 CREATE TABLE canon_events(event_id TEXT, project_id TEXT, chapter_id TEXT, event_type TEXT, story_time TEXT, event_ordinal INTEGER);
                 CREATE TABLE foreshadows(foreshadow_id TEXT, project_id TEXT, intent TEXT, status TEXT, plant_chapter_id TEXT, recover_window_end_chapter TEXT);
                 CREATE TABLE canon_knowledge(knower_id TEXT, epistemic_state TEXT, project_id TEXT);
                 CREATE TABLE artifacts(artifact_id TEXT, project_id TEXT, artifact_type TEXT, artifact_status TEXT, version INTEGER);
                 CREATE TABLE artifact_payloads(artifact_id TEXT, version INTEGER, payload_json TEXT);",
            )
            .unwrap();
        connection
            .execute_batch(
                "INSERT INTO chapters VALUES('chap:1','p1','vol:1',1,'一'),('chap:2','p1','vol:1',2,'二');
                 INSERT INTO artifacts VALUES('plan:1','p1','ChapterPlan','COMMITTED',1),('plan:2','p1','ChapterPlan','COMMITTED',1);
                 INSERT INTO foreshadows VALUES('fs:audit','p1','旧 clerk 的玻璃眼藏着什么？','PLANTED','chap:1',NULL);",
            )
            .unwrap();
        let plan_one = json!({"chapterId":"chap:1","craft":{
            "openLoops":[
                {"id":"loop-001","question":"墨块为何会晕染成名字？","openedChapter":1,"dueChapter":3},
                {"id":"loop-002","question":"旧 clerk 的玻璃眼藏着什么？","openedChapter":1,"dueChapter":5}
            ],
            "closedLoopIds":[]
        }});
        let plan_two = json!({"chapterId":"chap:2","craft":{
            "openLoops":[{"id":"loop-002","question":"旧 clerk 的玻璃眼藏着什么？","openedChapter":1,"dueChapter":5}],
            "closedLoopIds":["loop-001"]
        }});
        for (artifact_id, payload) in [("plan:1", plan_one), ("plan:2", plan_two)] {
            connection
                .execute(
                    "INSERT INTO artifact_payloads VALUES(?1,1,?2)",
                    libsql_rusqlite::params![artifact_id, payload.to_string()],
                )
                .unwrap();
        }
        connection
    }

    #[test]
    fn committed_plan_hooks_fill_the_foreshadow_ledger_without_duplicating_formal_rows() {
        let connection = connection_with_plan_loops();
        let view = canon(&connection, "p1", 60).unwrap();
        let items = view["foreshadows"]["items"].as_array().unwrap();
        let titles = items
            .iter()
            .filter_map(|item| item["title"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(titles, vec!["旧 clerk 的玻璃眼藏着什么？", "墨块为何会晕染成名字？"]);
        let derived = items
            .iter()
            .find(|item| item["title"] == "墨块为何会晕染成名字？")
            .unwrap();
        assert_eq!(derived["planted"], "第1章");
        assert_eq!(derived["planned"], "第3章");
        assert_eq!(derived["status"], "resolved");
    }

    #[test]
    fn a_work_without_plan_hooks_keeps_an_empty_foreshadow_ledger() {
        let connection = libsql_rusqlite::Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE chapters(chapter_id TEXT, project_id TEXT, volume_id TEXT, chapter_no INTEGER, title TEXT);
                 CREATE TABLE canon_entities(entity_id TEXT, project_id TEXT, canonical_name TEXT, entity_type TEXT, first_chapter_id TEXT);
                 CREATE TABLE canon_relations(relation_id TEXT, project_id TEXT, subject_id TEXT, predicate TEXT, object_id TEXT, superseded_by TEXT);
                 CREATE TABLE canon_events(event_id TEXT, project_id TEXT, chapter_id TEXT, event_type TEXT, story_time TEXT, event_ordinal INTEGER);
                 CREATE TABLE foreshadows(foreshadow_id TEXT, project_id TEXT, intent TEXT, status TEXT, plant_chapter_id TEXT, recover_window_end_chapter TEXT);
                 CREATE TABLE canon_knowledge(knower_id TEXT, epistemic_state TEXT, project_id TEXT);
                 CREATE TABLE artifacts(artifact_id TEXT, project_id TEXT, artifact_type TEXT, artifact_status TEXT, version INTEGER);
                 CREATE TABLE artifact_payloads(artifact_id TEXT, version INTEGER, payload_json TEXT);",
            )
            .unwrap();
        let view = canon(&connection, "p1", 60).unwrap();
        assert!(view["foreshadows"]["items"].as_array().unwrap().is_empty());
    }
}

#[cfg(test)]
mod canon_label_tests {
    use super::{entity_type_label, event_type_label, relation_label};

    #[test]
    fn canon_codes_never_reach_the_author() {
        assert_eq!(entity_type_label("PERSON"), "人物");
        assert_eq!(entity_type_label("LOCATION"), "地点");
        assert_eq!(event_type_label("DISCOVERY"), "发现");
        assert_eq!(event_type_label("SITUATION_CHANGE"), "局势变化");
        assert_eq!(relation_label("KNOWS"), "认识");
        assert_eq!(relation_label("SOMETHING_NEW"), "关系");
    }
}
