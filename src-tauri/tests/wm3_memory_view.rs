//! WM-G4/WM-G6: the read-only memory view, and the sync state that lets a
//! planning open skip the full receipt comparison.

mod craft_v3_support;

use ai_novel_production_system_core::commands::{query_memory_view_impl, KernelState};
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
