//! S3-5: the whole-work run report is a read-only projection over existing
//! authoritative tables, and it can be exported as JSON.

use ai_novel_production_system_core::commands::{
    export_work_run_report_impl, query_work_run_report_impl, KernelState,
};
use ai_novel_production_system_core::hash::sha256_canonical;
use ai_novel_production_system_core::project_db::paths::AppPaths;
use libsql_rusqlite::params;
use serde_json::{json, Value};

const NOW: &str = "2026-10-05T00:00:00Z";
const PROJECT_ID: &str = "proj-s3-work-report";

fn seed(root: &std::path::Path) -> KernelState {
    let state = KernelState::new(AppPaths::new(root.to_path_buf()));
    let connection = state.manager.create(PROJECT_ID, "运行报告测试", NOW).unwrap();
    connection
        .execute(
            "INSERT INTO books(book_id,project_id,book_no,title,status,created_at,updated_at) VALUES ('book:report',?1,1,'报告测试','ACTIVE',?2,?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO volumes(volume_id,project_id,book_id,volume_no,title,status,chapter_start,chapter_end,target_words,created_at,updated_at) VALUES ('volume:report',?1,'book:report',1,'报告卷','PRODUCING',1,2,50000,?2,?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,status,word_count,created_at,updated_at) VALUES ('chapter:report:1',?1,'volume:report',1,'第一章','COMMITTED',2400,?2,?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,status,word_count,created_at,updated_at) VALUES ('chapter:report:2',?1,'volume:report',2,'第二章','PLANNED',0,?2,?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO jobs(job_id,project_id,job_type,chapter_id,status,created_at,updated_at) VALUES ('job:report:1',?1,'CHAPTER','chapter:report:1','COMPLETED',?2,?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    for (run_id, status, capability) in [
        ("run:report:render", "COMPLETED", "RENDER_CHAPTER"),
        ("run:report:rewrite", "FAILED", "REWRITE_PASSAGES"),
    ] {
        connection
            .execute(
                "INSERT INTO model_runs(model_run_id,project_id,job_id,provider,model,idempotency_key,capability,status,created_at,updated_at) VALUES (?1,?2,'job:report:1','fixture','fixture',?1,?3,?4,?5,?5)",
                params![run_id, PROJECT_ID, capability, status, NOW],
            )
            .unwrap();
    }
    connection
        .execute(
            "INSERT INTO model_cost_ledger(ledger_id,project_id,model_run_id,cost_cents,token_total,cost_type,created_at) VALUES ('ledger:report:1',?1,'run:report:render',120,900,'ACTUAL',?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO production_events(event_id,project_id,job_id,event_type,payload_json,created_at) VALUES ('event:report:failure',?1,'job:report:1','AUTOPILOT_FAILURE',?2,?3)",
            params![PROJECT_ID, json!({"failure":{"class":"QUALITY_NOT_PASS","reason":"首轮人味不达标"}}).to_string(), NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO production_events(event_id,project_id,job_id,event_type,payload_json,created_at) VALUES ('event:report:action',?1,'job:report:1','AUTOPILOT_ACTION',?2,?3)",
            params![PROJECT_ID, json!({"action":"REGENERATE_CHAPTER","target":"chapter:report:1","commandType":"production_start","finalStatus":"ACCEPTED"}).to_string(), NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO production_events(event_id,project_id,job_id,event_type,payload_json,created_at) VALUES ('event:report:stop',?1,'job:report:1','AUTOPILOT_STOPPED',?2,?3)",
            params![PROJECT_ID, json!({"failureClass":"AUTHOR_DECISION","reason":"等待作者决定"}).to_string(), NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO decisions(decision_id,project_id,decision_type,outcome,payload_json,created_at,updated_at) VALUES ('decision:report:1',?1,'REVISION_FACT_REVIEW','OPEN','{}',?2,?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO change_requests(change_request_id,project_id,change_type,scope,summary,status,impact_seed_json,created_at,updated_at) VALUES ('change:report:1',?1,'REVISION','CHAPTER','修订测试','PENDING_APPROVAL','{}',?2,?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection.execute(
        "INSERT INTO model_runs(model_run_id,project_id,provider,model,idempotency_key,capability,status,created_at,updated_at) VALUES ('run:report:book',?1,'fixture','fixture','book-key','PLAN_BOOK_DIRECTION','FAILED',?2,?2)",
        params![PROJECT_ID, NOW],
    ).unwrap();
    let payload = json!({
        "payloadSchema":"production-receipt.r1",
        "chapterId":"chapter:report:1",
        "qualityStatus":"PASS",
        "qualityScore":92,
        "qualityRuleVersion":"chapter-quality.r1",
        "craftSkills":{
            "proseReview":{"editsApplied":0,"discarded":null},
            "continuity":{"unresolved":[]},
            "humanity":{
                "policy":"strict",
                "status":"ok",
                "finalScore":88,
                "rewrite":{"attempted":true,"applied":1,"resolved":true}
            }
        }
    });
    let payload_hash = sha256_canonical(&payload).unwrap();
    let scope_key =
        serde_json::to_string(&json!({"level":"CHAPTER","chapterId":"chapter:report:1"})).unwrap();
    connection
        .execute(
            "INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,semantic_lifecycle,payload_hash,provenance_json,created_at,committed_at) VALUES ('receipt:report:1',?1,'ProductionReceipt','CHAPTER',?2,1,'m0a.artifact.v1','COMMITTED','CANON',?3,'{}',?4,?4)",
            params![PROJECT_ID, scope_key, payload_hash, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES ('receipt:report:1',1,?1,?2)",
            params![payload.to_string(), payload_hash],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO canonical_heads(project_id,artifact_type,scope_level,scope_key,artifact_id,version,payload_hash) VALUES (?1,'ProductionReceipt','CHAPTER',?2,'receipt:report:1',1,?3)",
            params![PROJECT_ID, scope_key, payload_hash],
        )
        .unwrap();
    state
}

#[test]
fn s3_5_run_report_projects_calls_cost_quality_and_interventions() {
    let temp = tempfile::tempdir().unwrap();
    let state = seed(temp.path());
    let report = query_work_run_report_impl(&state, json!({"projectId": PROJECT_ID})).unwrap();
    assert_eq!(report["schema"], "work-run-report.r1");
    assert_eq!(report["source"], "LOCAL_READ_ONLY_PROJECTION");
    let summary = &report["summary"];
    assert_eq!(summary["committedChapters"], 1);
    assert_eq!(summary["committedWords"], 2400);
    assert_eq!(summary["receiptChapters"], 1);
    assert_eq!(summary["firstPassChapters"], 1);
    assert_eq!(summary["firstPassRate"], 1.0);
    assert_eq!(summary["actualCostCents"], 120);
    assert_eq!(summary["calls"], 3);
    assert_eq!(summary["failedCalls"], 2);
    assert_eq!(summary["qualityAverage"], 92);
    assert_eq!(summary["humanityAverage"], 88);
    assert_eq!(summary["humanityRewriteChapters"], 1);
    assert_eq!(summary["failureClasses"]["QUALITY_NOT_PASS"], 1);
    assert_eq!(summary["failureClasses"]["AUTHOR_DECISION"], 1);
    assert_eq!(summary["selfHealActionCount"], 1);
    assert_eq!(summary["pendingDecisionCount"], 1);
    assert_eq!(summary["pendingChangeRequestCount"], 1);

    let chapters = report["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0]["chapterNo"], 1);
    assert_eq!(chapters[0]["costCents"], 120);
    assert_eq!(chapters[0]["tokenTotal"], 900);
    assert_eq!(chapters[0]["calls"], 2);
    assert_eq!(chapters[0]["failedCalls"], 1);
    assert_eq!(chapters[0]["receipt"]["verdict"], "PASS");
    assert_eq!(chapters[0]["receipt"]["firstPass"], true);
    assert_eq!(chapters[0]["receipt"]["humanity"]["score"], 88);
    assert_eq!(chapters[0]["receipt"]["humanity"]["rewriteAttempted"], true);
    assert!(chapters[1]["receipt"].is_null());
    assert_eq!(report["qualityTrend"].as_array().unwrap().len(), 1);
    assert_eq!(report["autopilot"]["selfHealActions"][0]["action"], "REGENERATE_CHAPTER");
    assert_eq!(report["autopilot"]["selfHealActions"][0]["status"], "ACCEPTED");
    assert_eq!(report["manualInterventions"]["pendingDecisions"][0]["decisionId"], "decision:report:1");
    assert_eq!(report["manualInterventions"]["changeRequestTotal"], 1);
}

#[test]
fn s3_5_run_report_can_be_exported_as_json_file() {
    let temp = tempfile::tempdir().unwrap();
    let state = seed(temp.path());
    let output = temp.path().join("report-out");
    std::fs::create_dir_all(&output).unwrap();
    let exported = export_work_run_report_impl(
        &state,
        json!({"projectId": PROJECT_ID, "outputDir": output.to_string_lossy()}),
    )
    .unwrap();
    assert_eq!(exported["fileName"], "work-run-report.json");
    assert_eq!(exported["schema"], "work-run-report.r1");
    let path = exported["finalPath"].as_str().unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["schema"], "work-run-report.r1");
    assert_eq!(parsed["summary"]["actualCostCents"], 120);
    assert_eq!(parsed["chapters"].as_array().unwrap().len(), 2);
    assert!(!output.join("work-run-report.json.writing").exists());
}

#[test]
fn rv06_failure_followed_by_stop_is_not_double_counted() {
    let temp = tempfile::tempdir().unwrap();
    let state = seed(temp.path());
    let connection = state.manager.open(PROJECT_ID, "", NOW).unwrap();
    connection
        .execute(
            "INSERT INTO production_events(event_id,project_id,job_id,event_type,payload_json,created_at) VALUES ('event:report:stop-same-class',?1,'job:report:1','AUTOPILOT_STOPPED',?2,?3)",
            params![
                PROJECT_ID,
                json!({"failureClass":"QUALITY_NOT_PASS","reason":"阈值停止"}).to_string(),
                NOW
            ],
        )
        .unwrap();
    drop(connection);
    let report = query_work_run_report_impl(&state, json!({"projectId": PROJECT_ID})).unwrap();
    assert_eq!(report["summary"]["failureClasses"]["QUALITY_NOT_PASS"], 1);
    assert_eq!(report["summary"]["failureClasses"]["AUTHOR_DECISION"], 1);
    assert_eq!(report["autopilot"]["stops"].as_array().unwrap().len(), 2);
}

#[test]
fn rv07_standalone_chapter_plan_runs_are_counted_in_their_chapter() {
    let temp = tempfile::tempdir().unwrap();
    let state = seed(temp.path());
    let connection = state.manager.open(PROJECT_ID, "", NOW).unwrap();
    connection
        .execute(
            "INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,payload_hash,provenance_json,created_at,committed_at) VALUES ('artifact:report:ctx',?1,'ContextManifest','CHAPTER',?2,1,'m0a.artifact.v1','COMMITTED','0000000000000000000000000000000000000000000000000000000000000000','{\"createdBy\":\"test\",\"commandId\":\"cmd:test\"}',?3,?3)",
            params![
                PROJECT_ID,
                json!({"level":"CHAPTER","chapterId":"chapter:report:1"}).to_string(),
                NOW
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO model_runs(model_run_id,project_id,job_id,context_manifest_ref,provider,model,idempotency_key,capability,status,created_at,updated_at) VALUES ('run:report:plan',?1,NULL,'artifact:report:ctx','fixture','fixture','plan-key','PLAN_CHAPTER_CRAFT','FAILED',?2,?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO model_cost_ledger(ledger_id,project_id,model_run_id,cost_cents,token_total,cost_type,created_at) VALUES ('ledger:report:plan',?1,'run:report:plan',50,300,'ACTUAL',?2)",
            params![PROJECT_ID, NOW],
        )
        .unwrap();
    drop(connection);
    let report = query_work_run_report_impl(&state, json!({"projectId": PROJECT_ID})).unwrap();
    let first = report["chapters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|chapter| chapter["chapterNo"] == 1)
        .unwrap();
    assert_eq!(first["calls"], 3);
    assert_eq!(first["failedCalls"], 2);
    assert_eq!(first["costCents"], 170);
    assert_eq!(report["summary"]["calls"], 4);
}
