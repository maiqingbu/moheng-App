//! WM-G4/WM-G6: the read-only memory view, and the sync state that lets a
//! planning open skip the full receipt comparison.

mod craft_v3_support;

use ai_novel_production_system_core::commands::{query_memory_view_impl, support_session_impl, KernelState};
use ai_novel_production_system_core::production::{
    ProductionModelGateway, ProductionModelResponse, ResolvedProviderProfile,
};
use ai_novel_production_system_core::project_db::paths::AppPaths;
use craft_v3_support::*;
use serde_json::{json, Value};
use std::sync::Arc;

struct SetupGateway;

impl ProductionModelGateway for SetupGateway {
    fn resolve_profile(&self) -> Result<ResolvedProviderProfile, String> {
        Ok(ResolvedProviderProfile {
            provider: "wm3-provider".into(),
            model: "wm3-model".into(),
            endpoint: "fixture://wm3".into(),
            timeout_ms: 1_000,
                    temperature: None,
})
    }

    fn invoke(&self, capability: &str, _input: &Value) -> Result<ProductionModelResponse, String> {
        let output = match capability {
            "GENERATE_STORY_DIRECTIONS" => directions_output(),
            "GENERATE_STORY_BIBLE" => json!({"bibles":[bible(), bible(), bible()]}),
            other => return Err(format!("unexpected capability: {other}")),
        };
        Ok(ProductionModelResponse::deterministic(output))
    }
}

fn project() -> (tempfile::TempDir, KernelState, String) {
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(
        AppPaths::new(temp.path().to_path_buf()),
        Arc::new(SetupGateway),
    );
    let project_id = project_with_confirmed_bible(&state, "wm3");
    (temp, state, project_id)
}

#[test]
fn wm_g6_the_memory_view_lists_corrections_and_counts() {
    let (_temp, state, project_id) = project();
    command(
        &state,
        &project_id,
        "wm3:rule",
        "writing_rule_add",
        json!({"content":"不写主角吐血，代价用记忆缺失来表现"}),
    );
    command(
        &state,
        &project_id,
        "wm3:remember",
        "memory_correction_add",
        json!({"content":"老董从不喊林满的名字，只叫他账房","subject":"老董"}),
    );
    let view = query_memory_view_impl(&state, json!({"projectId":project_id})).unwrap();
    assert_eq!(view["counts"]["memories"], 0);
    assert_eq!(view["counts"]["events"], 0);
    assert_eq!(view["corrections"].as_array().unwrap().len(), 2);
    assert!(view["memories"].as_array().unwrap().is_empty());
    assert!(view["worn"].as_array().unwrap().is_empty());
    // A chapter's planned events have not been recorded yet: the view is
    // read-only and derives it all from the work's own tables.
    assert_eq!(view["events"].as_array().unwrap().len(), 0);
}

#[test]
fn p4_memory_question_uses_read_only_work_memory_query_and_does_not_fabricate() {
    let (_temp, state, project_id) = project();
    let session = support_session_impl(
        &state,
        json!({
            "projectId": project_id,
            "question": "作品里记得哪些外貌和习惯细节？",
            "requestedAt": "2026-12-23T00:00:00Z",
            "mode": "DIAGNOSE"
        }),
    )
    .unwrap();
    let steps = session["plan"]["steps"].as_array().unwrap();
    assert!(
        steps
            .iter()
            .any(|step| step["capabilityId"] == "query_work_memory"),
        "记忆问题必须计划查询作品长期记忆"
    );
    let calls = session["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["result"]["total"], 0);
    assert!(calls[0]["result"]["memories"].as_array().unwrap().is_empty());
    let invoked = session["receipt"]["capabilitiesInvoked"]
        .as_array()
        .unwrap();
    assert!(invoked.iter().any(|value| value == "query_work_memory"));
    // 没有任何细节入库时不得编造记忆内容。
    assert_eq!(session["finding"]["supportStatus"], "INSUFFICIENT");
    assert_eq!(session["finding"]["claim"], "已核对作品记录，暂时无法确认这个问题。");
}

#[test]
fn p4_non_memory_question_does_not_use_work_memory_query() {
    let (_temp, state, project_id) = project();
    let session = support_session_impl(
        &state,
        json!({
            "projectId": project_id,
            "question": "介绍一下这部作品的整体情况",
            "requestedAt": "2026-12-23T00:00:00Z",
            "mode": "DIAGNOSE"
        }),
    )
    .unwrap();
    let steps = session["plan"]["steps"].as_array().unwrap();
    assert!(
        !steps
            .iter()
            .any(|step| step["capabilityId"] == "query_work_memory"),
        "非记忆问题不应误派作品记忆查询"
    );
    let invoked = session["receipt"]["capabilitiesInvoked"]
        .as_array()
        .unwrap();
    assert!(!invoked.iter().any(|value| value == "query_work_memory"));
}

#[test]
fn wm_g4_the_sync_state_is_created_and_survives_an_empty_memory() {
    let (_temp, state, project_id) = project();
    // The view touches the same tables the sync uses; the migration must be
    // in place for a fresh project.
    query_memory_view_impl(&state, json!({"projectId":project_id})).unwrap();
    let synced = state
        .manager
        .with_read_connection(&project_id, "1970-01-01T00:00:00Z", |connection| {
            let exists: bool = connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='work_memory_sync_state')",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| {
                    ai_novel_production_system_core::project_db::ManagerError::ProjectCommand(
                        error.to_string(),
                    )
                })?;
            let index: bool = connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_chapters_project_status_no')",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| {
                    ai_novel_production_system_core::project_db::ManagerError::ProjectCommand(
                        error.to_string(),
                    )
                })?;
            Ok::<_, ai_novel_production_system_core::project_db::ManagerError>((exists, index))
        })
        .unwrap();
    assert!(synced.0, "migration 20 table is missing");
    assert!(synced.1, "migration 20 index is missing");
}

#[test]
fn later03_without_model_memory_question_answers_from_real_records_and_cites_them() {
    let (_temp, state, project_id) = project();
    {
        let connection = state.manager.open(&project_id, "", "2026-12-23T00:00:00Z").unwrap();
        for (chapter_no, detail) in [(1, "进门先看表"), (2, "进门先看表")] {
            connection
                .execute(
                    "INSERT INTO work_memory(project_id,chapter_id,ordinal,chapter_no,subject,kind,content) VALUES (?1,?2,0,?3,'林屿','HABIT',?4)",
                    libsql_rusqlite::params![project_id, format!("chapter:{chapter_no}"), chapter_no, detail],
                )
                .unwrap();
        }
    }
    let session = support_session_impl(
        &state,
        json!({
            "projectId": project_id,
            "question": "作品里记得林屿的哪些习惯？",
            "requestedAt": "2026-12-23T00:00:00Z",
            "mode": "DIAGNOSE"
        }),
    )
    .unwrap();
    assert_eq!(session["answer"]["planner"], "DETERMINISTIC");
    let sentences = session["answer"]["sentences"].as_array().unwrap();
    assert_eq!(sentences.len(), 1);
    assert!(sentences[0]["text"].as_str().unwrap().contains("林屿（第2章）：进门先看表"));
    assert_eq!(sentences[0]["sources"], json!(["call:step:1"]));
    assert_eq!(session["finding"]["supportStatus"], "SUPPORTED");
    assert!(session["finding"]["claim"].as_str().unwrap().contains("进门先看表"));
    assert_eq!(session["finding"]["sourceRefs"], json!(["call:step:1"]));
}

#[test]
fn later03_non_memory_question_without_model_does_not_invent_a_memory_answer() {
    let (_temp, state, project_id) = project();
    let session = support_session_impl(
        &state,
        json!({
            "projectId": project_id,
            "question": "介绍一下这部作品的整体情况",
            "requestedAt": "2026-12-23T00:00:00Z",
            "mode": "DIAGNOSE"
        }),
    )
    .unwrap();
    assert!(session["answer"].is_null());
    assert_ne!(session["finding"]["supportStatus"], "SUPPORTED");
}
