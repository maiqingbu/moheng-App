use serde_json::Value;

pub const EVENT_ACTION: &str = "AUTOPILOT_ACTION";
pub const EVENT_STOPPED: &str = "AUTOPILOT_STOPPED";
pub const EVENT_COMPLETED: &str = "AUTOPILOT_COMPLETED";
pub const EVENT_FAILURE: &str = "AUTOPILOT_FAILURE";

/// AutoPilot talks to the rest of the system only through existing queries,
/// existing commands, persistent audit events, and the existing export service.
pub trait AutoPilotGateway {
    fn query(&self, name: &str, request: Value) -> Result<Value, String>;

    /// Executes one existing command. An empty `project_id` is used only for
    /// `project_create_from_idea` (no project revision exists yet).
    fn command(
        &self,
        project_id: &str,
        command_id: &str,
        idempotency_key: &str,
        command_type: &str,
        payload: Value,
    ) -> Result<Value, String>;

    fn record_event(
        &self,
        project_id: &str,
        event_id: &str,
        event_type: &str,
        payload: Value,
    ) -> Result<(), String>;

    fn load_events(&self, project_id: &str) -> Result<Vec<Value>, String>;

    fn export_project(&self, project_id: &str, request_id: &str) -> Result<Value, String>;
}

pub fn stable_command_id(project_id: &str, label: &str) -> String {
    format!("autopilot:{project_id}:{label}")
}

pub fn action_recorded(events: &[Value], action: &str, target: Option<&str>) -> bool {
    events.iter().any(|event| {
        event["action"].as_str() == Some(action)
            && target.is_none_or(|wanted| event["target"].as_str() == Some(wanted))
    })
}

pub fn action_count(events: &[Value], action: &str, target: Option<&str>) -> u32 {
    events
        .iter()
        .filter(|event| {
            event["action"].as_str() == Some(action)
                && target.is_none_or(|wanted| event["target"].as_str() == Some(wanted))
        })
        .count() as u32
}
