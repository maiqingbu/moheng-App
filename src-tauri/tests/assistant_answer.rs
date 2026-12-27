//! Owner decision 2026-11-27: the assistant plans its queries with the
//! configured model, queries once more when they come back empty, and
//! answers only from what they returned.
use ai_novel_production_system_core::commands::{support_session_impl, KernelState};
use ai_novel_production_system_core::production::{
    ProductionModelGateway, ProductionModelResponse,
};
use ai_novel_production_system_core::project_db::paths::AppPaths;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

const NOW: &str = "2026-11-27T00:00:00Z";

/// A configured provider: plans foreshadowing first, nothing on the
/// follow-up round, and answers with a sentence citing `cited`.
struct AnswerGateway {
    cited: &'static str,
    verdict: Option<&'static str>,
    calls: Mutex<Vec<(String, Value)>>,
}

impl ProductionModelGateway for AnswerGateway {
    fn classifies_assistant_intent(&self) -> bool {
        true
    }

    fn plans_assistant_answers(&self) -> bool {
        true
    }

    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        self.calls
            .lock()
            .unwrap()
            .push((capability.to_string(), input.clone()));
        let reply = match capability {
            "CLASSIFY_ASSISTANT_INTENT" => {
                json!({"intent":"CONTINUITY","subjects":[],"attribute":null})
            }
            "PLAN_ASSISTANT_QUERY" if self.verdict.is_some() => json!({"steps":[
                {"capabilityId":"query_canon","input":{"entityIds":["玉符"]}}
            ]}),
            "PLAN_ASSISTANT_QUERY" if input.get("earlierResults").is_none() => json!({"steps":[
                {"capabilityId":"query_foreshadows","input":{}},
                {"capabilityId":"run_sql","input":{"sql":"DROP TABLE chapters"}}
            ]}),
            "PLAN_ASSISTANT_QUERY" => json!({"steps":[]}),
            "CHECK_ASSISTANT_ANSWER" => json!({"decisions":[
                {"index":0,"support":self.verdict.unwrap()}
            ]}),
            "COMPOSE_ASSISTANT_ANSWER" => json!({"sentences":[
                {"text":"玉符那条伏笔第 8 章前要回收。","sources":[self.cited]}
            ]}),
            other => return Err(format!("unexpected {other}")),
        };
        Ok(ProductionModelResponse::deterministic(reply))
    }
}

fn ask(cited: &'static str) -> (Value, Vec<(String, Value)>) {
    ask_with_record(cited, None)
}

fn ask_with_record(
    cited: &'static str,
    verdict: Option<&'static str>,
) -> (Value, Vec<(String, Value)>) {
    let temp = tempfile::tempdir().unwrap();
    let gateway = Arc::new(AnswerGateway {
        cited,
        verdict,
        calls: Mutex::new(Vec::new()),
    });
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let connection = state.manager.create("p1", "助手", NOW).unwrap();
    if verdict.is_some() {
        connection.execute(
            "INSERT INTO canon_entities(entity_id,project_id,canonical_name,entity_type,created_at,updated_at)
             VALUES ('玉符','p1','玉符','OBJECT',?1,?1)", [NOW],
        ).unwrap();
        connection.execute(
            "INSERT INTO canon_facts(fact_id,project_id,subject_id,predicate,object_json,authority_level,created_at,updated_at)
             VALUES ('fact:token','p1','玉符','status',?1,'A',?2,?2)",
            [r#"{"status":"已回收"}"#, NOW],
        ).unwrap();
    }
    drop(connection);
    let session = support_session_impl(
        &state,
        json!({"projectId":"p1","question":"还有哪些伏笔没回收？","mode":"DIAGNOSE","entityIds":[],"references":[],"requestedAt":NOW}),
    )
    .unwrap();
    let calls = gateway.calls.lock().unwrap().clone();
    (session, calls)
}

#[test]
fn round130_the_model_plans_only_menu_queries_and_an_empty_result_gets_one_follow_up() {
    let (session, calls) = ask("call:step:1");
    let steps = session["plan"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["capabilityId"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(steps, ["query_foreshadows"]);
    let planner_rounds = calls
        .iter()
        .filter(|(capability, _)| capability == "PLAN_ASSISTANT_QUERY")
        .count();
    assert_eq!(planner_rounds, 2);
    assert_eq!(session["answer"]["planner"], "MODEL");
    // The model planned the queries, so the question's kind is not asked
    // separately, and nothing came back, so no answer is asked for either.
    for skipped in ["CLASSIFY_ASSISTANT_INTENT", "COMPOSE_ASSISTANT_ANSWER"] {
        assert!(
            calls.iter().all(|(capability, _)| capability != skipped),
            "{skipped}"
        );
    }
}

#[test]
fn round130_an_answer_resting_on_nothing_returned_says_so_instead_of_repeating_the_question() {
    // The only query came back empty, so its call cannot be cited, and a
    // made-up record cannot either.
    for cited in ["call:step:1", "fact:made-up"] {
        let (session, _) = ask(cited);
        assert_eq!(
            session["finding"]["supportStatus"], "INSUFFICIENT",
            "{cited}"
        );
        assert_eq!(
            session["finding"]["claim"],
            "现有作品记录里查不到能回答这个问题的内容。"
        );
        assert_eq!(session["answer"]["sentences"], json!([]));
    }
}

#[test]
fn a_separate_verification_rejects_a_draft_that_disagrees_with_its_returned_record() {
    let (session, calls) = ask_with_record("fact:token", Some("UNSUPPORTED"));
    assert!(calls
        .iter()
        .any(|(capability, _)| capability == "CHECK_ASSISTANT_ANSWER"));
    assert_eq!(session["finding"]["supportStatus"], "INSUFFICIENT");
    assert_eq!(session["answer"]["sentences"], json!([]));
}

#[test]
fn premise_query_cites_the_confirmed_story_core_without_a_story_bible() {
    use ai_novel_production_system_core::commands::RepositoryReadAdapter;
    use ai_novel_production_system_core::harness::{ReadCapabilityAdapter, RequestedBounds};
    use ai_novel_production_system_core::hash::sha256_canonical;
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::new(AppPaths::new(temp.path()));
    let conn = state.manager.create("p1", "助手故事核心", NOW).unwrap();
    let body = json!({"storyCore":{"protagonist":"沈砚","desire":"找回姐姐"}});
    let digest = sha256_canonical(&body).unwrap();
    conn.execute(
        "INSERT INTO artifacts(artifact_id, project_id, artifact_type, scope_level, scope_key, version, schema_version, artifact_status, payload_hash, provenance_json, created_at)
         VALUES ('story:core','p1','StoryConstitution','PROJECT','{}',1,'r1','COMMITTED',?1,'{}',?2)",
        [&digest, NOW],
    ).unwrap();
    conn.execute("INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES ('story:core',1,?1,?2)",[&body.to_string(), &digest]).unwrap();
    conn.execute("INSERT INTO canonical_heads(project_id,artifact_type,scope_level,scope_key,artifact_id,version,payload_hash) VALUES ('p1','StoryConstitution','PROJECT','{}','story:core',1,?1)",[&digest]).unwrap();
    let adapter = RepositoryReadAdapter { connection: &conn, project_id: "p1" };
    let (result, sources, _) = adapter.invoke(
        "query_story_premise", &json!({}), &RequestedBounds { max_results: 5, max_serialized_bytes: 8192 },
    ).unwrap();
    assert_eq!(result["items"][0]["premise"]["storyCore"]["desire"], "找回姐姐");
    assert!(sources.iter().any(|source| source == "story:core"));
}

#[test]
fn project_question_without_a_chapter_still_returns_a_support_session() {
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::new(AppPaths::new(temp.path()));
    let connection = state.manager.create("empty-project", "新作品", NOW).unwrap();
    let body = json!({"storyCore":{"protagonist":"周梨"}});
    let digest = ai_novel_production_system_core::hash::sha256_canonical(&body).unwrap();
    connection.execute("INSERT INTO artifacts(artifact_id,project_id,artifact_type,scope_level,scope_key,version,schema_version,artifact_status,payload_hash,provenance_json,created_at) VALUES ('story:core','empty-project','StoryConstitution','PROJECT','{}',1,'r1','COMMITTED',?1,'{}',?2)", [&digest,NOW]).unwrap();
    connection.execute("INSERT INTO artifact_payloads(artifact_id,version,payload_json,payload_hash) VALUES ('story:core',1,?1,?2)", [&body.to_string(),&digest]).unwrap();
    connection.execute("INSERT INTO canonical_heads(project_id,artifact_type,scope_level,scope_key,artifact_id,version,payload_hash) VALUES ('empty-project','StoryConstitution','PROJECT','{}','story:core',1,?1)", [&digest]).unwrap();
    drop(connection);
    let response = support_session_impl(&state, json!({
        "projectId":"empty-project",
        "question":"全文搜索找不到已有的稿件",
        "mode":"DIAGNOSE",
        "requestedAt":NOW
    })).unwrap();
    assert!(response["receipt"]["capabilitiesInvoked"].as_array().is_some());
    assert_eq!(response["finding"]["supportStatus"], "INSUFFICIENT");
    assert_ne!(response["finding"]["claim"], "全文搜索找不到已有的稿件");
}
