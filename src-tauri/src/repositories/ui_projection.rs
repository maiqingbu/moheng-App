//! B11 formal UI read projections.
//!
//! These queries are deliberately bounded and read-only.  They are the
//! repository owner for the projections exposed by the Tauri FrontendPort;
//! commands only validate the request and open the project read connection.

use super::ops::{chapter_page, ProjectionPage};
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
            if part.contains("openingThreat") || part.contains("onPage") {
                "计划：第一章开头还没交代主角即将遇到的麻烦：谁会对他做什么、什么时候发生、开头怎么让读者知道".to_string()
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
    let total: i64 = if pending_only {
        connection.query_row(
            "SELECT COUNT(*) FROM decisions WHERE project_id=?1 AND outcome IN ('OPEN','PENDING')",
            [project_id],
            |row| row.get(0),
        )?
    } else if resolved_only {
        connection.query_row(
            &format!("SELECT COUNT(*) FROM decisions WHERE project_id=?1 AND outcome NOT IN ('OPEN','PENDING'){internal_filter}"),
            [project_id],
            |row| row.get(0),
        )?
    } else {
        connection.query_row(
            &format!("SELECT COUNT(*) FROM decisions WHERE project_id=?1{internal_filter}"),
            [project_id],
            |row| row.get(0),
        )?
    };
    let mut sql = String::from("SELECT decision_id,decision_type,outcome,COALESCE(reason,''),COALESCE(payload_json,'{}'),created_at FROM decisions WHERE project_id=?1");
    if pending_only {
        sql.push_str(" AND outcome IN ('OPEN','PENDING')");
    }
    if resolved_only {
        sql.push_str(" AND outcome NOT IN ('OPEN','PENDING')");
    }
    sql.push_str(internal_filter);
    sql.push_str(" ORDER BY created_at DESC, decision_id DESC LIMIT ?3 OFFSET ?4");
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(
        libsql_rusqlite::params![project_id, "", (limit + 1) as i64, start],
        |row| {
            let payload: String = row.get(4)?;
            let payload: Value = serde_json::from_str(&payload).unwrap_or_else(|_| json!({}));
            let outcome: String = row.get(2)?;
            let decision_type: String = row.get(1)?;
            let summary: String = row.get(3)?;
            let category = payload.get("category").and_then(Value::as_str).unwrap_or("项目事项");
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
            Ok(json!({"rememberable":rememberable,
                "id":row.get::<_,String>(0)?,"decisionType":&decision_type,"title":payload.get("title").and_then(Value::as_str).unwrap_or(category),
                "summary":if decision_type == "AUDIT_REMINDER" { author_reminder_text(&summary) } else { summary },"category":category,"priority":priority,
                "status":if outcome == "OPEN" || outcome == "PENDING" { "pending" } else { "resolved" },
                "createdAt":row.get::<_,String>(5)?,"recommendation":payload.get("recommendation"),"evidence":payload.get("evidence"),"allowedActions":payload.get("allowedActions")
            }))
        },
    )?;
    let items = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(serde_json::to_value(page(items, total, start, limit))?)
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
    let total: i64 = connection.query_row(
        "SELECT COUNT(*) FROM artifacts WHERE project_id=?1 AND scope_level='CHAPTER' AND scope_key=?2",
        libsql_rusqlite::params![project_id, scope], |row| row.get(0),
    )?;
    let current: Option<(String, i64)> = connection.query_row(
        "SELECT artifact_id,version FROM canonical_heads WHERE project_id=?1 AND scope_level='CHAPTER' AND scope_key=?2 AND artifact_type='FinalChapter'",
        libsql_rusqlite::params![project_id, scope], |row| Ok((row.get(0)?,row.get(1)?)),
    ).optional()?;
    let mut statement = connection.prepare("SELECT a.artifact_id,a.artifact_type,a.version,a.created_at,COALESCE(p.payload_json,'{}') FROM artifacts a LEFT JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version WHERE a.project_id=?1 AND a.scope_level='CHAPTER' AND a.scope_key=?2 ORDER BY a.version DESC,a.created_at DESC LIMIT ?3 OFFSET ?4")?;
    let rows = statement.query_map(libsql_rusqlite::params![project_id, scope, (limit + 1) as i64, start], |row| {
        let payload: String = row.get(4)?;
        let payload: Value = serde_json::from_str(&payload).unwrap_or_else(|_| json!({}));
        let id: String = row.get(0)?;
        let version: i64 = row.get(2)?;
        let artifact_type: String = row.get(1)?;
        let excerpt = payload.get("body").and_then(Value::as_str).unwrap_or("").chars().take(120).collect::<String>();
        Ok(json!({"id":format!("{id}:v{version}"),"chapterId":chapter_id,"label":format!("v{version} · {}",if artifact_type == "FinalChapter" { "正式版本" } else { "制作版本" }),"createdAt":row.get::<_,String>(3)?,"reason":artifact_type,"excerpt":excerpt,"current":current.as_ref().is_some_and(|(current_id,current_version)| current_id == &id && *current_version == version)}))
    })?;
    let items = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(serde_json::to_value(page(items, total, start, limit))?)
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
            if raw.chars().all(|character| character.is_ascii()) {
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
                return Ok(json!({"id":entry_id,"kind":"VERSION","title":"正式提交记录","status":"applied","createdAt":created_at,"summary":"一次正式项目提交已记录。","impact":"以提交回执为准。","scope":"当前作品","receipt":entry_id}));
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
    let total = match requested_kind {
        "VERSION" => versions,
        "CHANGE_REQUEST" => changes,
        "RETCON" => retcons,
        "all" => versions + changes + retcons,
        _ => 0,
    };
    Ok(
        json!({"entries":page(entries,total,start,limit),"stats":{"versions":versions,"changes":changes,"retcons":retcons,"pending":pending}}),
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
        assert!(text.contains("第 1 场的事件写成了细节"));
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
