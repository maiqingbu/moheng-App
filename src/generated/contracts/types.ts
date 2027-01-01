/* DO NOT EDIT - generated from contracts/schemas. */

export interface GoalConstraint {
  "id": string
  "description": string
  "kind"?: "CANON_REFS"
  "refs"?: Array<string>
  "volumeNo"?: number
}

export interface MacroDirection {
  "id": string
  "description": string
  "kind"?: "CANON_REFS"
  "refs"?: Array<string>
  "volumeNo"?: number
}

export interface FutureReservation {
  "reservationId": string
  "description": string
  "kind"?: "CANON_REFS"
  "refs"?: Array<string>
  "reservedForVolumeNo"?: number | null
  "reservedForVolumeId"?: string | null
  "notBeforeVolumeNo"?: number | null
  "prerequisites": Array<string>
  "mayForeshadow": boolean
  "mayReveal": boolean
  "authorityLevel": "A" | "B"
}

export interface VolumeIntentSeed {
  "seedId": string
  "description": string
  "kind"?: "CANON_REFS"
  "refs"?: Array<string>
  "stages"?: Array<VolumeStage>
  "climax"?: string
}

export interface StageStep {
  "id": string
  "goal": string
}

export interface VolumeStage {
  "id": string
  "goal": string
  "pressure": string
  "cast": Array<string>
  "newCast"?: Array<string>
  "turn": string
  "estimatedChapters": number
  "steps"?: Array<StageStep>
}

export interface Condition {
  "kind": string
  "value"?: unknown
}

export type TaskStatus = "NOT_STARTED" | "ACTIVE" | "SATISFIED" | "BLOCKED" | "INVALIDATED"

export interface VolumeTask {
  "taskId": string
  "class": "REQUIRED" | "OPTIONAL" | "FLEXIBLE" | "CLIMAX" | "RESERVED"
  "objective": string
  "dependsOnTaskIds": Array<string>
  "continuityThreadRefs": Array<string>
  "reservationRefs": Array<string>
  "completionPredicate": Condition
  "estimatedChapterCost": { "min"?: number | null; "preferred": number; "max"?: number | null }
  "earliestPressure"?: number | null
  "latestPressure"?: number | null
}

export interface SourceRef {
  "kind": string
  "ref": string
}

export interface EvidenceRef {
  "artifactId": string
  "version": number
  "rangeStart"?: number | null
  "rangeEnd"?: number | null
  "quote"?: string | null
}

export interface OmittedSource {
  "sourceRef": SourceRef
  "reason": string
}

export interface HorizonSlot {
  "slotNo": number
  "objective": string
  "tentative": unknown
}

export interface ContinuityThreadProjection {
  "threadId": string
  "status": "OPEN" | "SUSPENDED" | "RESOLVED" | "ABANDONED"
  "threadClass": string
  "sourceEventId"?: string | null
  "evidenceRefs": Array<EvidenceRef>
  "authorityLevel": "A" | "B" | "C"
}

export interface VolumeProgressProjection {
  "volumeId": string
  "activeTaskIds": Array<string>
  "blockedTaskIds": Array<string>
  "remainingChapterCapacity": number
  "planningPressure": {  }
  "generatedRevision": number
}

export interface TaskProgress {
  "taskId": string
  "status": TaskStatus
  "lastAdvancedChapterId"?: string | null
  "evidenceRefs": Array<EvidenceRef>
  "remainingConditions": Array<Condition>
  "metric"?: { "current": number; "target": number } | null
}

export type NarrativeDefinitions = unknown

export interface BookPlanR1 {
  "payloadSchema": unknown
  "planningMaturity": "SEED" | "APPROVED"
  "storyPromise": string
  "protagonistMacroDirection": string
  "endingBoundary": string
  "mustAchieve"?: Array<GoalConstraint>
  "mustNotBreak": Array<GoalConstraint>
  "relationshipMacroDirections"?: Array<MacroDirection>
  "majorMysteryGoals"?: Array<MacroDirection>
  "futureReservations"?: Array<FutureReservation>
  "volumeIntentSeeds"?: Array<VolumeIntentSeed>
  "openingCanonRefs"?: Array<string>
  "signingEvidenceRefs"?: Array<string>
  "openingActualStateDigest"?: string
  "openingHypotheses": Array<string>
  "globalLengthBudget": { "minWords"?: number | null; "preferredWords": number; "maxWords"?: number | null }
}

export interface VolumeIntentR1 {
  "payloadSchema": unknown
  "volumeFunction": string
  "entryConditions": Array<Condition>
  "mustAchieve": Array<GoalConstraint>
  "mustNotBreak": Array<GoalConstraint>
  "requiredExitConditions": Array<Condition>
  "futureReservationRefs": Array<string>
  "crossVolumeResponsibilityRefs": Array<string>
  "targetChapterRange": { "min": number; "preferred": number; "max": number }
  "targetWordRange": { "min"?: number | null; "preferred": number; "max"?: number | null }
  "sourceBookPlanRef"?: ArtifactRef
  "compiledFromProjectRevision"?: number
  "sourceCanonRefs"?: Array<string>
  "sourceEvidenceRefs"?: Array<string>
  "semanticDigest"?: string
}

export interface VolumePlanR1 {
  "payloadSchema": unknown
  "volumeIntentRef": ArtifactRef
  "routeVersion": number
  "tasks": Array<VolumeTask>
  "routeInvariants": Array<string>
  "requiredExitConditions": Array<Condition>
  "climaxReservation"?: { "taskId": string; "minRemainingCapacity": number } | null
  "capacityBudget": { "minChapters": number; "preferredChapters": number; "maxChapters": number }
  "goalContractRefs"?: Array<ArtifactRef>
  "compiledFromProjectRevision"?: number
  "sourceEvidenceRefs"?: Array<string>
  "semanticDigest"?: string
}

export interface ContextManifestR1 {
  "payloadSchema": unknown
  "executionMode": "OPENING_BOOTSTRAP" | "LONG_FORM"
  "compiledFromProjectRevision": number
  "compiledFromStateDigest": string
  "goalContractRefs": Array<ArtifactRef>
  "activeVolumeTaskRefs": Array<string>
  "continuityThreadRefs": Array<string>
  "futureReservationRefs": Array<string>
  "narrativeStateSources": Array<SourceRef>
  "selectedEvidence": Array<EvidenceRef>
  "hardSourceCount": number
  "omittedSoftSources": Array<OmittedSource>
  "budget": { "hardTokens": number; "softTokens": number; "totalTokens": number }
}

export interface ChapterPlanR1 {
  "stageStepRulesDigest"?: string
  "payloadSchema": unknown
  "chapterId": string
  "compiledFromProjectRevision": number
  "compiledFromStateDigest": string
  "contextManifestRef": ArtifactRef
  "chapterGoal": string
  "chapterRole"?: "普通" | "过渡" | "重要" | "升级" | "回报" | "高潮前" | "高潮"
  "activeTaskRefs": Array<string>
  "entityRefs"?: Array<string>
  "hardScope"?: { "taskRefs": Array<string>; "responsibilityRefs": Array<string>; "reservationRefs": Array<string>; "entityRefs": Array<string> }
  "continuityActions": Array<{ "threadRef": string; "disposition": "ADVANCE" | "RESOLVE" | "DEFER_WITH_BRIDGE" | "NO_LONGER_APPLICABLE_CHANGE_REQUEST"; "bridge"?: string | null }>
  "requiredStateOutcomes": Array<Condition>
  "forbiddenTransitions": Array<Condition>
  "knowledgeBoundaries": Array<string>
  "reservationRefs": Array<string>
  "sceneExecution": Array<unknown>
  "horizonPreview": Array<HorizonSlot>
}

export interface ChapterPlanR2 {
  "payloadSchema": unknown
  "chapterId": string
  "chapterTitle": string
  "compiledFromProjectRevision": number
  "compiledFromStateDigest": string
  "contextManifestRef": ArtifactRef
  "stageStepRulesDigest"?: string
  "chapterGoal": string
  "chapterRole"?: "普通" | "过渡" | "重要" | "升级" | "回报" | "高潮前" | "高潮"
  "activeTaskRefs": Array<string>
  "entityRefs"?: Array<string>
  "hardScope"?: { "taskRefs": Array<string>; "responsibilityRefs": Array<string>; "reservationRefs": Array<string>; "entityRefs": Array<string> }
  "continuityActions": Array<{ "threadRef": string; "disposition": "ADVANCE" | "RESOLVE" | "DEFER_WITH_BRIDGE" | "NO_LONGER_APPLICABLE_CHANGE_REQUEST"; "bridge"?: string | null }>
  "requiredStateOutcomes": Array<Condition>
  "forbiddenTransitions": Array<Condition>
  "knowledgeBoundaries": Array<string>
  "reservationRefs": Array<string>
  "horizonPreview": Array<HorizonSlot>
  "craft": { "bigTurn"?: string; "smallDiscovery"?: string; "protagonistWin"?: string; "device"?: { "name": string; "status": "NEW" | "ESCALATED"; "howUsed": string }; "warmth"?: string; "emotionalBeat"?: string; "situationChange": { "before": string; "after": string }; "scenes": Array<{ "place": string; "sceneType"?: string; "people": Array<{ "name": string; "wants": string; "hides": string; "whyHere": string }>; "conflict": string; "events": Array<string>; "readerQuestion": string; "estimatedCharacters"?: number }>; "newLosses"?: Array<string>; "endHook": string; "spine"?: { "goal": string; "change": string; "cost": string }; "openLoops"?: Array<{ "id": string; "question": string; "openedChapter": number; "dueChapter": number }>; "closedLoopIds"?: Array<string>; "conflictSignature"?: { "place": string; "people": Array<string>; "action": string }; "landmarks"?: Array<{ "scene": number; "action": string; "newConsequence": string }> }
}

export interface StoryBibleR1 {
  "payloadSchema": unknown
  "stage": "CANDIDATE" | "CONFIRMED"
  "generation": number
  "variant": string
  "angle": string
  "storyConstitutionRef": ArtifactRef
  "confirmedFromRef": unknown
  "normalWorld": string
  "mechanism": { "experience": string; "rules": Array<{ "rule": string; "numbers": string; "howReadersSeeIt": string }> }
  "protagonist": { "name": string; "gender": string; "personality": string; "flaw": string; "wantsNow": string; "humorStyle": string; "innerVoiceStyle": string }
  "emotionalAnchor": { "object": string; "memorySummary": string }
  "antagonist": { "name": string; "gender": string; "position": string; "wants": string; "method": string }
  "cast": Array<{ "name": string; "gender": string; "role": string; "relation": string; "privateAgenda": string; "speechStyle": string; "contrastWithProtagonist": string; "firstAppears": number }>
  "openingArc": Array<{ "chapter": number; "direction": string; "protagonistWin": string }>
  "createdAt": Rfc3339Utc
}

export interface Range {
  "min": number
  "max": number
}

export interface StyleCardR1 {
  "payloadSchema": unknown
  "stage": "CANDIDATE" | "CONFIRMED"
  "generation": number
  "variant": string
  "label": string
  "source": { "kind": "MARKET_ARCHETYPE" | "USER_SAMPLE"; "archetypeIds": Array<string>; "sampleDigest": string | null }
  "confirmedFromRef": unknown
  "targets": { "avgParagraphChars": Range; "shortParagraphPct": Range; "dialogueParagraphPct": Range; "similePer1k": Range; "explainPer1k": Range; "exclaimPer1k": Range; "questionPer1k": Range; "ellipsisPer1k": Range }
  "narration": { "person": "FIRST" | "THIRD"; "povPolicy": "STRICT" | "SHORT_CUTS_ALLOWED"; "voice": string }
  "openingStructure": Array<string>
  "rules": Array<string>
  "forbidden": Array<string>
  "examples": Array<{ "technique": string; "lines": Array<string> }>
  "createdAt": Rfc3339Utc
}

export interface ChapterExitStateR1 {
  "payloadSchema": unknown
  "chapterId": string
  "closedAt": string
  "stateDigest": string
  "activeThreadRefs": Array<string>
  "taskStates": Array<TaskProgress>
  "canonEventRefs": Array<string>
  "evidenceRefs": Array<EvidenceRef>
}

export interface VolumeExitStateR1 {
  "payloadSchema": unknown
  "volumeId": string
  "closedAt": string
  "stateDigest": string
  "remainingTaskIds": Array<string>
  "unresolvedThreadRefs": Array<string>
  "nextVolumeEligibility": "ELIGIBLE" | "BLOCKED"
  "handoffEvidenceRefs": Array<EvidenceRef>
}

export type OpaqueId = string

export type Rfc3339Utc = string

export type Sha256 = string

export type ArtifactType = "CreativeBrief" | "MarketSnapshot" | "MarketEvidenceBundle" | "GenreOpportunity" | "MarketStrategyContract" | "ProjectPitch" | "StoryBlueprint" | "NamingSystem" | "EntityNameDesign" | "StoryConstitution" | "StoryBible" | "StyleCard" | "ConstitutionSeal" | "BookPlan" | "MainContract" | "EndgameContract" | "BookStateSnapshot" | "BookExitState" | "BookHealthReport" | "BookCompletionReport" | "NarrativeTasteProfile" | "NarrativeSemanticSeal" | "VolumeIntent" | "VolumePlan" | "VolumeContract" | "PlanningStateLedger" | "VolumeExitState" | "VolumeHealthReport" | "ArcPlan" | "ArcContract" | "ArcExitState" | "ChapterPlan" | "SceneContract" | "DramaticAuthoringPlan" | "SceneStrategySet" | "SceneStrategyDecision" | "ContextManifest" | "ChapterCandidate" | "ReviewReport" | "NarrativeQualityReport" | "RevisionPatch" | "GatePolicy" | "GateCertificate" | "FinalChapter" | "ChapterSummary" | "ChapterExitState" | "ProductionReceipt" | "NarrativeObligationSet" | "ForeshadowPlan" | "CharacterArcPlan" | "KnowledgePlan" | "MysteryPlan" | "ReaderDesireSnapshot" | "ChangeRequest" | "ImpactPlan" | "RetconPlan" | "PlatformPolicy" | "OpeningContract" | "SimulatedSigningReceipt" | "PublishedChapterSnapshot" | "PublishedPerformanceSnapshot" | "PromptPackage" | "ModelRunReceipt" | "ExportPackage" | "BackupReceipt" | "IntegrityReport"

export type ArtifactStatus = "CANDIDATE" | "VALIDATED" | "COMMITTED" | "STALE" | "REJECTED" | "SUPERSEDED"

export type SemanticLifecycle = "PROPOSAL" | "APPROVED_PLAN" | "MATERIALIZED" | "CANON"

export type AuthorityLevel = "A" | "B" | "C" | "D"

export type ArtifactScopeLevel = "PROJECT" | "BOOK" | "VOLUME" | "ARC" | "CHAPTER" | "SCENE" | "ENTITY" | "MARKET"

export type CommandContractVersion = string

export type ProjectLifecycle = "ACTIVE" | "ARCHIVED" | "DELETING"

export interface HeadChange {
  "artifactType": ArtifactType
  "scope": ArtifactScope
  "artifactId": OpaqueId
  "version": number
  "payloadHash": Sha256
}

export interface PageRequest {
  "cursor"?: string | null
  "pageSize"?: number
}

export type SharedDefinitions = unknown

export interface ArtifactRef {
  "artifactId": OpaqueId
  "version": number
  "payloadHash": Sha256
}

export interface ArtifactScope {
  "level": ArtifactScopeLevel
  "bookId"?: OpaqueId
  "volumeId"?: OpaqueId
  "arcId"?: OpaqueId
  "chapterId"?: OpaqueId
  "sceneId"?: OpaqueId
  "entityId"?: OpaqueId
  "platformId"?: OpaqueId
}

export interface ArtifactEnvelope {
  "artifactId": OpaqueId
  "projectId": OpaqueId
  "artifactType": ArtifactType
  "scope": ArtifactScope
  "version": number
  "schemaVersion": string
  "artifactStatus": ArtifactStatus
  "semanticLifecycle"?: SemanticLifecycle
  "authorityLevel"?: AuthorityLevel
  "payload": unknown
  "payloadHash": Sha256
  "dependencyRefs": Array<ArtifactRef>
  "provenance": { "createdBy": string; "commandId": OpaqueId; "jobId"?: OpaqueId; "stepId"?: OpaqueId; "modelRunId"?: OpaqueId; "promptRef"?: OpaqueId; "contextManifestRef"?: OpaqueId; "decisionRefs"?: Array<OpaqueId>; "gateCertificateRefs"?: Array<OpaqueId> }
  "createdAt": Rfc3339Utc
  "committedAt"?: Rfc3339Utc
}

export interface CommandEnvelope {
  "commandId": OpaqueId
  "commandType": string
  "projectId"?: OpaqueId
  "expectedRevision"?: number
  "requestedAt": Rfc3339Utc
  "idempotencyKey": OpaqueId
  "payload": {  }
  "contractVersion": CommandContractVersion
}

export interface EmptyPayload {

}

export interface AutoPilotRunPayload {
  "projectId"?: string | null
  "creation"?: {  } | null
  "maxSteps"?: number | null
  "maxChapterAttempts"?: number | null
  "targetChapters"?: number | null
  "endingSummary"?: string | null
  "autoHandoff"?: boolean | null
  "requestedAt"?: string | null
}

export interface SettingsSavePayload {
  "settings"?: {  } | null
}

export interface ModelPricingSavePayload {
  "entries"?: Array<unknown> | null
}

export interface ProductionResetChapterQuotaPayload {
  "chapterId"?: string | null
}

export interface DecisionSubmitPayload {
  "decisionId": string | null
  "choice"?: string | null
  "note"?: string | null
}

export interface ThreadResponsibilityAdjustPayload {
  "threadRef"?: string | null
  "action"?: string | null
  "authorityLevel"?: string | null
  "intent"?: string | null
  "fulfillmentObject"?: string | null
  "resumeCondition"?: {  } | null
}

export interface ThreadWithdrawDecidePayload {
  "changeRequestId"?: string | null
  "decision"?: string | null
}

export interface GatePolicyUpdatePayload {
  "action": string | null
  "rule"?: {  } | null
  "predicate"?: string | null
}

export interface StoryDirectionsGeneratePayload {

}

export interface PitchRegeneratePayload {
  "adjustment"?: string | null
  "regeneratePitches"?: boolean | null
}

export interface PitchSelectPayload {
  "pitchIds"?: Array<string> | null
  "mode"?: string | null
}

export interface StorySetupSavePayload {
  "storyCore"?: {  } | null
}

export interface StoryBibleGeneratePayload {
  "adjustment"?: string | null
}

export interface StoryBibleConfirmPayload {
  "candidateId"?: string | null
  "bible"?: {  } | null
}

export interface StyleCardGeneratePayload {
  "source"?: string | null
  "primary"?: string | null
  "secondary"?: string | null
}

export interface StyleCardConfirmPayload {
  "candidateId"?: string | null
  "card"?: {  } | null
}

export interface StyleSampleSavePayload {
  "text"?: string | null
}

export interface OpeningReadyPayload {
  "approved"?: boolean | null
}

export interface OwnerCorrectionPayload {
  "content"?: string | null
  "subject"?: string | null
  "decisionId"?: string | null
}

export interface MemoryCorrectionRevokePayload {
  "correctionId": string | null
}

export interface MarketOpportunitySelectPayload {
  "marketOpportunityId"?: string | null
}

export interface OpeningEvaluatePayload {
  "platformId"?: string | null
  "signingEvaluationItems"?: Array<unknown> | null
  "openingCanonRefs"?: Array<string> | null
  "signingEvidenceRefs"?: Array<string> | null
}

export interface SigningConfirmPayload {
  "platformId"?: string | null
  "signingEvaluationItems"?: Array<unknown> | null
  "openingCanonRefs"?: Array<string> | null
  "signingEvidenceRefs"?: Array<string> | null
}

export interface PlanningConfirmInterruptedPayload {
  "chapterId"?: string | null
  "modelRunId"?: string | null
}

export interface BookPlanRevisePayload {
  "reason"?: string | null
}

export interface PlanningCreateVolumeIntentPayload {
  "volumeId"?: string | null
}

export interface PlanningCreateVolumePlanPayload {
  "volumeId"?: string | null
}

export interface PlanningCompileChapterPlanPayload {
  "chapterId"?: string | null
  "chapterGoalHint"?: string | null
  "scopeSelection"?: {  } | null
  "chapterLengthRange"?: {  } | null
  "plan"?: {  } | null
}

export interface PlanningPrepareNextChapterPayload {
  "volumeId"?: string | null
}

export interface ChapterRevisionConfirmPayload {
  "decisionId"?: string | null
  "choice"?: string | null
}

export interface ProductionStartPayload {
  "chapterId"?: string | null
  "volumeId"?: string | null
  "executionMode"?: string | null
  "entityIds"?: Array<unknown> | null
  "references"?: Array<unknown> | null
  "retryOfJobId"?: string | null
  "revision"?: { "sceneDrafts"?: boolean } | null
  "chapterLengthRange"?: {  } | null
  "chapterGoalHint"?: string | null
  "workerId"?: string | null
  "scopeSelection"?: {  } | null
  "presentEntityIds"?: Array<unknown> | null
  "acquiredFactIds"?: Array<unknown> | null
  "satisfiedTaskIds"?: Array<unknown> | null
}

export interface ProductionPausePayload {
  "jobId": string | null
  "workerId"?: string | null
}

export interface ProductionResumePayload {
  "jobId"?: string | null
  "workerId"?: string | null
}

export interface ProductionCancelPayload {
  "jobId": string | null
  "workerId"?: string | null
}

export interface RepairPlanCreatePayload {
  "diagnosisRef"?: string | null
  "findingRefs"?: Array<unknown> | null
  "requestedOperationKinds"?: Array<unknown> | null
}

export interface RepairAuthorizePayload {
  "repairPlanId"?: string | null
  "operationDigest"?: string | null
}

export interface RepairExecutePayload {
  "repairPlanId"?: string | null
  "authorizationId"?: string | null
}

export interface ChangeRequestCreatePayload {
  "changeRequestId"?: string | null
  "changeType"?: string | null
  "scope"?: string | null
  "summary"?: string | null
  "reason"?: string | null
  "targetFactId"?: string | null
  "targetRefs"?: Array<unknown> | null
  "sourceRefs"?: Array<unknown> | null
  "requestedChange"?: {  } | null
}

export interface ImpactPreflightPayload {
  "changeRequestId"?: string | null
}

export interface ImpactPagePayload {
  "changeRequestId"?: string | null
  "pageSize"?: number | null
  "continueGlobal"?: boolean | null
}

export interface ChangeRequestDecidePayload {
  "changeRequestId"?: string | null
  "decision"?: string | null
  "impactDigest"?: string | null
  "scopeAcknowledged"?: boolean | null
  "riskAcknowledged"?: boolean | null
  "retconPlanId"?: string | null
  "planDigest"?: string | null
  "approvedScopeClass"?: string | null
  "approvedRiskClass"?: string | null
  "requiresBackup"?: boolean | null
  "replacementDigest"?: string | null
  "targetAuthorityDigest"?: string | null
}

export interface ChangeRequestApplyPayload {
  "changeRequestId"?: string | null
  "impactDigest"?: string | null
}

export interface RetconPlanCreatePayload {
  "changeRequestId"?: string | null
  "retconPlanId"?: string | null
  "targetFactId"?: string | null
  "reason"?: string | null
  "fixType"?: string | null
  "replacement"?: {  } | null
  "evidenceRefs"?: Array<unknown> | null
}

export interface RetconApplyPayload {
  "changeRequestId"?: string | null
  "retconPlanId"?: string | null
  "planDigest"?: string | null
  "impactDigest"?: string | null
}

export interface VolumeRetryDirectionPayload {
  "volumeId"?: string | null
}

export interface VolumeReplanRoutePayload {
  "volumeId"?: string | null
  "reason"?: string | null
  "evidenceRefs"?: Array<string> | null
  "additionalChapters"?: number | null
  "expectedRealityDigest"?: string | null
  "acknowledgedResponsibilityRefs"?: Array<string> | null
  "trigger"?: string | null
}

export interface VolumeClosePayload {
  "volumeId"?: string | null
  "reason"?: string | null
  "faultInjection"?: string | null
}

export interface VolumeHandoffPayload {
  "currentVolumeId"?: string | null
  "nextVolumeId"?: string | null
  "title"?: string | null
  "chapterStart"?: number | null
  "chapterEnd"?: number | null
  "targetWords"?: number | null
}

export interface EndgameContractCreatePayload {
  "requestedEnding"?: {  } | null
  "mysteryMappings"?: Array<unknown> | null
  "reservationMappings"?: Array<unknown> | null
  "hardPayoffMappings"?: Array<unknown> | null
  "relevantRefs"?: Array<unknown> | null
}

export interface ProjectCreateFromIdeaPayload {
  "title"?: string | null
  "idea"?: string | null
  "mode"?: string | null
  "platform"?: string | null
  "length"?: string | null
  "forbidden"?: string | null
  "tags"?: Array<string> | null
}

export interface ProjectCreateFromMarketPayload {
  "title"?: string | null
  "mode"?: string | null
  "platform"?: string | null
  "length"?: string | null
  "forbidden"?: string | null
  "tags"?: Array<string> | null
  "marketOpportunityId"?: string | null
  "marketSourceDigest"?: string | null
  "marketSource"?: string | null
  "marketMaterial"?: string | null
}

export interface ProjectRenamePayload {
  "title"?: string | null
}

export interface IntegrityCheckRunPayload {
  "mode"?: string | null
}

export interface BackupCreatePayload {
  "kind"?: string | null
}

export interface BackupRestorePayload {
  "backupName": string | null
  "checksumSha256": string | null
}

export interface ZhuqueResultRecordPayload {
  "chapterId": string
  "finalChapterRef": { "artifactId": string; "version": number; "payloadHash": string }
  "bodySha256": string
  "outcome": "COMPLETED" | "ERROR"
  "reportedVerdict": string
  "evidence": string
  "rates": unknown
}

export interface RunAutopilotQueuePayload {
  "items"?: Array<{ "projectId": string; "priority"?: number | null; "targetChapters"?: number | null; "maxChapterAttempts"?: number | null; "autoHandoff"?: boolean | null }> | null
  "requestedAt"?: string | null
  "pausedProjectIds"?: Array<string> | null
  "cancelledProjectIds"?: Array<string> | null
  "maxProjects"?: number | null
}

export interface ExportSubmissionBatchPayload {
  "requestId"?: string | null
  "projectIds"?: Array<string> | null
  "outputDir"?: string | null
  "requestedAt"?: string | null
}

export interface QueryWorkRunReportPayload {
  "projectId"?: string | null
}

export interface ExportWorkRunReportPayload {
  "projectId"?: string | null
  "outputDir"?: string | null
}

export interface CommandPayloadsR1 {
  "commandType": "settings_save" | "global_settings_save" | "model_pricing_save" | "production_reset_chapter_quota" | "decision_submit" | "thread_responsibility_adjust" | "thread_withdraw_decide" | "gate_policy_update" | "story_directions_generate" | "pitch_regenerate" | "pitch_select" | "story_setup_save" | "story_bible_generate" | "story_bible_confirm" | "style_card_generate" | "style_card_confirm" | "style_sample_save" | "opening_ready" | "opening_start_creating" | "writing_rule_add" | "memory_correction_add" | "memory_correction_revoke" | "market_refresh" | "market_opportunity_select" | "opening_evaluate" | "autopilot_run" | "signing_retry" | "signing_confirm" | "planning_confirm_interrupted" | "planning_finalize_book_plan" | "book_plan_revise" | "planning_create_volume_intent" | "planning_create_volume_plan" | "planning_compile_chapter_plan" | "planning_prepare_next_chapter" | "chapter_revision_confirm" | "zhuque_result_record" | "production_start" | "production_pause" | "production_resume" | "production_cancel" | "repair_plan_create" | "repair_authorize" | "repair_execute" | "change_request_create" | "impact_preflight" | "impact_expand" | "impact_resume" | "impact_cancel" | "change_request_decide" | "change_request_apply" | "retcon_plan_create" | "retcon_apply" | "dependency_summary_bootstrap" | "volume_retry_direction" | "volume_replan_route" | "volume_close" | "volume_handoff" | "endgame_contract_create" | "complete_book" | "project_create_from_idea" | "project_create_from_market" | "project_rename" | "project_archive" | "project_restore" | "project_duplicate" | "project_delete" | "integrity_check_run" | "backup_create" | "backup_restore" | "run_autopilot_queue" | "export_submission_batch" | "query_work_run_report" | "export_work_run_report"
  "payload": {  }
}

export interface ProjectCommandReceipt {
  "receiptId": OpaqueId
  "projectId": OpaqueId
  "resultProjectId": OpaqueId
  "commandId": OpaqueId
  "idempotencyKey": OpaqueId
  "commandType": string
  "beforeRevision": number
  "afterRevision": number
  "requestDigest": Sha256
  "committedAt": Rfc3339Utc
  "receiptDigest": Sha256
  "controlResult"?: { "jobId": OpaqueId; "control": "PAUSE" | "CANCEL"; "applied": boolean; "actionStatus": "PRODUCTION_PAUSED" | "PRODUCTION_CANCELLED" | "PRODUCTION_CONTROL_NOT_ACCEPTED"; "message": string }
}

export interface CommitBundle {
  "commitId": OpaqueId
  "projectId": OpaqueId
  "commandId": OpaqueId
  "idempotencyKey": OpaqueId
  "expectedProjectRevision"?: number
  "contractVersion": CommandContractVersion
  "createdAt": Rfc3339Utc
  "artifacts": Array<ArtifactEnvelope>
  "headUpdates"?: Array<HeadChange>
  "canonDelta"?: Array<CanonDelta>
  "obligationDelta"?: Array<ObligationDelta>
  "foreshadowDelta"?: Array<ForeshadowDelta>
  "knowledgeDelta"?: Array<KnowledgeDelta>
  "stateDelta"?: Array<StateDelta>
  "dependencyEdges"?: Array<DependencyEdge>
  "jobUpdates"?: Array<JobUpdate>
  "decisionUpdates"?: Array<DecisionUpdate>
  "readerDesireDelta"?: Array<ReaderDesireDelta>
  "gateCertificates"?: Array<GateCertificate>
  "receiptDraft"?: ReceiptDraft
}

export interface CanonDelta {
  "entityId"?: OpaqueId
  "factId": OpaqueId
  "subjectId"?: OpaqueId
  "predicate"?: string
  "objectJson"?: {  }
  "relationId"?: OpaqueId
  "validFromChapterId"?: OpaqueId
  "validToChapterId"?: OpaqueId
  "authorityLevel"?: AuthorityLevel
  "eventType"?: string
  "payloadJson"?: {  }
}

export interface ObligationDelta {
  "obligationId": OpaqueId
  "scope"?: "BOOK" | "VOLUME" | "ARC" | "CHAPTER"
  "obligationType": string
  "authorityLevel"?: "A" | "B" | "C"
  "lifecycle"?: "PROPOSED" | "APPROVED" | "PLANTED" | "PROGRESSING" | "RESOLVED" | "ABANDONED" | "SUPERSEDED"
  "mustResolveBeforeChapter"?: OpaqueId
  "description"?: string
  "prerequisites"?: Array<OpaqueId>
  "decisionRef"?: OpaqueId
  "payloadJson"?: {  }
}

export interface ForeshadowDelta {
  "foreshadowId": OpaqueId
  "intent": string
  "status"?: "PLANTED" | "REINFORCED" | "RECOVERED" | "ABANDONED" | "STALE"
  "plantChapterId"?: OpaqueId
  "recoverWindowEndChapter"?: OpaqueId
  "forbiddenRevealBeforeChapter"?: OpaqueId
  "secretPayloadRef"?: OpaqueId
  "payloadJson"?: {  }
}

export interface KnowledgeDelta {
  "knowledgeId": OpaqueId
  "knowerId": OpaqueId
  "factId": OpaqueId
  "epistemicState": "KNOWS" | "BELIEVES_TRUE" | "BELIEVES_FALSE" | "SUSPECTS" | "CONCEALS" | "UNKNOWN"
  "visibilityScope"?: string
  "fromChapterId"?: OpaqueId
  "untilChapterId"?: OpaqueId
  "payloadJson"?: {  }
}

export interface StateDelta {
  "stateId": OpaqueId
  "stateType": string
  "valueJson"?: {  }
  "chapterId"?: OpaqueId
  "payloadJson"?: {  }
}

export interface DependencyEdge {
  "edgeId"?: OpaqueId
  "sourceRef": OpaqueId
  "targetRef": OpaqueId
  "dependencyType": "HARD_CONTRACT" | "PLAN_INPUT" | "CANON_FACT" | "STATE_INPUT" | "KNOWLEDGE_INPUT" | "FORESHADOW_INPUT" | "OBLIGATION_INPUT" | "EVIDENCE" | "PRESENTATION" | "SOFT_CONTEXT"
  "scope": string
  "impactClass": "HARD" | "REVIEW_REQUIRED" | "SOFT" | "EVIDENCE"
  "sourceHash": Sha256
  "selector"?: string
  "entityId"?: OpaqueId
  "payloadJson"?: {  }
}

export interface JobUpdate {
  "jobId": OpaqueId
  "status"?: "QUEUED" | "RUNNING" | "PAUSING" | "PAUSED" | "WAITING_MODEL" | "WAITING_DECISION" | "WAITING_BUDGET" | "BLOCKED" | "COMPLETED" | "FAILED" | "CANCELLED"
  "currentStage"?: string
  "attemptNo"?: number
  "repairRound"?: number
  "errorCode"?: string
  "payloadJson"?: {  }
}

export interface DecisionUpdate {
  "decisionId": OpaqueId
  "decisionType": string
  "outcome": string
  "reason"?: string
  "sourceRef"?: OpaqueId
  "payloadJson"?: {  }
}

export interface ReaderDesireDelta {
  "desireId": OpaqueId
  "desireType": string
  "status"?: "OPEN" | "ESCALATED" | "PARTIAL_PAYOFF" | "PAID" | "ABANDONED" | "STALE"
  "expectedPayoffChapter"?: OpaqueId
  "createdChapterId"?: OpaqueId
  "lastTouchedChapterId"?: OpaqueId
  "payloadJson"?: {  }
}

export interface CommitDeltas {
  "canonDelta"?: Array<CanonDelta>
  "obligationDelta"?: Array<ObligationDelta>
  "foreshadowDelta"?: Array<ForeshadowDelta>
  "knowledgeDelta"?: Array<KnowledgeDelta>
  "stateDelta"?: Array<StateDelta>
  "dependencyEdges"?: Array<DependencyEdge>
  "jobUpdates"?: Array<JobUpdate>
  "decisionUpdates"?: Array<DecisionUpdate>
  "readerDesireDelta"?: Array<ReaderDesireDelta>
}

export interface CommitReceipt {
  "receiptId": OpaqueId
  "commitId": OpaqueId
  "projectId": OpaqueId
  "commandId": OpaqueId
  "idempotencyKey": OpaqueId
  "beforeRevision": number
  "afterRevision": number
  "bundleDigest": Sha256
  "committedArtifactRefs": Array<ArtifactRef>
  "headChanges": Array<HeadChange>
  "appliedDeltaCounts": Record<string, number>
  "gateCertificateRefs": Array<OpaqueId>
  "committedAt": Rfc3339Utc
  "receiptDigest": Sha256
}

export interface DomainReceipt {
  "receiptId": OpaqueId
  "projectId": OpaqueId
  "domain": string
  "commandId": OpaqueId
  "commitReceiptId": OpaqueId
  "artifactRefs": Array<ArtifactRef>
  "payload": {  }
  "createdAt": Rfc3339Utc
  "receiptDigest": Sha256
}

export interface GateCertificate {
  "certificateId": OpaqueId
  "projectId": OpaqueId
  "gatePolicyRef": ArtifactRef
  "subjectRef": ArtifactRef
  "evidenceRefs": Array<ArtifactRef>
  "sourceDigest": Sha256
  "passedAt": Rfc3339Utc
  "certificateDigest": Sha256
}

export interface ReceiptDraft {
  "domain": string
  "receiptId"?: OpaqueId
  "artifactRefs"?: Array<ArtifactRef>
  "payload"?: {  }
}

export interface QueryEnvelope {
  "projectId": OpaqueId
  "scope": string
  "pagination": PageRequest
}

export interface ProjectCatalogRecord {
  "projectId": OpaqueId
  "projectPath": string
  "title": string
  "lifecycle": ProjectLifecycle
  "createdAt": Rfc3339Utc
  "updatedAt": Rfc3339Utc
  "lastOpenedAt"?: Rfc3339Utc
  "projectSchemaVersion": string
  "compatibilityState": "COMPATIBLE" | "MIGRATION_REQUIRED" | "RECOVERY"
}

export interface Budget {
  "budgetId": OpaqueId
  "projectId": OpaqueId
  "chapterId": OpaqueId
  "importanceClass": "NORMAL" | "IMPORTANT" | "CRITICAL"
  "modelPolicyRef"?: OpaqueId
  "targetModelRuns": number
  "softMaxModelRuns": number
  "hardMaxModelRuns": number
  "inputTokenBudget": number
  "outputTokenBudget": number
  "repairRunLimit": number
  "wallClockBudgetMs": number
  "costBudgetCents": number
  "strategySearchBudget": number
  "frozenAt": Rfc3339Utc
}

export interface HealthSourceRef {
  "kind": string
  "ref": string
}

export interface HealthFactor {
  "factorCode": "OBLIGATION_OVERDUE" | "FORESHADOW_AGING" | "ROUTE_DRIFT" | "TASK_BLOCKAGE" | "CONTEXT_GROWTH" | "MODEL_COST_DRIFT" | "READER_DESIRE" | "QUALITY_DRIFT"
  "truthClass": "DETERMINISTIC_RUNTIME" | "SOFT_ADVISORY"
  "status": "EVALUATED" | "INSUFFICIENT_DATA" | "SOURCE_UNAVAILABLE"
  "severity": "healthy" | "attention" | "risk"
  "summary": string
  "detail": string
  "sourceRefs": Array<HealthSourceRef>
  "sourceRefsTotal"?: number
  "sourceRefsTruncated"?: boolean
  "sourceRefsNextCursor"?: string | null
  "recommendedDestination": string
}

export interface HealthIssue {
  "issueId": string
  "factorCode": "OBLIGATION_OVERDUE" | "FORESHADOW_AGING" | "ROUTE_DRIFT" | "TASK_BLOCKAGE" | "CONTEXT_GROWTH" | "MODEL_COST_DRIFT" | "READER_DESIRE" | "QUALITY_DRIFT"
  "severity": "healthy" | "attention" | "risk"
  "title": string
  "detail": string
  "location": string
  "dueChapter"?: number | null
  "recommendedDestination": string
  "sourceRefs": Array<HealthSourceRef>
}

export interface HealthIssuesPage {
  "items": Array<HealthIssue>
  "nextCursor": string | null
  "total": number
}

export interface HealthSourcePage {
  "items": Array<HealthSourceRef>
  "total": number
  "truncated": boolean
  "nextCursor": string | null
}

export interface HealthCoverage {
  "totalFactors": number
  "evaluatedFactors": number
  "insufficientFactors": number
  "unavailableFactors": number
}

export interface HealthCounters {
  "openObligations": number
  "overdueObligations": number
  "openForeshadows": number
  "overdueForeshadows": number
  "blockedRequiredTasks": number
  "blockedOptionalTasks": number
  "overdueReaderDesires": number
  "qualitySamples": number
  "comparableContextRuns": number
  "comparableCostRuns": number
}

export interface HealthProvenance {
  "queryMode": "ON_DEMAND"
  "cacheMode": "PROJECTION_ONLY" | "NO_CACHE"
  "sourceRevision": number
  "bounded": boolean
  "fullManuscriptScan": boolean
  "factorSources": Record<string, Array<HealthSourceRef>>
  "factorSourcePages"?: Record<string, HealthSourcePage>
}

export interface LongFormHealthProjectionR1 {
  "payloadSchema": string
  "projectId": string
  "projectRevision": number
  "checkedAt": string
  "score": number | null
  "level": "not_evaluated" | "insufficient_data" | "source_unavailable" | "healthy" | "attention" | "risk"
  "coverage": { "totalFactors": number; "evaluatedFactors": number; "insufficientFactors": number; "unavailableFactors": number }
  "factors": Array<HealthFactor>
  "issues": HealthIssuesPage
  "counters": HealthCounters
  "provenance": HealthProvenance
}

export interface EndgameContractR1 {
  "payloadSchema": unknown
  "compiledFromProjectRevision": number
  "compiledFromRelevantStateDigest": string
  "bookPlanRef": ArtifactRef
  "endingBoundaryDigest": string
  "requestedEnding": { "summary": string; "confirmationSource": unknown; "confirmedAt": string }
  "hardResponsibilities": Array<{ "responsibilityId": string; "kind": "OBLIGATION" | "MYSTERY" | "PAYOFF" | "FUTURE_RESERVATION" | "CONTINUITY" | "TASK" | "ENDING_BOUNDARY"; "sourceRefs": Array<string>; "authorityClass": "A" | "B" | "C"; "requiredDisposition": string }>
  "mysteryMappings"?: Array<{ "sourceMysteryId": string; "mappedResponsibilityRefs": Array<string>; "mappingConfirmation": unknown }>
  "hardPayoffMappings"?: Array<{ "payoffId": string; "fulfillmentEvidenceRefs": Array<string>; "fulfilled": boolean }>
  "reservationMappings"?: Array<{ "reservationId": string; "fulfillmentEvidenceRefs": Array<string>; "mappingConfirmation": unknown }>
  "relevantRefs"?: Array<string>
  "createdAt": string
}

export interface EndgameConstraintSnapshotR1 {
  "payloadSchema": unknown
  "projectId": string
  "projectRevision": number
  "relevantStateDigest": string
  "requestedEndingConfirmed": boolean
  "hardResponsibilityCount": number
  "unresolvedHardObligations": number
  "unmappedMysteries": number
  "unresolvedHardPayoffs": number
  "unfulfilledHardReservations": number
  "openHardContinuity": number
  "blockedRequiredTasks": number
  "finalVolumeClosed": boolean
  "planStale": boolean
}

export interface CompletionSnapshotR1 {
  "payloadSchema": unknown
  "projectId": string
  "projectRevision": number
  "relevantStateDigest": string
  "status": "READY" | "BLOCKED" | "NEEDS_DECISION" | "SOURCE_UNAVAILABLE"
  "blockerCount": number
  "advisoryCount": number
  "checks": Array<{  }>
}

export interface BookExitStateR1 {
  "payloadSchema": unknown
  "closedAt": string
  "projectRevision": number
  "relevantStateDigest": string
  "endgameContractRef": ArtifactRef
  "finalChapterCount": number
  "firstFinalChapterRef": unknown
  "lastFinalChapterRef": unknown
  "manuscriptInventoryDigest": string
  "canonDigest": string
  "knowledgeDigest": string
  "continuityDigest": string
  "reservationDigest": string
  "obligationDigest": string
  "taskRealityDigest": string
  "finalChapterInventoryDigest": string
  "finalVolumeExitStateRef": ArtifactRef
  "completionReportRef": string
}

export interface BookCompletionReportR1 {
  "payloadSchema": unknown
  "completedAt": string
  "projectRevision": number
  "relevantStateDigest": string
  "endgameContractRef": ArtifactRef
  "completionGateResult": string
  "checkSummaries": Array<{  }>
  "exportPreflightDigest": string
  "bookExitStateRef": ArtifactRef
  "completionReceiptRef": string
}
