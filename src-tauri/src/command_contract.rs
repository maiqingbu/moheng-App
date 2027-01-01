//! P1 command input contracts (`contracts/schemas/command/command-payloads-r1.schema.json`).
//!
//! Every write command dispatched by `commands::execute_command_impl` validates
//! its payload against the shared JSON Schema before reaching its handler.
//! The schema is the single source of truth for field names and types; the
//! generated validator lives in `generated::contracts` for TS/Rust consumers.
//!
//! Contract failures keep the existing typed error prefix `IPC_INVALID:` and
//! name the offending payload path (`IPC_INVALID:payload.jobId`), matching the
//! error strings handlers already returned for missing payload fields.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::OnceLock;

const SCHEMA_SOURCE: &str = include_str!("../../contracts/schemas/command/command-payloads-r1.schema.json");

struct Contract {
    validator: jsonschema::Validator,
    commands: BTreeSet<String>,
}

fn contract() -> &'static Contract {
    static CONTRACT: OnceLock<Contract> = OnceLock::new();
    CONTRACT.get_or_init(|| {
        let schema: Value =
            serde_json::from_str(SCHEMA_SOURCE).expect("command payload schema is JSON");
        let commands = schema
            .pointer("/properties/commandType/enum")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
        let validator = jsonschema::draft202012::new(&schema)
            .expect("command payload schema is a valid Draft 2020-12 schema");
        Contract {
            validator,
            commands,
        }
    })
}

/// Validates one command request's payload. Commands outside the contract
/// (unsupported types) are left to the dispatcher's `IPC_UNSUPPORTED` reply.
pub fn validate_command_payload(command_type: &str, request: &Value) -> Result<(), String> {
    let contract = contract();
    if !contract.commands.contains(command_type) {
        return Ok(());
    }
    let payload = request
        .get("payload")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if !payload.is_object() {
        return Err("IPC_INVALID:payload".into());
    }
    let document = json!({"commandType": command_type, "payload": payload});
    let Some(error) = contract.validator.iter_errors(&document).next() else {
        return Ok(());
    };
    Err(format!("IPC_INVALID:{}", error_path(&error)))
}

fn error_path(error: &jsonschema::ValidationError<'_>) -> String {
    let pointer = match error.kind() {
        jsonschema::error::ValidationErrorKind::Required { property } => {
            let parent = error.instance_path().as_str().trim_end_matches('/');
            let property = property.as_str().unwrap_or_default();
            format!("{parent}/{property}")
        }
        _ => error.instance_path().as_str().to_string(),
    };
    let path = pointer
        .trim_matches('/')
        .replace('/', ".");
    if path.is_empty() {
        "payload".to_owned()
    } else {
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(command_type: &str, payload: Value) -> Value {
        json!({
            "type": command_type,
            "commandId": "CMD-test",
            "projectId": "prj:test",
            "idempotencyKey": "CMD-test",
            "expectedRevision": 0,
            "requestedAt": "2026-01-01T00:00:00Z",
            "payload": payload
        })
    }

    #[test]
    fn missing_or_mistyped_payload_fields_report_the_existing_typed_error() {
        assert_eq!(
            validate_command_payload("production_pause", &request("production_pause", json!({}))),
            Err("IPC_INVALID:payload.jobId".to_string())
        );
        assert_eq!(
            validate_command_payload(
                "decision_submit",
                &request("decision_submit", json!({"decisionId": 7}))
            ),
            Err("IPC_INVALID:payload.decisionId".to_string())
        );
        assert_eq!(
            validate_command_payload(
                "production_start",
                &request("production_start", json!({"chapterId": 7}))
            ),
            Err("IPC_INVALID:payload.chapterId".to_string())
        );
    }

    #[test]
    fn payload_contract_accepts_valid_requests_and_keeps_forward_compatible_fields() {
        assert!(validate_command_payload(
            "production_start",
            &request(
                "production_start",
                json!({
                    "chapterId": "ch:1",
                    "entityIds": [],
                    "references": [],
                    "chapterLengthRange": {"min": 2000, "max": 3000},
                    "futureField": {"kept": true}
                })
            )
        )
        .is_ok());
        assert!(validate_command_payload("opening_start_creating", &request("opening_start_creating", json!({}))).is_ok());
        assert!(validate_command_payload("production_pause", &request("production_pause", json!({"jobId": "job:1"}))).is_ok());
        // Unsupported command types stay with the dispatcher's IPC_UNSUPPORTED reply.
        assert!(validate_command_payload("not_a_command", &request("not_a_command", json!({}))).is_ok());
        assert_eq!(
            validate_command_payload("project_rename", &request("project_rename", json!("title"))),
            Err("IPC_INVALID:payload".to_string())
        );
    }

    #[test]
    fn contract_covers_every_write_command_arm() {
        let contract = contract();
        for command in [
            "settings_save",
            "global_settings_save",
            "model_pricing_save",
            "decision_submit",
            "autopilot_run",
            "production_start",
            "production_pause",
            "production_resume",
            "production_cancel",
            "repair_execute",
            "change_request_create",
            "impact_preflight",
            "retcon_apply",
            "volume_close",
            "volume_handoff",
            "endgame_contract_create",
            "complete_book",
            "project_create_from_idea",
            "project_create_from_market",
            "backup_restore",
            "signing_retry",
            "planning_finalize_book_plan",
        ] {
            assert!(contract.commands.contains(command), "missing contract for {command}");
        }
        assert!(contract.commands.contains("zhuque_result_record"));
        assert_eq!(contract.commands.len(), 74);
    }
}
