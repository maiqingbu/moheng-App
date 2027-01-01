// DO NOT EDIT - generated from contracts/schemas.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GoalConstraint {
    pub id: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_no: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MacroDirection {
    pub id: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_no: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FutureReservation {
    pub reservation_id: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserved_for_volume_no: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserved_for_volume_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_before_volume_no: Option<i64>,
    pub prerequisites: Vec<String>,
    pub may_foreshadow: bool,
    pub may_reveal: bool,
    pub authority_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeIntentSeed {
    pub seed_id: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stages: Option<Vec<VolumeStage>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub climax: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StageStep {
    pub id: String,
    pub goal: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeStage {
    pub id: String,
    pub goal: String,
    pub pressure: String,
    pub cast: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_cast: Option<Vec<String>>,
    pub turn: String,
    pub estimated_chapters: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<StageStep>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TaskStatus {
    #[serde(rename = "NOT_STARTED")]
    NotStarted,
    #[serde(rename = "ACTIVE")]
    Active,
    #[serde(rename = "SATISFIED")]
    Satisfied,
    #[serde(rename = "BLOCKED")]
    Blocked,
    #[serde(rename = "INVALIDATED")]
    Invalidated,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeTask {
    pub task_id: String,
    pub class: String,
    pub objective: String,
    pub depends_on_task_ids: Vec<String>,
    pub continuity_thread_refs: Vec<String>,
    pub reservation_refs: Vec<String>,
    pub completion_predicate: Condition,
    pub estimated_chapter_cost: VolumeTaskEstimatedChapterCost,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earliest_pressure: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_pressure: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeTaskEstimatedChapterCost {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    pub preferred: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceRef {
    pub kind: String,
    pub ref_: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvidenceRef {
    pub artifact_id: String,
    pub version: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_start: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_end: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmittedSource {
    pub source_ref: SourceRef,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HorizonSlot {
    pub slot_no: i64,
    pub objective: String,
    pub tentative: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContinuityThreadProjection {
    pub thread_id: String,
    pub status: String,
    pub thread_class: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_event_id: Option<String>,
    pub evidence_refs: Vec<EvidenceRef>,
    pub authority_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeProgressProjection {
    pub volume_id: String,
    pub active_task_ids: Vec<String>,
    pub blocked_task_ids: Vec<String>,
    pub remaining_chapter_capacity: i64,
    pub planning_pressure: VolumeProgressProjectionPlanningPressure,
    pub generated_revision: i64,
}

pub type VolumeProgressProjectionPlanningPressure =
    std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskProgress {
    pub task_id: String,
    pub status: TaskStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_advanced_chapter_id: Option<String>,
    pub evidence_refs: Vec<EvidenceRef>,
    pub remaining_conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric: Option<TaskProgressMetric>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskProgressMetric {
    pub current: i64,
    pub target: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Range {
    pub min: f64,
    pub max: f64,
}

pub type OpaqueId = String;

pub type Rfc3339Utc = String;

pub type Sha256 = String;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ArtifactType {
    #[serde(rename = "CreativeBrief")]
    CreativeBrief,
    #[serde(rename = "MarketSnapshot")]
    MarketSnapshot,
    #[serde(rename = "MarketEvidenceBundle")]
    MarketEvidenceBundle,
    #[serde(rename = "GenreOpportunity")]
    GenreOpportunity,
    #[serde(rename = "MarketStrategyContract")]
    MarketStrategyContract,
    #[serde(rename = "ProjectPitch")]
    ProjectPitch,
    #[serde(rename = "StoryBlueprint")]
    StoryBlueprint,
    #[serde(rename = "NamingSystem")]
    NamingSystem,
    #[serde(rename = "EntityNameDesign")]
    EntityNameDesign,
    #[serde(rename = "StoryConstitution")]
    StoryConstitution,
    #[serde(rename = "StoryBible")]
    StoryBible,
    #[serde(rename = "StyleCard")]
    StyleCard,
    #[serde(rename = "ConstitutionSeal")]
    ConstitutionSeal,
    #[serde(rename = "BookPlan")]
    BookPlan,
    #[serde(rename = "MainContract")]
    MainContract,
    #[serde(rename = "EndgameContract")]
    EndgameContract,
    #[serde(rename = "BookStateSnapshot")]
    BookStateSnapshot,
    #[serde(rename = "BookExitState")]
    BookExitState,
    #[serde(rename = "BookHealthReport")]
    BookHealthReport,
    #[serde(rename = "BookCompletionReport")]
    BookCompletionReport,
    #[serde(rename = "NarrativeTasteProfile")]
    NarrativeTasteProfile,
    #[serde(rename = "NarrativeSemanticSeal")]
    NarrativeSemanticSeal,
    #[serde(rename = "VolumeIntent")]
    VolumeIntent,
    #[serde(rename = "VolumePlan")]
    VolumePlan,
    #[serde(rename = "VolumeContract")]
    VolumeContract,
    #[serde(rename = "PlanningStateLedger")]
    PlanningStateLedger,
    #[serde(rename = "VolumeExitState")]
    VolumeExitState,
    #[serde(rename = "VolumeHealthReport")]
    VolumeHealthReport,
    #[serde(rename = "ArcPlan")]
    ArcPlan,
    #[serde(rename = "ArcContract")]
    ArcContract,
    #[serde(rename = "ArcExitState")]
    ArcExitState,
    #[serde(rename = "ChapterPlan")]
    ChapterPlan,
    #[serde(rename = "SceneContract")]
    SceneContract,
    #[serde(rename = "DramaticAuthoringPlan")]
    DramaticAuthoringPlan,
    #[serde(rename = "SceneStrategySet")]
    SceneStrategySet,
    #[serde(rename = "SceneStrategyDecision")]
    SceneStrategyDecision,
    #[serde(rename = "ContextManifest")]
    ContextManifest,
    #[serde(rename = "ChapterCandidate")]
    ChapterCandidate,
    #[serde(rename = "ReviewReport")]
    ReviewReport,
    #[serde(rename = "NarrativeQualityReport")]
    NarrativeQualityReport,
    #[serde(rename = "RevisionPatch")]
    RevisionPatch,
    #[serde(rename = "GatePolicy")]
    GatePolicy,
    #[serde(rename = "GateCertificate")]
    GateCertificate,
    #[serde(rename = "FinalChapter")]
    FinalChapter,
    #[serde(rename = "ChapterSummary")]
    ChapterSummary,
    #[serde(rename = "ChapterExitState")]
    ChapterExitState,
    #[serde(rename = "ProductionReceipt")]
    ProductionReceipt,
    #[serde(rename = "NarrativeObligationSet")]
    NarrativeObligationSet,
    #[serde(rename = "ForeshadowPlan")]
    ForeshadowPlan,
    #[serde(rename = "CharacterArcPlan")]
    CharacterArcPlan,
    #[serde(rename = "KnowledgePlan")]
    KnowledgePlan,
    #[serde(rename = "MysteryPlan")]
    MysteryPlan,
    #[serde(rename = "ReaderDesireSnapshot")]
    ReaderDesireSnapshot,
    #[serde(rename = "ChangeRequest")]
    ChangeRequest,
    #[serde(rename = "ImpactPlan")]
    ImpactPlan,
    #[serde(rename = "RetconPlan")]
    RetconPlan,
    #[serde(rename = "PlatformPolicy")]
    PlatformPolicy,
    #[serde(rename = "OpeningContract")]
    OpeningContract,
    #[serde(rename = "SimulatedSigningReceipt")]
    SimulatedSigningReceipt,
    #[serde(rename = "PublishedChapterSnapshot")]
    PublishedChapterSnapshot,
    #[serde(rename = "PublishedPerformanceSnapshot")]
    PublishedPerformanceSnapshot,
    #[serde(rename = "PromptPackage")]
    PromptPackage,
    #[serde(rename = "ModelRunReceipt")]
    ModelRunReceipt,
    #[serde(rename = "ExportPackage")]
    ExportPackage,
    #[serde(rename = "BackupReceipt")]
    BackupReceipt,
    #[serde(rename = "IntegrityReport")]
    IntegrityReport,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ArtifactStatus {
    #[serde(rename = "CANDIDATE")]
    Candidate,
    #[serde(rename = "VALIDATED")]
    Validated,
    #[serde(rename = "COMMITTED")]
    Committed,
    #[serde(rename = "STALE")]
    Stale,
    #[serde(rename = "REJECTED")]
    Rejected,
    #[serde(rename = "SUPERSEDED")]
    Superseded,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SemanticLifecycle {
    #[serde(rename = "PROPOSAL")]
    Proposal,
    #[serde(rename = "APPROVED_PLAN")]
    ApprovedPlan,
    #[serde(rename = "MATERIALIZED")]
    Materialized,
    #[serde(rename = "CANON")]
    Canon,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AuthorityLevel {
    #[serde(rename = "A")]
    A,
    #[serde(rename = "B")]
    B,
    #[serde(rename = "C")]
    C,
    #[serde(rename = "D")]
    D,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ArtifactScopeLevel {
    #[serde(rename = "PROJECT")]
    Project,
    #[serde(rename = "BOOK")]
    Book,
    #[serde(rename = "VOLUME")]
    Volume,
    #[serde(rename = "ARC")]
    Arc,
    #[serde(rename = "CHAPTER")]
    Chapter,
    #[serde(rename = "SCENE")]
    Scene,
    #[serde(rename = "ENTITY")]
    Entity,
    #[serde(rename = "MARKET")]
    Market,
}

pub type CommandContractVersion = String;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ProjectLifecycle {
    #[serde(rename = "ACTIVE")]
    Active,
    #[serde(rename = "ARCHIVED")]
    Archived,
    #[serde(rename = "DELETING")]
    Deleting,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeadChange {
    pub artifact_type: ArtifactType,
    pub scope: ArtifactScope,
    pub artifact_id: OpaqueId,
    pub version: i64,
    pub payload_hash: Sha256,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<i64>,
}

pub type EmptyPayload = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AutoPilotRunPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creation: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_steps: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_chapter_attempts: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_chapters: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_handoff: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsSavePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelPricingSavePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductionResetChapterQuotaPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecisionSubmitPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadResponsibilityAdjustPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fulfillment_object: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_condition: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadWithdrawDecidePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatePolicyUpdatePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicate: Option<String>,
}

pub type StoryDirectionsGeneratePayload = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PitchRegeneratePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adjustment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regenerate_pitches: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PitchSelectPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StorySetupSavePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story_core: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleGeneratePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adjustment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleConfirmPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bible: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StyleCardGeneratePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StyleCardConfirmPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StyleSampleSavePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpeningReadyPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnerCorrectionPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemoryCorrectionRevokePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarketOpportunitySelectPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_opportunity_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpeningEvaluatePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_evaluation_items: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_canon_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_evidence_refs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SigningConfirmPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_evaluation_items: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_canon_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_evidence_refs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanningConfirmInterruptedPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_run_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BookPlanRevisePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanningCreateVolumeIntentPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanningCreateVolumePlanPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanningCompileChapterPlanPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_goal_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_selection: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_length_range: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanningPrepareNextChapterPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterRevisionConfirmPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductionStartPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_ids: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_of_job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<ProductionStartPayloadRevision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_length_range: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_goal_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_selection: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub present_entity_ids: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acquired_fact_ids: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub satisfied_task_ids: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductionStartPayloadRevision {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_drafts: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductionPausePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductionResumePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductionCancelPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepairPlanCreatePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnosis_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finding_refs: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_operation_kinds: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepairAuthorizePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repair_plan_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation_digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepairExecutePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repair_plan_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChangeRequestCreatePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_fact_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_refs: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_refs: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_change: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImpactPreflightPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImpactPagePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continue_global: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChangeRequestDecidePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_acknowledged: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_acknowledged: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retcon_plan_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_scope_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_risk_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_backup: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_authority_digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChangeRequestApplyPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact_digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RetconPlanCreatePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retcon_plan_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_fact_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_refs: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RetconApplyPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retcon_plan_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact_digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeRetryDirectionPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeReplanRoutePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additional_chapters: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_reality_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_responsibility_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeClosePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault_injection: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeHandoffPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_volume_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_volume_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_start: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_end: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_words: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndgameContractCreatePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_ending: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mystery_mappings: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reservation_mappings: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hard_payoff_mappings: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relevant_refs: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectCreateFromIdeaPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idea: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forbidden: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectCreateFromMarketPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forbidden: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_opportunity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_source_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_material: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectRenamePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IntegrityCheckRunPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackupCreatePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackupRestorePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ZhuqueResultRecordPayload {
    pub chapter_id: String,
    pub final_chapter_ref: ZhuqueResultRecordPayloadFinalChapterRef,
    pub body_sha256: String,
    pub outcome: serde_json::Value,
    pub reported_verdict: String,
    pub evidence: String,
    pub rates: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ZhuqueResultRecordPayloadFinalChapterRef {
    pub artifact_id: String,
    pub version: i64,
    pub payload_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunAutopilotQueuePayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_project_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancelled_project_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_projects: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportSubmissionBatchPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QueryWorkRunReportPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportWorkRunReportPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanonDelta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<OpaqueId>,
    pub fact_id: OpaqueId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_json: Option<CanonDeltaObjectJson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_from_chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_to_chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority_level: Option<AuthorityLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<CanonDeltaPayloadJson>,
}

pub type CanonDeltaObjectJson = std::collections::BTreeMap<String, serde_json::Value>;

pub type CanonDeltaPayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObligationDelta {
    pub obligation_id: OpaqueId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    pub obligation_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifecycle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub must_resolve_before_chapter: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prerequisites: Option<Vec<OpaqueId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_ref: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<ObligationDeltaPayloadJson>,
}

pub type ObligationDeltaPayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ForeshadowDelta {
    pub foreshadow_id: OpaqueId,
    pub intent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plant_chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recover_window_end_chapter: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forbidden_reveal_before_chapter: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_payload_ref: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<ForeshadowDeltaPayloadJson>,
}

pub type ForeshadowDeltaPayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KnowledgeDelta {
    pub knowledge_id: OpaqueId,
    pub knower_id: OpaqueId,
    pub fact_id: OpaqueId,
    pub epistemic_state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<KnowledgeDeltaPayloadJson>,
}

pub type KnowledgeDeltaPayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StateDelta {
    pub state_id: OpaqueId,
    pub state_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_json: Option<StateDeltaValueJson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<StateDeltaPayloadJson>,
}

pub type StateDeltaValueJson = std::collections::BTreeMap<String, serde_json::Value>;

pub type StateDeltaPayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DependencyEdge {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_id: Option<OpaqueId>,
    pub source_ref: OpaqueId,
    pub target_ref: OpaqueId,
    pub dependency_type: String,
    pub scope: String,
    pub impact_class: String,
    pub source_hash: Sha256,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<DependencyEdgePayloadJson>,
}

pub type DependencyEdgePayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JobUpdate {
    pub job_id: OpaqueId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_stage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_no: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repair_round: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<JobUpdatePayloadJson>,
}

pub type JobUpdatePayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecisionUpdate {
    pub decision_id: OpaqueId,
    pub decision_type: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<DecisionUpdatePayloadJson>,
}

pub type DecisionUpdatePayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReaderDesireDelta {
    pub desire_id: OpaqueId,
    pub desire_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_payoff_chapter: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_touched_chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_json: Option<ReaderDesireDeltaPayloadJson>,
}

pub type ReaderDesireDeltaPayloadJson = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthSourceRef {
    pub kind: String,
    pub ref_: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthFactor {
    pub factor_code: String,
    pub truth_class: String,
    pub status: String,
    pub severity: String,
    pub summary: String,
    pub detail: String,
    pub source_refs: Vec<HealthSourceRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_refs_total: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_refs_truncated: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_refs_next_cursor: Option<String>,
    pub recommended_destination: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthIssue {
    pub issue_id: String,
    pub factor_code: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_chapter: Option<i64>,
    pub recommended_destination: String,
    pub source_refs: Vec<HealthSourceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthIssuesPage {
    pub items: Vec<HealthIssue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthSourcePage {
    pub items: Vec<HealthSourceRef>,
    pub total: i64,
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthCoverage {
    pub total_factors: i64,
    pub evaluated_factors: i64,
    pub insufficient_factors: i64,
    pub unavailable_factors: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthCounters {
    pub open_obligations: i64,
    pub overdue_obligations: i64,
    pub open_foreshadows: i64,
    pub overdue_foreshadows: i64,
    pub blocked_required_tasks: i64,
    pub blocked_optional_tasks: i64,
    pub overdue_reader_desires: i64,
    pub quality_samples: i64,
    pub comparable_context_runs: i64,
    pub comparable_cost_runs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthProvenance {
    pub query_mode: String,
    pub cache_mode: String,
    pub source_revision: i64,
    pub bounded: bool,
    pub full_manuscript_scan: bool,
    pub factor_sources: HealthProvenanceFactorSources,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor_source_pages: Option<HealthProvenanceFactorSourcePages>,
}

pub type HealthProvenanceFactorSources = std::collections::BTreeMap<String, Vec<HealthSourceRef>>;

pub type HealthProvenanceFactorSourcePages = std::collections::BTreeMap<String, HealthSourcePage>;

pub type NarrativeDefinitions = serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BookPlanR1 {
    pub payload_schema: serde_json::Value,
    pub planning_maturity: String,
    pub story_promise: String,
    pub protagonist_macro_direction: String,
    pub ending_boundary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub must_achieve: Option<Vec<GoalConstraint>>,
    pub must_not_break: Vec<GoalConstraint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationship_macro_directions: Option<Vec<MacroDirection>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub major_mystery_goals: Option<Vec<MacroDirection>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub future_reservations: Option<Vec<FutureReservation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_intent_seeds: Option<Vec<VolumeIntentSeed>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_canon_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_evidence_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_actual_state_digest: Option<String>,
    pub opening_hypotheses: Vec<String>,
    pub global_length_budget: BookPlanR1GlobalLengthBudget,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BookPlanR1GlobalLengthBudget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_words: Option<i64>,
    pub preferred_words: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_words: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeIntentR1 {
    pub payload_schema: serde_json::Value,
    pub volume_function: String,
    pub entry_conditions: Vec<Condition>,
    pub must_achieve: Vec<GoalConstraint>,
    pub must_not_break: Vec<GoalConstraint>,
    pub required_exit_conditions: Vec<Condition>,
    pub future_reservation_refs: Vec<String>,
    pub cross_volume_responsibility_refs: Vec<String>,
    pub target_chapter_range: VolumeIntentR1TargetChapterRange,
    pub target_word_range: VolumeIntentR1TargetWordRange,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_book_plan_ref: Option<ArtifactRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compiled_from_project_revision: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_canon_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_evidence_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeIntentR1TargetChapterRange {
    pub min: i64,
    pub preferred: i64,
    pub max: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeIntentR1TargetWordRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    pub preferred: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumePlanR1 {
    pub payload_schema: serde_json::Value,
    pub volume_intent_ref: ArtifactRef,
    pub route_version: i64,
    pub tasks: Vec<VolumeTask>,
    pub route_invariants: Vec<String>,
    pub required_exit_conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub climax_reservation: Option<VolumePlanR1ClimaxReservation>,
    pub capacity_budget: VolumePlanR1CapacityBudget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_contract_refs: Option<Vec<ArtifactRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compiled_from_project_revision: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_evidence_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumePlanR1ClimaxReservation {
    pub task_id: String,
    pub min_remaining_capacity: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumePlanR1CapacityBudget {
    pub min_chapters: i64,
    pub preferred_chapters: i64,
    pub max_chapters: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContextManifestR1 {
    pub payload_schema: serde_json::Value,
    pub execution_mode: String,
    pub compiled_from_project_revision: i64,
    pub compiled_from_state_digest: String,
    pub goal_contract_refs: Vec<ArtifactRef>,
    pub active_volume_task_refs: Vec<String>,
    pub continuity_thread_refs: Vec<String>,
    pub future_reservation_refs: Vec<String>,
    pub narrative_state_sources: Vec<SourceRef>,
    pub selected_evidence: Vec<EvidenceRef>,
    pub hard_source_count: i64,
    pub omitted_soft_sources: Vec<OmittedSource>,
    pub budget: ContextManifestR1Budget,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContextManifestR1Budget {
    pub hard_tokens: i64,
    pub soft_tokens: i64,
    pub total_tokens: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_step_rules_digest: Option<String>,
    pub payload_schema: serde_json::Value,
    pub chapter_id: String,
    pub compiled_from_project_revision: i64,
    pub compiled_from_state_digest: String,
    pub context_manifest_ref: ArtifactRef,
    pub chapter_goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_role: Option<String>,
    pub active_task_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hard_scope: Option<ChapterPlanR1HardScope>,
    pub continuity_actions: Vec<ChapterPlanR1ContinuityActionsItem>,
    pub required_state_outcomes: Vec<Condition>,
    pub forbidden_transitions: Vec<Condition>,
    pub knowledge_boundaries: Vec<String>,
    pub reservation_refs: Vec<String>,
    pub scene_execution: Vec<serde_json::Value>,
    pub horizon_preview: Vec<HorizonSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR1HardScope {
    pub task_refs: Vec<String>,
    pub responsibility_refs: Vec<String>,
    pub reservation_refs: Vec<String>,
    pub entity_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR1ContinuityActionsItem {
    pub thread_ref: String,
    pub disposition: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2 {
    pub payload_schema: serde_json::Value,
    pub chapter_id: String,
    pub chapter_title: String,
    pub compiled_from_project_revision: i64,
    pub compiled_from_state_digest: String,
    pub context_manifest_ref: ArtifactRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_step_rules_digest: Option<String>,
    pub chapter_goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_role: Option<String>,
    pub active_task_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_refs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hard_scope: Option<ChapterPlanR2HardScope>,
    pub continuity_actions: Vec<ChapterPlanR2ContinuityActionsItem>,
    pub required_state_outcomes: Vec<Condition>,
    pub forbidden_transitions: Vec<Condition>,
    pub knowledge_boundaries: Vec<String>,
    pub reservation_refs: Vec<String>,
    pub horizon_preview: Vec<HorizonSlot>,
    pub craft: ChapterPlanR2Craft,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2HardScope {
    pub task_refs: Vec<String>,
    pub responsibility_refs: Vec<String>,
    pub reservation_refs: Vec<String>,
    pub entity_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2ContinuityActionsItem {
    pub thread_ref: String,
    pub disposition: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2Craft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub big_turn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_discovery: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protagonist_win: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<ChapterPlanR2CraftDevice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warmth: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emotional_beat: Option<String>,
    pub situation_change: ChapterPlanR2CraftSituationChange,
    pub scenes: Vec<ChapterPlanR2CraftScenesItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_losses: Option<Vec<String>>,
    pub end_hook: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spine: Option<ChapterPlanR2CraftSpine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_loops: Option<Vec<ChapterPlanR2CraftOpenLoopsItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_loop_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict_signature: Option<ChapterPlanR2CraftConflictSignature>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landmarks: Option<Vec<ChapterPlanR2CraftLandmarksItem>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2CraftDevice {
    pub name: String,
    pub status: String,
    pub how_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2CraftSituationChange {
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2CraftScenesItem {
    pub place: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_type: Option<String>,
    pub people: Vec<ChapterPlanR2CraftScenesItemPeopleItem>,
    pub conflict: String,
    pub events: Vec<String>,
    pub reader_question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_characters: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2CraftScenesItemPeopleItem {
    pub name: String,
    pub wants: String,
    pub hides: String,
    pub why_here: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2CraftSpine {
    pub goal: String,
    pub change: String,
    pub cost: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2CraftOpenLoopsItem {
    pub id: String,
    pub question: String,
    pub opened_chapter: i64,
    pub due_chapter: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2CraftConflictSignature {
    pub place: String,
    pub people: Vec<String>,
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterPlanR2CraftLandmarksItem {
    pub scene: i64,
    pub action: String,
    pub new_consequence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleR1 {
    pub payload_schema: serde_json::Value,
    pub stage: String,
    pub generation: i64,
    pub variant: String,
    pub angle: String,
    pub story_constitution_ref: ArtifactRef,
    pub confirmed_from_ref: serde_json::Value,
    pub normal_world: String,
    pub mechanism: StoryBibleR1Mechanism,
    pub protagonist: StoryBibleR1Protagonist,
    pub emotional_anchor: StoryBibleR1EmotionalAnchor,
    pub antagonist: StoryBibleR1Antagonist,
    pub cast: Vec<StoryBibleR1CastItem>,
    pub opening_arc: Vec<StoryBibleR1OpeningArcItem>,
    pub created_at: Rfc3339Utc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleR1Mechanism {
    pub experience: String,
    pub rules: Vec<StoryBibleR1MechanismRulesItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleR1MechanismRulesItem {
    pub rule: String,
    pub numbers: String,
    pub how_readers_see_it: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleR1Protagonist {
    pub name: String,
    pub gender: String,
    pub personality: String,
    pub flaw: String,
    pub wants_now: String,
    pub humor_style: String,
    pub inner_voice_style: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleR1EmotionalAnchor {
    pub object: String,
    pub memory_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleR1Antagonist {
    pub name: String,
    pub gender: String,
    pub position: String,
    pub wants: String,
    pub method: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleR1CastItem {
    pub name: String,
    pub gender: String,
    pub role: String,
    pub relation: String,
    pub private_agenda: String,
    pub speech_style: String,
    pub contrast_with_protagonist: String,
    pub first_appears: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryBibleR1OpeningArcItem {
    pub chapter: i64,
    pub direction: String,
    pub protagonist_win: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StyleCardR1 {
    pub payload_schema: serde_json::Value,
    pub stage: String,
    pub generation: i64,
    pub variant: String,
    pub label: String,
    pub source: StyleCardR1Source,
    pub confirmed_from_ref: serde_json::Value,
    pub targets: StyleCardR1Targets,
    pub narration: StyleCardR1Narration,
    pub opening_structure: Vec<String>,
    pub rules: Vec<String>,
    pub forbidden: Vec<String>,
    pub examples: Vec<StyleCardR1ExamplesItem>,
    pub created_at: Rfc3339Utc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StyleCardR1Source {
    pub kind: String,
    pub archetype_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StyleCardR1Targets {
    pub avg_paragraph_chars: Range,
    pub short_paragraph_pct: Range,
    pub dialogue_paragraph_pct: Range,
    pub simile_per1k: Range,
    pub explain_per1k: Range,
    pub exclaim_per1k: Range,
    pub question_per1k: Range,
    pub ellipsis_per1k: Range,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StyleCardR1Narration {
    pub person: String,
    pub pov_policy: String,
    pub voice: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StyleCardR1ExamplesItem {
    pub technique: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChapterExitStateR1 {
    pub payload_schema: serde_json::Value,
    pub chapter_id: String,
    pub closed_at: String,
    pub state_digest: String,
    pub active_thread_refs: Vec<String>,
    pub task_states: Vec<TaskProgress>,
    pub canon_event_refs: Vec<String>,
    pub evidence_refs: Vec<EvidenceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VolumeExitStateR1 {
    pub payload_schema: serde_json::Value,
    pub volume_id: String,
    pub closed_at: String,
    pub state_digest: String,
    pub remaining_task_ids: Vec<String>,
    pub unresolved_thread_refs: Vec<String>,
    pub next_volume_eligibility: String,
    pub handoff_evidence_refs: Vec<EvidenceRef>,
}

pub type SharedDefinitions = serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtifactRef {
    pub artifact_id: OpaqueId,
    pub version: i64,
    pub payload_hash: Sha256,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtifactScope {
    pub level: ArtifactScopeLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arc_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform_id: Option<OpaqueId>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtifactEnvelope {
    pub artifact_id: OpaqueId,
    pub project_id: OpaqueId,
    pub artifact_type: ArtifactType,
    pub scope: ArtifactScope,
    pub version: i64,
    pub schema_version: String,
    pub artifact_status: ArtifactStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_lifecycle: Option<SemanticLifecycle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority_level: Option<AuthorityLevel>,
    pub payload: serde_json::Value,
    pub payload_hash: Sha256,
    pub dependency_refs: Vec<ArtifactRef>,
    pub provenance: ArtifactEnvelopeProvenance,
    pub created_at: Rfc3339Utc,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed_at: Option<Rfc3339Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtifactEnvelopeProvenance {
    pub created_by: String,
    pub command_id: OpaqueId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_run_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_ref: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_manifest_ref: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_refs: Option<Vec<OpaqueId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_certificate_refs: Option<Vec<OpaqueId>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommandEnvelope {
    pub command_id: OpaqueId,
    pub command_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<i64>,
    pub requested_at: Rfc3339Utc,
    pub idempotency_key: OpaqueId,
    pub payload: CommandEnvelopePayload,
    pub contract_version: CommandContractVersion,
}

pub type CommandEnvelopePayload = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommandPayloadsR1 {
    pub command_type: String,
    pub payload: CommandPayloadsR1Payload,
}

pub type CommandPayloadsR1Payload = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectCommandReceipt {
    pub receipt_id: OpaqueId,
    pub project_id: OpaqueId,
    pub result_project_id: OpaqueId,
    pub command_id: OpaqueId,
    pub idempotency_key: OpaqueId,
    pub command_type: String,
    pub before_revision: i64,
    pub after_revision: i64,
    pub request_digest: Sha256,
    pub committed_at: Rfc3339Utc,
    pub receipt_digest: Sha256,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_result: Option<ProjectCommandReceiptControlResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectCommandReceiptControlResult {
    pub job_id: OpaqueId,
    pub control: String,
    pub applied: bool,
    pub action_status: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommitBundle {
    pub commit_id: OpaqueId,
    pub project_id: OpaqueId,
    pub command_id: OpaqueId,
    pub idempotency_key: OpaqueId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_project_revision: Option<i64>,
    pub contract_version: CommandContractVersion,
    pub created_at: Rfc3339Utc,
    pub artifacts: Vec<ArtifactEnvelope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_updates: Option<Vec<HeadChange>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canon_delta: Option<Vec<CanonDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obligation_delta: Option<Vec<ObligationDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreshadow_delta: Option<Vec<ForeshadowDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge_delta: Option<Vec<KnowledgeDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_delta: Option<Vec<StateDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependency_edges: Option<Vec<DependencyEdge>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_updates: Option<Vec<JobUpdate>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_updates: Option<Vec<DecisionUpdate>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader_desire_delta: Option<Vec<ReaderDesireDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_certificates: Option<Vec<GateCertificate>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt_draft: Option<ReceiptDraft>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommitDeltas {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canon_delta: Option<Vec<CanonDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obligation_delta: Option<Vec<ObligationDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreshadow_delta: Option<Vec<ForeshadowDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge_delta: Option<Vec<KnowledgeDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_delta: Option<Vec<StateDelta>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependency_edges: Option<Vec<DependencyEdge>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_updates: Option<Vec<JobUpdate>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_updates: Option<Vec<DecisionUpdate>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader_desire_delta: Option<Vec<ReaderDesireDelta>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommitReceipt {
    pub receipt_id: OpaqueId,
    pub commit_id: OpaqueId,
    pub project_id: OpaqueId,
    pub command_id: OpaqueId,
    pub idempotency_key: OpaqueId,
    pub before_revision: i64,
    pub after_revision: i64,
    pub bundle_digest: Sha256,
    pub committed_artifact_refs: Vec<ArtifactRef>,
    pub head_changes: Vec<HeadChange>,
    pub applied_delta_counts: CommitReceiptAppliedDeltaCounts,
    pub gate_certificate_refs: Vec<OpaqueId>,
    pub committed_at: Rfc3339Utc,
    pub receipt_digest: Sha256,
}

pub type CommitReceiptAppliedDeltaCounts = std::collections::BTreeMap<String, i64>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DomainReceipt {
    pub receipt_id: OpaqueId,
    pub project_id: OpaqueId,
    pub domain: String,
    pub command_id: OpaqueId,
    pub commit_receipt_id: OpaqueId,
    pub artifact_refs: Vec<ArtifactRef>,
    pub payload: DomainReceiptPayload,
    pub created_at: Rfc3339Utc,
    pub receipt_digest: Sha256,
}

pub type DomainReceiptPayload = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GateCertificate {
    pub certificate_id: OpaqueId,
    pub project_id: OpaqueId,
    pub gate_policy_ref: ArtifactRef,
    pub subject_ref: ArtifactRef,
    pub evidence_refs: Vec<ArtifactRef>,
    pub source_digest: Sha256,
    pub passed_at: Rfc3339Utc,
    pub certificate_digest: Sha256,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReceiptDraft {
    pub domain: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt_id: Option<OpaqueId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_refs: Option<Vec<ArtifactRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<ReceiptDraftPayload>,
}

pub type ReceiptDraftPayload = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QueryEnvelope {
    pub project_id: OpaqueId,
    pub scope: String,
    pub pagination: PageRequest,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectCatalogRecord {
    pub project_id: OpaqueId,
    pub project_path: String,
    pub title: String,
    pub lifecycle: ProjectLifecycle,
    pub created_at: Rfc3339Utc,
    pub updated_at: Rfc3339Utc,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_opened_at: Option<Rfc3339Utc>,
    pub project_schema_version: String,
    pub compatibility_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Budget {
    pub budget_id: OpaqueId,
    pub project_id: OpaqueId,
    pub chapter_id: OpaqueId,
    pub importance_class: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_policy_ref: Option<OpaqueId>,
    pub target_model_runs: i64,
    pub soft_max_model_runs: i64,
    pub hard_max_model_runs: i64,
    pub input_token_budget: i64,
    pub output_token_budget: i64,
    pub repair_run_limit: i64,
    pub wall_clock_budget_ms: i64,
    pub cost_budget_cents: i64,
    pub strategy_search_budget: i64,
    pub frozen_at: Rfc3339Utc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LongFormHealthProjectionR1 {
    pub payload_schema: String,
    pub project_id: String,
    pub project_revision: i64,
    pub checked_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<i64>,
    pub level: String,
    pub coverage: LongFormHealthProjectionR1Coverage,
    pub factors: Vec<HealthFactor>,
    pub issues: HealthIssuesPage,
    pub counters: HealthCounters,
    pub provenance: HealthProvenance,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LongFormHealthProjectionR1Coverage {
    pub total_factors: i64,
    pub evaluated_factors: i64,
    pub insufficient_factors: i64,
    pub unavailable_factors: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndgameContractR1 {
    pub payload_schema: serde_json::Value,
    pub compiled_from_project_revision: i64,
    pub compiled_from_relevant_state_digest: String,
    pub book_plan_ref: ArtifactRef,
    pub ending_boundary_digest: String,
    pub requested_ending: EndgameContractR1RequestedEnding,
    pub hard_responsibilities: Vec<EndgameContractR1HardResponsibilitiesItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mystery_mappings: Option<Vec<EndgameContractR1MysteryMappingsItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hard_payoff_mappings: Option<Vec<EndgameContractR1HardPayoffMappingsItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reservation_mappings: Option<Vec<EndgameContractR1ReservationMappingsItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relevant_refs: Option<Vec<String>>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndgameContractR1RequestedEnding {
    pub summary: String,
    pub confirmation_source: serde_json::Value,
    pub confirmed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndgameContractR1HardResponsibilitiesItem {
    pub responsibility_id: String,
    pub kind: String,
    pub source_refs: Vec<String>,
    pub authority_class: String,
    pub required_disposition: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndgameContractR1MysteryMappingsItem {
    pub source_mystery_id: String,
    pub mapped_responsibility_refs: Vec<String>,
    pub mapping_confirmation: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndgameContractR1HardPayoffMappingsItem {
    pub payoff_id: String,
    pub fulfillment_evidence_refs: Vec<String>,
    pub fulfilled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndgameContractR1ReservationMappingsItem {
    pub reservation_id: String,
    pub fulfillment_evidence_refs: Vec<String>,
    pub mapping_confirmation: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndgameConstraintSnapshotR1 {
    pub payload_schema: serde_json::Value,
    pub project_id: String,
    pub project_revision: i64,
    pub relevant_state_digest: String,
    pub requested_ending_confirmed: bool,
    pub hard_responsibility_count: i64,
    pub unresolved_hard_obligations: i64,
    pub unmapped_mysteries: i64,
    pub unresolved_hard_payoffs: i64,
    pub unfulfilled_hard_reservations: i64,
    pub open_hard_continuity: i64,
    pub blocked_required_tasks: i64,
    pub final_volume_closed: bool,
    pub plan_stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionSnapshotR1 {
    pub payload_schema: serde_json::Value,
    pub project_id: String,
    pub project_revision: i64,
    pub relevant_state_digest: String,
    pub status: String,
    pub blocker_count: i64,
    pub advisory_count: i64,
    pub checks: Vec<CompletionSnapshotR1ChecksItem>,
}

pub type CompletionSnapshotR1ChecksItem = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BookExitStateR1 {
    pub payload_schema: serde_json::Value,
    pub closed_at: String,
    pub project_revision: i64,
    pub relevant_state_digest: String,
    pub endgame_contract_ref: ArtifactRef,
    pub final_chapter_count: i64,
    pub first_final_chapter_ref: serde_json::Value,
    pub last_final_chapter_ref: serde_json::Value,
    pub manuscript_inventory_digest: String,
    pub canon_digest: String,
    pub knowledge_digest: String,
    pub continuity_digest: String,
    pub reservation_digest: String,
    pub obligation_digest: String,
    pub task_reality_digest: String,
    pub final_chapter_inventory_digest: String,
    pub final_volume_exit_state_ref: ArtifactRef,
    pub completion_report_ref: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BookCompletionReportR1 {
    pub payload_schema: serde_json::Value,
    pub completed_at: String,
    pub project_revision: i64,
    pub relevant_state_digest: String,
    pub endgame_contract_ref: ArtifactRef,
    pub completion_gate_result: String,
    pub check_summaries: Vec<BookCompletionReportR1CheckSummariesItem>,
    pub export_preflight_digest: String,
    pub book_exit_state_ref: ArtifactRef,
    pub completion_receipt_ref: String,
}

pub type BookCompletionReportR1CheckSummariesItem =
    std::collections::BTreeMap<String, serde_json::Value>;
