//! P5 real-model Q&A samples: facts, knowledge, continuity, conflicting
//! records and a repair suggestion, on a copy of a finished work. Checks the
//! planned steps and that every shown sentence has a record behind it.
use ai_novel_production_system_core::commands::{
    execute_command_impl, query_assistant_repair_plan_impl, support_session_impl, KernelState,
};
use ai_novel_production_system_core::production::ConfiguredProductionGateway;
use ai_novel_production_system_core::project_db::paths::AppPaths;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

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

fn state_on_a_copy() -> (tempfile::TempDir, KernelState, String) {
    let source = std::path::PathBuf::from(std::env::var("MOHENG_REAL_APP_DATA_DIR").unwrap());
    let project_id = std::env::var("MOHENG_REAL_PROJECT_ID").unwrap();
    let temp = tempfile::tempdir().unwrap();
    std::fs::copy(
        source.join("provider-settings.json"),
        temp.path().join("provider-settings.json"),
    )
    .unwrap();
    std::fs::copy(source.join("catalog.db"), temp.path().join("catalog.db")).unwrap();
    copy_dir(
        &source.join("projects").join(&project_id),
        &temp.path().join("projects").join(&project_id),
    );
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
    let paths = AppPaths::new(temp.path());
    let state = KernelState::with_production_gateway(
        paths.clone(),
        Arc::new(ConfiguredProductionGateway::for_desktop(paths)),
    );
    (temp, state, project_id)
}

fn sentence_sources(result: &Value) -> (usize, usize) {
    let refs: BTreeSet<&str> = result["finding"]["sourceRefs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut sentences = 0;
    let mut bad_sources = 0;
    for sentence in result["answer"]["sentences"]
        .as_array()
        .into_iter()
        .flatten()
    {
        sentences += 1;
        let sources: Vec<&str> = sentence["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if sources.is_empty() || sources.iter().any(|source| !refs.contains(source)) {
            bad_sources += 1;
        }
    }
    (sentences, bad_sources)
}

#[test]
#[ignore = "real provider: five paid Q&A samples on a copy of the work"]
fn real_provider_answers_facts_knowledge_continuity_conflicts_and_repairs() {
    assert_eq!(
        std::env::var("MOHENG_RUN_REAL_ASSISTANT_ANSWER").as_deref(),
        Ok("1")
    );
    let (_temp, state, project_id) = state_on_a_copy();
    let cases = [
        (
            "事实",
            "沈砚在找的人是谁？",
            true,
            &["query_story_premise", "query_canon"][..],
        ),
        ("知情", "沈砚知道林恪就是幕后的人吗？", false, &[][..]),
        (
            "连续性",
            "沈砚答应过要找回姐姐，这件事后来有交代吗？",
            false,
            &[][..],
        ),
        (
            "记录冲突",
            "沈砚的哪只手出了问题？",
            true,
            &["search_project_text", "query_canon"][..],
        ),
    ];
    let mut cited = 0;
    for (index, (kind, question, must_cite, expected_any)) in cases.iter().enumerate() {
        if std::env::var("P5_ONLY")
            .as_deref()
            .is_ok_and(|only| only != *kind)
        {
            continue;
        }
        let result = support_session_impl(
            &state,
            json!({
                "projectId":project_id,"question":question,"mode":"DIAGNOSE","scope":"PROJECT",
                "requestedAt":format!("2026-12-05T09:00:{index:02}Z")
            }),
        )
        .unwrap();
        let steps = result["plan"]["steps"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0);
        assert!(steps >= 1, "{kind}: no planned steps: {result}");
        let status = result["finding"]["supportStatus"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        assert!(
            ["SUPPORTED", "INFERRED", "INSUFFICIENT", "CONFLICTING"].contains(&status.as_str()),
            "{kind}: unexpected status {status}: {result}"
        );
        let claim = result["finding"]["claim"].as_str().unwrap_or_default();
        assert!(!claim.trim().is_empty(), "{kind}: empty claim: {result}");
        let capabilities: Vec<&str> = result["receipt"]["capabilitiesInvoked"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        assert!(
            !capabilities.is_empty(),
            "{kind}: no capability invoked: {result}"
        );
        if !expected_any.is_empty() {
            assert!(
                expected_any
                    .iter()
                    .any(|capability| capabilities.contains(capability)),
                "{kind}: the plan did not consult {expected_any:?}: {capabilities:?}"
            );
        }
        let (sentences, bad_sources) = sentence_sources(&result);
        assert_eq!(
            bad_sources, 0,
            "{kind}: a shown sentence has no record or an unknown source"
        );
        if *must_cite {
            assert!(
                sentences >= 1,
                "{kind}: expected a grounded answer with sources, got {status}: {result}"
            );
        }
        if sentences > 0 {
            cited += 1;
        }
        let sentence_text = result["answer"]["sentences"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|sentence| sentence["text"].as_str())
            .collect::<String>();
        println!(
            "P5_REAL kind={kind} status={status} sentences={sentences} steps={steps} capabilities={capabilities:?} claim={claim} sources={:?}",
            result["finding"]["sourceRefs"]
        );
        println!("P5_REAL_ANSWER kind={kind} text={sentence_text}");
        if std::env::var("P5_DEBUG").as_deref() == Ok("1") {
            for call in result["calls"].as_array().into_iter().flatten() {
                println!(
                    "P5_REAL_CALL kind={kind} capability={} input={} result={}",
                    call["capabilityId"],
                    call["input"],
                    call["result"]
                        .to_string()
                        .chars()
                        .take(1200)
                        .collect::<String>()
                );
            }
        }
    }
    // The work has records for the protagonist and his sister, so at least
    // two of the four questions must come back with a cited answer.
    let required_citations = if std::env::var("P5_ONLY").is_ok() {
        1
    } else {
        2
    };
    assert!(
        cited >= required_citations,
        "only {cited} of 4 questions had a cited answer"
    );

    let repair = query_assistant_repair_plan_impl(
        &state,
        json!({
            "projectId":project_id,
            "question":"搜索记录不对，我写过的那段话怎么都搜不出来，帮我重建搜索",
            "requestedAt":"2026-12-05T09:10:00Z"
        }),
    )
    .unwrap();
    println!("P5_REAL_REPAIR {}", serde_json::to_string(&repair).unwrap());
    assert_eq!(repair["intent"]["intent"], "REBUILD_FTS", "{repair}");
    assert_eq!(repair["action"], "EXECUTABLE", "{repair}");
    assert_eq!(
        repair["proposedOperations"][0]["operation"], "rebuild_fts",
        "{repair}"
    );
    assert!(repair["intent"]["source"].is_string(), "{repair}");
    use ai_novel_production_system_core::repositories::support::load_repair_execution_receipt;
    let write = |command_type: &str, request: Value| {
        let command_id = format!("p1:real-assistant:{command_type}");
        execute_command_impl(
            &state,
            json!({
                "type":command_type,"commandId":command_id,"idempotencyKey":format!("{command_id}:key"),
                "projectId":project_id,"expectedRevision":state.manager.project_revision(&project_id).unwrap(),
                "requestedAt":"2026-12-05T09:11:00Z","payload":request,
            }),
        ).unwrap()
    };
    let saved = write("repair_plan_create", json!({
        "findingRefs":repair["findingRefs"],"requestedOperationKinds":["rebuild_fts"],
    }));
    let plan = &saved["result"]["repairPlan"];
    assert_eq!(plan["projectId"], project_id);
    let plan_id = plan["repairPlanId"].as_str().unwrap();
    let auth_id = format!("assistant-authorization:{plan_id}");
    assert_eq!(write("repair_authorize", json!({
        "repairPlanId":plan_id,"operationDigest":plan["operationDigest"],
    }))["finalStatus"], "committed");
    assert_eq!(write("repair_execute", json!({
        "repairPlanId":plan_id,"authorizationId":auth_id,
    }))["finalStatus"], "committed");

    let reopened = KernelState::new(AppPaths::new(_temp.path()));
    let connection = reopened.manager.open(&project_id, "", "2026-12-05T09:12:00Z").unwrap();
    let readback = load_repair_execution_receipt(&connection, &project_id, &auth_id)
        .unwrap().expect("real assistant repair persisted a receipt");
    assert_eq!(readback.status, "REPAIR_VERIFIED");
    assert_eq!(readback.operation_digest, plan["operationDigest"].as_str().unwrap());
    assert!(load_repair_execution_receipt(&connection, "another-project", &auth_id)
        .unwrap().is_none());
    println!("P5_REAL_RESULT cited={cited}/4 repair=REPAIR_VERIFIED reopen=PASS cross_project=PASS");
}
