use crate::commit::CommitService;
use crate::generated::types::{
    ArtifactEnvelope, ArtifactRef, CommitBundle, CommitReceipt, ContextManifestR1,
    ContextManifestR1Budget, EvidenceRef, OmittedSource, SourceRef, VolumeProgressProjection,
    VolumeProgressProjectionPlanningPressure,
};
use crate::hash::sha256_canonical;
use crate::repositories::narrative::{
    CanonEventRecord, CanonFactRecord, EvidenceRecord, ForeshadowRecord, KnowledgeRecord,
    MysteryRecord, ObligationRecord, RelationRecord, TaskStateRecord,
};
use libsql_rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ContextHardSource {
    Canon,
    Continuity,
    Contract,
    Evidence,
    Knowledge,
    Reservation,
    Task,
    Unknown,
}

impl ContextHardSource {
    pub fn code(self) -> &'static str {
        match self {
            Self::Canon => "CANON",
            Self::Continuity => "CONTINUITY",
            Self::Contract => "CONTRACT",
            Self::Evidence => "EVIDENCE",
            Self::Knowledge => "KNOWLEDGE",
            Self::Reservation => "RESERVATION",
            Self::Task => "TASK",
            Self::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeBounds {
    pub project_id: String,
    pub entity_ids: Vec<String>,
    pub volume_id: Option<String>,
    pub chapter_id: Option<String>,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CurrentNarrativeStateView {
    pub bounds: RuntimeBounds,
    pub facts: Vec<CanonFactRecord>,
    pub relations: Vec<RelationRecord>,
    pub knowledge: Vec<KnowledgeRecord>,
    pub events: Vec<CanonEventRecord>,
    pub active_responsibilities: Vec<ObligationRecord>,
    pub world_time: Option<String>,
    pub source_refs: Vec<SourceRef>,
    pub truncated: bool,
    #[serde(skip)]
    pub truncated_sources: BTreeSet<ContextHardSource>,
}

impl CurrentNarrativeStateView {
    pub fn from_records(
        bounds: RuntimeBounds,
        facts: Vec<CanonFactRecord>,
        relations: Vec<RelationRecord>,
        knowledge: Vec<KnowledgeRecord>,
        events: Vec<CanonEventRecord>,
        active_responsibilities: Vec<ObligationRecord>,
        truncated: bool,
    ) -> Self {
        let world_time = events
            .iter()
            .filter_map(|event| event.story_time.clone())
            .max();
        let mut source_refs = BTreeSet::new();
        for fact in &facts {
            source_refs.insert(fact.fact_id.clone());
        }
        for relation in &relations {
            source_refs.insert(relation.relation_id.clone());
        }
        for knowledge in &knowledge {
            source_refs.insert(knowledge.knowledge_id.clone());
        }
        for event in &events {
            source_refs.insert(event.event_id.clone());
        }
        for obligation in &active_responsibilities {
            source_refs.insert(obligation.obligation_id.clone());
        }
        let truncated_sources = if truncated {
            [ContextHardSource::Unknown].into_iter().collect()
        } else {
            BTreeSet::new()
        };
        Self {
            bounds,
            facts,
            relations,
            knowledge,
            events,
            active_responsibilities,
            world_time,
            source_refs: source_refs
                .into_iter()
                .map(|ref_value| SourceRef {
                    kind: "authority".into(),
                    ref_: ref_value,
                })
                .collect(),
            truncated,
            truncated_sources,
        }
    }

    pub fn mark_truncated(&mut self, source: ContextHardSource) {
        self.truncated = true;
        self.truncated_sources.insert(source);
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResumeContext {
    pub present_entities: BTreeSet<String>,
    pub acquired_facts: BTreeSet<String>,
    pub satisfied_tasks: BTreeSet<String>,
    pub meetings: BTreeSet<(String, String)>,
    pub current_chapter: i64,
    pub current_volume: Option<String>,
}

pub fn evaluate_resume_condition(
    condition: &Value,
    context: &ResumeContext,
) -> Result<bool, String> {
    let object = condition
        .as_object()
        .ok_or_else(|| "resume condition must be an object".to_string())?;
    let kind = object
        .get("kind")
        .and_then(Value::as_str)
        .filter(|kind| !kind.is_empty())
        .ok_or_else(|| "resume condition requires kind".to_string())?;
    let value = object
        .get("value")
        .ok_or_else(|| "resume condition requires value".to_string())?;
    match kind {
        "NEXT_MEETING" => {
            let value = value
                .as_object()
                .ok_or_else(|| "NEXT_MEETING value must be an object".to_string())?;
            let a = value
                .get("entityA")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| "NEXT_MEETING requires entityA".to_string())?;
            let b = value
                .get("entityB")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| "NEXT_MEETING requires entityB".to_string())?;
            Ok(context.meetings.contains(&(a.to_string(), b.to_string()))
                || context.meetings.contains(&(b.to_string(), a.to_string())))
        }
        "ENTITY_PRESENT" => Ok(context.present_entities.contains(
            value
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("ENTITY_PRESENT value must be a non-empty id")?,
        )),
        "KNOWLEDGE_ACQUIRED" => Ok(context.acquired_facts.contains(
            value
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("KNOWLEDGE_ACQUIRED value must be a non-empty fact id")?,
        )),
        "TASK_SATISFIED" => Ok(context.satisfied_tasks.contains(
            value
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("TASK_SATISFIED value must be a non-empty task id")?,
        )),
        "AFTER_CHAPTER" => {
            let chapter = value
                .as_i64()
                .filter(|chapter| *chapter >= 0)
                .ok_or_else(|| "AFTER_CHAPTER value must be a non-negative integer".to_string())?;
            Ok(context.current_chapter >= chapter)
        }
        "IN_VOLUME" => Ok(context.current_volume.as_deref()
            == Some(
                value
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or("IN_VOLUME value must be a non-empty volume id")?,
            )),
        _ => Err(format!("unknown resume condition kind: {kind}")),
    }
}

pub fn validate_resume_condition(condition: &Value) -> Result<(), String> {
    evaluate_resume_condition(condition, &ResumeContext::default()).map(|_| ())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContinuityThreadView {
    pub thread_id: String,
    pub thread_class: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub fulfillment_object: Option<String>,
    pub logical_status: String,
    pub source_event_ref: Option<String>,
    pub evidence_refs: Vec<EvidenceRef>,
    pub participant_entities: Vec<String>,
    pub resume_condition: Value,
    pub authority_level: String,
    pub current_disposition: String,
    pub source_refs: Vec<SourceRef>,
}

fn evidence_ref(record: &EvidenceRecord) -> EvidenceRef {
    EvidenceRef {
        artifact_id: record.source_artifact_id.clone(),
        version: record.version,
        range_start: record.range_start,
        range_end: record.range_end,
        quote: record.quote.clone(),
    }
}

type EvidenceRefIdentity = (String, i64, Option<i64>, Option<i64>, Option<String>);

fn evidence_ref_identity(reference: &EvidenceRef) -> EvidenceRefIdentity {
    (
        reference.artifact_id.clone(),
        reference.version,
        reference.range_start,
        reference.range_end,
        reference.quote.clone(),
    )
}

fn append_indexed_evidence_refs(
    first_indices: &[usize],
    second_indices: &[usize],
    evidence: &[EvidenceRecord],
    evidence_refs: &mut Vec<EvidenceRef>,
    seen: &mut HashSet<EvidenceRefIdentity>,
) {
    let (mut first, mut second) = (0, 0);
    while first < first_indices.len() || second < second_indices.len() {
        let index = match (
            first_indices.get(first).copied(),
            second_indices.get(second).copied(),
        ) {
            (Some(left), Some(right)) if left == right => {
                first += 1;
                second += 1;
                left
            }
            (Some(left), Some(right)) if left < right => {
                first += 1;
                left
            }
            (Some(_), Some(right)) => {
                second += 1;
                right
            }
            (Some(left), None) => {
                first += 1;
                left
            }
            (None, Some(right)) => {
                second += 1;
                right
            }
            (None, None) => break,
        };
        let reference = evidence_ref(&evidence[index]);
        if seen.insert(evidence_ref_identity(&reference)) {
            evidence_refs.push(reference);
        }
    }
}

pub fn build_continuity_threads(
    obligations: &[ObligationRecord],
    foreshadows: &[ForeshadowRecord],
    mysteries: &[MysteryRecord],
    evidence: &[EvidenceRecord],
    resume_context: &ResumeContext,
) -> Result<Vec<ContinuityThreadView>, String> {
    let mut evidence_by_fact: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut evidence_by_event: HashMap<&str, Vec<usize>> = HashMap::new();
    if !obligations.is_empty() {
        for (index, item) in evidence.iter().enumerate() {
            if let Some(fact_id) = item.fact_id.as_deref() {
                evidence_by_fact.entry(fact_id).or_default().push(index);
            }
            if let Some(event_id) = item.event_id.as_deref() {
                evidence_by_event.entry(event_id).or_default().push(index);
            }
        }
    }

    let mut result = Vec::new();
    for obligation in obligations {
        let logical_status = match obligation.lifecycle.as_str() {
            "RESOLVED" | "RECOVERED" => "RESOLVED",
            "ABANDONED" => "ABANDONED",
            "APPROVED" | "PLANTED" | "PROGRESSING" => {
                // Storage represents a candidate without a trigger as an empty object.
                let candidate_without_trigger = obligation.authority_level == "C"
                    && obligation.obligation_type == "CONTINUITY_CANDIDATE"
                    && obligation.resume_condition.as_object().is_some_and(serde_json::Map::is_empty);
                if candidate_without_trigger
                    || evaluate_resume_condition(&obligation.resume_condition, resume_context)?
                {
                    "OPEN"
                } else {
                    "SUSPENDED"
                }
            }
            _ => {
                return Err(format!(
                    "unknown obligation lifecycle: {}",
                    obligation.lifecycle
                ))
            }
        };
        let mut evidence_refs = obligation.evidence_refs.clone();
        let mut seen = evidence_refs
            .iter()
            .map(evidence_ref_identity)
            .collect::<HashSet<_>>();
        let fact_indices = evidence_by_fact
            .get(obligation.obligation_id.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default();
        let event_indices = obligation
            .source_event_id
            .as_deref()
            .and_then(|event_id| evidence_by_event.get(event_id))
            .map(Vec::as_slice)
            .unwrap_or_default();
        append_indexed_evidence_refs(
            fact_indices,
            event_indices,
            evidence,
            &mut evidence_refs,
            &mut seen,
        );
        result.push(ContinuityThreadView {
            thread_id: format!("thread:{}", obligation.obligation_id),
            thread_class: obligation.obligation_type.clone(),
            description: obligation.description.clone(),
            fulfillment_object: obligation.fulfillment_object.clone(),
            logical_status: logical_status.into(),
            source_event_ref: obligation
                .source_event_id
                .clone()
                .map(|id| format!("event:{id}")),
            evidence_refs,
            participant_entities: obligation.participant_entities.clone(),
            resume_condition: obligation.resume_condition.clone(),
            authority_level: obligation.authority_level.clone(),
            current_disposition: obligation.lifecycle.clone(),
            source_refs: vec![SourceRef {
                kind: "obligation".into(),
                ref_: obligation.obligation_id.clone(),
            }],
        });
    }
    for foreshadow in foreshadows {
        let logical_status = match foreshadow.status.as_str() {
            "RESOLVED" | "RECOVERED" => "RESOLVED",
            "ABANDONED" => "ABANDONED",
            "PLANTED" | "REINFORCED" | "STALE" => "OPEN",
            other => return Err(format!("unknown foreshadow status: {other}")),
        };
        result.push(ContinuityThreadView { thread_id: format!("thread:{}", foreshadow.foreshadow_id), thread_class: "FORESHADOW".into(), description: foreshadow.intent.clone(), fulfillment_object: foreshadow.secret_payload_ref.clone(), logical_status: logical_status.into(), source_event_ref: None, evidence_refs: Vec::new(), participant_entities: Vec::new(), resume_condition: json!({"kind":"ENTITY_PRESENT","value":foreshadow.secret_payload_ref}), authority_level: "C".into(), current_disposition: foreshadow.status.clone(), source_refs: vec![SourceRef { kind: "foreshadow".into(), ref_: foreshadow.foreshadow_id.clone() }] });
    }
    for mystery in mysteries {
        let logical_status = match mystery.status.as_str() {
            "RESOLVED" | "RECOVERED" => "RESOLVED",
            "ABANDONED" => "ABANDONED",
            "OPEN" | "PROGRESSING" => "OPEN",
            other => return Err(format!("unknown mystery status: {other}")),
        };
        result.push(ContinuityThreadView {
            thread_id: format!("thread:{}", mystery.mystery_id),
            thread_class: mystery.mystery_type.clone(),
            description: mystery.mystery_type.clone(),
            fulfillment_object: mystery.core_fact_id.clone(),
            logical_status: logical_status.into(),
            source_event_ref: None,
            evidence_refs: Vec::new(),
            participant_entities: Vec::new(),
            resume_condition: Value::Null,
            authority_level: "C".into(),
            current_disposition: mystery.status.clone(),
            source_refs: vec![SourceRef {
                kind: "mystery".into(),
                ref_: mystery.mystery_id.clone(),
            }],
        });
    }
    result.sort_by(|left, right| left.thread_id.cmp(&right.thread_id));
    Ok(result)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VolumeProgressInput {
    pub volume_id: String,
    pub remaining_chapter_capacity: i64,
    pub tasks: Vec<TaskStateRecord>,
    pub planning_pressure: VolumeProgressProjectionPlanningPressure,
    pub generated_revision: i64,
}

pub fn build_volume_progress(input: VolumeProgressInput) -> VolumeProgressProjection {
    let mut active = Vec::new();
    let mut blocked = Vec::new();
    for task in &input.tasks {
        match task.value.get("status").and_then(Value::as_str) {
            Some("ACTIVE") => active.push(task.state_id.clone()),
            Some("BLOCKED") => blocked.push(task.state_id.clone()),
            _ => {}
        }
    }
    active.sort();
    blocked.sort();
    VolumeProgressProjection {
        volume_id: input.volume_id,
        active_task_ids: active,
        blocked_task_ids: blocked,
        remaining_chapter_capacity: input.remaining_chapter_capacity.max(0),
        planning_pressure: input.planning_pressure,
        generated_revision: input.generated_revision,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GoalContractField {
    pub field_path: String,
    pub source_ref: ArtifactRef,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_source_refs: Vec<ArtifactRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_field_paths: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContextPlanTask {
    pub task_ref: String,
    pub contract: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContextCompilerInput {
    pub execution_mode: String,
    pub project_revision: i64,
    pub goal_contract_refs: Vec<ArtifactRef>,
    pub goal_contract_fields: Vec<GoalContractField>,
    pub state: CurrentNarrativeStateView,
    pub continuity_threads: Vec<ContinuityThreadView>,
    pub plan_task_refs: Vec<String>,
    pub plan_task_contexts: Vec<ContextPlanTask>,
    pub task_states: Vec<TaskStateRecord>,
    pub active_task_refs: Vec<String>,
    pub future_reservation_refs: Vec<String>,
    pub selected_evidence: Vec<EvidenceRef>,
    pub omitted_soft_sources: Vec<OmittedSource>,
    pub hard_tokens: i64,
    pub soft_tokens: i64,
}

pub fn context_hard_scope(input: &ContextCompilerInput) -> Value {
    let responsibility_refs = input
        .goal_contract_fields
        .iter()
        .find(|field| {
            field.field_path == "volumeIntent.crossVolumeResponsibilityRefs"
                || field
                    .additional_field_paths
                    .iter()
                    .any(|path| path == "volumeIntent.crossVolumeResponsibilityRefs")
        })
        .and_then(|field| field.value.as_array())
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| {
            input
                .continuity_threads
                .iter()
                .map(|thread| thread.thread_id.clone())
                .collect()
        });
    json!({
        "taskRefs":input.plan_task_refs,
        "responsibilityRefs":responsibility_refs,
        "reservationRefs":input.future_reservation_refs,
        "entityRefs":input.state.bounds.entity_ids
    })
}

pub const CONTEXT_HARD_TOKEN_LIMIT: i64 = 8192;
pub const CONTEXT_HARD_SERIALIZED_BYTE_LIMIT: usize = 65536;
pub const CONTEXT_COMPILER_VERSION: &str = "b06-context-compiler.r8";
pub const CONTEXT_DIGEST_ALGORITHM_VERSION: &str = "sha256-canonical.r2";
pub const CONTEXT_HARD_BUDGET_POLICY_VERSION: &str = "b06-hard-budget.r4";
/// QC-1: how many facts, relations and knowledge items a context's state
/// may load before `fit_context_hard_budget` trims them to the budget.
pub const STATE_SOURCE_LIMIT: i64 = 1_000;
/// Why a fact, relation or knowledge item was left out of a context.
const TRIMMED_REASON: &str = "上下文预算：较旧或较次要的设定这次不带入，仍在作品档案里。";
pub const CONTEXT_TOKEN_ESTIMATOR_VERSION: &str = "unicode-scalar-ascii-triplets.r1";
pub const CONTEXT_HARD_CONTRACT_CLASSIFICATION_VERSION: &str = "b06-contract-hard-fields.r3";
pub const OPENING_HARD_CONTRACT_FIELDS: &[&str] = &[
    "StoryConstitution.storyCore.protagonist",
    "StoryConstitution.storyCore.desire",
    "StoryConstitution.storyCore.mechanism",
    "StoryConstitution.storyCore.conflict",
    "StoryConstitution.storyCore.readerPromise",
    "StoryConstitution.storyCore.worldRules",
    "StoryConstitution.storyCore.forbiddenReveals",
    "MainContract.hardRules",
    "OpeningContract.firstChapterGoal",
    "OpeningContract.firstThreeChapterPromise",
    "OpeningContract.forbiddenReveals",
];
pub const LONG_FORM_HARD_CONTRACT_FIELDS: &[&str] = &[
    "StoryConstitution.storyCore.worldRules",
    "StoryConstitution.storyCore.mechanism",
    "StoryConstitution.storyCore.forbiddenReveals",
    "MainContract.hardRules",
    "BookPlan.futureReservations.applicable",
    "VolumeIntent.mustAchieve",
    "VolumeIntent.mustNotBreak",
    "VolumeIntent.requiredExitConditions",
    "VolumeIntent.futureReservationRefs",
    "VolumeIntent.crossVolumeResponsibilityRefs",
];
pub const LONG_FORM_OPENING_CANON_REFERENCE_RULES: &[&str] = &[
    "source=BookPlan.openingCanonRefs;fields=VolumeIntent.mustAchieve,VolumeIntent.mustNotBreak;hard=id+canonRefs;description=SOFT_CANON_DUPLICATE",
    "source=BookPlan.openingCanonRefs;opening-owner-items;hard=canonicalRefsOnly;description=SOFT_CANON_DUPLICATE",
];

/// Projects only current-volume or earlier reservations from a BookPlan into
/// the LONG_FORM contract set. Volume IDs are resolved by the authority
/// repository before calling this pure classifier.
pub fn project_applicable_future_reservations(
    book_plan: &Value,
    current_volume_no: i64,
    volume_numbers: &BTreeMap<String, i64>,
    explicit_refs: &BTreeSet<String>,
    revealed_refs: &BTreeSet<String>,
) -> Result<(Vec<Value>, usize), String> {
    let reservations = book_plan
        .get("futureReservations")
        .and_then(Value::as_array)
        .ok_or_else(|| "CONTEXT_SOURCE_UNAVAILABLE|source=CONTRACT|scope=LONG_FORM".to_string())?;
    let mut applicable = BTreeMap::new();
    let mut excluded = 0usize;
    for item in reservations {
        let unavailable =
            || "CONTEXT_SOURCE_UNAVAILABLE|source=CONTRACT|scope=LONG_FORM".to_string();
        let reservation_id = item
            .get("reservationId")
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(unavailable)?;
        let reserved_for_no = item.get("reservedForVolumeNo").and_then(Value::as_i64);
        let reserved_for_id_no = item
            .get("reservedForVolumeId")
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty())
            .map(|id| volume_numbers.get(id).copied().ok_or_else(unavailable))
            .transpose()?;
        if reserved_for_no.is_some()
            && reserved_for_id_no.is_some()
            && reserved_for_no != reserved_for_id_no
        {
            return Err(unavailable());
        }
        let reserved_for_no = reserved_for_no.or(reserved_for_id_no);
        let explicitly_selected = explicit_refs.contains(reservation_id);
        if !explicitly_selected
            && (revealed_refs.contains(reservation_id)
                || reserved_for_no.is_some_and(|number| number > current_volume_no))
        {
            excluded += 1;
            continue;
        }

        let prerequisites = item
            .get("prerequisites")
            .and_then(Value::as_array)
            .ok_or_else(unavailable)?;
        let may_foreshadow = item
            .get("mayForeshadow")
            .and_then(Value::as_bool)
            .ok_or_else(unavailable)?;
        let may_reveal = item
            .get("mayReveal")
            .and_then(Value::as_bool)
            .ok_or_else(unavailable)?;
        let mut projection = serde_json::Map::new();
        projection.insert("reservationId".into(), json!(reservation_id));
        for field in [
            "notBeforeVolumeNo",
            "reservedForVolumeNo",
            "reservedForVolumeId",
        ] {
            if let Some(value) = item.get(field).filter(|value| !value.is_null()) {
                projection.insert(field.into(), value.clone());
            }
        }
        if item
            .get("reservedForVolumeNo")
            .and_then(Value::as_i64)
            .is_none()
        {
            if let Some(reserved_for_id_no) = reserved_for_id_no {
                projection.insert("reservedForVolumeNo".into(), json!(reserved_for_id_no));
            }
        }
        projection.insert("mayForeshadow".into(), json!(may_foreshadow));
        projection.insert("mayReveal".into(), json!(may_reveal));
        projection.insert("prerequisites".into(), json!(prerequisites));
        if applicable
            .insert(reservation_id.to_owned(), Value::Object(projection))
            .is_some()
        {
            return Err(unavailable());
        }
    }
    Ok((applicable.into_values().collect(), excluded))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ContextDigestConfig {
    compiler_version: &'static str,
    digest_algorithm_version: &'static str,
    hard_budget_policy_version: &'static str,
    token_estimator_version: &'static str,
    contract_classification_version: &'static str,
    hard_token_limit: i64,
    hard_serialized_byte_limit: usize,
}

const CURRENT_CONTEXT_DIGEST_CONFIG: ContextDigestConfig = ContextDigestConfig {
    compiler_version: CONTEXT_COMPILER_VERSION,
    digest_algorithm_version: CONTEXT_DIGEST_ALGORITHM_VERSION,
    hard_budget_policy_version: CONTEXT_HARD_BUDGET_POLICY_VERSION,
    token_estimator_version: CONTEXT_TOKEN_ESTIMATOR_VERSION,
    contract_classification_version: CONTEXT_HARD_CONTRACT_CLASSIFICATION_VERSION,
    hard_token_limit: CONTEXT_HARD_TOKEN_LIMIT,
    hard_serialized_byte_limit: CONTEXT_HARD_SERIALIZED_BYTE_LIMIT,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextHardBudgetUsage {
    pub estimated_tokens: i64,
    pub serialized_bytes: usize,
    pub source_sizes: Vec<ContextHardSourceSize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContextHardSourceSize {
    pub kind: String,
    pub source_ref: String,
    pub selection_kind: Option<String>,
    pub selection_ref: Option<String>,
    pub field_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_source_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_field_paths: Vec<String>,
    pub estimated_tokens: i64,
    pub serialized_bytes: usize,
    pub adjustable: bool,
}

/// Measures the full HARD input payload deterministically. The provider may
/// use a model-specific tokenizer, so admission uses a stable estimate: one
/// unit per non-ASCII scalar and three ASCII bytes per token unit.
pub fn measure_context_hard_budget(
    input: &ContextCompilerInput,
) -> Result<ContextHardBudgetUsage, String> {
    let mut hard_input = input.clone();
    hard_input.hard_tokens = 0;
    hard_input.soft_tokens = 0;
    hard_input.omitted_soft_sources.clear();
    let serialized = serde_json::to_string(&hard_input).map_err(|error| error.to_string())?;
    let ascii_bytes = serialized.bytes().filter(u8::is_ascii).count();
    let non_ascii_scalars = serialized
        .chars()
        .filter(|character| !character.is_ascii())
        .count();
    let estimated_tokens = (ascii_bytes.div_ceil(3) + non_ascii_scalars) as i64;
    Ok(ContextHardBudgetUsage {
        estimated_tokens,
        serialized_bytes: serialized.len(),
        source_sizes: context_hard_source_sizes(input)?,
    })
}

fn context_hard_source_sizes(
    input: &ContextCompilerInput,
) -> Result<Vec<ContextHardSourceSize>, String> {
    fn push(
        output: &mut Vec<ContextHardSourceSize>,
        kind: &str,
        source_ref: &str,
        selection: Option<(&str, &str)>,
        field_path: Option<&str>,
        value: &Value,
        adjustable: bool,
    ) -> Result<(), String> {
        let selection_kind = selection.map(|(kind, _)| kind);
        let selection_ref = selection.map(|(_, reference)| reference);
        let serialized = serde_json::to_string(&json!({
            "kind":kind,
            "sourceRef":source_ref,
            "selectionKind":selection_kind,
            "selectionRef":selection_ref,
            "fieldPath":field_path,
            "value":value
        }))
        .map_err(|error| error.to_string())?;
        let ascii_bytes = serialized.bytes().filter(u8::is_ascii).count();
        let non_ascii_scalars = serialized
            .chars()
            .filter(|character| !character.is_ascii())
            .count();
        output.push(ContextHardSourceSize {
            kind: kind.into(),
            source_ref: source_ref.into(),
            selection_kind: selection_kind.map(ToOwned::to_owned),
            selection_ref: selection_ref.map(ToOwned::to_owned),
            field_path: field_path.map(ToOwned::to_owned),
            additional_source_refs: Vec::new(),
            additional_field_paths: Vec::new(),
            estimated_tokens: (ascii_bytes.div_ceil(3) + non_ascii_scalars) as i64,
            serialized_bytes: serialized.len(),
            adjustable,
        });
        Ok(())
    }

    let mut sizes = Vec::new();
    for field in &input.goal_contract_fields {
        let field_value = json!({
            "value":field.value,
            "additionalSourceRefs":field.additional_source_refs,
            "additionalFieldPaths":field.additional_field_paths
        });
        push(
            &mut sizes,
            "CONTRACT",
            &field.source_ref.artifact_id,
            None,
            Some(&field.field_path),
            &field_value,
            false,
        )?;
        let size = sizes.last_mut().expect("contract source was just added");
        size.additional_source_refs = field
            .additional_source_refs
            .iter()
            .map(|source| {
                format!(
                    "{}@{}#{}",
                    source.artifact_id, source.version, source.payload_hash
                )
            })
            .collect();
        size.additional_field_paths = field.additional_field_paths.clone();
    }
    for entity_id in &input.state.bounds.entity_ids {
        push(
            &mut sizes,
            "ENTITY",
            entity_id,
            Some(("ENTITY", entity_id)),
            None,
            &json!({"entityId":entity_id}),
            true,
        )?;
    }
    for fact in &input.state.facts {
        push(
            &mut sizes,
            "CANON",
            &fact.fact_id,
            Some(("ENTITY", &fact.subject_id)),
            None,
            &serde_json::to_value(fact).map_err(|error| error.to_string())?,
            true,
        )?;
    }
    for relation in &input.state.relations {
        push(
            &mut sizes,
            "CANON",
            &relation.relation_id,
            Some(("ENTITY", &relation.subject_id)),
            None,
            &serde_json::to_value(relation).map_err(|error| error.to_string())?,
            true,
        )?;
    }
    for knowledge in &input.state.knowledge {
        push(
            &mut sizes,
            "KNOWLEDGE",
            &knowledge.knowledge_id,
            Some(("ENTITY", &knowledge.knower_id)),
            None,
            &serde_json::to_value(knowledge).map_err(|error| error.to_string())?,
            true,
        )?;
    }
    for event in &input.state.events {
        push(
            &mut sizes,
            "CANON",
            &event.event_id,
            None,
            None,
            &serde_json::to_value(event).map_err(|error| error.to_string())?,
            false,
        )?;
    }
    for responsibility in &input.state.active_responsibilities {
        push(
            &mut sizes,
            "CONTINUITY",
            &responsibility.obligation_id,
            Some(("RESPONSIBILITY", &responsibility.obligation_id)),
            None,
            &serde_json::to_value(responsibility).map_err(|error| error.to_string())?,
            true,
        )?;
    }
    for thread in &input.continuity_threads {
        push(
            &mut sizes,
            "CONTINUITY",
            &thread.thread_id,
            Some(("RESPONSIBILITY", &thread.thread_id)),
            None,
            &serde_json::to_value(thread).map_err(|error| error.to_string())?,
            true,
        )?;
    }
    for task_ref in &input.plan_task_refs {
        push(
            &mut sizes,
            "TASK",
            task_ref,
            Some(("TASK", task_ref)),
            None,
            &json!({"taskRef":task_ref}),
            true,
        )?;
    }
    for task in &input.plan_task_contexts {
        push(
            &mut sizes,
            "TASK",
            &task.task_ref,
            Some(("TASK", &task.task_ref)),
            None,
            &task.contract,
            true,
        )?;
    }
    for task in &input.task_states {
        push(
            &mut sizes,
            "TASK",
            &task.state_id,
            Some(("TASK", &task.state_id)),
            None,
            &serde_json::to_value(task).map_err(|error| error.to_string())?,
            true,
        )?;
    }
    for reservation_ref in &input.future_reservation_refs {
        push(
            &mut sizes,
            "RESERVATION",
            reservation_ref,
            Some(("RESERVATION", reservation_ref)),
            None,
            &json!({"reservationRef":reservation_ref}),
            true,
        )?;
    }
    for evidence in &input.selected_evidence {
        let reference = format!(
            "{}@{}:{}-{}",
            evidence.artifact_id,
            evidence.version,
            evidence.range_start.unwrap_or_default(),
            evidence.range_end.unwrap_or_default()
        );
        push(
            &mut sizes,
            "EVIDENCE",
            &reference,
            None,
            None,
            &serde_json::to_value(evidence).map_err(|error| error.to_string())?,
            false,
        )?;
    }
    sizes.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.source_ref.cmp(&b.source_ref))
            .then_with(|| a.field_path.cmp(&b.field_path))
    });
    Ok(sizes)
}

/// The chapter number each of the given source ids was recorded in.
pub type SourceChapters<'a> = dyn Fn(&[&str]) -> Result<BTreeMap<String, i64>, String> + 'a;

/// QC-1 (owner decision 2026-10-26: works aim at 20 million characters, so
/// the facts and knowledge of a person outgrow any context): a context over
/// the HARD budget leaves out adjustable facts, relations and knowledge
/// instead of failing, and records each in `omitted_soft_sources`; the ledger
/// keeps them. What goes first: knowledge of a fact not in the context, then
/// facts superseded in kind by a newer one (same person and predicate), then
/// knowledge, then the newest of each kind by authority C, B, A; within a
/// rank, the oldest chapter (from `chapters`, by source id) first.
pub fn fit_context_hard_budget(
    input: &mut ContextCompilerInput,
    chapters: &SourceChapters<'_>,
) -> Result<ContextHardBudgetUsage, String> {
    let mut chapters_known = None;
    loop {
        let usage = measure_context_hard_budget(input)?;
        let mut excess_tokens = usage.estimated_tokens - CONTEXT_HARD_TOKEN_LIMIT;
        let mut excess_bytes =
            usage.serialized_bytes as i64 - CONTEXT_HARD_SERIALIZED_BYTE_LIMIT as i64;
        if excess_tokens <= 0 && excess_bytes <= 0 {
            return Ok(usage);
        }
        // Only a context over budget needs the chapters its sources are from.
        if chapters_known.is_none() {
            let ids = input
                .state
                .source_refs
                .iter()
                .map(|source| source.ref_.as_str())
                .collect::<Vec<_>>();
            chapters_known = Some(chapters(&ids)?);
        }
        let known = chapters_known.as_ref().expect("loaded above");
        let sizes = usage
            .source_sizes
            .iter()
            .filter(|size| size.adjustable)
            .map(|size| {
                (
                    size.source_ref.as_str(),
                    (size.estimated_tokens, size.serialized_bytes as i64),
                )
            })
            .collect::<HashMap<_, _>>();
        let mut dropped = BTreeSet::new();
        for (kind, source) in trim_order(&input.state, known) {
            if excess_tokens <= 0 && excess_bytes <= 0 {
                break;
            }
            // Knowledge of a fact left out goes with it.
            let with_knowledge = input
                .state
                .knowledge
                .iter()
                .filter(|item| item.fact_id.as_deref() == Some(source.as_str()))
                .map(|item| ("KNOWLEDGE", item.knowledge_id.clone()))
                .collect::<Vec<_>>();
            for (kind, id) in std::iter::once((kind, source)).chain(with_knowledge) {
                if !dropped.insert(id.clone()) {
                    continue;
                }
                let (tokens, bytes) = sizes.get(id.as_str()).copied().unwrap_or((0, 0));
                excess_tokens -= tokens;
                excess_bytes -= bytes;
                input.omitted_soft_sources.push(OmittedSource {
                    source_ref: SourceRef {
                        kind: kind.into(),
                        ref_: id,
                    },
                    reason: TRIMMED_REASON.into(),
                });
            }
        }
        if dropped.is_empty() {
            // Nothing adjustable is left; the budget check reports it.
            return Ok(usage);
        }
        let state = &mut input.state;
        state.facts.retain(|fact| !dropped.contains(&fact.fact_id));
        state
            .relations
            .retain(|relation| !dropped.contains(&relation.relation_id));
        state
            .knowledge
            .retain(|item| !dropped.contains(&item.knowledge_id));
        state
            .source_refs
            .retain(|source| !dropped.contains(&source.ref_));
    }
}

/// The adjustable sources of `state` in the order `fit_context_hard_budget`
/// leaves them out, as `(kind, id)`.
fn trim_order(
    state: &CurrentNarrativeStateView,
    chapters: &BTreeMap<String, i64>,
) -> Vec<(&'static str, String)> {
    let chapter = |id: &str| chapters.get(id).copied().unwrap_or(i64::MIN);
    let authority = |level: &str| match level {
        "A" => 5,
        "B" => 4,
        _ => 3,
    };
    let mut newest = HashMap::<(&str, &str), (i64, &str)>::new();
    for fact in &state.facts {
        let key = (fact.subject_id.as_str(), fact.predicate.as_str());
        let candidate = (chapter(&fact.fact_id), fact.fact_id.as_str());
        let entry = newest.entry(key).or_insert(candidate);
        *entry = (*entry).max(candidate);
    }
    let fact_ids = state
        .facts
        .iter()
        .map(|fact| fact.fact_id.as_str())
        .collect::<HashSet<_>>();
    let mut ranked = Vec::new();
    for fact in &state.facts {
        let key = (fact.subject_id.as_str(), fact.predicate.as_str());
        let rank = if newest[&key].1 == fact.fact_id {
            authority(&fact.authority_level)
        } else {
            1
        };
        ranked.push((rank, chapter(&fact.fact_id), "CANON", fact.fact_id.clone()));
    }
    for relation in &state.relations {
        ranked.push((
            authority(&relation.authority_level),
            chapter(&relation.relation_id),
            "CANON",
            relation.relation_id.clone(),
        ));
    }
    for item in &state.knowledge {
        let about_absent = item
            .fact_id
            .as_deref()
            .is_some_and(|fact| !fact_ids.contains(fact));
        ranked.push((
            if about_absent { 0 } else { 2 },
            chapter(&item.knowledge_id),
            "KNOWLEDGE",
            item.knowledge_id.clone(),
        ));
    }
    ranked.sort();
    ranked
        .into_iter()
        .map(|(_, _, kind, id)| (kind, id))
        .collect()
}

pub fn validate_context_hard_budget(
    input: &ContextCompilerInput,
) -> Result<ContextHardBudgetUsage, String> {
    let usage = measure_context_hard_budget(input)?;
    if usage.estimated_tokens > CONTEXT_HARD_TOKEN_LIMIT
        || usage.serialized_bytes > CONTEXT_HARD_SERIALIZED_BYTE_LIMIT
    {
        let scope = context_scope(&input.state.bounds);
        let details = serde_json::to_string(&json!({
            "usedTokens":usage.estimated_tokens,
            "limitTokens":CONTEXT_HARD_TOKEN_LIMIT,
            "serializedBytes":usage.serialized_bytes,
            "limitBytes":CONTEXT_HARD_SERIALIZED_BYTE_LIMIT,
            "scope":scope,
            "budgetPolicyVersion":CONTEXT_HARD_BUDGET_POLICY_VERSION,
            "contractClassificationVersion":CONTEXT_HARD_CONTRACT_CLASSIFICATION_VERSION,
            "sourceSizes":usage.source_sizes
        }))
        .map_err(|error| error.to_string())?;
        return Err(format!("CONTEXT_HARD_BUDGET_EXCEEDED|details={details}"));
    }
    Ok(usage)
}

fn context_scope(bounds: &RuntimeBounds) -> String {
    if let Some(chapter_id) = bounds.chapter_id.as_deref() {
        format!("CHAPTER:{chapter_id}")
    } else if let Some(volume_id) = bounds.volume_id.as_deref() {
        format!("VOLUME:{volume_id}")
    } else {
        format!("PROJECT:{}", bounds.project_id)
    }
}

pub fn relevant_state_digest(input: &ContextCompilerInput) -> Result<String, String> {
    relevant_state_digest_with_config(input, CURRENT_CONTEXT_DIGEST_CONFIG)
}

fn relevant_state_digest_with_config(
    input: &ContextCompilerInput,
    config: ContextDigestConfig,
) -> Result<String, String> {
    validate_context_hard_completeness(input)?;
    let mut goal_contract_refs = input.goal_contract_refs.clone();
    goal_contract_refs.sort_by(|a, b| a.artifact_id.cmp(&b.artifact_id));
    let mut goal_contract_fields = input.goal_contract_fields.clone();
    for field in &mut goal_contract_fields {
        field.additional_source_refs.sort_by(|a, b| {
            a.artifact_id
                .cmp(&b.artifact_id)
                .then_with(|| a.version.cmp(&b.version))
        });
        field.additional_field_paths.sort();
    }
    goal_contract_fields.sort_by(|a, b| {
        a.source_ref
            .artifact_id
            .cmp(&b.source_ref.artifact_id)
            .then_with(|| a.field_path.cmp(&b.field_path))
    });
    let mut facts = input.state.facts.clone();
    facts.sort_by(|a, b| a.fact_id.cmp(&b.fact_id));
    let mut relations = input.state.relations.clone();
    relations.sort_by(|a, b| a.relation_id.cmp(&b.relation_id));
    let mut knowledge = input.state.knowledge.clone();
    knowledge.sort_by(|a, b| a.knowledge_id.cmp(&b.knowledge_id));
    let mut events = input.state.events.clone();
    events.sort_by(|a, b| a.event_id.cmp(&b.event_id));
    let mut threads = input.continuity_threads.clone();
    threads.sort_by(|a, b| a.thread_id.cmp(&b.thread_id));
    let mut plan_task_refs = input.plan_task_refs.clone();
    plan_task_refs.sort();
    let mut plan_task_contexts = input.plan_task_contexts.clone();
    plan_task_contexts.sort_by(|a, b| a.task_ref.cmp(&b.task_ref));
    let mut task_states = input.task_states.clone();
    task_states.sort_by(|a, b| a.state_id.cmp(&b.state_id));
    let mut task_refs = input.active_task_refs.clone();
    task_refs.sort();
    let mut entity_ids = input.state.bounds.entity_ids.clone();
    entity_ids.sort();
    let mut future_reservation_refs = input.future_reservation_refs.clone();
    future_reservation_refs.sort();
    let mut selected_evidence = input.selected_evidence.clone();
    selected_evidence.sort_by(|a, b| {
        a.artifact_id
            .cmp(&b.artifact_id)
            .then_with(|| a.range_start.cmp(&b.range_start))
            .then_with(|| a.range_end.cmp(&b.range_end))
    });
    sha256_canonical(&json!({
        "executionMode":input.execution_mode,
        "contextCompilerVersion":config.compiler_version,
        "digestAlgorithmVersion":config.digest_algorithm_version,
        "hardBudgetPolicy":{
            "version":config.hard_budget_policy_version,
            "tokenEstimatorVersion":config.token_estimator_version,
            "tokenLimit":config.hard_token_limit,
            "serializedByteLimit":config.hard_serialized_byte_limit
        },
        "hardContractClassification":{
            "version":config.contract_classification_version,
            "openingFields":OPENING_HARD_CONTRACT_FIELDS,
            "longFormFields":LONG_FORM_HARD_CONTRACT_FIELDS,
            "longFormOpeningCanonReferenceRules":LONG_FORM_OPENING_CANON_REFERENCE_RULES
        },
        "facts":facts,
        "relations":relations,
        "knowledge":knowledge,
        "events":events,
        "threads":threads,
        "planTaskRefs":plan_task_refs,
        "planTaskContexts":plan_task_contexts,
        "taskStates":task_states,
        "activeTaskRefs":task_refs,
        "entityRefs":entity_ids,
        "goalContractRefs":goal_contract_refs,
        "goalContractFields":goal_contract_fields,
        "futureReservationRefs":future_reservation_refs,
        "selectedEvidence":selected_evidence
    }))
    .map_err(|error| error.to_string())
}

pub fn compile_context_manifest(
    mut input: ContextCompilerInput,
) -> Result<ContextManifestR1, String> {
    validate_context_hard_completeness(&input)?;
    let hard_budget_usage = measure_context_hard_budget(&input)?;
    input
        .goal_contract_refs
        .sort_by(|a, b| a.artifact_id.cmp(&b.artifact_id));
    input
        .selected_evidence
        .sort_by(|a, b| a.artifact_id.cmp(&b.artifact_id));
    input.active_task_refs.sort();
    input
        .continuity_threads
        .sort_by(|a, b| a.thread_id.cmp(&b.thread_id));
    let digest = relevant_state_digest(&input)?;
    let mut state_sources = input.state.source_refs.clone();
    state_sources.sort_by(|a, b| a.ref_.cmp(&b.ref_));
    let hard_source_count = (input.goal_contract_fields.len()
        + state_sources.len()
        + input.continuity_threads.len()
        + input.plan_task_refs.len()
        + input.plan_task_contexts.len()
        + input.task_states.len()
        + input.selected_evidence.len()) as i64;
    Ok(ContextManifestR1 {
        payload_schema: json!("context-manifest.r1"),
        execution_mode: input.execution_mode,
        compiled_from_project_revision: input.project_revision,
        compiled_from_state_digest: digest,
        goal_contract_refs: input.goal_contract_refs,
        active_volume_task_refs: input.active_task_refs,
        continuity_thread_refs: input
            .continuity_threads
            .iter()
            .map(|thread| thread.thread_id.clone())
            .collect(),
        future_reservation_refs: input.future_reservation_refs,
        narrative_state_sources: state_sources,
        selected_evidence: input.selected_evidence,
        hard_source_count,
        omitted_soft_sources: input.omitted_soft_sources,
        budget: ContextManifestR1Budget {
            hard_tokens: hard_budget_usage.estimated_tokens,
            soft_tokens: input.soft_tokens.max(0),
            total_tokens: hard_budget_usage.estimated_tokens + input.soft_tokens.max(0),
        },
    })
}

pub fn validate_context_hard_completeness(input: &ContextCompilerInput) -> Result<(), String> {
    let mut sources = input.state.truncated_sources.clone();
    if input.state.truncated && sources.is_empty() {
        sources.insert(ContextHardSource::Unknown);
    }
    if sources.is_empty() {
        validate_context_hard_budget(input)?;
        return Ok(());
    }
    let sources = sources
        .into_iter()
        .map(ContextHardSource::code)
        .collect::<Vec<_>>()
        .join(",");
    let scope = if let Some(chapter_id) = input.state.bounds.chapter_id.as_deref() {
        format!("CHAPTER:{chapter_id}")
    } else if let Some(volume_id) = input.state.bounds.volume_id.as_deref() {
        format!("VOLUME:{volume_id}")
    } else {
        format!("PROJECT:{}", input.state.bounds.project_id)
    };
    Err(format!(
        "CONTEXT_HARD_INCOMPLETE|sources={sources}|scope={scope}"
    ))
}

/// B06's persisted opening context owner. Callers provide only a typed
/// authority request; this function resolves the bounded authority input,
/// compiles the manifest with the existing narrative compiler, and records the
/// resulting artifact through the frozen CommitService.
pub fn commit_opening_context_owner(
    connection: &libsql_rusqlite::Connection,
    project_id: &str,
    authority_request: &Value,
    expected_revision: i64,
    command_id: &str,
    idempotency_key: &str,
    now: &str,
) -> Result<(CommitReceipt, ArtifactRef), String> {
    if authority_request
        .get("executionMode")
        .and_then(Value::as_str)
        != Some("OPENING_BOOTSTRAP")
    {
        return Err("B06_OPENING_CONTEXT_MODE_REQUIRED".into());
    }
    let input = crate::commands::context_input_from_authority(
        connection,
        authority_request,
        project_id,
        expected_revision,
    )?;
    let context = compile_context_manifest(input)?;
    let payload = serde_json::to_value(&context).map_err(|error| error.to_string())?;
    let payload_hash =
        crate::hash::sha256_canonical(&payload).map_err(|error| error.to_string())?;
    let chapter_id = authority_request
        .get("chapterId")
        .and_then(Value::as_str)
        .ok_or_else(|| "B06_OPENING_CHAPTER_REQUIRED".to_string())?;
    let artifact_id = format!("context:{project_id}:{command_id}");
    let artifact: ArtifactEnvelope = serde_json::from_value(json!({
        "artifactId":artifact_id,
        "projectId":project_id,
        "artifactType":"ContextManifest",
        "scope":{"level":"CHAPTER","chapterId":chapter_id},
        "version":1,
        "schemaVersion":"m0a.artifact.v1",
        "artifactStatus":"CANDIDATE",
        "semanticLifecycle":"APPROVED_PLAN",
        "payload":payload,
        "payloadHash":payload_hash,
        "dependencyRefs":context.goal_contract_refs,
        "provenance":{"createdBy":"B06::ContextCompilerOwner","commandId":command_id,"stepId":"B06::ContextCompilerOwner"},
        "createdAt":now
    }))
    .map_err(|error| format!("B06_CONTEXT_ARTIFACT_INVALID:{error}"))?;
    let reference = ArtifactRef {
        artifact_id: artifact.artifact_id.clone(),
        version: artifact.version,
        payload_hash: artifact.payload_hash.clone(),
    };
    let bundle: CommitBundle = serde_json::from_value(json!({
        "commitId":format!("commit:{command_id}"),
        "projectId":project_id,
        "commandId":command_id,
        "idempotencyKey":idempotency_key,
        "expectedProjectRevision":expected_revision,
        "contractVersion":"m0a.v1",
        "createdAt":now,
        "artifacts":[artifact],
        "receiptDraft":{"domain":"B06_OPENING_CONTEXT","artifactRefs":[reference.clone()],"payload":{"owner":"B06::ContextCompilerOwner","executionMode":"OPENING_BOOTSTRAP","compiledFromStateDigest":context.compiled_from_state_digest}}
    }))
    .map_err(|error| format!("B06_CONTEXT_BUNDLE_INVALID:{error}"))?;
    let receipt =
        CommitService::commit(connection, &bundle, now).map_err(|error| error.to_string())?;
    Ok((receipt, reference))
}

/// B06 context owner for an ordinary LONG_FORM chapter. The compiler reads
/// the same bounded authority input as the opening path, but the caller may
/// select the execution mode explicitly. Persistence still goes through the
/// existing ContextManifest artifact and CommitService boundary.
#[allow(clippy::too_many_arguments)]
pub fn commit_context_manifest_owner(
    connection: &Connection,
    project_id: &str,
    authority_request: &Value,
    expected_revision: i64,
    command_id: &str,
    idempotency_key: &str,
    execution_mode: &str,
    now: &str,
) -> Result<(CommitReceipt, ArtifactRef), String> {
    if !matches!(execution_mode, "OPENING_BOOTSTRAP" | "LONG_FORM") {
        return Err("B06_CONTEXT_MODE_REQUIRED".into());
    }
    let mut authority = authority_request.clone();
    authority["executionMode"] = json!(execution_mode);
    let input = crate::commands::context_input_from_authority(
        connection,
        &authority,
        project_id,
        expected_revision,
    )?;
    let context = compile_context_manifest(input)?;
    let payload = serde_json::to_value(&context).map_err(|error| error.to_string())?;
    let payload_hash =
        crate::hash::sha256_canonical(&payload).map_err(|error| error.to_string())?;
    let chapter_id = authority
        .get("chapterId")
        .and_then(Value::as_str)
        .ok_or_else(|| "B06_CHAPTER_REQUIRED".to_string())?;
    let artifact_id = format!("context:{project_id}:{command_id}");
    let artifact: ArtifactEnvelope = serde_json::from_value(json!({
        "artifactId":artifact_id,
        "projectId":project_id,
        "artifactType":"ContextManifest",
        "scope":{"level":"CHAPTER","chapterId":chapter_id},
        "version":1,
        "schemaVersion":"m0a.artifact.v1",
        "artifactStatus":"CANDIDATE",
        "semanticLifecycle":"APPROVED_PLAN",
        "payload":payload,
        "payloadHash":payload_hash,
        "dependencyRefs":context.goal_contract_refs,
        "provenance":{"createdBy":"B06::ContextCompilerOwner","commandId":command_id,"stepId":"B06::ContextCompilerOwner"},
        "createdAt":now
    }))
    .map_err(|error| format!("B06_CONTEXT_ARTIFACT_INVALID:{error}"))?;
    let reference = ArtifactRef {
        artifact_id: artifact.artifact_id.clone(),
        version: artifact.version,
        payload_hash: artifact.payload_hash.clone(),
    };
    let bundle: CommitBundle = serde_json::from_value(json!({
        "commitId":format!("commit:{command_id}"),
        "projectId":project_id,
        "commandId":command_id,
        "idempotencyKey":idempotency_key,
        "expectedProjectRevision":expected_revision,
        "contractVersion":"m0a.v1",
        "createdAt":now,
        "artifacts":[artifact],
        "receiptDraft":{"domain":"B06_CONTEXT_MANIFEST","artifactRefs":[reference.clone()],"payload":{"owner":"B06::ContextCompilerOwner","executionMode":execution_mode,"compiledFromStateDigest":context.compiled_from_state_digest}}
    }))
    .map_err(|error| format!("B06_CONTEXT_BUNDLE_INVALID:{error}"))?;
    let receipt =
        CommitService::commit(connection, &bundle, now).map_err(|error| error.to_string())?;
    Ok((receipt, reference))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanStaleStatus {
    Valid,
    PlanStale,
}

pub fn evaluate_plan_stale(
    _compiled_revision: i64,
    compiled_digest: &str,
    _current_revision: i64,
    current_digest: &str,
) -> PlanStaleStatus {
    if compiled_digest == current_digest {
        PlanStaleStatus::Valid
    } else {
        PlanStaleStatus::PlanStale
    }
}

#[cfg(test)]
mod b2_context_tests {
    use super::*;

    fn empty_input() -> ContextCompilerInput {
        ContextCompilerInput {
            execution_mode: "LONG_FORM".into(),
            project_revision: 7,
            goal_contract_refs: Vec::new(),
            goal_contract_fields: Vec::new(),
            state: CurrentNarrativeStateView::from_records(
                RuntimeBounds {
                    project_id: "project:b2".into(),
                    entity_ids: Vec::new(),
                    volume_id: Some("volume:b2".into()),
                    chapter_id: Some("chapter:b2".into()),
                    limit: 100,
                },
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                false,
            ),
            continuity_threads: Vec::new(),
            plan_task_refs: Vec::new(),
            plan_task_contexts: Vec::new(),
            task_states: Vec::new(),
            active_task_refs: Vec::new(),
            future_reservation_refs: Vec::new(),
            selected_evidence: Vec::new(),
            omitted_soft_sources: Vec::new(),
            hard_tokens: 0,
            soft_tokens: 0,
        }
    }

    fn qc1_fact(id: &str, predicate: &str, value: &str, authority: &str) -> CanonFactRecord {
        CanonFactRecord {
            fact_id: id.into(),
            subject_id: "沈砚".into(),
            predicate: predicate.into(),
            object_json: json!({"value":value}),
            authority_level: authority.into(),
        }
    }

    #[test]
    fn qc1_a_context_over_budget_drops_the_oldest_of_each_kind_and_keeps_the_newest() {
        // Owner decision 2026-10-26: works aim at 20 million characters, so a
        // person's facts outgrow the context; the compiler trims instead of
        // failing and records what it left out.
        let mut facts = (1..=300)
            .map(|chapter| {
                qc1_fact(
                    &format!("canon:own:{chapter:03}"),
                    "owns_item",
                    &format!("第{chapter}章得到的一件旧物，带着当时的来历和用途说明"),
                    "C",
                )
            })
            .collect::<Vec<_>>();
        facts.push(qc1_fact(
            "canon:status",
            "status",
            "左手小指触觉永久消失",
            "A",
        ));
        let mut chapters = (1..=300)
            .map(|chapter| (format!("canon:own:{chapter:03}"), chapter))
            .collect::<BTreeMap<_, _>>();
        chapters.insert("canon:status".into(), 1);
        let knowledge = vec![KnowledgeRecord {
            knowledge_id: "know:own:001".into(),
            knower_id: "沈砚".into(),
            fact_id: Some("canon:own:001".into()),
            epistemic_state: "KNOWS".into(),
            visibility_scope: None,
            from_chapter_id: None,
            from_story_time: None,
        }];
        let mut input = empty_input();
        input.state = CurrentNarrativeStateView::from_records(
            input.state.bounds.clone(),
            facts,
            Vec::new(),
            knowledge,
            Vec::new(),
            Vec::new(),
            false,
        );
        assert!(validate_context_hard_budget(&input).is_err());
        fit_context_hard_budget(&mut input, &|_| Ok(chapters.clone())).unwrap();
        assert!(validate_context_hard_budget(&input).is_ok());
        let kept = input
            .state
            .facts
            .iter()
            .map(|fact| fact.fact_id.as_str())
            .collect::<Vec<_>>();
        assert!(kept.contains(&"canon:status"));
        assert!(
            kept.contains(&"canon:own:300"),
            "the newest of its kind stays"
        );
        assert!(!kept.contains(&"canon:own:001"), "the oldest goes first");
        assert!(
            input.state.knowledge.is_empty(),
            "knowledge of a dropped fact goes with it"
        );
        assert!(!input
            .state
            .source_refs
            .iter()
            .any(|source| source.ref_ == "canon:own:001"));
        let omitted = input
            .omitted_soft_sources
            .iter()
            .find(|source| source.source_ref.ref_ == "canon:own:001")
            .expect("the dropped fact is recorded");
        assert_eq!(omitted.source_ref.kind, "CANON");
    }

    #[test]
    fn rv14_same_revision_digest_change_requires_recompile() {
        assert_eq!(
            evaluate_plan_stale(7, "old-context-digest", 7, "new-context-digest"),
            PlanStaleStatus::PlanStale
        );
    }

    #[test]
    fn craft_hard_context_budget_r4_allows_8192_tokens_and_trims_to_them() {
        // Owner decision (2026-10-18): facts accumulate across chapters, so
        // the hard budget doubles until relevance selection (FX-13) lands;
        // r4 (2026-10-26) trims adjustable sources to it instead of failing.
        assert_eq!(CONTEXT_HARD_TOKEN_LIMIT, 8192);
        assert_eq!(CONTEXT_HARD_SERIALIZED_BYTE_LIMIT, 65536);
        assert_eq!(CONTEXT_HARD_BUDGET_POLICY_VERSION, "b06-hard-budget.r4");
    }

    #[test]
    fn rv14_digest_changes_when_hard_budget_policy_version_changes() {
        let input = empty_input();
        let original = relevant_state_digest(&input).unwrap();
        let next_policy = ContextDigestConfig {
            hard_budget_policy_version: "b06-hard-budget.r5",
            ..CURRENT_CONTEXT_DIGEST_CONFIG
        };
        let updated = relevant_state_digest_with_config(&input, next_policy).unwrap();
        assert_ne!(original, updated);
    }

    #[test]
    fn rv14_digest_versions_contract_classification_and_compiler_rules() {
        let input = empty_input();
        let original = relevant_state_digest(&input).unwrap();
        assert_eq!(original, relevant_state_digest(&input).unwrap());

        let next_classification = ContextDigestConfig {
            contract_classification_version: "b06-contract-hard-fields.r4",
            ..CURRENT_CONTEXT_DIGEST_CONFIG
        };
        let reclassified = relevant_state_digest_with_config(&input, next_classification).unwrap();
        assert_ne!(original, reclassified);

        let next_compiler = ContextDigestConfig {
            compiler_version: "b06-context-compiler.r9",
            ..CURRENT_CONTEXT_DIGEST_CONFIG
        };
        let recompiled = relevant_state_digest_with_config(&input, next_compiler).unwrap();
        assert_ne!(original, recompiled);
    }

    #[test]
    fn rv09_future_reservation_default_scope_excludes_future_and_revealed_items() {
        let book_plan = json!({"futureReservations":[
            {"reservationId":"reservation:earlier","reservedForVolumeNo":2,"notBeforeVolumeNo":2,"prerequisites":[],"mayForeshadow":true,"mayReveal":true},
            {"reservationId":"reservation:current","reservedForVolumeNo":3,"notBeforeVolumeNo":3,"prerequisites":[],"mayForeshadow":true,"mayReveal":true},
            {"reservationId":"reservation:future","reservedForVolumeNo":4,"notBeforeVolumeNo":4,"prerequisites":[],"mayForeshadow":true,"mayReveal":true},
            {"reservationId":"reservation:revealed","reservedForVolumeNo":2,"notBeforeVolumeNo":2,"prerequisites":[],"mayForeshadow":true,"mayReveal":true},
            {"reservationId":"reservation:unbounded","prerequisites":[],"mayForeshadow":true,"mayReveal":true}
        ]});
        let revealed = BTreeSet::from(["reservation:revealed".to_string()]);
        let (reservations, excluded) = project_applicable_future_reservations(
            &book_plan,
            3,
            &BTreeMap::new(),
            &BTreeSet::new(),
            &revealed,
        )
        .unwrap();
        let refs = reservations
            .iter()
            .filter_map(|reservation| reservation["reservationId"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            refs,
            vec![
                "reservation:current",
                "reservation:earlier",
                "reservation:unbounded"
            ]
        );
        assert_eq!(excluded, 2);
    }

    #[test]
    fn rv09_explicit_future_reservation_keeps_gate_metadata_in_hard_projection() {
        let book_plan = json!({"futureReservations":[{
            "reservationId":"reservation:future:5",
            "reservedForVolumeId":"volume:5",
            "notBeforeVolumeNo":5,
            "prerequisites":["fact:before-reveal"],
            "mayForeshadow":true,
            "mayReveal":false
        }]});
        let explicit = BTreeSet::from(["reservation:future:5".to_string()]);
        let volume_numbers = BTreeMap::from([("volume:5".to_string(), 5)]);
        let (reservations, excluded) = project_applicable_future_reservations(
            &book_plan,
            1,
            &volume_numbers,
            &explicit,
            &BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(excluded, 0);
        assert_eq!(reservations.len(), 1);
        assert_eq!(reservations[0]["reservationId"], "reservation:future:5");
        assert_eq!(reservations[0]["reservedForVolumeId"], "volume:5");
        assert_eq!(reservations[0]["reservedForVolumeNo"], 5);
        assert_eq!(reservations[0]["notBeforeVolumeNo"], 5);
        assert_eq!(
            reservations[0]["prerequisites"],
            json!(["fact:before-reveal"])
        );
        assert_eq!(reservations[0]["mayForeshadow"], true);
        assert_eq!(reservations[0]["mayReveal"], false);
    }

    fn fx1_obligation(source_event_id: Option<&str>) -> ObligationRecord {
        ObligationRecord {
            obligation_id: "obligation:promise".into(),
            obligation_type: "PROMISE".into(),
            authority_level: "B".into(),
            lifecycle: "APPROVED".into(),
            description: "兑现承诺".into(),
            fulfillment_object: None,
            source_event_id: source_event_id.map(ToOwned::to_owned),
            resume_condition: json!({"kind":"AFTER_CHAPTER","value":0}),
            participant_entities: Vec::new(),
            evidence_refs: Vec::new(),
        }
    }

    fn fx1_evidence(
        evidence_id: &str,
        fact_id: Option<&str>,
        event_id: Option<&str>,
        quote: &str,
    ) -> EvidenceRecord {
        EvidenceRecord {
            evidence_id: evidence_id.into(),
            fact_id: fact_id.map(ToOwned::to_owned),
            relation_id: None,
            event_id: event_id.map(ToOwned::to_owned),
            final_chapter_id: "chapter:one".into(),
            source_artifact_id: "final:one".into(),
            version: 1,
            evidence_type: "ACTUAL_NARRATIVE".into(),
            quote: Some(quote.into()),
            range_start: Some(0),
            range_end: Some(quote.chars().count() as i64),
        }
    }

    #[test]
    fn fx1_evidence_without_event_is_not_attached_to_unrelated_obligation() {
        let threads = build_continuity_threads(
            &[fx1_obligation(None)],
            &[],
            &[],
            &[fx1_evidence(
                "evidence:unrelated",
                Some("fact:unrelated"),
                None,
                "无关事实",
            )],
            &ResumeContext::default(),
        )
        .unwrap();

        assert!(threads[0].evidence_refs.is_empty());
    }

    #[test]
    fn fx1_evidence_matches_only_same_source_event() {
        let threads = build_continuity_threads(
            &[fx1_obligation(Some("event:promise"))],
            &[],
            &[],
            &[
                fx1_evidence("evidence:matching", None, Some("event:promise"), "承诺原文"),
                fx1_evidence(
                    "evidence:other-event",
                    None,
                    Some("event:other"),
                    "其他事件",
                ),
                fx1_evidence(
                    "evidence:matching-fact",
                    Some("obligation:promise"),
                    Some("event:other"),
                    "责任事实原文",
                ),
            ],
            &ResumeContext::default(),
        )
        .unwrap();

        let quotes = threads[0]
            .evidence_refs
            .iter()
            .filter_map(|reference| reference.quote.as_deref())
            .collect::<Vec<_>>();
        assert_eq!(quotes, vec!["承诺原文", "责任事实原文"]);
    }

    fn fx7_obligation(id: &str, source_event_id: Option<&str>) -> ObligationRecord {
        let mut obligation = fx1_obligation(source_event_id);
        obligation.obligation_id = id.into();
        obligation
    }

    fn fx7_reference_evidence_refs(
        obligation: &ObligationRecord,
        evidence: &[EvidenceRecord],
    ) -> Vec<EvidenceRef> {
        let mut references = obligation.evidence_refs.clone();
        for record in evidence.iter().filter(|record| {
            record.fact_id.as_deref() == Some(obligation.obligation_id.as_str())
                || (record.event_id.is_some() && record.event_id == obligation.source_event_id)
        }) {
            let reference = evidence_ref(record);
            if !references.contains(&reference) {
                references.push(reference);
            }
        }
        references
    }

    fn fx7_reference_threads(
        obligations: &[ObligationRecord],
        evidence: &[EvidenceRecord],
    ) -> Vec<ContinuityThreadView> {
        let mut threads = obligations
            .iter()
            .map(|obligation| {
                let logical_status = match obligation.lifecycle.as_str() {
                    "RESOLVED" | "RECOVERED" => "RESOLVED",
                    "ABANDONED" => "ABANDONED",
                    "APPROVED" | "PLANTED" | "PROGRESSING" => {
                        if evaluate_resume_condition(
                            &obligation.resume_condition,
                            &ResumeContext::default(),
                        )
                        .unwrap()
                        {
                            "OPEN"
                        } else {
                            "SUSPENDED"
                        }
                    }
                    other => panic!("unexpected fixture lifecycle: {other}"),
                };
                ContinuityThreadView {
                    thread_id: format!("thread:{}", obligation.obligation_id),
                    thread_class: obligation.obligation_type.clone(),
                    description: obligation.description.clone(),
                    fulfillment_object: obligation.fulfillment_object.clone(),
                    logical_status: logical_status.into(),
                    source_event_ref: obligation
                        .source_event_id
                        .clone()
                        .map(|id| format!("event:{id}")),
                    evidence_refs: fx7_reference_evidence_refs(obligation, evidence),
                    participant_entities: obligation.participant_entities.clone(),
                    resume_condition: obligation.resume_condition.clone(),
                    authority_level: obligation.authority_level.clone(),
                    current_disposition: obligation.lifecycle.clone(),
                    source_refs: vec![SourceRef {
                        kind: "obligation".into(),
                        ref_: obligation.obligation_id.clone(),
                    }],
                }
            })
            .collect::<Vec<_>>();
        threads.sort_by(|left, right| left.thread_id.cmp(&right.thread_id));
        threads
    }

    #[test]
    fn active_continuity_candidate_without_resume_condition_remains_readable() {
        let mut candidate = fx1_obligation(None);
        candidate.obligation_type = "CONTINUITY_CANDIDATE".into();
        candidate.authority_level = "C".into();
        candidate.lifecycle = "PROGRESSING".into();
        candidate.resume_condition = json!({});

        let threads = build_continuity_threads(
            std::slice::from_ref(&candidate),
            &[],
            &[],
            &[],
            &ResumeContext::default(),
        )
        .unwrap();
        assert_eq!(threads[0].logical_status, "OPEN");
        assert_eq!(threads[0].authority_level, "C");

        candidate.resume_condition = json!({"value":3});
        assert!(build_continuity_threads(
            &[candidate],
            &[],
            &[],
            &[],
            &ResumeContext::default(),
        )
        .is_err());
    }

    #[test]
    fn fx7_continuity_index_preserves_output_order_and_content() {
        let evidence = vec![
            fx1_evidence("event-first", None, Some("event:z"), "event-first"),
            fx1_evidence(
                "fact-and-event",
                Some("obligation:z"),
                Some("event:z"),
                "fact-and-event",
            ),
            fx1_evidence("fact-a", Some("obligation:a"), None, "fact-a"),
            fx1_evidence("other-event", None, Some("event:other"), "other-event"),
            fx1_evidence("unscoped", None, None, "unscoped"),
        ];
        let mut z = fx7_obligation("obligation:z", Some("event:z"));
        z.evidence_refs.push(evidence_ref(&evidence[1]));
        let obligations = [z, fx7_obligation("obligation:a", None)];

        let threads =
            build_continuity_threads(&obligations, &[], &[], &evidence, &ResumeContext::default())
                .unwrap();

        assert_eq!(threads, fx7_reference_threads(&obligations, &evidence));
    }

    #[cfg(feature = "scale-bench")]
    #[test]
    fn fx7_continuity_build_is_linear() {
        #[cfg(debug_assertions)]
        use std::time::Duration;
        use std::time::Instant;

        const OBLIGATION_COUNT: usize = 5_000;
        const EVIDENCE_PER_OBLIGATION: usize = 20;
        let obligations = (0..OBLIGATION_COUNT)
            .map(|index| {
                let id = format!("obligation:fx7:{index:04}");
                let event_id = format!("event:fx7:{index:04}");
                fx7_obligation(&id, Some(&event_id))
            })
            .collect::<Vec<_>>();
        let evidence = (0..OBLIGATION_COUNT * EVIDENCE_PER_OBLIGATION)
            .map(|index| {
                let obligation_index = index / EVIDENCE_PER_OBLIGATION;
                let obligation_id = format!("obligation:fx7:{obligation_index:04}");
                let event_id = format!("event:fx7:{obligation_index:04}");
                EvidenceRecord {
                    evidence_id: format!("evidence:fx7:{index:06}"),
                    fact_id: Some(obligation_id),
                    relation_id: None,
                    event_id: Some(event_id),
                    final_chapter_id: "chapter:fx7".into(),
                    source_artifact_id: format!("final:fx7:{index:06}"),
                    version: 1,
                    evidence_type: "ACTUAL_NARRATIVE".into(),
                    quote: Some(format!("quote:{index}")),
                    range_start: Some(0),
                    range_end: Some(1),
                }
            })
            .collect::<Vec<_>>();

        let started = Instant::now();
        let threads =
            build_continuity_threads(&obligations, &[], &[], &evidence, &ResumeContext::default())
                .unwrap();
        let elapsed = started.elapsed();

        assert_eq!(threads.len(), OBLIGATION_COUNT);
        assert!(threads
            .iter()
            .all(|thread| thread.evidence_refs.len() == EVIDENCE_PER_OBLIGATION));
        println!(
            "FX7_CONTINUITY_BUILD obligations={OBLIGATION_COUNT} evidence={} elapsed_ms={:.3}",
            evidence.len(),
            elapsed.as_secs_f64() * 1000.0
        );
        #[cfg(debug_assertions)]
        assert!(
            elapsed < Duration::from_secs(2),
            "continuity build took {elapsed:?}"
        );
    }
}
