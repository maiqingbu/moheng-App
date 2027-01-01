use super::gateway::EVENT_ACTION;
use super::*;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct FakeProject {
    project_id: String,
    mode: String,
    run_state: String,
    block_reason: Option<String>,
    setup_status: String,
    selected_pitch: Option<String>,
    pitches: Vec<Value>,
    opening_ready: bool,
    opening_completed: i64,
    committed: i64,
    next_number: i64,
    next_chapter: Option<Value>,
    chapter_plan: Option<Value>,
    is_active: bool,
    held: Option<Value>,
    signing_status: String,
    signing_confirmed: bool,
    book_plan_status: String,
    volume_status: String,
    volume_planned: i64,
    volume_committed: i64,
    active_volume_id: String,
    handoff_volume: Option<Value>,
    job_status: String,
    completion_status: String,
    completed: bool,
    decisions: Vec<Value>,
    events: Vec<Value>,
    commands: Vec<Value>,
    export_calls: u32,
    fail_production: Option<String>,
    fail_story_directions: Option<String>,
}

impl Default for FakeProject {
    fn default() -> Self {
        Self {
            project_id: "fake-project".into(),
            mode: "AUTO".into(),
            run_state: "IDLE".into(),
            block_reason: None,
            setup_status: "NOT_SELECTED".into(),
            selected_pitch: None,
            pitches: Vec::new(),
            opening_ready: false,
            opening_completed: 0,
            committed: 0,
            next_number: 1,
            next_chapter: None,
            chapter_plan: None,
            is_active: false,
            held: None,
            signing_status: "NOT_STARTED".into(),
            signing_confirmed: false,
            book_plan_status: "DRAFT".into(),
            volume_status: "ACTIVE".into(),
            volume_planned: 10,
            volume_committed: 0,
            active_volume_id: "volume-1".into(),
            handoff_volume: None,
            job_status: "COMPLETED".into(),
            completion_status: "NOT_READY".into(),
            completed: false,
            decisions: Vec::new(),
            events: Vec::new(),
            commands: Vec::new(),
            export_calls: 0,
            fail_production: None,
            fail_story_directions: None,
        }
    }
}

impl FakeProject {
    fn chapter(&self, execution_mode: &str) -> Value {
        json!({
            "id": format!("chapter-{}", self.next_number),
            "number": self.next_number,
            "volumeId": self.active_volume_id,
            "executionMode": execution_mode,
            "quota": {"remaining": 8, "exhausted": false}
        })
    }

    fn center(&self) -> Value {
        json!({
            "activeChapterId": self.next_chapter.as_ref().and_then(|value| value["id"].as_str()),
            "isActive": self.is_active,
            "jobStatus": self.job_status,
            "committedChapters": self.committed,
            "openingProgress": {"completed": self.opening_completed, "total": 3},
            "nextChapter": self.next_chapter,
            "chapterPlan": self.chapter_plan,
            "heldDraft": self.held,
            "jobError": self.held.as_ref().and_then(|value| value["error"].as_str()),
            "gate": {"status": if self.held.is_some() { "BLOCKED" } else { "PASS" },
                     "reason": self.held.as_ref().and_then(|value| value["reason"].as_str())},
            "signing": {
                "status": self.signing_status,
                "confirmation": {"confirmed": self.signing_confirmed},
                "platformMatrix": [
                    {"platformId":"qidian","mainstream":true,"status":"PASS"},
                    {"platformId":"other","mainstream":true,"status":"FAIL"}
                ]
            },
            "bookPlan": {"status": self.book_plan_status, "reapprovalRequired": false},
            "productionStage": if self.is_active { "GENERATING" } else { "IDLE" }
        })
    }

    fn overview(&self) -> Value {
        json!({
            "project": {
                "id": self.project_id,
                "mode": self.mode,
                "runState": self.run_state,
                "blockReason": self.block_reason,
                "phase": "WRITING",
                "signingStatus": self.signing_status,
                "committedChapters": self.committed,
                "revision": self.commands.len() as i64
            },
            "pendingDecisionCount": self.decisions.len()
        })
    }

    fn volume(&self) -> Value {
        let mut items = vec![json!({
            "id": "volume-1",
            "number": 1,
            "status": self.volume_status,
            "plannedChapters": self.volume_planned,
            "chapterStart": 1,
            "chapterEnd": self.volume_planned,
            "committedChapters": self.volume_committed
        })];
        if let Some(next) = &self.handoff_volume {
            items.push(next.clone());
        }
        Value::Array(items)
    }
}

struct FakeGateway {
    inner: Arc<Mutex<FakeProject>>,
}

impl FakeGateway {
    fn new(project: FakeProject) -> (Self, Arc<Mutex<FakeProject>>) {
        let inner = Arc::new(Mutex::new(project));
        (Self { inner: inner.clone() }, inner)
    }
}

impl AutoPilotGateway for FakeGateway {
    fn query(&self, name: &str, _request: Value) -> Result<Value, String> {
        let project = self.inner.lock().unwrap();
        Ok(match name {
            "overview" => project.overview(),
            "story_setup" => json!({"status": project.setup_status, "selectedPitchId": project.selected_pitch}),
            "story_directions" => json!({"pitches": project.pitches, "generationState": {"status":"IDLE"}}),
            "opening_ready" => json!({"ready": project.opening_ready}),
            "production_center" => project.center(),
            "volume_list" => json!({"items": project.volume()}),
            "completion_status" => json!({"status": project.completion_status, "completed": project.completed}),
            "decisions" => json!({"items": project.decisions}),
            other => return Err(format!("AUTOPILOT_UNKNOWN_QUERY:{other}")),
        })
    }

    fn command(
        &self,
        project_id: &str,
        command_id: &str,
        _idempotency_key: &str,
        command_type: &str,
        payload: Value,
    ) -> Result<Value, String> {
        let mut project = self.inner.lock().unwrap();
        project.commands.push(json!({
            "projectId": project_id,
            "commandId": command_id,
            "type": command_type,
            "payload": payload
        }));
        match command_type {
            "project_create_from_idea" => {
                project.project_id = "created-project".into();
                if let Some(mode) = payload["mode"].as_str() {
                    project.mode = mode.into();
                }
                Ok(json!({"projectId":"created-project","finalStatus":"committed"}))
            }
            "story_directions_generate" => {
                if let Some(error) = project.fail_story_directions.clone() {
                    return Err(error);
                }
                project.pitches = vec![
                    json!({
                        "id":"pitch-1","name":"雨夜账本",
                        "promise":"每章回收线索并留下新问题",
                        "protagonistDesire":"查明账本去向",
                        "mechanism":"每次追查都有代价",
                        "worldConflict":"旧秩序掩盖真相",
                        "openingHook":"雨夜的账本少了一页"
                    }),
                    json!({"id":"pitch-2","name":"另一方向"}),
                ];
                Ok(json!({"finalStatus":"committed"}))
            }
            "pitch_select" => {
                project.selected_pitch = payload["pitchIds"][0].as_str().map(ToOwned::to_owned);
                project.setup_status = "SELECTED".into();
                Ok(json!({"finalStatus":"committed"}))
            }
            "story_setup_save" => {
                assert!(payload["storyCore"]["desire"].as_str().is_some());
                project.setup_status = "SETUP_SAVED".into();
                Ok(json!({"finalStatus":"committed"}))
            }
            "opening_ready" => {
                project.opening_ready = true;
                project.next_number = 1;
                project.next_chapter = Some(project.chapter("OPENING_BOOTSTRAP"));
                Ok(json!({"finalStatus":"committed"}))
            }
            "opening_start_creating" => Ok(json!({"finalStatus":"committed"})),
            "opening_evaluate" => {
                project.signing_status = "PASS".into();
                Ok(json!({"finalStatus":"committed"}))
            }
            "signing_confirm" => {
                project.signing_confirmed = true;
                Ok(json!({"finalStatus":"committed"}))
            }
            "book_plan_revise" => {
                project.book_plan_status = "APPROVED".into();
                Ok(json!({"finalStatus":"committed"}))
            }
            "planning_prepare_next_chapter" => {
                project.next_number = project.committed + 1;
                project.next_chapter = Some(project.chapter("LONG_FORM"));
                project.chapter_plan = None;
                Ok(json!({"finalStatus":"committed"}))
            }
            "planning_compile_chapter_plan" => {
                project.chapter_plan = Some(json!({
                    "ref": {"artifactId": format!("plan-{}", project.next_number)}
                }));
                if let Some(chapter) = project.next_chapter.as_mut() {
                    chapter["planReady"] = json!(true);
                }
                if project.held.as_ref().and_then(|held| held["error"].as_str()) == Some("PLAN_STALE") {
                    project.held = None;
                    project.block_reason = None;
                    project.run_state = "ACTIVE".into();
                }
                Ok(json!({"finalStatus":"committed"}))
            }
            "production_start" => {
                if let Some(error) = project.fail_production.clone() {
                    return Err(error);
                }
                let mode = payload["executionMode"].as_str().unwrap_or("LONG_FORM");
                project.committed += 1;
                if mode == "OPENING_BOOTSTRAP" {
                    project.opening_completed += 1;
                    if project.opening_completed < 3 {
                        project.next_number = project.opening_completed + 1;
                        project.next_chapter = Some(project.chapter("OPENING_BOOTSTRAP"));
                    } else {
                        project.next_chapter = None;
                        project.chapter_plan = None;
                    }
                } else {
                    project.volume_committed += 1;
                    project.next_chapter = None;
                    project.chapter_plan = None;
                }
                Ok(json!({"finalStatus":"committed","finalStatusKind":"committed"}))
            }
            "volume_close" => {
                project.volume_status = "CLOSED".into();
                Ok(json!({"finalStatus":"committed"}))
            }
            "volume_handoff" => {
                let volume_id = payload["nextVolumeId"].as_str().unwrap_or("volume-2").to_string();
                let start = payload["chapterStart"].as_i64().unwrap_or(4);
                let end = payload["chapterEnd"].as_i64().unwrap_or(start);
                project.active_volume_id = volume_id.clone();
                project.volume_committed = 0;
                project.handoff_volume = Some(json!({
                    "id": volume_id,
                    "number": 2,
                    "status": "ACTIVE",
                    "plannedChapters": (end - start + 1).max(1),
                    "chapterStart": start,
                    "chapterEnd": end,
                    "committedChapters": 0
                }));
                Ok(json!({"finalStatus":"committed","volumeDirection":"PLANNED"}))
            }
            "decision_submit" => {
                let decision_id = payload["decisionId"].as_str().unwrap_or("");
                project.decisions.retain(|item| item["id"] != decision_id);
                Ok(json!({"finalStatus":"committed"}))
            }
            "endgame_contract_create" => {
                project.completion_status = "READY".into();
                Ok(json!({"finalStatus":"committed"}))
            }
            "complete_book" => {
                project.completed = true;
                project.completion_status = "COMPLETE".into();
                Ok(json!({"finalStatus":"committed"}))
            }
            "planning_create_volume_intent" | "planning_create_volume_plan" => {
                Ok(json!({"finalStatus":"committed"}))
            }
            other => Err(format!("FAKE_UNHANDLED_COMMAND:{other}")),
        }
    }

    fn record_event(
        &self,
        _project_id: &str,
        event_id: &str,
        event_type: &str,
        payload: Value,
    ) -> Result<(), String> {
        self.inner.lock().unwrap().events.push(json!({
            "eventId": event_id,
            "eventType": event_type,
            "payload": payload
        }));
        Ok(())
    }

    fn load_events(&self, _project_id: &str) -> Result<Vec<Value>, String> {
        // AutoPilot itself records typed action payloads; the fake mirrors the
        // production adapter's payload shape for restart checks.
        Ok(self
            .inner
            .lock()
            .unwrap()
            .events
            .iter()
            .map(|event| event["payload"].clone())
            .collect())
    }

    fn export_project(&self, _project_id: &str, request_id: &str) -> Result<Value, String> {
        let mut project = self.inner.lock().unwrap();
        project.export_calls += 1;
        Ok(json!({"requestId": request_id, "format":"TXT", "status":"EXPORTED"}))
    }
}

fn options(project_id: &str, target: Option<i64>) -> AutoPilotOptions {
    AutoPilotOptions {
        project_id: Some(project_id.into()),
        creation: None,
        max_steps: 160,
        max_chapter_attempts: 3,
        target_chapters: target,
        ending_summary: None,
        auto_handoff: false,
        requested_at: "2026-12-28T00:00:00Z".into(),
    }
}

#[test]
fn owner_20261228_autopilot_runs_new_project_to_ten_chapters_unattended() {
    let mut project = FakeProject::default();
    project.project_id = String::new();
    let (gateway, shared) = FakeGateway::new(project);
    let mut opts = options("", Some(10));
    opts.project_id = None;
    opts.creation = Some(json!({"title":"雨夜账本","idea":"一个关于账本与证据的故事"}));

    let report = flow::run(&gateway, &opts).expect("autopilot run");
    assert_eq!(report["status"], "TARGET_REACHED", "report={report}");
    assert_eq!(report["projectId"], "created-project");

    let project = shared.lock().unwrap();
    assert_eq!(project.committed, 10, "ten chapters committed exactly once");
    let types: Vec<&str> = project
        .commands
        .iter()
        .filter_map(|command| command["type"].as_str())
        .collect();
    for required in [
        "project_create_from_idea",
        "story_directions_generate",
        "pitch_select",
        "story_setup_save",
        "opening_ready",
        "opening_start_creating",
        "opening_evaluate",
        "signing_confirm",
        "book_plan_revise",
        "planning_create_volume_intent",
        "planning_create_volume_plan",
        "planning_prepare_next_chapter",
        "planning_compile_chapter_plan",
        "production_start",
    ] {
        assert!(types.contains(&required), "missing command {required}: {types:?}");
    }
    let produced: Vec<&str> = project
        .commands
        .iter()
        .filter(|command| command["type"] == "production_start")
        .filter_map(|command| command["payload"]["chapterId"].as_str())
        .collect();
    let unique: std::collections::BTreeSet<&str> = produced.iter().copied().collect();
    assert_eq!(unique.len(), 10, "no chapter produced twice");
}

#[test]
fn owner_20261228_autopilot_restart_is_idempotent_from_projections() {
    let project = FakeProject::default();
    let (gateway, shared) = FakeGateway::new(project);
    let opts = options("fake-project", Some(6));
    let first = flow::run(&gateway, &opts).expect("first run");
    assert_eq!(first["status"], "TARGET_REACHED");
    let commands_after_first = shared.lock().unwrap().commands.len();
    let second = flow::run(&gateway, &opts).expect("second run");
    assert_eq!(second["status"], "TARGET_REACHED");
    let project = shared.lock().unwrap();
    assert_eq!(project.committed, 6);
    assert_eq!(
        project.commands.len(),
        commands_after_first,
        "restart from completed projection executes no new command"
    );
}

#[test]
fn owner_20261228_volume_close_endgame_complete_and_export_are_covered() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 3;
    project.volume_committed = 3;
    project.completion_status = "NEEDS_DECISION".into();
    let (gateway, shared) = FakeGateway::new(project);
    let mut opts = options("fake-project", None);
    opts.ending_summary = Some("主角公开账本并承担后果，所有线索闭环。".into());

    let report = flow::run(&gateway, &opts).expect("endgame run");
    assert_eq!(report["status"], "COMPLETED", "report={report}");
    let project = shared.lock().unwrap();
    let types: Vec<&str> = project
        .commands
        .iter()
        .filter_map(|command| command["type"].as_str())
        .collect();
    for required in [
        "volume_close",
        "endgame_contract_create",
        "complete_book",
    ] {
        assert!(types.contains(&required), "missing {required}: {types:?}");
    }
    assert_eq!(project.export_calls, 1);
    assert!(project.completed);
    let endgame = project
        .commands
        .iter()
        .find(|command| command["type"] == "endgame_contract_create")
        .unwrap();
    assert_eq!(
        endgame["payload"]["requestedEnding"]["confirmationSource"],
        "USER_CONFIRMED"
    );
}

#[test]
fn owner_20261228_volume_handoff_creates_next_volume_through_existing_command() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 3;
    project.volume_committed = 3;
    let (gateway, shared) = FakeGateway::new(project);
    let mut opts = options("fake-project", None);
    opts.auto_handoff = true;
    opts.max_steps = 3;
    let report = flow::run(&gateway, &opts).expect("handoff run");
    assert_eq!(report["status"], "STEP_LIMIT", "report={report}");
    let project = shared.lock().unwrap();
    let handoff = project
        .commands
        .iter()
        .find(|command| command["type"] == "volume_handoff")
        .expect("volume_handoff command");
    assert_eq!(handoff["payload"]["currentVolumeId"], "volume-1");
    assert_eq!(handoff["payload"]["chapterStart"], 4);
    assert_eq!(handoff["payload"]["chapterEnd"], 6);
    assert_eq!(handoff["payload"]["targetWords"], 9000);
    let next_volume_id = handoff["payload"]["nextVolumeId"].as_str().unwrap();
    let prepare = project
        .commands
        .iter()
        .find(|command| command["type"] == "planning_prepare_next_chapter")
        .expect("next volume prepares its first chapter after handoff");
    assert_eq!(prepare["payload"]["volumeId"], next_volume_id);
    assert!(project.export_calls == 0);
}

#[test]
fn owner_20261228_ending_without_author_confirmation_stops_for_author() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 3;
    project.volume_committed = 3;
    project.completion_status = "NEEDS_DECISION".into();
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", None)).expect("run");
    assert_eq!(report["status"], "STOPPED", "report={report}");
    assert_eq!(report["failureClass"], FAILURE_AUTHOR_DECISION);
    assert!(report["reason"].as_str().unwrap().contains("作者确认结局"));
    let project = shared.lock().unwrap();
    assert!(!project
        .commands
        .iter()
        .any(|command| command["type"] == "endgame_contract_create"));
    assert_eq!(project.export_calls, 0);
}

#[test]
fn owner_20261228_injected_fact_change_stops_and_stays_pending() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 10;
    project.volume_committed = 3;
    project.decisions = vec![json!({
        "id":"decision-fact-1",
        "decisionType":"CHAPTER_REVISION_FACT_REVIEW",
        "title":"事实变更需要作者确认",
        "summary":"主角手中的证据与既定事实冲突",
        "status":"pending",
        "rememberable":true
    })];
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(10))).expect("run");
    assert_eq!(report["status"], "STOPPED", "report={report}");
    assert_eq!(report["failureClass"], FAILURE_AUTHOR_DECISION);
    assert!(report["reason"].as_str().unwrap().contains("待决定页"));
    assert!(report["reason"].as_str().unwrap().contains("作者"));
    let project = shared.lock().unwrap();
    assert_eq!(project.decisions.len(), 1);
    assert!(project.commands.is_empty(), "must not select or auto-confirm fact change");
}

#[test]
fn owner_20261228_routine_reminder_is_auto_acknowledged_and_audited() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 3;
    project.volume_committed = 3;
    project.completion_status = "NEEDS_DECISION".into();
    project.decisions = vec![json!({
        "id":"decision-reminder-1",
        "decisionType":"AUDIT_REMINDER",
        "title":"有 1 条常规内容提醒",
        "summary":"核对本章节奏即可",
        "status":"pending",
        "rememberable":false
    })];
    let (gateway, shared) = FakeGateway::new(project);
    let mut opts = options("fake-project", None);
    opts.max_steps = 3;
    let _ = flow::run(&gateway, &opts).expect("run");
    let project = shared.lock().unwrap();
    assert!(project.commands.iter().any(|command| {
        command["type"] == "decision_submit"
            && command["payload"]["choice"] == "ACKNOWLEDGE"
            && command["payload"]["decisionId"] == "decision-reminder-1"
    }));
    assert!(project.events.iter().any(|event| {
        event["eventType"] == EVENT_ACTION
            && event["payload"]["action"] == "ACKNOWLEDGE_AUDIT_REMINDER"
    }));
}

#[test]
fn owner_20261228_budget_exhaustion_stops_without_auto_quota_add() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 10;
    project.volume_committed = 3;
    project.next_chapter = Some(json!({
        "id":"chapter-4","number":4,"volumeId":"volume-1","executionMode":"LONG_FORM"
    }));
    project.chapter_plan = Some(json!({"ref":{"artifactId":"plan-4"}}));
    project.fail_production = Some("BUDGET_EXHAUSTED".into());
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(10))).expect("run");
    assert_eq!(report["status"], "STOPPED", "report={report}");
    assert_eq!(report["failureClass"], FAILURE_BUDGET_OR_QUOTA);
    assert!(report["reason"].as_str().unwrap().contains("不自动追加额度"));
    let project = shared.lock().unwrap();
    assert_eq!(project.volume_committed, 3);
    assert!(!project.commands.iter().any(|command| {
        command["type"].as_str().unwrap_or("").contains("quota")
            || command["type"].as_str().unwrap_or("").contains("budget")
    }));
}

#[test]
fn owner_20261228_consecutive_failures_reach_threshold_and_stop() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 10;
    project.volume_committed = 3;
    project.next_chapter = Some(json!({
        "id":"chapter-4","number":4,"volumeId":"volume-1","executionMode":"LONG_FORM"
    }));
    project.chapter_plan = Some(json!({"ref":{"artifactId":"plan-4"}}));
    project.fail_production = Some("PROVIDER_TIMEOUT".into());
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(10))).expect("run");
    assert_eq!(report["status"], "STOPPED", "report={report}");
    assert_eq!(report["failureClass"], FAILURE_THRESHOLD);
    assert!(report["reason"].as_str().unwrap().contains("上限"));
    let project = shared.lock().unwrap();
    let production_calls = project
        .commands
        .iter()
        .filter(|command| command["type"] == "production_start")
        .count();
    assert_eq!(production_calls, 3);
}

#[test]
fn owner_20261228_pause_and_cancel_take_effect_immediately() {
    for state in ["PAUSED", "CANCELLED"] {
        let mut project = FakeProject::default();
        project.run_state = state.into();
        let (gateway, shared) = FakeGateway::new(project);
        let report = flow::run(&gateway, &options("fake-project", Some(10))).expect("run");
        assert_eq!(report["status"], "STOPPED");
        assert_eq!(report["failureClass"], "PAUSED_OR_CANCELLED");
        assert!(shared.lock().unwrap().commands.is_empty());
    }
}

#[test]
fn owner_20261228_cancelled_job_stops_even_when_run_state_is_failed() {
    let mut project = FakeProject::default();
    project.run_state = "FAILED".into();
    project.job_status = "CANCELLED".into();
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(10))).expect("run");
    assert_eq!(report["status"], "STOPPED");
    assert_eq!(report["failureClass"], "PAUSED_OR_CANCELLED");
    assert!(shared.lock().unwrap().commands.is_empty());
}

#[test]
fn owner_20261228_auto_mode_is_required() {
    let mut project = FakeProject::default();
    project.mode = "MANUAL".into();
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(10))).expect("run");
    assert_eq!(report["status"], "STOPPED");
    assert_eq!(report["failureClass"], FAILURE_AUTHOR_DECISION);
    assert!(report["reason"].as_str().unwrap().contains("AUTO"));
    assert!(shared.lock().unwrap().commands.is_empty());
}

#[test]
fn owner_20261228_held_draft_regenerates_with_retry_of_job() {
    let mut project = FakeProject::default();
    project.setup_status = "SETUP_SAVED".into();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 10;
    project.volume_committed = 3;
    project.next_chapter = Some(json!({
        "id":"chapter-4","number":4,"volumeId":"volume-1","executionMode":"LONG_FORM"
    }));
    project.chapter_plan = Some(json!({"ref":{"artifactId":"plan-4"}}));
    project.held = Some(json!({
        "jobId":"job-held-4",
        "error":"NARRATIVE_REVIEW_REQUIRED",
        "reason":"B08_QUALITY_NOT_PASS",
        "qualityReport":{"verdict":"FAIL","verdictReasons":["结局钩子偏弱"]}
    }));
    let (gateway, shared) = FakeGateway::new(project);
    let opts = options("fake-project", Some(4));
    let report = flow::run(&gateway, &opts).expect("run");
    assert_eq!(report["status"], "TARGET_REACHED", "report={report}");
    let project = shared.lock().unwrap();
    let retry = project
        .commands
        .iter()
        .find(|command| command["type"] == "production_start")
        .expect("retry command");
    assert_eq!(retry["payload"]["retryOfJobId"], "job-held-4");
    assert_eq!(retry["payload"]["chapterId"], "chapter-4");
    assert!(project.events.iter().any(|event| {
        event["payload"]["action"] == "REGENERATE_CHAPTER"
    }));
}

#[test]
fn owner_20261228_stepwise_frontend_runs_reach_same_target_with_distinct_audit_events() {
    let mut project = FakeProject::default();
    project.setup_status = "SETUP_SAVED".into();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 5;
    project.volume_committed = 3;
    project.completion_status = "NEEDS_DECISION".into();
    let (gateway, shared) = FakeGateway::new(project);
    let mut last = Value::Null;
    let mut calls = 0;
    loop {
        calls += 1;
        assert!(calls < 100, "stepwise loop must terminate");
        let mut opts = options("fake-project", Some(5));
        opts.max_steps = 1;
        opts.requested_at = format!("2026-12-28T00:00:{:02}Z", calls % 60);
        last = flow::run(&gateway, &opts).expect("step");
        if last["status"] != "STEP_LIMIT" {
            break;
        }
    }
    assert_eq!(last["status"], "TARGET_REACHED", "last={last}");
    let project = shared.lock().unwrap();
    assert_eq!(project.committed, 5, "two more chapters committed exactly once");
    let mut produce_ids: Vec<String> = project
        .events
        .iter()
        .filter(|event| event["payload"]["action"] == "PRODUCE_CHAPTER")
        .filter_map(|event| event["eventId"].as_str().map(ToOwned::to_owned))
        .collect();
    produce_ids.sort();
    produce_ids.dedup();
    assert_eq!(
        produce_ids.len(),
        2,
        "each chapter keeps its own audit event id: {produce_ids:?}"
    );
    let mut action_ids: Vec<String> = project
        .events
        .iter()
        .map(|event| event["eventId"].as_str().unwrap_or("").to_owned())
        .collect();
    let total = action_ids.len();
    action_ids.sort();
    action_ids.dedup();
    assert_eq!(
        action_ids.len(),
        total,
        "stepwise calls must not collapse distinct audit rows"
    );
}

fn long_form_project_with_blocked_plan(run_state: &str, block_reason: Option<&str>) -> FakeProject {
    let mut project = FakeProject::default();
    project.run_state = run_state.into();
    project.block_reason = block_reason.map(ToOwned::to_owned);
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 10;
    project.volume_committed = 3;
    project.next_chapter = Some(json!({
        "id":"chapter-4","number":4,"volumeId":"volume-1","executionMode":"LONG_FORM"
    }));
    project.chapter_plan = Some(json!({"ref":{"artifactId":"plan-4"}}));
    project.held = Some(json!({
        "jobId":"job-stale-4",
        "error":"PLAN_STALE",
        "reason":"PLAN_STALE:RECOMPILE_REQUIRED",
        "qualityReport":{"verdict":"FAIL"}
    }));
    project
}

#[test]
fn rv06_plan_stale_blocked_state_recompiles_plan_instead_of_treating_as_author_pause() {
    let project = long_form_project_with_blocked_plan("BLOCKED", Some("PLAN_STALE"));
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(4))).expect("run");
    assert_eq!(report["status"], "TARGET_REACHED", "report={report}");
    let project = shared.lock().unwrap();
    assert!(project.commands.iter().any(|command| {
        command["type"] == "planning_compile_chapter_plan"
    }));
    assert!(project.events.iter().any(|event| {
        event["payload"]["action"] == "RECOMPILE_CHAPTER_PLAN"
    }));
}

#[test]
fn rv06_legacy_paused_plan_stale_is_a_system_block_not_an_author_pause() {
    let project = long_form_project_with_blocked_plan("PAUSED", Some("PLAN_STALE"));
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(4))).expect("run");
    assert_eq!(report["status"], "TARGET_REACHED", "report={report}");
    assert!(shared.lock().unwrap().commands.iter().any(|command| {
        command["type"] == "planning_compile_chapter_plan"
    }));
}

#[test]
fn rv06_retry_limit_counts_consecutive_failures_not_full_history() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 10;
    project.volume_committed = 3;
    project.next_chapter = Some(json!({
        "id":"chapter-4","number":4,"volumeId":"volume-1","executionMode":"LONG_FORM"
    }));
    project.chapter_plan = Some(json!({"ref":{"artifactId":"plan-4"}}));
    project.fail_production = Some("PROVIDER_TIMEOUT".into());
    // Old history: two failures, then a successful commit for this chapter.
    project.events = vec![
        json!({"eventId":"e1","eventType":"AUTOPILOT_FAILURE","payload":{"action":"FAILURE","target":"chapter-4","failure":{"class":"AUTO_RETRY"}}}),
        json!({"eventId":"e2","eventType":"AUTOPILOT_FAILURE","payload":{"action":"FAILURE","target":"chapter-4","failure":{"class":"AUTO_RETRY"}}}),
        json!({"eventId":"e3","eventType":"AUTOPILOT_ACTION","payload":{"action":"PRODUCE_CHAPTER","target":"chapter-4","finalStatus":"committed"}}),
    ];
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(4))).expect("run");
    assert_eq!(report["status"], "STOPPED", "report={report}");
    let production_calls = shared
        .lock()
        .unwrap()
        .commands
        .iter()
        .filter(|command| command["type"] == "production_start")
        .count();
    assert_eq!(production_calls, 3, "consecutive failure budget must reset after a commit");
}

#[test]
fn rv14c_project_level_failure_count_ignores_chapter_history_and_resets() {
    let mut project = FakeProject::default();
    project.fail_story_directions = Some("PROVIDER_TIMEOUT".into());
    project.events = vec![
        json!({"payload":{"action":"FAILURE","target":null,"failure":{"class":"AUTO_RETRY"}}}),
        json!({"payload":{"action":"SAVE_STORY_SETUP","target":null,"finalStatus":"committed"}}),
        json!({"payload":{"action":"FAILURE","target":"chapter-4","failure":{"class":"AUTO_RETRY"}}}),
    ];
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", None)).expect("run");
    assert_eq!(report["status"], "STOPPED", "report={report}");
    assert_eq!(report["failureClass"], "CONSECUTIVE_FAILURE_THRESHOLD");
    let calls = shared
        .lock()
        .unwrap()
        .commands
        .iter()
        .filter(|command| command["type"] == "story_directions_generate")
        .count();
    assert_eq!(
        calls, 3,
        "project-level failures must reset after a committed action and ignore chapter failures"
    );
}

#[test]
fn rv06_auto_ack_does_not_acknowledge_a_reminder_for_another_chapter() {
    let mut project = FakeProject::default();
    project.opening_ready = true;
    project.opening_completed = 3;
    project.committed = 3;
    project.signing_status = "PASS".into();
    project.signing_confirmed = true;
    project.book_plan_status = "APPROVED".into();
    project.volume_planned = 10;
    project.volume_committed = 3;
    project.next_chapter = Some(json!({
        "id":"chapter-4","number":4,"volumeId":"volume-1","executionMode":"LONG_FORM"
    }));
    project.chapter_plan = Some(json!({"ref":{"artifactId":"plan-4"}}));
    project.decisions = vec![json!({
        "id":"decision-old-chapter",
        "decisionType":"AUDIT_REMINDER",
        "title":"第 3 章有 1 条内容需要你留意",
        "summary":"审计提醒",
        "category":"审计提醒",
        "rememberable":false,
        "chapterId":"chapter-3"
    })];
    let (gateway, shared) = FakeGateway::new(project);
    let report = flow::run(&gateway, &options("fake-project", Some(4))).expect("run");
    assert_eq!(report["status"], "STOPPED", "report={report}");
    let project = shared.lock().unwrap();
    assert!(
        !project
            .commands
            .iter()
            .any(|command| command["type"] == "decision_submit"),
        "reminder for another chapter must stay for the author"
    );
}

#[test]
fn rv06_chapter_goal_review_reminder_is_not_routine_auto_acknowledged() {
    let decision = json!({
        "decisionType":"AUDIT_REMINDER",
        "title":"第 4 章有 1 条内容需要你留意",
        "summary":"本章目标里的「查明真相」在正文里没有出现",
        "rememberable":false
    });
    assert!(!super::policy::is_routine_auto_decision(&decision));
}
