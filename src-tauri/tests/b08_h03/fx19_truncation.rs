use super::*;

/// The first AUDIT_EXTRACT reply is cut off mid-JSON (as the provider did on
/// 2026-10-17); every later reply is complete.
#[derive(Default)]
struct TruncatedOnceAuditGateway {
    audits: AtomicUsize,
    audit_inputs: std::sync::Mutex<Vec<Value>>,
}

impl ProductionModelGateway for TruncatedOnceAuditGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let first_audit = capability == "AUDIT_EXTRACT" && {
            self.audit_inputs.lock().unwrap().push(input.clone());
            self.audits.fetch_add(1, Ordering::SeqCst) == 0
        };
        if first_audit {
            return Ok(ProductionModelResponse {
                output: Value::Null,
                raw_response: Some(
                    json!({"choices":[{"message":{"content":"{\"qualityFindings\":[],\"canonCandidates\":[{\"factId\":\"fact:cut"},"finish_reason":"stop"}]})
                        .to_string(),
                ),
                usage: ProductionModelResponse::deterministic(Value::Null).usage,
            });
        }
        RecordingGateway.invoke(capability, input)
    }
}

#[test]
fn fx19_reply_cut_off_mid_json_is_resent_once_and_the_chapter_commits() {
    let temp = tempfile::tempdir().unwrap();
    let gateway = Arc::new(TruncatedOnceAuditGateway::default());
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let project_id = "p-fx19-truncated-once";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:fx19","idempotencyKey":"key:fx19",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false}
    }))
    .unwrap();
    assert_eq!(gateway.audits.load(Ordering::SeqCst), 2);
    // Real run round 12: resent as it was, a reply cut off at the output
    // limit was cut off again five times; the resend now says why.
    let inputs = gateway.audit_inputs.lock().unwrap();
    assert!(inputs[0].get("outputFeedback").is_none());
    assert!(inputs[1]["outputFeedback"]["instruction"]
        .as_str()
        .unwrap()
        .contains("截断"));
    // Batch 10/19: a cut-off audit is told to cap the list it overflowed on.
    let instruction = inputs[1]["outputFeedback"]["instruction"].as_str().unwrap();
    assert!(instruction.contains("evidenceRanges"), "{instruction}");
    assert!(instruction.contains("最多 8 条"), "{instruction}");
    drop(inputs);
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    let statuses = connection
        .prepare("SELECT status FROM model_runs WHERE project_id=?1 AND capability='AUDIT_EXTRACT' ORDER BY attempt_no")
        .unwrap()
        .query_map([project_id], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(statuses.len(), 2);
    assert_ne!(statuses[0], "COMPLETED");
    assert_eq!(statuses[1], "COMPLETED");
}

/// Two values of the single-valued `location` for a new subject in one
/// chapter; `second_quote` decides whether the evidence overlaps the first.
struct InChapterLocationGateway {
    second_quote: &'static str,
}

impl ProductionModelGateway for InChapterLocationGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            let candidate = |fact: &str, place: &str, quote: &str| {
                json!({"factId":fact,"subjectId":"entity:fx19:guard","entityId":"entity:fx19:guard",
                    "canonicalName":"守卫","entityType":"CHARACTER","predicate":"location",
                    "objectJson":{"place":place},"authorityLevel":"B",
                    "evidence":{"start":0,"end":1,"quote":quote}})
            };
            // Listed out of reading order on purpose.
            response.output["canonCandidates"] = json!([
                candidate("fact:fx19:hall", "大厅", self.second_quote),
                candidate("fact:fx19:door", "石门", "林舟推开石门"),
            ]);
            response.output["knowledgeCandidates"] = json!([]);
            response.output["auditCompleteness"] = json!("COMPLETE_WITH_DELTA");
        }
        Ok(response)
    }
}

fn produce_in_chapter(
    second_quote: &'static str,
    project_id: &str,
) -> (tempfile::TempDir, KernelState, Result<Value, String>) {
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(
        AppPaths::new(temp.path()),
        Arc::new(InChapterLocationGateway { second_quote }),
    );
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    let result = execute_command_impl(
        &state,
        json!({
            "type":"production_start","commandId":format!("cmd:{project_id}"),"idempotencyKey":format!("key:{project_id}"),
            "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
            "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false}
        }),
    );
    (temp, state, result)
}

#[test]
fn fx19_two_values_in_one_chapter_replace_each_other_in_reading_order() {
    let project_id = "p-fx19-in-chapter";
    let (_temp, state, result) = produce_in_chapter("没有完成它", project_id);
    result.unwrap();
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    let chapter_id: String = connection
        .query_row(
            "SELECT chapter_id FROM chapters WHERE project_id=?1",
            [project_id],
            |row| row.get(0),
        )
        .unwrap();
    // The audit lists the hall first and the door second.
    let hall = new_audit_item_id("canon", &chapter_id, 1);
    let door = new_audit_item_id("canon", &chapter_id, 2);
    let superseded_by = |fact_id: &str| {
        connection
            .query_row::<Option<String>, _, _>(
                "SELECT superseded_by FROM canon_facts WHERE project_id=?1 AND fact_id=?2",
                [project_id, fact_id],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(superseded_by(&door).as_deref(), Some(hall.as_str()));
    assert_eq!(superseded_by(&hall), None);
}

#[test]
fn fx19_two_values_with_overlapping_evidence_are_still_a_conflict() {
    let project_id = "p-fx19-overlap";
    let (_temp, state, result) = produce_in_chapter("推开石门，实际", project_id);
    // LD-1 step 2: the chapter commits; the conflicting value is held back.
    assert_eq!(result.unwrap()["finalStatus"], "committed");
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    assert_held_back(&connection, project_id, "B08_CANON_");
}

/// The first AUDIT_EXTRACT reply is not JSON at all (a garbled reply seen on
/// 2026-10-18); every later reply is complete.
#[derive(Default)]
struct GarbledOnceAuditGateway {
    audits: AtomicUsize,
}

impl ProductionModelGateway for GarbledOnceAuditGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        if capability == "AUDIT_EXTRACT" && self.audits.fetch_add(1, Ordering::SeqCst) == 0 {
            return Ok(ProductionModelResponse {
                output: Value::Null,
                raw_response: Some(
                    json!({"choices":[{"message":{"content":"p\na5873...h，uFP是（，"},"finish_reason":"stop"}]})
                        .to_string(),
                ),
                usage: ProductionModelResponse::deterministic(Value::Null).usage,
            });
        }
        RecordingGateway.invoke(capability, input)
    }
}

#[test]
fn craft_a_reply_that_is_not_json_is_resent_once_and_the_chapter_commits() {
    let temp = tempfile::tempdir().unwrap();
    let gateway = Arc::new(GarbledOnceAuditGateway::default());
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let project_id = "p-craft-garbled-once";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:garbled","idempotencyKey":"key:craft:garbled",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false}
    }))
    .unwrap();
    assert_eq!(gateway.audits.load(Ordering::SeqCst), 2);
}

/// The first audit quotes a sentence that is not in the body (as a real
/// audit did on 2026-10-18 by quoting the plan); later audits are correct.
#[derive(Default)]
struct UnlocatableQuoteOnceGateway {
    audit_inputs: std::sync::Mutex<Vec<Value>>,
}

impl ProductionModelGateway for UnlocatableQuoteOnceGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            let mut inputs = self.audit_inputs.lock().unwrap();
            if inputs.is_empty() {
                response.output["canonCandidates"][0]["evidence"]["quote"] =
                    json!("林舟推门而入，计划里的句子");
            }
            inputs.push(input.clone());
        }
        Ok(response)
    }
}

#[test]
fn craft_audit_with_unlocatable_evidence_is_rerun_once_with_the_quotes() {
    let temp = tempfile::tempdir().unwrap();
    let gateway = Arc::new(UnlocatableQuoteOnceGateway::default());
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let project_id = "p-craft-audit-quotes";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    let result = execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:audit-quotes","idempotencyKey":"key:craft:audit-quotes",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
    }))
    .unwrap();
    assert_eq!(result["finalStatus"], "committed");
    let inputs = gateway.audit_inputs.lock().unwrap();
    assert_eq!(inputs.len(), 2);
    assert!(inputs[0].get("auditFeedback").is_none());
    assert_eq!(
        inputs[1]["auditFeedback"]["rejectedFor"],
        "B08_AUDIT_INCOMPLETE_EVIDENCE_REBOUND"
    );
    assert_eq!(
        inputs[1]["auditFeedback"]["unlocatableQuotes"],
        json!(["林舟推门而入，计划里的句子"])
    );
}

/// Every audit quotes a sentence that is not in the body.
#[derive(Default)]
struct UnlocatableQuoteAlwaysGateway {
    audits: std::sync::atomic::AtomicUsize,
}

impl ProductionModelGateway for UnlocatableQuoteAlwaysGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            self.audits
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut extra = response.output["canonCandidates"][0].clone();
            extra["factId"] = json!("fact:plan-quote");
            extra["evidence"]["quote"] = json!("林舟推门而入，计划里的句子");
            response.output["canonCandidates"]
                .as_array_mut()
                .unwrap()
                .push(extra);
        }
        Ok(response)
    }
}

#[test]
fn craft_audit_still_unlocatable_after_the_rerun_drops_and_records_the_candidate() {
    let temp = tempfile::tempdir().unwrap();
    let gateway = Arc::new(UnlocatableQuoteAlwaysGateway::default());
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let project_id = "p-craft-audit-drop";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    let result = execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:audit-drop","idempotencyKey":"key:craft:audit-drop",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
    }))
    .unwrap();
    assert_eq!(result["finalStatus"], "committed");
    assert_eq!(gateway.audits.load(std::sync::atomic::Ordering::SeqCst), 2);
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    let dropped: String = connection
        .query_row(
            "SELECT json_extract(p.payload_json,'$.audit.normalization.droppedUnlocatable') FROM artifacts a JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version WHERE a.artifact_type='ReviewReport'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(dropped.contains("fact:plan-quote"));
}

/// Every canon candidate quotes a passage the body does not have, on both
/// audit runs (real run 2026-10-24: four paraphrased quotes on chapter 2).
struct AllCanonUnlocatableGateway;

impl ProductionModelGateway for AllCanonUnlocatableGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            for (index, item) in response.output["canonCandidates"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .enumerate()
            {
                item["evidence"]["quote"] = json!(format!("正文里没有的第{index}句改写"));
            }
        }
        Ok(response)
    }
}

#[test]
fn a_chapter_whose_every_fact_stays_unlocatable_commits_and_reports_them() {
    // Owner decision 2026-10-24 kept such a chapter out; LD-1.4 (2026-10-25)
    // commits it and the reminder names every fact that was not recorded.
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(
        AppPaths::new(temp.path()),
        Arc::new(AllCanonUnlocatableGateway),
    );
    let project_id = "p-craft-audit-empty";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    let result = execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:audit-empty","idempotencyKey":"key:craft:audit-empty",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
    }))
    .unwrap();
    assert_eq!(result["finalStatus"], "committed");
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    assert_eq!(
        b08_committed_final_count_for_chapter(&connection, project_id, &chapter_id),
        1
    );
    assert_held_back(&connection, project_id, "B08_AUDIT_INCOMPLETE_EVIDENCE");
}

/// The audit reports the reveal of a reservation the project never had, as
/// a real audit did on 2026-10-19.
struct InventedReservationGateway;

impl ProductionModelGateway for InventedReservationGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            response.output["revealedReservationRefs"] = json!(["resv:invented:secret"]);
        }
        Ok(response)
    }
}

#[test]
fn craft_audit_reveal_of_an_unknown_reservation_is_dropped_and_recorded() {
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(
        AppPaths::new(temp.path()),
        Arc::new(InventedReservationGateway),
    );
    let project_id = "p-craft-invented-reservation";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    let result = execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:invented-resv","idempotencyKey":"key:craft:invented-resv",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
    }))
    .unwrap();
    assert_eq!(result["finalStatus"], "committed");
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    let dropped: String = connection
        .query_row(
            "SELECT json_extract(p.payload_json,'$.audit.normalization.droppedInventedReservations') FROM artifacts a JOIN artifact_payloads p ON p.artifact_id=a.artifact_id AND p.version=a.version WHERE a.artifact_type='ReviewReport'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(dropped, "[\"resv:invented:secret\"]");
}

/// The audit names a new fact with the id of a fact already in Canon, as a
/// real audit did on 2026-10-19 by copying ids from the authority context.
struct ReusedFactIdGateway;

impl ProductionModelGateway for ReusedFactIdGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            response.output["canonCandidates"][0]["factId"] = json!("fact:actual:seed");
        }
        Ok(response)
    }
}

#[test]
fn craft_a_new_fact_reusing_an_existing_fact_id_gets_its_own_id() {
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(
        AppPaths::new(temp.path()),
        Arc::new(ReusedFactIdGateway),
    );
    let project_id = "p-craft-reused-fact-id";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    let result = execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:reused-id","idempotencyKey":"key:craft:reused-id",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
    }))
    .unwrap();
    assert_eq!(result["finalStatus"], "committed");
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    // The committed fact keeps its row; the new fact is stored beside it.
    let seed: (String, String) = connection
        .query_row(
            "SELECT predicate, object_json FROM canon_facts WHERE fact_id='fact:actual:seed'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        seed,
        (
            "location".to_string(),
            "{\"place\":\"stone-door\"}".to_string()
        )
    );
    let opened: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_facts WHERE predicate='opened' AND fact_id<>'fact:actual:seed'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(opened, 1);
}

/// The audit names its knowledge with an id an earlier chapter's knowledge
/// already has, as a real audit did on 2026-10-25 (chapter 4's `know-1`
/// replaced chapter 1's and made the signing evaluation stale).
struct ReusedKnowledgeIdGateway;

impl ProductionModelGateway for ReusedKnowledgeIdGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            let fact = response.output["canonCandidates"][0].clone();
            response.output["knowledgeCandidates"] = json!([{
                "knowledgeId":"know-1","knowerId":fact["subjectId"],"factId":fact["factId"],
                "epistemicState":"KNOWS","visibilityScope":format!("CHARACTER:{}", fact["subjectId"].as_str().unwrap()),
                "acquiredStoryTime":fact["storyTime"],"evidence":fact["evidence"]
            }]);
        }
        Ok(response)
    }
}

#[test]
fn craft_new_knowledge_reusing_an_existing_knowledge_id_gets_its_own_id() {
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(
        AppPaths::new(temp.path()),
        Arc::new(ReusedKnowledgeIdGateway),
    );
    let project_id = "p-craft-reused-knowledge-id";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    connection
        .execute(
            "INSERT INTO canon_knowledge(knowledge_id,project_id,knower_id,fact_id,epistemic_state,visibility_scope,created_at,updated_at) VALUES ('know-1',?1,'entity:actual:linzhou','fact:actual:seed','KNOWS','CHARACTER:entity:actual:linzhou',?2,?2)",
            libsql_rusqlite::params![project_id, NOW],
        )
        .unwrap();
    drop(connection);
    let result = execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:reused-knowledge","idempotencyKey":"key:craft:reused-knowledge",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
    }))
    .unwrap();
    assert_eq!(result["finalStatus"], "committed");
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    // The committed knowledge keeps its row; the new one is stored beside it.
    let seed: String = connection
        .query_row(
            "SELECT fact_id FROM canon_knowledge WHERE knowledge_id='know-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(seed, "fact:actual:seed");
    let added: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM canon_knowledge WHERE knowledge_id<>'know-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(added, 1);
}

/// The audit names a new thread `thread-1` instead of `thread:<id>`, as a
/// real audit did on 2026-10-25 and failed chapter 1 on every retry.
struct BareThreadRefGateway;

impl ProductionModelGateway for BareThreadRefGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            let evidence = response.output["canonCandidates"][0]["evidence"].clone();
            response.output["continuityCandidates"] = json!([{
                "threadRef":"thread-1","disposition":"ADVANCE",
                "promotionSignals":{"mysteryOrRevealResponsibility":false},
                "evidence":evidence
            }]);
        }
        Ok(response)
    }
}

/// An earlier chapter's audit already named a thread `thread-1` too, as on
/// 2026-10-25 when chapter 2 then failed with B08_THREAD_TRANSITION_OUTSIDE_PLAN.
#[test]
fn craft_new_thread_named_without_the_thread_prefix_gets_a_thread_of_its_own() {
    let temp = tempfile::tempdir().unwrap();
    let state = KernelState::with_production_gateway(
        AppPaths::new(temp.path()),
        Arc::new(BareThreadRefGateway),
    );
    let project_id = "p-craft-bare-thread-ref";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    connection.execute(
        "INSERT INTO narrative_obligations(obligation_id,project_id,scope,obligation_type,authority_level,source_artifact_id,source_version,description,prerequisites_json,lifecycle,created_at,updated_at,resume_condition_json) SELECT 'thread-1',?1,'BOOK','PROMISE','B',artifact_id,version,'上一章的承诺','[]','PROGRESSING',?2,?2,'{\"kind\":\"ENTITY_PRESENT\",\"value\":\"entity:actual:linzhou\"}' FROM artifacts WHERE project_id=?1 LIMIT 1",
        libsql_rusqlite::params![project_id, NOW],
    ).unwrap();
    drop(connection);
    let result = execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:bare-thread","idempotencyKey":"key:craft:bare-thread",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
    }))
    .unwrap();
    assert_eq!(result["finalStatus"], "committed");
    let connection = state.manager.open(project_id, "FX19", NOW).unwrap();
    let earlier: String = connection
        .query_row(
            "SELECT description FROM narrative_obligations WHERE obligation_id='thread-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(earlier, "上一章的承诺");
}

/// The first audit states a fact with a predicate the canon semantics policy
/// does not register, as a real audit did on 2026-10-19; later audits keep
/// to registered predicates.
#[derive(Default)]
struct UnregisteredPredicateOnceGateway {
    audit_inputs: std::sync::Mutex<Vec<Value>>,
}

impl ProductionModelGateway for UnregisteredPredicateOnceGateway {
    fn invoke(&self, capability: &str, input: &Value) -> Result<ProductionModelResponse, String> {
        let mut response = RecordingGateway.invoke(capability, input)?;
        if capability == "AUDIT_EXTRACT" {
            let mut inputs = self.audit_inputs.lock().unwrap();
            if inputs.is_empty() {
                response.output["canonCandidates"][0]["predicate"] = json!("lost_memory");
            }
            inputs.push(input.clone());
        }
        Ok(response)
    }
}

#[test]
fn craft_audit_with_an_unregistered_predicate_is_rerun_once_with_the_registered_ones() {
    let temp = tempfile::tempdir().unwrap();
    let gateway = Arc::new(UnregisteredPredicateOnceGateway::default());
    let state = KernelState::with_production_gateway(AppPaths::new(temp.path()), gateway.clone());
    let project_id = "p-craft-unregistered-predicate";
    let connection = state.manager.create(project_id, "FX19", NOW).unwrap();
    let chapter_id = seed_chapter_and_gate(&connection, project_id);
    drop(connection);
    let result = execute_command_impl(&state, json!({
        "type":"production_start","commandId":"cmd:craft:predicate","idempotencyKey":"key:craft:predicate",
        "projectId":project_id,"expectedRevision":0,"requestedAt":NOW,
        "payload":{"chapterId":chapter_id,"executionMode":"OPENING_BOOTSTRAP","skillsEnabled":false,"entityIds":["entity:actual:linzhou"]}
    }))
    .unwrap();
    assert_eq!(result["finalStatus"], "committed");
    let inputs = gateway.audit_inputs.lock().unwrap();
    assert_eq!(inputs.len(), 2);
    assert!(inputs[1]["auditFeedback"]["rejectedFor"]
        .as_str()
        .unwrap()
        .starts_with("B08_CANON_SEMANTICS_UNRESOLVED_PREDICATE_SEMANTICS"));
    assert!(inputs[1]["auditFeedback"]["registeredPredicates"]
        .as_array()
        .unwrap()
        .contains(&json!("opened")));
}
