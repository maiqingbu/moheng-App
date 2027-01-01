use ai_novel_production_system_core::commands::{execute_command_impl, KernelState};
use ai_novel_production_system_core::project_db::paths::AppPaths;
use libsql_rusqlite::{params, Connection};
use serde_json::{json, Value};
use tempfile::tempdir;

const PROJECT: &str = "p-write01";
const CHAPTER: &str = "chap:one";
const NOW: &str = "2026-12-21T00:00:00Z";

fn seed(connection: &Connection, current: &str, decision_source: &str) {
    let scope = json!({"level":"CHAPTER","chapterId":CHAPTER}).to_string();
    connection.execute(
        "INSERT INTO books(book_id,project_id,book_no,title,status,created_at,updated_at) VALUES ('book:one',?1,1,'书','ACTIVE',?2,?2)",
        params![PROJECT, NOW],
    ).unwrap();
    connection.execute(
        "INSERT INTO volumes(volume_id,project_id,book_id,volume_no,title,status,chapter_start,chapter_end,target_words,created_at,updated_at) VALUES ('vol:one',?1,'book:one',1,'卷','READY',1,10,1000,?2,?2)",
        params![PROJECT, NOW],
    ).unwrap();
    connection.execute(
        "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,importance_class,status,final_artifact_id,final_version,created_at,updated_at) VALUES (?1,?2,'vol:one',1,'章','NORMAL','COMMITTED',?3,1,?4,?4)",
        params![CHAPTER, PROJECT, current, NOW],
    ).unwrap();
    for (id, hash) in [("art:old", "a".repeat(64)), ("art:new", "b".repeat(64))] {
        connection.execute(
            "INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,payload_hash,provenance_json,created_at,committed_at) VALUES (?1,?2,'FinalChapter','CHAPTER',?3,1,'m0a.artifact.v1','COMMITTED',?4,'{\"createdBy\":\"test\",\"commandId\":\"cmd:seed\"}',?5,?5)",
            params![id, PROJECT, scope, hash, NOW],
        ).unwrap();
        connection.execute(
            "INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES (?1,1,?2,?3)",
            params![id, json!({"body":"合成正文"}).to_string(), hash],
        ).unwrap();
    }
    let hash = if current == "art:old" { "a" } else { "b" }.repeat(64);
    connection.execute(
        "INSERT INTO canonical_heads(project_id,artifact_type,scope_level,scope_key,artifact_id,version,payload_hash) VALUES (?1,'FinalChapter','CHAPTER',?2,?3,1,?4)",
        params![PROJECT, scope, current, hash],
    ).unwrap();
    connection.execute(
        "INSERT INTO canon_entities(entity_id,project_id,canonical_name,entity_type,created_at,updated_at) VALUES ('ent:one',?1,'人物','CHARACTER',?2,?2)",
        params![PROJECT, NOW],
    ).unwrap();
    let hash = if decision_source == "art:old" {
        "a"
    } else {
        "b"
    }
    .repeat(64);
    let payload = json!({
        "chapterId":CHAPTER,
        "finalRef":{"artifactId":decision_source,"version":1,"payloadHash":hash},
        "allowedActions":["CONFIRM","DISCARD"],
        "deltas":{"canonDelta":[{
            "factId":"fact:one","subjectId":"ent:one","predicate":"status",
            "objectJson":{"value":"ready"},"validFromChapterId":CHAPTER,
            "payloadJson":{"sourceArtifactId":decision_source,"sourceVersion":1,"chapterId":CHAPTER}
        }],"knowledgeDelta":[],"obligationDelta":[],"foreshadowDelta":[],"stateDelta":[]}
    });
    connection.execute(
        "INSERT INTO decisions(decision_id,project_id,decision_type,outcome,reason,source_ref,payload_json,created_at,updated_at) VALUES ('decision:one',?1,'CHAPTER_REVISION_FACT_REVIEW','PENDING','待确认',?2,?3,?4,?4)",
        params![PROJECT, decision_source, payload.to_string(), NOW],
    ).unwrap();
}

fn request(choice: &str) -> Value {
    json!({"type":"chapter_revision_confirm","projectId":PROJECT,"commandId":"cmd:confirm",
        "idempotencyKey":"key:confirm","requestedAt":NOW,
        "payload":{"decisionId":"decision:one","choice":choice}})
}

fn state(temp: &tempfile::TempDir) -> KernelState {
    let state = KernelState::new(AppPaths::new(temp.path()));
    state.manager.create(PROJECT, "合成作品", NOW).unwrap();
    state
}

#[test]
fn current_revision_fact_can_be_confirmed() {
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed(&connection, "art:new", "art:new");
    drop(connection);
    assert_eq!(
        execute_command_impl(&state, request("CONFIRM")).unwrap()["finalStatus"],
        "committed"
    );
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    let source: String = connection
        .query_row(
            "SELECT source_artifact_id FROM canon_facts WHERE fact_id='fact:one'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(source, "art:new");
}

#[test]
fn replaced_revision_fact_cannot_be_confirmed() {
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed(&connection, "art:new", "art:old");
    drop(connection);
    let result = execute_command_impl(&state, request("CONFIRM"));
    assert!(matches!(result, Err(ref error) if error.contains("B08_REVISION_DECISION_STALE")));
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    let count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_facts WHERE project_id=?1",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn replaced_legacy_decision_is_shown_only_in_history() {
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed(&connection, "art:new", "art:old");
    use ai_novel_production_system_core::repositories::{runtime, ui_projection};

    assert_eq!(
        runtime::pending_decision_count(&connection, PROJECT).unwrap(),
        0
    );
    let pending =
        ui_projection::decisions(&connection, PROJECT, Some("pending"), None, 30).unwrap();
    assert_eq!(pending["items"].as_array().unwrap().len(), 0);
    let history =
        ui_projection::decisions(&connection, PROJECT, Some("resolved"), None, 30).unwrap();
    let old = &history["items"][0];
    assert_eq!(old["chapterId"], CHAPTER);
    assert_eq!(old["supersededByRevision"], true);
    assert_eq!(old["status"], "resolved");
    assert_eq!(old["allowedActions"], json!([]));
}

#[test]
fn replay_cannot_change_the_decision_choice() {
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed(&connection, "art:new", "art:new");
    drop(connection);
    execute_command_impl(&state, request("CONFIRM")).unwrap();
    assert_eq!(
        execute_command_impl(&state, request("CONFIRM")).unwrap()["replayed"],
        true
    );
    assert!(
        matches!(execute_command_impl(&state, request("DISCARD")), Err(ref error) if error.contains("IDEMPOTENCY_CONFLICT"))
    );
}


#[test]
fn replacing_a_receipt_at_the_same_timestamp_refreshes_work_memory() {
    use ai_novel_production_system_core::repositories::{artifacts::ArtifactRepository, work_memory};
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let conn = state.manager.open(PROJECT, "", NOW).unwrap();
    seed(&conn, "art:new", "art:new");
    let scope = json!({"level":"CHAPTER","chapterId":CHAPTER}).to_string();
    for (id, detail) in [("receipt:old", "门是铜制"), ("receipt:new", "门是石制")] {
        let payload = json!({"continuityDetails":[{"subject":"暗门","kind":"OBJECT","detail":detail}]});
        let hash = ai_novel_production_system_core::hash::sha256_canonical(&payload).unwrap();
        conn.execute(
            "INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,payload_hash,provenance_json,created_at,committed_at)
             VALUES (?1,?2,'ProductionReceipt','CHAPTER',?3,1,'m0a.artifact.v1','COMMITTED',?4,'{}',?5,?5)",
            params![id, PROJECT, scope, hash, NOW],
        ).unwrap();
        conn.execute(
            "INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES (?1,1,?2,?3)",
            params![id, payload.to_string(), hash],
        ).unwrap();
        let reference = serde_json::from_value(json!({"artifactId":id,"version":1,"payloadHash":hash})).unwrap();
        ArtifactRepository::promote_head(&conn, PROJECT, &reference, "ProductionReceipt", "CHAPTER", &scope).unwrap();
        work_memory::refresh(&conn, PROJECT).unwrap();
        let memories = work_memory::all_memories(&conn, PROJECT).unwrap();
        assert_eq!(memories.len(), 1);
        assert_eq!(memories[0].detail, detail);
    }
}

#[test]
fn manual_zhuque_receipt_only_matches_the_current_official_version() {
    use ai_novel_production_system_core::commands::query_chapter_version_impl;
    use sha2::{Digest, Sha256};

    let temp = tempdir().unwrap();
    let state = state(&temp);
    let db = state.manager.open(PROJECT, "", NOW).unwrap();
    seed(&db, "art:old", "art:old");
    drop(db);
    let version = |id: &str| query_chapter_version_impl(&state,
        json!({"projectId":PROJECT,"chapterId":CHAPTER,"versionId":id})).unwrap();
    assert_eq!(version("art:old:v1")["zhuque"]["status"], "PENDING");
    let body_sha = format!("{:x}", Sha256::digest("合成正文".as_bytes()));
    let record = |id: &str, reference: &str, hash: &str, verdict: &str, human: f64| {
        json!({"type":"zhuque_result_record","projectId":PROJECT,
            "commandId":format!("cmd:zhuque-{id}"),"idempotencyKey":format!("key:zhuque-{id}"),"requestedAt":NOW,
            "payload":{"chapterId":CHAPTER,"outcome":"COMPLETED","reportedVerdict":verdict,
                "evidence":"离线夹具截图","bodySha256":hash,
                "rates":{"human":human,"suspectedAI":0,"ai":100.0-human},
                "finalChapterRef":{"artifactId":reference,"version":1,
                    "payloadHash":if reference=="art:old" {"a".repeat(64)} else {"b".repeat(64)}}}})
    };
    let invalid = execute_command_impl(&state,record("wrong","art:old",&"0".repeat(64),"未发现明显的人工创作特征",0.0));
    assert!(invalid.unwrap_err().contains("ZHUQUE_RESULT_STALE"));
    let failed = record("failed","art:old",&body_sha,"未发现明显的人工创作特征",0.0);
    assert_eq!(execute_command_impl(&state,failed.clone()).unwrap()["finalStatus"],"committed");
    assert_eq!(execute_command_impl(&state,failed).unwrap()["replayed"],true);
    assert_eq!(version("art:old:v1")["zhuque"]["status"], "FAIL");
    let passed = record("passed","art:old",&body_sha,"人工创作特征显著",100.0);
    execute_command_impl(&state,passed).unwrap();
    assert_eq!(version("art:old:v1")["zhuque"]["status"], "PASS");

    let db = state.manager.open(PROJECT, "", NOW).unwrap();
    db.execute("UPDATE chapters SET final_artifact_id='art:new' WHERE project_id=?1 AND chapter_id=?2", params![PROJECT,CHAPTER]).unwrap();
    let scope = json!({"level":"CHAPTER","chapterId":CHAPTER}).to_string();
    let replacement = serde_json::from_value(json!({
        "artifactId":"art:new","version":1,"payloadHash":"b".repeat(64)
    })).unwrap();
    ai_novel_production_system_core::repositories::artifacts::ArtifactRepository::promote_head(
        &db, PROJECT, &replacement, "FinalChapter", "CHAPTER", &scope,
    ).unwrap();
    assert_eq!(db.query_row("SELECT count(*) FROM production_events WHERE event_type='ZHUQUE_RESULT_RECORDED'",
        [], |r| r.get::<_,i64>(0)).unwrap(),2);
    drop(db);
    assert_eq!(version("art:new:v1")["zhuque"]["status"], "STALE");
    assert_eq!(version("art:new:v1")["zhuque"]["bodySha256"],body_sha);
    assert!(execute_command_impl(&state,record("late","art:old",&body_sha,"人工创作特征显著",100.0))
        .unwrap_err().contains("ZHUQUE_RESULT_STALE"));
}
