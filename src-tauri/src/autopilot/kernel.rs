use super::flow;
use super::gateway::AutoPilotGateway;
use super::policy::AutoPilotOptions;
use crate::commands::{self, KernelState};
use serde_json::{json, Value};

const DEFAULT_NOW: &str = "2026-12-28T00:00:00Z";

pub struct KernelAutoPilotGateway<'a> {
    state: &'a KernelState,
    requested_at: String,
}

impl<'a> KernelAutoPilotGateway<'a> {
    pub fn new(state: &'a KernelState, requested_at: &str) -> Self {
        Self {
            state,
            requested_at: requested_at.to_owned(),
        }
    }

    fn project_id_from(request: &Value) -> String {
        request
            .get("projectId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    }
}

impl AutoPilotGateway for KernelAutoPilotGateway<'_> {
    fn query(&self, name: &str, request: Value) -> Result<Value, String> {
        let project_id = Self::project_id_from(&request);
        match name {
            "overview" => commands::query_project_overview_impl(self.state, request),
            "story_directions" => commands::query_story_directions_impl(self.state, request),
            "story_setup" => commands::query_story_setup_impl(self.state, request),
            "opening_ready" => commands::query_opening_ready_impl(
                self.state,
                json!({"request": request}),
            ),
            "production_center" => commands::query_production_center_impl(self.state, request),
            "volume_list" => commands::query_volume_list_impl(self.state, request),
            "completion_status" => commands::query_completion_status_impl(self.state, request),
            "decisions" => commands::query_decisions_impl(self.state, request),
            other => {
                let _ = project_id;
                Err(format!("AUTOPILOT_UNKNOWN_QUERY:{other}"))
            }
        }
    }

    fn command(
        &self,
        project_id: &str,
        command_id: &str,
        idempotency_key: &str,
        command_type: &str,
        payload: Value,
    ) -> Result<Value, String> {
        let mut request = json!({
            "type": command_type,
            "commandId": command_id,
            "idempotencyKey": idempotency_key,
            "requestedAt": self.requested_at,
            "payload": payload
        });
        if !project_id.is_empty() {
            let revision = self
                .state
                .manager
                .project_revision(project_id)
                .map_err(|error| error.to_string())?;
            request["projectId"] = json!(project_id);
            request["expectedRevision"] = json!(revision);
        }
        commands::execute_command_impl(self.state, request)
    }

    fn record_event(
        &self,
        project_id: &str,
        event_id: &str,
        event_type: &str,
        payload: Value,
    ) -> Result<(), String> {
        let handle = self
            .state
            .manager
            .open(project_id, "", &self.requested_at)
            .map_err(|error| error.to_string())?;
        crate::repositories::runtime::persist_autopilot_event(
            &handle,
            project_id,
            event_id,
            event_type,
            &payload,
            &self.requested_at,
        )
    }

    fn load_events(&self, project_id: &str) -> Result<Vec<Value>, String> {
        self.state.manager.with_read_connection(project_id, &self.requested_at, |connection| {
            crate::repositories::runtime::load_autopilot_events(connection, project_id)
                .map_err(crate::project_db::ManagerError::ProjectCommand)
        }).map_err(|error| error.to_string())
    }

    fn export_project(&self, project_id: &str, request_id: &str) -> Result<Value, String> {
        let handle = self
            .state
            .manager
            .open(project_id, "", &self.requested_at)
            .map_err(|error| error.to_string())?;
        let project_dir = self
            .state
            .manager
            .project_directory(project_id)
            .map_err(|error| error.to_string())?;
        let receipt = crate::export::create_export(
            &handle,
            &project_dir,
            project_id,
            request_id,
            "TXT",
            None,
            None,
        )?;
        serde_json::to_value(receipt).map_err(|error| error.to_string())
    }
}

pub fn run_autopilot_command_impl(
    state: &KernelState,
    request: &Value,
    envelope_project_id: Option<&str>,
    requested_at: &str,
) -> Result<Value, String> {
    let mut payload = request
        .get("payload")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if payload.get("projectId").is_none() {
        if let Some(project_id) = envelope_project_id {
            payload["projectId"] = json!(project_id);
        }
    }
    let options = AutoPilotOptions::from_payload(&payload, requested_at)?;
    let gateway = KernelAutoPilotGateway::new(state, &options.requested_at);
    flow::run(&gateway, &options)
}

pub fn query_autopilot_status_impl(
    state: &KernelState,
    request: Value,
) -> Result<Value, String> {
    let project_id = request
        .get("projectId")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "IPC_INVALID:projectId".to_string())?
        .to_owned();
    let gateway = KernelAutoPilotGateway::new(state, DEFAULT_NOW);
    let events = gateway.load_events(&project_id)?;
    let actions: Vec<Value> = events
        .iter()
        .filter(|event| event["action"].as_str() != Some("FAILURE"))
        .cloned()
        .collect();
    let last_failure = events
        .iter()
        .rev()
        .find(|event| event["failure"].is_object())
        .cloned();
    let overview = gateway.query("overview", json!({"projectId": project_id}))?;
    let decisions = gateway
        .query(
            "decisions",
            json!({"projectId": project_id, "status":"pending", "pageSize":100}),
        )
        .unwrap_or_else(|_| json!({"items":[]}));
    let center = gateway
        .query(
            "production_center",
            json!({"projectId": project_id, "scope":"PROJECT", "pageSize":50}),
        )
        .unwrap_or_else(|_| json!({}));
    let project = &overview["project"];
    let mode = project["mode"].as_str().unwrap_or("");
    let run_state = project["runState"].as_str().unwrap_or("");
    let block_reason = project["blockReason"].as_str().unwrap_or("");
    let author_paused_or_cancelled = run_state == "CANCELLED"
        || (run_state == "PAUSED" && block_reason != "PLAN_STALE");
    // Only decisions the author must handle block auto mode; routine audit
    // reminders stay in the flow's auto-acknowledge path (D2).
    let pending_decisions: Vec<Value> = decisions["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|decision| !super::policy::is_routine_auto_decision(decision))
        .collect();
    Ok(json!({
        "projectId": project_id,
        "mode": mode,
        "runState": run_state,
        "blockReason": project["blockReason"],
        "phase": project["phase"],
        "signingStatus": project["signingStatus"],
        "committedChapters": center["committedChapters"].as_i64().unwrap_or(project["committedChapters"].as_i64().unwrap_or(0)),
        "nextChapter": center["nextChapter"],
        "productionStage": center["productionStage"],
        "waiting": center["isActive"].as_bool().unwrap_or(false) || run_state == "ACTIVE",
        "canResume": mode.eq_ignore_ascii_case("AUTO") && !author_paused_or_cancelled,
        "pendingDecisions": pending_decisions,
        "requiresAuthor": !pending_decisions.is_empty(),
        "actions": actions,
        "lastFailure": last_failure
    }))
}
