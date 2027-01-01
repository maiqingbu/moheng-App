//! S1-A AutoPilot orchestration service.
//!
//! The service is an application-layer state machine: every step is rebuilt
//! from existing projections, advances through existing commands, and records
//! auditable actions in the existing `production_events` table. It adds no
//! tables, migrations, engines, or error codes.

pub mod flow;
pub mod gateway;
pub mod kernel;
pub mod policy;
pub mod queue;

pub use gateway::{
    AutoPilotGateway, EVENT_ACTION, EVENT_COMPLETED, EVENT_FAILURE, EVENT_STOPPED,
};
pub use kernel::{query_autopilot_status_impl, run_autopilot_command_impl};
pub use queue::run_autopilot_queue_impl;
pub use policy::{
    classify_failure, AutoPilotOptions, FailureClassification, FAILURE_AUTHOR_DECISION,
    FAILURE_AUTO_REGENERATE, FAILURE_AUTO_REPLAN, FAILURE_AUTO_RETRY, FAILURE_BUDGET_OR_QUOTA,
    FAILURE_FACT_OR_PLOT, FAILURE_THRESHOLD, FAILURE_UNKNOWN_REMOTE,
};

#[cfg(test)]
mod tests;
