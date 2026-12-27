//! FX-17 offline replay of a real-model chapter run (no network, no cost).
//!
//! MOHENG_REPLAY_ROOT: an app-data copy (catalog.db + projects/<id>/project.db)
//! MOHENG_REPLAY_PROJECT_ID / MOHENG_REPLAY_CHAPTER_NO
//! MOHENG_REPLAY_RESPONSES: dir with manifest.json (ordered capability,
//! inputDigest and provider response) or existing <CAPABILITY>.json bodies.
use ai_novel_production_system_core::commands::{execute_command_impl, KernelState};
use ai_novel_production_system_core::production::{
    ProductionModelGateway, ProductionModelResponse,
};
use ai_novel_production_system_core::project_db::paths::AppPaths;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const NOW: &str = "2026-09-12T06:00:00Z";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplayEntry {
    capability: String,
    input_digest: String,
    response: Value,
}

enum ReplayGateway {
    Ordered(Mutex<VecDeque<ReplayEntry>>),
    ByCapability(PathBuf),
}

impl ReplayGateway {
    fn from_directory(root: PathBuf) -> Result<Self, String> {
        match std::fs::read(root.join("manifest.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(|entries| Self::Ordered(Mutex::new(entries)))
                .map_err(|error| format!("REPLAY_MANIFEST_INVALID:{error}")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(Self::ByCapability(root))
            }
            Err(error) => Err(format!("REPLAY_MANIFEST_READ_FAILED:{error}")),
        }
    }

    fn verify_consumed(&self) -> Result<(), String> {
        if let Self::Ordered(entries) = self {
            let entries = entries.lock().map_err(|error| error.to_string())?;
            if let Some(next) = entries.front() {
                return Err(format!("REPLAY_UNCONSUMED:{}", next.capability));
            }
        }
        Ok(())
    }
}

fn decode_provider_reply(body: &Value, capability: &str) -> Result<ProductionModelResponse, String> {
    let content = body["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| format!("REPLAY_CONTENT_MISSING:{capability}"))?;
    let output = serde_json::from_str(content)
        .map_err(|error| format!("REPLAY_CONTENT_INVALID:{capability}:{error}"))?;
    Ok(ProductionModelResponse::deterministic(output))
}

impl ProductionModelGateway for ReplayGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        match self {
            Self::Ordered(entries) => {
                let digest = ai_novel_production_system_core::hash::sha256_canonical(input)
                    .map_err(|error| error.to_string())?;
                let mut entries = entries.lock().map_err(|error| error.to_string())?;
                let entry = entries.front()
                    .ok_or_else(|| format!("REPLAY_UNEXPECTED_CALL:{capability}"))?;
                if entry.capability != capability || entry.input_digest != digest {
                    return Err(format!("REPLAY_CALL_MISMATCH:{capability}:{digest}"));
                }
                let reply = decode_provider_reply(&entry.response, capability)?;
                entries.pop_front();
                Ok(reply)
            }
            Self::ByCapability(root) => {
                let raw = std::fs::read(root.join(format!("{capability}.json")))
                    .map_err(|_| format!("REPLAY_MISSING:{capability}"))?;
                let body = serde_json::from_slice(&raw)
                    .map_err(|error| format!("REPLAY_BODY_INVALID:{capability}:{error}"))?;
                decode_provider_reply(&body, capability)
            }
        }
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
#[ignore = "offline replay of recorded real-model responses; needs MOHENG_REPLAY_* env"]
fn replay_recorded_real_chapter_run() {
    let env = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} required"));
    let temp = tempfile::tempdir().unwrap();
    copy_dir(Path::new(&env("MOHENG_REPLAY_ROOT")), temp.path());
    let project_id = env("MOHENG_REPLAY_PROJECT_ID");
    libsql_rusqlite::Connection::open(temp.path().join("catalog.db"))
        .unwrap()
        .execute(
            "UPDATE projects SET project_path=?2 WHERE project_id=?1",
            (
                &project_id,
                temp.path()
                    .join("projects")
                    .join(&project_id)
                    .to_str()
                    .unwrap(),
            ),
        )
        .unwrap();
    let chapter_no: i64 = env("MOHENG_REPLAY_CHAPTER_NO").parse().unwrap();
    let gateway = Arc::new(ReplayGateway::from_directory(
        PathBuf::from(env("MOHENG_REPLAY_RESPONSES")),
    ).unwrap());
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let connection = state.manager.open(&project_id, "", NOW).unwrap();
    let chapter_id: String = connection
        .query_row(
            "SELECT chapter_id FROM chapters WHERE project_id=?1 AND chapter_no=?2",
            (&project_id, chapter_no),
            |row| row.get(0),
        )
        .unwrap();
    drop(connection);
    let revision = state.manager.overview(&project_id).unwrap().1;
    let result = execute_command_impl(
        &state,
        json!({
            "type":"production_start","commandId":"cmd:fx17:replay","idempotencyKey":"key:fx17:replay",
            "projectId":project_id,"expectedRevision":revision,"requestedAt":NOW,
            "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,
                "targetChineseCharacters":1800}
        }),
    );
    match result {
        Ok(response) => {
            assert_eq!(response["finalStatus"], "committed", "{response}");
        }
        Err(error) => panic!("replay failed: {error}"),
    }
    gateway.verify_consumed().unwrap();
}

#[test]
fn ordered_replay_binds_each_call_and_preserves_repeated_capabilities() {
    let input = [
        ("RENDER_CHAPTER_CRAFT", json!({"chapter":4,"instruction":"用短句"})),
        ("REWRITE_PASSAGES", json!({"body":"第2次。","findings":["ordinal_residue"]})),
        ("REWRITE_PASSAGES", json!({"body":"她先核对登记时间。","findings":[]})),
    ];
    let fixtures = include_bytes!("fixtures/fx17_batch3_ordered_replies.json");
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("manifest.json"), fixtures).unwrap();
    let gateway = ReplayGateway::from_directory(temp.path().to_path_buf()).unwrap();

    assert!(gateway.verify_consumed().unwrap_err().contains("REPLAY_UNCONSUMED"));
    for (index, (capability, input)) in input.iter().enumerate() {
        let wrong_input = json!({"different": index});
        let mismatch = gateway.invoke(capability, &wrong_input).err().unwrap();
        assert!(mismatch.starts_with("REPLAY_CALL_MISMATCH"), "{mismatch}");
        let result = gateway.invoke(capability, input).unwrap();
        ai_novel_production_system_core::model_output::check(capability, &result.output).unwrap();
        if index == 0 {
            assert_eq!(result.output["body"], "她先核对登记时间。");
        } else {
            assert_eq!(result.output["edits"].as_array().unwrap().len(), usize::from(index == 1));
        }
        assert_eq!(result.usage.provider_reported_cost_cents, Some(0));
    }
    gateway.verify_consumed().unwrap();
    let exhausted = gateway.invoke(input[0].0, &input[0].1).err().unwrap();
    assert!(exhausted.starts_with("REPLAY_UNEXPECTED_CALL"), "{exhausted}");
}
