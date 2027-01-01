import type {
  AutopilotRunInput,
  AutopilotRunReport,
  AutopilotQueueReport,
  AutopilotQueueRequest,
  SubmissionBatchReport,
  AutopilotStatusProjection,
  WorkRunReport,
  WorkRunReportExport,
  BookHealthProjection,
  HealthSourcePage,
  CanonProjection,
  ChapterListItem,
  ChapterProjection,
  ChapterVersionDetail,
  ChapterVersionExport,
  ExportCapabilityProjection,
  ExportQueryProjection,
  ExportReceiptProjection,
  CommandReceipt,
  DecisionItem,
  CommandRequest,
  CommandStatus,
  FrontendPort,
  HistoryProjection,
  MarketOpportunity,
  MarketDiscoveryProjection,
  MarketStrategyProjection,
  PageResult,
  ProductionCenterProjection,
  ProjectLibraryProjection,
  ProjectOverviewProjection,
  ProjectQueryRequest,
  DependencySummaryBootstrapProjection,
  RetconContextProjection,
  NarrativeContextProjection,
  NarrativeRuntimeQueryRequest,
  NarrativeStateProjection,
  ContinuityProjection,
  PendingWithdrawRequestsProjection,
  PlanStaleProjection,
  PlanningRouteProjection,
  SupportSessionProjection,
  SupportCheckpointProjection,
  SearchHit,
  SettingsProjection,
  ProviderSettingsInput,
  AssistantRepairPlan,
  AssistantIntentResolution,
  ProviderModelList,
  SetupChangeDraftResult,
  SetupDraftTarget,
  BackupEntry,
  OpeningReadyProjection,
  StoryDirectionProjection,
  StorySetupProjection,
  CraftSetupProjection,
  OwnerCorrection,
  WorkMemoryView,
  VersionProjection,
  VolumeDetailProjection,
  VolumeProgressProjection,
  VolumeSummary,
  VolumeLifecycleProjection,
  CompletionStatusProjection,
  EndgameMappingWorkflowProjection,
  SoftCreativeAdviceProjection,
} from '../../application/contracts'

export interface TauriInvoke {
  invoke<T>(command: string, payload?: unknown): Promise<T>
}

const invokeQuery = <T>(ipc: TauriInvoke, command: string, args?: unknown): Promise<T> =>
  ipc.invoke<T>(command, args).catch(error => {
    const message = error instanceof Error ? error.message : String(error)
    if (/^command\s+[^\r\n]+\s+not found$/i.test(message.trim())) {
      throw new Error(`IPC_UNSUPPORTED:${command}`)
    }
    throw error
  })

/**
 * Owner commands (B07 planning, B14 endgame) answer with a wrapper
 * `{finalStatus, receipt:{…}, result}`. The application layer speaks one flat
 * `CommandReceipt`, so unwrap it here; otherwise a committed write looks like a
 * binding change and the caller refuses its own receipt.
 */
export const normalizeCommandReceipt = (raw: unknown): CommandReceipt => {
  if (!raw || typeof raw !== 'object') return raw as CommandReceipt
  const envelope = raw as Record<string, unknown>
  const nested = envelope.receipt
  if (typeof envelope.commandId === 'string' || !nested || typeof nested !== 'object') {
    return raw as CommandReceipt
  }
  const receipt = nested as Record<string, unknown>
  const commandId = envelope.commandId ?? receipt.commandId
  return {
    ...receipt,
    ...envelope,
    ...(commandId === undefined ? {} : { commandId: String(commandId) }),
    finalStatus: (envelope.finalStatus ?? receipt.finalStatus ?? 'committed') as CommandReceipt['finalStatus'],
    message: String(envelope.message ?? receipt.message ?? '权威事务已完成，界面将重新查询。'),
    acceptedAt: String(envelope.acceptedAt ?? receipt.acceptedAt ?? receipt.committedAt ?? ''),
  } as CommandReceipt
}

export class TauriFrontendPort implements FrontendPort {
  constructor(private readonly ipc: TauriInvoke) {}
  queryProjectLibrary(): Promise<ProjectLibraryProjection> { return invokeQuery(this.ipc, 'query_project_library') }
  queryProjectOverview(request: ProjectQueryRequest): Promise<ProjectOverviewProjection> { return invokeQuery(this.ipc, 'query_project_overview', { request }) }
  queryCommandReceipt(request: { projectId: string; idempotencyKey: string }) { return invokeQuery<CommandReceipt | null>(this.ipc, 'query_command_receipt', { request }) }
  executeCommand(request: CommandRequest, onStatus?: (status: CommandStatus, message: string) => void): Promise<CommandReceipt> {
    onStatus?.('submitting', '正在提交正式事务')
    return invokeQuery<CommandReceipt>(this.ipc, 'execute_command', { request }).then(raw => {
      const receipt = normalizeCommandReceipt(raw)
      onStatus?.(receipt.finalStatus, receipt.message)
      return receipt
    })
  }
  queryGlobalSettings(): Promise<SettingsProjection> { return invokeQuery(this.ipc, 'query_global_settings') }
  queryContinuity(request: NarrativeRuntimeQueryRequest): Promise<ContinuityProjection> { return invokeQuery(this.ipc, 'query_continuity', { request }) }
  queryPendingWithdrawRequests(request: ProjectQueryRequest): Promise<PendingWithdrawRequestsProjection> { return invokeQuery(this.ipc, 'query_pending_withdraw_requests', { request }) }
  queryPlanRoute(request: Omit<NarrativeRuntimeQueryRequest, 'currentChapter'> & { volumeId: string }): Promise<PlanningRouteProjection> { return invokeQuery(this.ipc, 'query_plan_route', { request }) }
  queryVolumeLifecycle(request: ProjectQueryRequest & { volumeId: string }): Promise<VolumeLifecycleProjection> { return invokeQuery(this.ipc, 'query_volume_lifecycle', { request }) }
  queryCompletionStatus(request: ProjectQueryRequest): Promise<CompletionStatusProjection> { return invokeQuery(this.ipc, 'query_completion_status', { request }) }
  queryEndgameMappingOptions(request: ProjectQueryRequest): Promise<EndgameMappingWorkflowProjection> { return invokeQuery(this.ipc, 'query_endgame_mapping_options', { request }) }
  queryEndgameAdvice(request: ProjectQueryRequest): Promise<SoftCreativeAdviceProjection> { return invokeQuery(this.ipc, 'query_endgame_advice', { request }) }
  queryCompletionQuality(request: ProjectQueryRequest): Promise<SoftCreativeAdviceProjection> { return invokeQuery(this.ipc, 'query_completion_quality', { request }) }
  supportSession(request: { projectId: string; question: string; mode?: 'INSPECT' | 'DIAGNOSE'; scope?: string } & NarrativeRuntimeQueryRequest): Promise<SupportSessionProjection> { return invokeQuery(this.ipc, 'support_session', { request }) }
  supportCheckpointResume(request: { projectId: string; checkpointId: string }): Promise<SupportCheckpointProjection> { return invokeQuery(this.ipc, 'support_checkpoint_resume', { request }) }
  listProviderModels(settings: ProviderSettingsInput): Promise<ProviderModelList> { return invokeQuery<ProviderModelList>(this.ipc, 'provider_list_models', { settings }) }
  testProvider(settings: ProviderSettingsInput, onStatus?: (status: CommandStatus, message: string) => void): Promise<CommandReceipt> {
    onStatus?.('submitting', settings.apiKey ? '正在测试 Provider…' : '正在等待系统钥匙串授权')
    return invokeQuery<CommandReceipt>(this.ipc, 'test_provider', { settings }).then(receipt => {
      onStatus?.(receipt.finalStatus, receipt.message)
      return receipt
    })
  }
  queryMarketStrategy(request: ProjectQueryRequest) { return invokeQuery<MarketStrategyProjection>(this.ipc, 'query_market_strategy', { request }) }
  queryStoryDirections(request: ProjectQueryRequest) { return invokeQuery<StoryDirectionProjection>(this.ipc, 'query_story_directions', { request }) }
  queryStorySetup(request: ProjectQueryRequest) { return invokeQuery<StorySetupProjection>(this.ipc, 'query_story_setup', { request }) }
  queryCraftSetup(request: ProjectQueryRequest) { return invokeQuery<CraftSetupProjection>(this.ipc, 'query_craft_setup', { request }) }
  queryOwnerCorrections(request: ProjectQueryRequest) { return invokeQuery<{ items: OwnerCorrection[] }>(this.ipc, 'query_owner_corrections', { request }) }
  queryMemoryView(request: ProjectQueryRequest) { return invokeQuery<WorkMemoryView>(this.ipc, 'query_memory_view', { request }) }
  queryOpeningReady(request: ProjectQueryRequest) { return invokeQuery<OpeningReadyProjection>(this.ipc, 'query_opening_ready', { request }) }
  queryAssistantRepairPlan(request: ProjectQueryRequest & { question: string }) { return invokeQuery<AssistantRepairPlan>(this.ipc, 'query_assistant_repair_plan', { request }) }
  queryBackups(request: ProjectQueryRequest) { return invokeQuery<{ projectId: string; backups: BackupEntry[] }>(this.ipc, 'query_backups', { request }) }
  classifyAssistantIntent(request: ProjectQueryRequest & { question: string; entry: 'DIAGNOSE' | 'CHANGE' | 'REPAIR' }) { return invokeQuery<AssistantIntentResolution>(this.ipc, 'classify_assistant_intent', { request }) }
  draftSetupChange(request: ProjectQueryRequest & { question: string; targetType?: SetupDraftTarget; requestedAt?: string }) { return invokeQuery<SetupChangeDraftResult>(this.ipc, 'draft_setup_change', { request }) }
  queryProductionCenter(request: ProjectQueryRequest) { return invokeQuery<ProductionCenterProjection>(this.ipc, 'query_production_center', { request }) }
  queryVolumeList(request: ProjectQueryRequest) { return invokeQuery<PageResult<VolumeSummary>>(this.ipc, 'query_volume_list', { request }) }
  queryVolumeDetail(request: Parameters<FrontendPort['queryVolumeDetail']>[0]) { return invokeQuery<VolumeDetailProjection>(this.ipc, 'query_volume_detail', { request }) }
  queryDecisions(request: Parameters<FrontendPort['queryDecisions']>[0]) { return invokeQuery<PageResult<DecisionItem>>(this.ipc, 'query_decisions', { request }) }
  queryReaderVolumes(request: ProjectQueryRequest) { return invokeQuery<PageResult<VolumeSummary>>(this.ipc, 'query_reader_volumes', { request }) }
  queryChapterList(request: Parameters<FrontendPort['queryChapterList']>[0]) { return invokeQuery<PageResult<ChapterListItem>>(this.ipc, 'query_chapter_list', { request }) }
  queryChapterFinal(request: Parameters<FrontendPort['queryChapterFinal']>[0]) { return invokeQuery<ChapterProjection>(this.ipc, 'query_chapter_final', { request }) }
  queryChapterVersions(request: Parameters<FrontendPort['queryChapterVersions']>[0]) { return invokeQuery<PageResult<VersionProjection>>(this.ipc, 'query_chapter_versions', { request }) }
  queryChapterVersion(request: Parameters<FrontendPort['queryChapterVersion']>[0]) { return invokeQuery<ChapterVersionDetail>(this.ipc, 'query_chapter_version', { request }) }
  exportChapterVersion(request: Parameters<FrontendPort['exportChapterVersion']>[0]) { return invokeQuery<ChapterVersionExport>(this.ipc, 'export_chapter_version', { request }) }
  queryExportDirectory() { return invokeQuery<{ defaultDirectory: string; source: 'SAVED' | 'SYSTEM_DEFAULT' }>(this.ipc, 'query_export_directory') }
  setExportDirectory(request: { directory: string }) { return invokeQuery<{ defaultDirectory: string; source: 'SAVED' }>(this.ipc, 'set_export_directory', { request }) }
  pickExportDirectory(request?: { startDirectory?: string }) { return invokeQuery<{ cancelled: boolean; directory: string | null }>(this.ipc, 'pick_export_directory', { request }) }
  queryExportCapability(request: ProjectQueryRequest) { return invokeQuery<ExportCapabilityProjection>(this.ipc, 'query_export_capability', { request }) }
  createExport(request: { projectId: string; requestId: string; format: 'TXT'; volumeId?: string; outputDir?: string }) { return invokeQuery<ExportReceiptProjection>(this.ipc, 'create_export', { request }) }
  exportSubmissionBatch(request: { requestId: string; projectIds: string[]; outputDir: string }) { return invokeQuery<SubmissionBatchReport>(this.ipc, 'export_submission_batch', { request }) }
  queryExportReceipt(request: { projectId: string; requestId: string }) { return invokeQuery<ExportQueryProjection>(this.ipc, 'query_export_receipt', { request }) }
  queryLatestExportReceipt(request: ProjectQueryRequest) { return invokeQuery<ExportQueryProjection>(this.ipc, 'query_latest_export_receipt', { request }) }
  queryCanon(request: ProjectQueryRequest) { return invokeQuery<CanonProjection>(this.ipc, 'query_canon', { request }) }
  queryRetconContext(request: ProjectQueryRequest & { query?: string }) { return invokeQuery<RetconContextProjection>(this.ipc, 'query_retcon_context', { request }) }
  queryDependencySummaryBootstrap(request: ProjectQueryRequest) { return invokeQuery<DependencySummaryBootstrapProjection>(this.ipc, 'query_dependency_summary_bootstrap', { request }) }
  queryBookHealth(request: ProjectQueryRequest) { return invokeQuery<BookHealthProjection>(this.ipc, 'query_book_health', { request }) }
  queryBookHealthFactorSources(request: ProjectQueryRequest & { factorCode: string }) { return invokeQuery<HealthSourcePage>(this.ipc, 'query_book_health_factor_sources', { request }) }
  queryHistory(request: Parameters<FrontendPort['queryHistory']>[0]) { return invokeQuery<HistoryProjection>(this.ipc, 'query_history', { request }) }
  queryAutopilotStatus(request: ProjectQueryRequest) { return invokeQuery<AutopilotStatusProjection>(this.ipc, 'query_autopilot_status', { request }) }
  queryWorkRunReport(request: ProjectQueryRequest) { return invokeQuery<WorkRunReport>(this.ipc, 'query_work_run_report', { request }) }
  runAutopilotQueue(request: AutopilotQueueRequest) { return invokeQuery<AutopilotQueueReport>(this.ipc, 'run_autopilot_queue', { request }) }
  exportWorkRunReport(request: { projectId: string; outputDir?: string }) { return invokeQuery<WorkRunReportExport>(this.ipc, 'export_work_run_report', { request }) }
  runAutopilot(request: AutopilotRunInput): Promise<AutopilotRunReport> {
    const requestedAt = request.requestedAt ?? new Date().toISOString()
    const random = typeof globalThis.crypto?.randomUUID === 'function'
      ? globalThis.crypto.randomUUID()
      : `${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
    const commandId = request.commandId ?? `autopilot-${request.projectId ?? 'new'}-${random}`
    const payload: Record<string, unknown> = { maxSteps: request.maxSteps ?? 1, requestedAt }
    if (request.projectId) payload.projectId = request.projectId
    if (request.creation) payload.creation = request.creation
    if (request.maxChapterAttempts != null) payload.maxChapterAttempts = request.maxChapterAttempts
    if (request.targetChapters != null) payload.targetChapters = request.targetChapters
    if (request.endingSummary) payload.endingSummary = request.endingSummary
    if (request.autoHandoff != null) payload.autoHandoff = request.autoHandoff
    const envelope: CommandRequest = {
      type: 'autopilot_run',
      commandId,
      idempotencyKey: request.idempotencyKey ?? commandId,
      projectId: request.projectId,
      ...(request.expectedRevision != null ? { expectedRevision: request.expectedRevision } : {}),
      requestedAt,
      payload,
    }
    return invokeQuery<AutopilotRunReport>(this.ipc, 'execute_command', { request: envelope })
  }
  queryChangeRequest(request: Parameters<FrontendPort['queryChangeRequest']>[0]) { return invokeQuery<Record<string, unknown>>(this.ipc, 'query_change_request', { request }) }
  queryProjectSettings(request: ProjectQueryRequest) { return invokeQuery<SettingsProjection>(this.ipc, 'query_project_settings', { request }) }
  searchFulltext(request: Parameters<FrontendPort['searchFulltext']>[0]) { return invokeQuery<PageResult<SearchHit>>(this.ipc, 'search_fulltext', { request }) }
  queryMarketOpportunities() { return invokeQuery<MarketDiscoveryProjection>(this.ipc, 'query_market_opportunities') }
}

export function getTauriInvoke(): TauriInvoke | null {
  const candidate = (globalThis as { __TAURI__?: { core?: TauriInvoke } }).__TAURI__?.core
  return candidate ?? null
}
