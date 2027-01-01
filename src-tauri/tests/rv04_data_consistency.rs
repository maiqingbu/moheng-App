use ai_novel_production_system_core::commit::CommitService;
use ai_novel_production_system_core::commands::{execute_command_impl, KernelState};
use ai_novel_production_system_core::hash::sha256_canonical;
use ai_novel_production_system_core::project_db::paths::AppPaths;
use libsql_rusqlite::{params, Connection};
use serde_json::{json, Value};
use tempfile::tempdir;

const PROJECT: &str = "p-rv04";
const CHAPTER_THREE: &str = "chap:111111111111111111111111";
const CHAPTER_FIVE: &str = "chap:555555555555555555555555";
const NOW: &str = "2026-12-31T00:00:00Z";

fn state(temp: &tempfile::TempDir) -> KernelState {
    let state = KernelState::new(AppPaths::new(temp.path()));
    state.manager.create(PROJECT, "RV04 作品", NOW).unwrap();
    state
}

fn seed_chapter(connection: &Connection, chapter_id: &str, chapter_no: i64, final_id: &str) {
    let scope = json!({"level":"CHAPTER","chapterId":chapter_id}).to_string();
    let hash = sha256_canonical(&json!({"body":"合成正文"})).unwrap();
    connection
        .execute(
            "INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,payload_hash,provenance_json,created_at,committed_at) VALUES (?1,?2,'FinalChapter','CHAPTER',?3,1,'m0a.artifact.v1','COMMITTED',?4,'{\"createdBy\":\"test\",\"commandId\":\"cmd:seed\"}',?5,?5)",
            params![final_id, PROJECT, scope, hash, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES (?1,1,?2,?3)",
            params![final_id, json!({"body":"合成正文"}).to_string(), hash],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO canonical_heads(project_id,artifact_type,scope_level,scope_key,artifact_id,version,payload_hash) VALUES (?1,'FinalChapter','CHAPTER',?2,?3,1,?4)",
            params![PROJECT, scope, final_id, hash],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO chapters(chapter_id,project_id,volume_id,chapter_no,title,importance_class,status,final_artifact_id,final_version,created_at,updated_at) VALUES (?1,?2,'vol:one',?3,?4,'NORMAL','COMMITTED',?5,1,?6,?6)",
            params![chapter_id, PROJECT, chapter_no, format!("第{chapter_no}章"), final_id, NOW],
        )
        .unwrap();
}

fn seed_base(connection: &Connection) {
    connection
        .execute(
            "INSERT INTO books(book_id,project_id,book_no,title,status,created_at,updated_at) VALUES ('book:one',?1,1,'书','ACTIVE',?2,?2)",
            params![PROJECT, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO volumes(volume_id,project_id,book_id,volume_no,title,status,chapter_start,chapter_end,target_words,created_at,updated_at) VALUES ('vol:one',?1,'book:one',1,'卷','READY',1,10,1000,?2,?2)",
            params![PROJECT, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO canon_entities(entity_id,project_id,canonical_name,entity_type,created_at,updated_at) VALUES ('ent:one',?1,'人物','CHARACTER',?2,?2)",
            params![PROJECT, NOW],
        )
        .unwrap();
}

fn insert_audit_artifact(connection: &Connection) {
    let scope = json!({"level":"CHAPTER","chapterId":CHAPTER_THREE}).to_string();
    let payload = json!({"audit":{}});
    let hash = sha256_canonical(&payload).unwrap();
    connection
        .execute(
            "INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,payload_hash,provenance_json,created_at,committed_at) VALUES ('art:audit',?1,'ReviewReport','CHAPTER',?2,1,'m0a.artifact.v1','COMMITTED',?3,'{\"createdBy\":\"test\",\"commandId\":\"cmd:seed\"}',?4,?4)",
            params![PROJECT, scope, hash, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES ('art:audit',1,?1,?2)",
            params![payload.to_string(), hash],
        )
        .unwrap();
}

fn final_artifact_bundle(
    final_id: &str,
    account: &str,
    command_id: &str,
    validated_evidence: Value,
    pending_deltas: Value,
) -> Value {
    let scope = json!({"level":"CHAPTER","chapterId":CHAPTER_THREE});
    let payload = json!({
        "payloadSchema":"final-chapter.r1",
        "chapterId":CHAPTER_THREE,
        "body":"合成正文",
        "bodyDigest":"d".repeat(64),
        "wordCount":4,
        "auditRef":{"artifactId":"art:audit","version":1,"payloadHash":sha256_canonical(&json!({"audit":{}})).unwrap()},
        "validatedEvidence":validated_evidence,
        "validatedObligationEvidence":[]
    });
    let hash = sha256_canonical(&payload).unwrap();
    let artifact = json!({
        "artifactId":final_id,
        "projectId":PROJECT,
        "artifactType":"FinalChapter",
        "scope":scope,
        "version":1,
        "schemaVersion":"m0a.artifact.v1",
        "artifactStatus":"VALIDATED",
        "payload":payload,
        "payloadHash":hash,
        "dependencyRefs":[],
        "provenance":{"createdBy":"test","commandId":command_id},
        "createdAt":NOW
    });
    let decision_payload = json!({
        "title":"第3章修订后的事实变化",
        "category":"剧情事实",
        "chapterId":CHAPTER_THREE,
        "chapterNumber":3,
        "finalRef":{"artifactId":final_id,"version":1,"payloadHash":hash},
        "previousFinalRef":{"artifactId":"art:old","version":1,"payloadHash":sha256_canonical(&json!({"body":"合成正文"})).unwrap()},
        "deltas":pending_deltas
    });
    json!({
        "commitId":format!("commit:{command_id}"),
        "projectId":PROJECT,
        "commandId":command_id,
        "idempotencyKey":format!("key:{account}"),
        "expectedProjectRevision":0,
        "contractVersion":"m0a.v1",
        "createdAt":NOW,
        "artifacts":[artifact],
        "decisionUpdates":[{
            "decisionId":format!("dec:{account}"),
            "decisionType":"CHAPTER_REVISION_FACT_REVIEW",
            "outcome":"PENDING",
            "reason":"待确认",
            "sourceRef":final_id,
            "payloadJson":decision_payload
        }]
    })
}

#[test]
fn rv04_pending_revision_keeps_old_evidence_until_discard() {
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed_base(&connection);
    seed_chapter(&connection, CHAPTER_THREE, 3, "art:old");
    insert_audit_artifact(&connection);
    // Historical evidence/event from the previous official version.
    connection
        .execute(
            "INSERT INTO canon_evidence(evidence_id,project_id,fact_id,event_id,final_chapter_id,source_artifact_id,source_version,evidence_type,quote,range_start,range_end,created_at) VALUES ('evidence:old',?1,'fact:old','event:old',?2,'art:old',1,'ACTUAL_NARRATIVE','旧正文',0,3,?3)",
            params![PROJECT, CHAPTER_THREE, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO canon_events(event_id,project_id,chapter_id,event_type,payload_json,created_at) VALUES ('event:old',?1,?2,'DISCOVERY','{}',?3)",
            params![PROJECT, CHAPTER_THREE, NOW],
        )
        .unwrap();
    let pending_deltas = json!({
        "canonDelta":[{
            "factId":"fact:late","subjectId":"ent:one","predicate":"status",
            "objectJson":{"value":"changed"},"validFromChapterId":CHAPTER_THREE,
            "payloadJson":{"sourceArtifactId":"art:rev","sourceVersion":1,"chapterId":CHAPTER_THREE}
        }],
        "knowledgeDelta":[],"obligationDelta":[],"foreshadowDelta":[],"stateDelta":[]
    });
    let evidence = json!([{
        "evidenceId":"evidence:rev:1","factId":"fact:late","eventId":"event:fact:late",
        "quote":"合成正文","rangeStart":0,"rangeEnd":4,"evidenceType":"ACTUAL_NARRATIVE"
    }]);
    let bundle: ai_novel_production_system_core::generated::types::CommitBundle =
        serde_json::from_value(final_artifact_bundle(
            "art:rev",
            "pending",
            "cmd:rev-pending",
            evidence,
            pending_deltas,
        ))
        .unwrap();
    CommitService::commit(&connection, &bundle, NOW).unwrap();
    let rev_hash: String = connection
        .query_row(
            "SELECT payload_hash FROM artifacts WHERE project_id=?1 AND artifact_id='art:rev' AND version=1",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    connection
        .execute(
            "DELETE FROM canonical_heads WHERE project_id=?1 AND artifact_type='FinalChapter' AND scope_level='CHAPTER' AND scope_key=?2",
            params![
                PROJECT,
                json!({"level":"CHAPTER","chapterId":CHAPTER_THREE}).to_string()
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO canonical_heads(project_id,artifact_type,scope_level,scope_key,artifact_id,version,payload_hash) VALUES (?1,'FinalChapter','CHAPTER',?2,'art:rev',1,?3)",
            params![
                PROJECT,
                json!({"level":"CHAPTER","chapterId":CHAPTER_THREE}).to_string(),
                rev_hash
            ],
        )
        .unwrap();
    connection
        .execute(
            "UPDATE chapters SET final_artifact_id='art:rev', final_version=1 WHERE project_id=?1 AND chapter_id=?2",
            params![PROJECT, CHAPTER_THREE],
        )
        .unwrap();
    let evidence_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_evidence WHERE project_id=?1",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    let event_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_events WHERE project_id=?1",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    let fact_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_facts WHERE project_id=?1",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((evidence_count, event_count, fact_count), (1, 1, 0));
    let old_evidence: String = connection
        .query_row(
            "SELECT source_artifact_id FROM canon_evidence WHERE evidence_id='evidence:old'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(old_evidence, "art:old");
    drop(connection);
    execute_command_impl(&state, confirm_request("dec:pending", "DISCARD")).unwrap();
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    let evidence_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_evidence WHERE project_id=?1",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    let event_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_events WHERE project_id=?1",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    let new_evidence: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_evidence WHERE project_id=?1 AND evidence_id='evidence:rev:1'",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((evidence_count, event_count, new_evidence), (1, 1, 0));
}

fn seed_pending_decision(
    connection: &Connection,
    decision_id: &str,
    final_id: &str,
    validated_evidence: Value,
    deltas: Value,
) {
    let payload_body = json!({
        "payloadSchema":"final-chapter.r1",
        "chapterId":CHAPTER_THREE,
        "body":"合成正文",
        "bodyDigest":"d".repeat(64),
        "wordCount":4,
        "auditRef":{"artifactId":"art:audit","version":1,"payloadHash":sha256_canonical(&json!({"audit":{}})).unwrap()},
        "validatedEvidence":validated_evidence,
        "validatedObligationEvidence":[]
    });
    let payload_hash = sha256_canonical(&payload_body).unwrap();
    let payload = json!({
        "title":"第3章修订后的事实变化",
        "category":"剧情事实",
        "chapterId":CHAPTER_THREE,
        "chapterNumber":3,
        "finalRef":{"artifactId":final_id,"version":1,"payloadHash":payload_hash},
        "allowedActions":["CONFIRM","DISCARD"],
        "deltas":deltas
    });
    connection
        .execute(
            "INSERT INTO decisions(decision_id,project_id,decision_type,outcome,reason,source_ref,payload_json,created_at,updated_at) VALUES (?1,?2,'CHAPTER_REVISION_FACT_REVIEW','PENDING','待确认',?3,?4,?5,?5)",
            params![decision_id, PROJECT, final_id, payload.to_string(), NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,payload_hash,provenance_json,created_at,committed_at) VALUES (?1,?2,'FinalChapter','CHAPTER',?3,1,'m0a.artifact.v1','COMMITTED',?4,'{\"createdBy\":\"test\",\"commandId\":\"cmd:seed\"}',?5,?5)",
            params![
                final_id,
                PROJECT,
                json!({"level":"CHAPTER","chapterId":CHAPTER_THREE}).to_string(),
                payload_hash,
                NOW
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES (?1,1,?2,?3)",
            params![final_id, payload_body.to_string(), payload_hash],
        )
        .unwrap();
    connection
        .execute(
            "DELETE FROM canonical_heads WHERE project_id=?1 AND artifact_type='FinalChapter' AND scope_key=?2",
            params![
                PROJECT,
                json!({"level":"CHAPTER","chapterId":CHAPTER_THREE}).to_string()
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO canonical_heads(project_id,artifact_type,scope_level,scope_key,artifact_id,version,payload_hash) VALUES (?1,'FinalChapter','CHAPTER',?2,?3,1,?4)",
            params![
                PROJECT,
                json!({"level":"CHAPTER","chapterId":CHAPTER_THREE}).to_string(),
                final_id,
                payload_hash
            ],
        )
        .unwrap();
    connection
        .execute(
            "UPDATE chapters SET final_artifact_id=?1 WHERE project_id=?2 AND chapter_id=?3",
            params![final_id, PROJECT, CHAPTER_THREE],
        )
        .unwrap();
}

fn confirm_request(decision_id: &str, choice: &str) -> Value {
    json!({
        "type":"chapter_revision_confirm","projectId":PROJECT,
        "commandId":format!("cmd:rv04:{decision_id}:{choice}"),
        "idempotencyKey":format!("key:rv04:{decision_id}:{choice}"),
        "requestedAt":NOW,
        "payload":{"decisionId":decision_id,"choice":choice}
    })
}

#[test]
fn rv04_discarded_revision_writes_no_evidence_or_events() {
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed_base(&connection);
    seed_chapter(&connection, CHAPTER_THREE, 3, "art:old");
    insert_audit_artifact(&connection);
    let deltas = json!({
        "canonDelta":[{
            "factId":"fact:late","subjectId":"ent:one","predicate":"status","eventType":"DISCOVERY",
            "objectJson":{"value":"changed"},"validFromChapterId":CHAPTER_THREE,
            "payloadJson":{"sourceArtifactId":"art:new","sourceVersion":1,"chapterId":CHAPTER_THREE,"eventId":"event:fact:late","storyTime":"夜"}
        }],
        "knowledgeDelta":[],"obligationDelta":[],"foreshadowDelta":[],"stateDelta":[]
    });
    let evidence = json!([{
        "evidenceId":"evidence:new:1","factId":"fact:late","eventId":"event:fact:late",
        "quote":"合成正文","rangeStart":0,"rangeEnd":4,"evidenceType":"ACTUAL_NARRATIVE"
    }]);
    seed_pending_decision(&connection, "dec:discard", "art:new", evidence, deltas);
    drop(connection);
    execute_command_impl(&state, confirm_request("dec:discard", "DISCARD")).unwrap();
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    for table in ["canon_facts", "canon_evidence", "canon_events"] {
        let count: i64 = connection
            .query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE project_id=?1"),
                [PROJECT],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0, "{table} must stay empty after discard");
    }
}

#[test]
fn rv04_late_confirmation_keeps_later_chapter_facts_relations_and_state() {
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed_base(&connection);
    seed_chapter(&connection, CHAPTER_THREE, 3, "art:old");
    seed_chapter(&connection, CHAPTER_FIVE, 5, "art:five");
    insert_audit_artifact(&connection);
    connection
        .execute(
            "INSERT INTO canon_facts(fact_id,project_id,subject_id,predicate,object_json,valid_from_chapter_id,authority_level,created_at,updated_at) VALUES ('fact:later',?1,'ent:one','status','{\"value\":\"later\"}',?2,'C',?3,?3)",
            params![PROJECT, CHAPTER_FIVE, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO canon_relations(relation_id,project_id,subject_id,predicate,object_id,valid_from_chapter_id,authority_level,created_at,updated_at) VALUES ('relation:later',?1,'ent:one','relationship','ent:one',?2,'C',?3,?3)",
            params![PROJECT, CHAPTER_FIVE, NOW],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO state_deltas(state_id,project_id,state_type,value_json,chapter_id,payload_json,created_at,updated_at) VALUES ('task:one',?1,'custom','{\"status\":\"DONE\"}',?2,'{}',?3,?3)",
            params![PROJECT, CHAPTER_FIVE, NOW],
        )
        .unwrap();
    let deltas = json!({
        "canonDelta":[{
            "factId":"fact:late","subjectId":"ent:one","predicate":"status","eventType":"DISCOVERY",
            "objectJson":{"value":"late"},"validFromChapterId":CHAPTER_THREE,
            "payloadJson":{"sourceArtifactId":"art:new","sourceVersion":1,"chapterId":CHAPTER_THREE,"eventId":"event:fact:late","storyTime":"夜"}
        },{
            "factId":"fact:relation","subjectId":"ent:one","predicate":"relationship",
            "objectJson":{"objectId":"ent:one"},"relationId":"relation:late",
            "validFromChapterId":CHAPTER_THREE,
            "payloadJson":{"objectId":"ent:one","chapterId":CHAPTER_THREE,"sourceArtifactId":"art:new","sourceVersion":1}
        }],
        "knowledgeDelta":[],"obligationDelta":[],"foreshadowDelta":[],
        "stateDelta":[{"stateId":"task:one","stateType":"custom","chapterId":CHAPTER_THREE,"valueJson":{"status":"ACTIVE"},"payloadJson":{}}]
    });
    let evidence = json!([{
        "evidenceId":"evidence:new:1","factId":"fact:late","eventId":"event:fact:late",
        "quote":"合成正文","rangeStart":0,"rangeEnd":4,"evidenceType":"ACTUAL_NARRATIVE"
    }]);
    // art:new needs its canonical payload hash to match the decision finalRef.
    seed_pending_decision(&connection, "dec:late", "art:new", evidence, deltas);
    drop(connection);
    execute_command_impl(&state, confirm_request("dec:late", "CONFIRM")).unwrap();
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    let late_superseded: Option<String> = connection
        .query_row(
            "SELECT superseded_by FROM canon_facts WHERE fact_id='fact:late'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(late_superseded.as_deref(), Some("fact:later"));
    let later_current: Option<String> = connection
        .query_row(
            "SELECT superseded_by FROM canon_facts WHERE fact_id='fact:later'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(later_current, None);
    let late_relation: Option<String> = connection
        .query_row(
            "SELECT superseded_by FROM canon_relations WHERE relation_id='relation:late'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(late_relation.as_deref(), Some("relation:later"));
    let (state_chapter, state_value): (String, String) = connection
        .query_row(
            "SELECT chapter_id,value_json FROM state_deltas WHERE state_id='task:one'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(state_chapter, CHAPTER_FIVE);
    assert!(state_value.contains("DONE"));
    let evidence_bound: (String, String) = connection
        .query_row(
            "SELECT final_chapter_id,source_artifact_id FROM canon_evidence WHERE evidence_id='evidence:new:1'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!((evidence_bound.0.as_str(), evidence_bound.1.as_str()), (CHAPTER_THREE, "art:new"));
    let event_exists: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM canon_events WHERE project_id=?1 AND event_id='event:fact:late')",
            [PROJECT],
            |row| row.get(0),
        )
        .unwrap();
    assert!(event_exists, "confirmed fact event must exist");
}

#[test]
fn rv04_read_only_diagnostic_reports_historical_anomalies() {
    use ai_novel_production_system_core::commit::diagnose_canon_temporal_anomalies;
    let temp = tempdir().unwrap();
    let state = state(&temp);
    let connection = state.manager.open(PROJECT, "", NOW).unwrap();
    seed_base(&connection);
    seed_chapter(&connection, CHAPTER_THREE, 3, "art:old");
    seed_chapter(&connection, CHAPTER_FIVE, 5, "art:five");
    connection
        .execute_batch(
            "INSERT INTO canon_facts(fact_id,project_id,subject_id,predicate,object_json,valid_from_chapter_id,superseded_by,authority_level,created_at,updated_at) VALUES ('fact:older', 'p-rv04','ent:one','status','{}','chap:555555555555555555555555','fact:newer','C','now','now');
             INSERT INTO canon_facts(fact_id,project_id,subject_id,predicate,object_json,valid_from_chapter_id,authority_level,created_at,updated_at) VALUES ('fact:newer', 'p-rv04','ent:one','status','{}','chap:111111111111111111111111','C','now','now');
             INSERT INTO canon_evidence(evidence_id,project_id,fact_id,final_chapter_id,source_artifact_id,source_version,evidence_type,created_at) VALUES ('evidence:orphan','p-rv04','fact:missing','chap:111111111111111111111111','art:old',1,'ACTUAL_NARRATIVE','now');",
        )
        .unwrap();
    let before: i64 = connection
        .query_row("SELECT COUNT(*) FROM canon_evidence", [], |row| row.get(0))
        .unwrap();
    let report = diagnose_canon_temporal_anomalies(&connection, PROJECT).unwrap();
    let after: i64 = connection
        .query_row("SELECT COUNT(*) FROM canon_evidence", [], |row| row.get(0))
        .unwrap();
    assert_eq!(before, after, "diagnostic must not mutate the database");
    assert_eq!(report["invertedSupersedeFacts"].as_array().unwrap().len(), 1);
    assert_eq!(report["orphanEvidenceCount"], 1);
}
