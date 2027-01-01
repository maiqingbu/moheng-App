import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type {
  AutopilotRunReport,
  AutopilotStatusProjection,
  WorkRunReport,
  WorkRunReportExport,
  BookHealthProjection,
  HealthSourcePage,
  CanonProjection,
  ChapterListItem,
  ChapterProjection,
  ExportQueryProjection,
  CommandReceipt,
  CommandRequest,
  CommandStatus,
  ContinuityProjection,
  PendingWithdrawRequestsProjection,
  FrontendPort,
  DecisionItem,
  HistoryProjection,
  AssistantRepairPlan,
  MarketStrategyProjection,
  OpeningReadyProjection,
  PageResult,
  PlanningRouteProjection,
  ProductionCenterProjection,
  ProjectOverviewProjection,
  SearchHit,
  SettingsProjection,
  ProviderSettingsInput,
  DependencySummaryBootstrapProjection,
  RetconContextProjection,
  StorySetupProjection,
  CraftSetupProjection,
  SetupDraftTarget,
  SupportCheckpointProjection,
  SupportSessionProjection,
  StoryDirectionProjection,
  VersionProjection,
  ChapterVersionDetail,
  ChapterVersionExport,
  VolumeDetailProjection,
  VolumeSummary,
  VolumeLifecycleProjection,
  WorkMemoryView
} from '../../application/contracts'
import { getFrontendPort } from '../../app/providers/runtimePort'
import { withChapterLengthRange } from '../presentation/chapterLength'
import {
  isInFlight,
  parseContextHardBudgetFailure,
  receiptSummary,
  repairExecutionLabel,
  type ContextHardBudgetFailure,
} from '../presentation/productLanguage'
import { useProjectLibraryStore } from './projectLibraryStore'

const frontendPort = getFrontendPort()

export interface CommandUiState {
  status: CommandStatus
  message: string
  commandId?: string
  confirmation?: 'pending' | 'confirmed'
  receiptId?: string
  repairOutcome?: 'receipt' | 'unknown' | 'not_executed'
  contextBudget?: ContextHardBudgetFailure
  retryable?: boolean
  retryKey?: string
}

export interface CommandBinding {
  commandId: string
  sourceProjectId: string | null
  generation: number
}

const emptyPage = <T>(): PageResult<T> => ({ items: [], nextCursor: null, total: 0 })
type HistoryKind = 'all' | 'VERSION' | 'CHANGE_REQUEST' | 'RETCON' | 'AUTOPILOT'
export type AutopilotControlState = 'IDLE' | 'RUNNING' | 'PAUSE_REQUESTED' | 'PAUSED' | 'CANCEL_REQUESTED' | 'CANCELLED'
type RepairOutcomeIdentity = { projectId: string; repairPlanId: string; authorizationId: string }
type RepairOutcomeRead =
  | { kind: 'receipt'; receipt: CommandReceipt }
  | { kind: 'not_executed' }
  | { kind: 'unknown' }
type PendingCommandConfirmation = {
  projectId: string | null
  receipt?: CommandReceipt
  repair?: RepairOutcomeIdentity
  commandId?: string
  commandType?: string
  idempotencyKey?: string
}

const isFormalWriteCommand = (type: string) =>
  type === 'opening_ready'
  || type === 'chapter_revision_confirm'
  || ['production_', 'planning_', 'opening_', 'volume_', 'change_request_', 'retcon_', 'repair_', 'thread_'].some(prefix => type.startsWith(prefix))

const isTransportFailure = (error: unknown) => {
  if (!(error instanceof Error) || /^IPC_(?:INVALID|UNSUPPORTED):/.test(error.message)) return false
  return /EXECUTE_COMMAND_WORKER_FAILED|timeout|timed out|transport|response lost|lost response|network|failed to fetch|failed to invoke|connection (?:closed|reset|lost)/i.test(error.message)
}

export const useProjectStore = defineStore('project-projection', () => {
  const currentProjectId = ref<string | null>(null)
  const overview = ref<ProjectOverviewProjection | null>(null)
  const marketStrategy = ref<MarketStrategyProjection | null>(null)
  const directions = ref<StoryDirectionProjection | null>(null)
  const storySetup = ref<StorySetupProjection | null>(null)
  const craftSetup = ref<CraftSetupProjection | null>(null)
  const openingReady = ref<OpeningReadyProjection | null>(null)
  const assistantSession = ref<SupportSessionProjection | null>(null)
  const assistantCheckpoint = ref<SupportCheckpointProjection | null>(null)
  const production = ref<ProductionCenterProjection | null>(null)
  const volumes = ref<PageResult<VolumeSummary> | null>(null)
  const volumeDetail = ref<VolumeDetailProjection | null>(null)
  const planningRoute = ref<PlanningRouteProjection | null>(null)
  const continuityProjection = ref<ContinuityProjection | null>(null)
  const withdrawRequests = ref<PendingWithdrawRequestsProjection | null>(null)
  const continuityVolumeId = ref<string | null>(null)
  const volumeLifecycle = ref<VolumeLifecycleProjection | null>(null)
  const decisions = ref<PageResult<DecisionItem> | null>(null)
  const readerVolumes = ref<PageResult<VolumeSummary> | null>(null)
  const chapterLists = ref<Record<string, PageResult<ChapterListItem>>>({})
  const activeChapter = ref<ChapterProjection | null>(null)
  const chapterVersions = ref<PageResult<VersionProjection>>(emptyPage())
  const chapterVersionDetail = ref<ChapterVersionDetail | null>(null)
  const chapterVersionExport = ref<ChapterVersionExport | null>(null)
  const canon = ref<CanonProjection | null>(null)
  const memoryView = ref<WorkMemoryView | null>(null)
  const health = ref<BookHealthProjection | null>(null)
  const healthFactorSourcePages = ref<Record<string, HealthSourcePage>>({})
  const healthError = ref('')
  const history = ref<HistoryProjection | null>(null)
  const historyKind = ref<HistoryKind | null>(null)
  const settings = ref<SettingsProjection | null>(null)
  const autopilotStatus = ref<AutopilotStatusProjection | null>(null)
  const autopilotRunning = ref(false)
  const autopilotControl = ref<AutopilotControlState>('IDLE')
  const autopilotLastReport = ref<AutopilotRunReport | null>(null)
  const autopilotError = ref('')
  const autopilotMessage = ref('')
  const autopilotResumingChapter = ref(false)
  const autopilotTargetChapters = ref<number | null>(null)
  const autopilotAutoHandoff = ref(true)
  const autopilotMaxChapterAttempts = ref(3)
  const searchResults = ref<PageResult<SearchHit>>(emptyPage())
  const loading = ref(false)
  const workspaceLoading = ref<Record<string, boolean>>({})
  const loadError = ref('')
  const commandStates = ref<Record<string, CommandUiState>>({})
  const advancedMode = ref(false)
  function setAdvancedMode(value: boolean) {
    advancedMode.value = value
  }
  let loadSequence = 0
  let requestedAssistantAuthorization: string | undefined
  const pendingConfirmations = new Map<string, PendingCommandConfirmation>()
  const workspaceSequences = new Map<string, number>()
  const inFlightCommands = new Map<string, Promise<CommandReceipt>>()
  const busyRetryRequests = new Map<string, CommandRequest>()
  const busyProjectCounts = ref(new Map<string, number>())
  // FX-15: while a chapter generates or an AI suggestion runs, the backend holds
  // this work's writer; writes are refused up front instead of waiting to fail.
  function isProjectWriteLocked(projectId: string | null) {
    return projectId !== null && (
      (currentProjectId.value === projectId && (production.value?.isActive === true || (autopilotRunning.value && !autopilotResumingChapter.value)))
      || (busyProjectCounts.value.get(projectId) ?? 0) > 0
    )
  }
  const writeLocked = computed(() => isProjectWriteLocked(currentProjectId.value))
  // The owner's corrections are local and take effect from the next chapter,
  // so they may be written while a chapter is being produced (WM-2a).
  const writeLockAllowed = new Set(['production_pause', 'production_cancel', 'writing_rule_add', 'memory_correction_add', 'memory_correction_revoke'])
  const globalCommandTypes = new Set(['project_create_from_idea', 'project_create_from_market', 'global_settings_save'])
  const modelBusyCommandTypes = new Set([
    'production_start', 'story_directions_generate', 'pitch_regenerate', 'story_bible_generate',
    'opening_evaluate', 'book_plan_revise', 'planning_prepare_next_chapter', 'volume_retry_direction',
  ])
  async function withProjectBusy<T>(work: () => Promise<T>, projectId = currentProjectId.value): Promise<T> {
    if (!projectId) return work()
    const counts = new Map(busyProjectCounts.value)
    counts.set(projectId, (counts.get(projectId) ?? 0) + 1)
    busyProjectCounts.value = counts
    try {
      return await work()
    } finally {
      const next = new Map(busyProjectCounts.value)
      const count = (next.get(projectId) ?? 1) - 1
      if (count > 0) next.set(projectId, count)
      else next.delete(projectId)
      busyProjectCounts.value = next
    }
  }

  const project = computed(() => overview.value?.project ?? null)
  // What the shell shows as running: a command on its way, or a page reading.
  const activity = computed<'command' | 'loading' | null>(() =>
    Object.values(commandStates.value).some(state => isInFlight(state.status))
      ? 'command'
      : loading.value || Object.values(workspaceLoading.value).some(Boolean) ? 'loading' : null)
  const pendingDecisionCount = computed(() => overview.value?.pendingDecisionCount ?? decisions.value?.items.filter(item => item.status === 'pending').length ?? 0)
  const pendingDecisions = computed(() => decisions.value?.items.filter(item => item.status === 'pending') ?? [])
  const recentOfficialChapters = computed(() => overview.value?.recentChapters ?? [])

  function queryBase(scope: string, pageSize = 50, projectId = currentProjectId.value) {
    if (!projectId) throw new Error('当前没有打开的作品。')
    return { projectId, scope, cursor: null, pageSize }
  }

  function resetWorkspaces() {
    requestedAssistantAuthorization = undefined
    marketStrategy.value = null
    directions.value = null
    storySetup.value = null
    craftSetup.value = null
    openingReady.value = null
    assistantSession.value = null
    assistantCheckpoint.value = null
    production.value = null
    volumes.value = null
    volumeDetail.value = null
    planningRoute.value = null
    continuityProjection.value = null
    continuityVolumeId.value = null
    volumeLifecycle.value = null
    decisions.value = null
    readerVolumes.value = null
    chapterLists.value = {}
    activeChapter.value = null
    chapterVersions.value = emptyPage()
    chapterVersionDetail.value = null
    chapterVersionExport.value = null
    canon.value = null
    memoryView.value = null
    health.value = null
    healthFactorSourcePages.value = {}
    healthError.value = ''
    history.value = null
    historyKind.value = null
    settings.value = null
    searchResults.value = emptyPage()
    autopilotStatus.value = null
    autopilotLastReport.value = null
    autopilotError.value = ''
    autopilotMessage.value = ''
    autopilotResumingChapter.value = false
    if (!autopilotRunning.value) autopilotControl.value = 'IDLE'
  }

  async function bootstrap(projectId?: string) {
    if (!projectId) return
    if (currentProjectId.value === projectId && overview.value) return
    await openProject(projectId)
  }

  async function openProject(projectId: string) {
    if (!projectId) return
    const requestSequence = ++loadSequence
    const switching = currentProjectId.value !== projectId
    if (switching) {
      overview.value = null
      resetWorkspaces()
      commandStates.value = {}
    }
    currentProjectId.value = projectId
    loading.value = true
    loadError.value = ''
    try {
      const next = await frontendPort.queryProjectOverview({ projectId, scope:'overview', cursor:null, pageSize:8 })
      if (requestSequence !== loadSequence || currentProjectId.value !== projectId) return
      overview.value = next
      void useProjectLibraryStore().refresh()
    } catch (error) {
      if (requestSequence !== loadSequence || currentProjectId.value !== projectId) return
      overview.value = null
      loadError.value = error instanceof Error ? error.message : '无法读取项目概览。'
    } finally {
      if (requestSequence === loadSequence) loading.value = false
    }
  }

  async function refresh() {
    if (currentProjectId.value) await openProject(currentProjectId.value)
  }

  // Batch 71: a write is refused when the work changed after this page read
  // its revision (a long job finished, a decision was taken elsewhere). That
  // refusal writes nothing, so the same request can go once more with the
  // fresh revision instead of making the author restart the application.
  async function refreshProjectRevision(projectId: string): Promise<number | null> {
    if (currentProjectId.value !== projectId) return null
    try {
      const next = await frontendPort.queryProjectOverview({ projectId, scope:'overview', cursor:null, pageSize:8 })
      if (currentProjectId.value !== projectId) return null
      overview.value = next
      return next.project?.revision ?? null
    } catch {
      return null
    }
  }

  function clearProject() {
    loadSequence += 1
    currentProjectId.value = null
    overview.value = null
    resetWorkspaces()
    loadError.value = ''
  }

  async function withWorkspace<T>(key: string, loader: () => Promise<T>, assign: (value: T) => void) {
    // Only the latest request for this workspace may replace its projection.
    const sequence = (workspaceSequences.get(key) ?? 0) + 1
    workspaceSequences.set(key, sequence)
    const projectId = currentProjectId.value
    workspaceLoading.value[key] = true
    try {
      const value = await loader()
      // A route transition can start the workspace query while AppShell is
      // still completing a duplicate openProject() for the same project. The
      // project-id binding is the authority for clobber protection; a newer
      // generation for that same project must not discard the already valid
      // projection and leave the page blank.
      if (projectId !== currentProjectId.value || workspaceSequences.get(key) !== sequence) return value
      assign(value)
      return value
    } finally {
      if (workspaceSequences.get(key) === sequence) workspaceLoading.value[key] = false
    }
  }

  async function loadMarket(force=false) {
    if (marketStrategy.value && !force) return marketStrategy.value
    return withWorkspace('market', () => frontendPort.queryMarketStrategy(queryBase('market', 20)), v => { marketStrategy.value=v })
  }
  async function loadDirections(force=false) {
    if (directions.value && !force) return directions.value
    return withWorkspace('directions', () => frontendPort.queryStoryDirections(queryBase('directions', 10)), v => { directions.value=v })
  }
  async function loadStorySetup(force=false) {
    if (storySetup.value && !force) return storySetup.value
    return withWorkspace('story-setup', () => frontendPort.queryStorySetup(queryBase('story-setup', 1)), v => { storySetup.value = v })
  }
  async function loadCraftSetup(force=false) {
    if (craftSetup.value && !force) return craftSetup.value
    return withWorkspace('craft-setup', () => frontendPort.queryCraftSetup(queryBase('craft-setup', 1)), v => { craftSetup.value = v })
  }
  async function loadOpeningReady(force=false) {
    if (openingReady.value && !force) return openingReady.value
    return withWorkspace('opening-ready', () => frontendPort.queryOpeningReady(queryBase('opening-ready', 1)), v => { openingReady.value = v })
  }
  async function loadProduction(force=false) {
    if (production.value && !force) return production.value
    return withWorkspace('production', () => frontendPort.queryProductionCenter(queryBase('production', 20)), v => { production.value=v })
  }
  async function queryWorkRunReport(): Promise<WorkRunReport> {
    const projectId = currentProjectId.value
    if (!projectId) throw new Error('当前没有打开的作品。')
    return frontendPort.queryWorkRunReport(queryBase('production:run-report', 1, projectId))
  }
  async function exportWorkRunReport(outputDir?: string): Promise<WorkRunReportExport> {
    const projectId = currentProjectId.value
    if (!projectId) throw new Error('当前没有打开的作品。')
    return frontendPort.exportWorkRunReport({ projectId, ...(outputDir ? { outputDir } : {}) })
  }

  async function readRepairOutcome(identity: RepairOutcomeIdentity): Promise<RepairOutcomeRead> {
    if (currentProjectId.value !== identity.projectId) return { kind: 'unknown' }
    const projection = await loadProduction(true)
    if (currentProjectId.value !== identity.projectId) return { kind: 'unknown' }
    const repair = projection.repair
    if (!repair
      || repair.repairPlanId !== identity.repairPlanId
      || repair.authorizationId !== identity.authorizationId) return { kind: 'unknown' }

    const durable = repair.executionReceipt
    if (durable) {
      if (durable.projectId !== identity.projectId
        || durable.repairPlanId !== identity.repairPlanId
        || durable.authorizationId !== identity.authorizationId
        || durable.operationDigest !== repair.operationDigest
        || durable.beforeRevision !== repair.basedOnProjectRevision) return { kind: 'unknown' }
      const ownerFailed = durable.postconditions.some(item =>
        item && typeof item === 'object' && (item as Record<string, unknown>).status === 'OWNER_EXECUTION_FAILED',
      )
      let finalStatus: CommandReceipt['finalStatus']
      if (durable.status === 'REPAIR_VERIFIED') finalStatus = 'committed'
      else if (durable.status === 'REPAIR_VERIFICATION_INCOMPLETE') finalStatus = 'blocked'
      else if (durable.status === 'REPAIR_VERIFICATION_FAILED') finalStatus = ownerFailed ? 'failed' : 'blocked'
      else return { kind: 'unknown' }
      return {
        kind: 'receipt',
        receipt: {
          commandId: `repair-recovered:${identity.authorizationId}`,
          projectId: identity.projectId,
          acceptedAt: durable.executedAt ?? new Date().toISOString(),
          finalStatus,
          message: repairExecutionLabel(durable),
          receiptId: durable.receiptRef,
          beforeRevision: durable.beforeRevision ?? undefined,
          afterRevision: durable.afterRevision ?? undefined,
          receipt: { ...durable },
        },
      }
    }
    if (repair.status === 'AUTHORIZED' && !repair.consumedAt) return { kind: 'not_executed' }
    return { kind: 'unknown' }
  }

  function sameRepairIdentity(left: RepairOutcomeIdentity, right: RepairOutcomeIdentity) {
    return left.projectId === right.projectId
      && left.repairPlanId === right.repairPlanId
      && left.authorizationId === right.authorizationId
  }

  function applyRepairOutcome(key: string, identity: RepairOutcomeIdentity, outcome: RepairOutcomeRead): CommandReceipt | null {
    const matchingKeys = [...pendingConfirmations.entries()]
      .filter(([, pending]) => pending.repair && sameRepairIdentity(pending.repair, identity))
      .map(([pendingKey]) => pendingKey)
    const keys = new Set([key, ...matchingKeys])
    if (outcome.kind === 'receipt') {
      const receipt = {
        ...outcome.receipt,
        commandId: commandStates.value[key]?.commandId ?? outcome.receipt.commandId,
      }
      for (const stateKey of keys) {
        commandStates.value[stateKey] = {
          status: receipt.finalStatus,
          commandId: commandStates.value[stateKey]?.commandId ?? receipt.commandId,
          receiptId: receipt.receiptId,
          confirmation: 'confirmed',
          repairOutcome: 'receipt',
          message: receipt.message,
        }
        pendingConfirmations.delete(stateKey)
      }
      return receipt
    }
    if (outcome.kind === 'not_executed') {
      const message = '当前作品没有这项修复的执行结果记录，且授权尚未使用。请到写作页核对后，再由你明确确认是否执行。'
      for (const stateKey of keys) {
        commandStates.value[stateKey] = {
          status: 'blocked',
          commandId: commandStates.value[stateKey]?.commandId,
          confirmation: 'confirmed',
          repairOutcome: 'not_executed',
          message,
        }
        pendingConfirmations.delete(stateKey)
      }
      return null
    }
    const message = '修复执行结果待确认，当前无法读取匹配的正式结果记录。请重新读取；系统不会自动再次执行。'
    commandStates.value[key] = {
      status: 'processing',
      commandId: commandStates.value[key]?.commandId,
      confirmation: 'pending',
      repairOutcome: 'unknown',
      message,
    }
    pendingConfirmations.set(key, { projectId: identity.projectId, repair: identity, commandType: 'repair_execute' })
    return null
  }

  async function requeryRepairOutcome(key: string, identity: RepairOutcomeIdentity): Promise<CommandReceipt | null> {
    let outcome: RepairOutcomeRead
    try {
      outcome = await readRepairOutcome(identity)
    } catch {
      outcome = { kind: 'unknown' }
    }
    return applyRepairOutcome(key, identity, outcome)
  }
  async function loadVolumes(force=false) {
    if (volumes.value && !force) return volumes.value
    return withWorkspace('volumes', () => frontendPort.queryVolumeList(queryBase('volumes', 20)), v => { volumes.value=v })
  }
  async function loadVolumeDetail(volumeId:string, force=false) {
    if (volumeDetail.value?.volume.id === volumeId && !force) return volumeDetail.value
    return withWorkspace('volume-detail', () => frontendPort.queryVolumeDetail({ ...queryBase(`volume:${volumeId}`, 30), volumeId }), v => { volumeDetail.value=v })
  }
  async function loadPlanningRoute(volumeId:string, force=false) {
    if (planningRoute.value?.volumeId === volumeId && !force) return planningRoute.value
    return withWorkspace('planning-route', () => frontendPort.queryPlanRoute({ ...queryBase(`plan-route:${volumeId}`, 30), volumeId }), route => { planningRoute.value = route })
  }
  async function loadContinuity(volumeId: string, force = false) {
    if (continuityProjection.value && continuityVolumeId.value === volumeId && !force) return continuityProjection.value
    return withWorkspace('continuity', () => frontendPort.queryContinuity({
      ...queryBase(`continuity:${volumeId}`, 100),
      volumeId,
    }), value => {
      continuityProjection.value = value
      continuityVolumeId.value = volumeId
    })
  }
  async function loadWithdrawRequests() {
    return withWorkspace('withdraw-requests', () => frontendPort.queryPendingWithdrawRequests(queryBase('withdraw-requests', 50)), value => { withdrawRequests.value = value })
  }
  async function decideWithdrawRequest(changeRequestId: string, decision: 'APPROVE' | 'REJECT') {
    try {
      return await runCommand(`withdraw-decision:${changeRequestId}`, { type: 'thread_withdraw_decide', payload: { changeRequestId, decision } })
    } finally {
      await loadWithdrawRequests()
    }
  }
  async function loadVolumeLifecycle(volumeId:string, force=false) {
    if (volumeLifecycle.value?.volumeId === volumeId && !force) return volumeLifecycle.value
    return withWorkspace('volume-lifecycle', () => frontendPort.queryVolumeLifecycle({ ...queryBase(`volume-lifecycle:${volumeId}`, 30), volumeId }), value => { volumeLifecycle.value = value })
  }
  async function loadDecisions(status:'pending'|'resolved'|'all'='all', force=false) {
    if (decisions.value && !force && status==='all') return decisions.value
    return withWorkspace('decisions', () => frontendPort.queryDecisions({ ...queryBase('decisions', 50), status }), v => { decisions.value=v })
  }
  async function loadReaderVolumes(force=false) {
    if (readerVolumes.value && !force) return readerVolumes.value
    return withWorkspace('reader-volumes', () => frontendPort.queryReaderVolumes(queryBase('reader:volumes', 30)), v => { readerVolumes.value=v })
  }
  async function loadChapterList(volumeId:string, force=false) {
    if (chapterLists.value[volumeId] && !force) return chapterLists.value[volumeId]
    return withWorkspace(`chapters:${volumeId}`, () => frontendPort.queryChapterList({ ...queryBase(`reader:volume:${volumeId}`, 40), volumeId }), v => { chapterLists.value={...chapterLists.value,[volumeId]:v} })
  }
  async function loadChapter(chapterId:string) {
    return withWorkspace('chapter', () => frontendPort.queryChapterFinal({ ...queryBase(`reader:chapter:${chapterId}`, 1), chapterId }), v => { activeChapter.value=v })
  }
  async function loadChapterVersions(chapterId:string) {
    return withWorkspace('chapter-versions', () => frontendPort.queryChapterVersions({ ...queryBase(`history:chapter:${chapterId}`, 30), chapterId }), v => { chapterVersions.value=v })
  }
  /// 历史版本是只读的：看哪一版就读哪一版，不会改动当前正文。
  async function loadChapterVersion(chapterId:string, versionId:string) {
    chapterVersionExport.value = null
    return withWorkspace('chapter-version', () => frontendPort.queryChapterVersion({ ...queryBase(`history:chapter:${chapterId}:${versionId}`, 1), chapterId, versionId }), v => { chapterVersionDetail.value=v })
  }
  async function exportChapterVersion(chapterId:string, versionId:string, outputDir?: string) {
    const projectId = currentProjectId.value
    if (!projectId) throw new Error('当前没有打开的作品。')
    const exported = await frontendPort.exportChapterVersion({ projectId, chapterId, versionId, ...(outputDir ? { outputDir } : {}) })
    chapterVersionExport.value = exported
    return exported
  }
  async function loadExportCapability(projectId = currentProjectId.value) {
    return frontendPort.queryExportCapability(queryBase('reader:export-capability', 1, projectId))
  }
  async function createExport(requestId:string, format:'TXT'='TXT', projectId = currentProjectId.value, volumeId?: string, outputDir?: string) {
    if (!projectId) throw new Error('当前没有打开的作品。')
    return frontendPort.createExport({ projectId, requestId, format, ...(volumeId ? { volumeId } : {}), ...(outputDir ? { outputDir } : {}) })
  }
  async function queryExportDirectory() {
    return frontendPort.queryExportDirectory()
  }
  async function setExportDirectory(directory: string) {
    return frontendPort.setExportDirectory({ directory })
  }
  async function pickExportDirectory(startDirectory?: string) {
    return frontendPort.pickExportDirectory(startDirectory ? { startDirectory } : undefined)
  }
  async function queryExportReceipt(requestId:string, projectId = currentProjectId.value):Promise<ExportQueryProjection> {
    if (!projectId) throw new Error('当前没有打开的作品。')
    return frontendPort.queryExportReceipt({ projectId, requestId })
  }
  async function loadLatestExportReceipt(projectId = currentProjectId.value):Promise<ExportQueryProjection> {
    return frontendPort.queryLatestExportReceipt(queryBase('reader:latest-export', 1, projectId))
  }
  async function loadCanon(force=false) {
    if (canon.value && !force) return canon.value
    return withWorkspace('graph', () => frontendPort.queryCanon(queryBase('graph:overview', 60)), v => { canon.value=v })
  }
  async function loadMemory(force=false) {
    if (memoryView.value && !force) return memoryView.value
    return withWorkspace('memory', () => frontendPort.queryMemoryView(queryBase('memory:view', 80)), v => { memoryView.value=v })
  }
  async function loadHealth(force=false, cursor: string | null = null) {
    if (health.value && !force && cursor === null) return health.value
    healthError.value = ''
    if (force && cursor === null) healthFactorSourcePages.value = {}
    try {
      return await withWorkspace('health', () => frontendPort.queryBookHealth({ ...queryBase('health', 30), cursor }), v => { health.value=v })
    } catch (error) {
      healthError.value = error instanceof Error ? error.message : '暂时无法完成这一项检查。'
      throw error
    }
  }
  async function loadHealthFactorSources(factorCode: string, cursor: string | null = null) {
    if (!currentProjectId.value) return null
    return withWorkspace(
      `health-sources:${factorCode}`,
      () => frontendPort.queryBookHealthFactorSources({ ...queryBase(`health:sources:${factorCode}`, 50), factorCode, cursor }),
      page => { healthFactorSourcePages.value = { ...healthFactorSourcePages.value, [factorCode]: page } },
    )
  }
  async function loadHistory(kind:HistoryKind='all', force=false, cursor: string | null = null) {
    if (history.value && historyKind.value === kind && !force && cursor === null) return history.value
    const pageCursor = cursor && historyKind.value === kind ? cursor : null
    return withWorkspace('history', async () => {
      const page = await frontendPort.queryHistory({ ...queryBase('history', 40), cursor: pageCursor, kind })
      if (!pageCursor || !history.value || historyKind.value !== kind) return page
      const existing = new Set(history.value.entries.items.map(entry => `${entry.kind}:${entry.id}`))
      const appended = page.entries.items.filter(entry => !existing.has(`${entry.kind}:${entry.id}`))
      return {
        ...page,
        entries: { ...page.entries, items: [...history.value.entries.items, ...appended] },
      }
    }, v => { history.value=v; historyKind.value=kind })
  }
  async function queryChangeRequest(changeRequestId: string) {
    return frontendPort.queryChangeRequest({ ...queryBase(`history:change:${changeRequestId}`, 40), changeRequestId })
  }
  async function queryRetconContext(query?: string): Promise<RetconContextProjection> {
    return frontendPort.queryRetconContext({ ...queryBase('history:retcon-context', 30), query })
  }
  async function queryDependencySummaryBootstrap(): Promise<DependencySummaryBootstrapProjection> {
    return frontendPort.queryDependencySummaryBootstrap(queryBase('history:dependency-summary', 1))
  }
  /** WM-2a: the owner's corrections in force. */
  async function loadCorrections() {
    return (await frontendPort.queryOwnerCorrections(queryBase('corrections', 50))).items
  }
  async function loadSettings(force=false) {
    if (settings.value && !force) return settings.value
    return withWorkspace('settings', () => frontendPort.queryProjectSettings(queryBase('settings', 1)), v => { settings.value=v })
  }
  async function loadAutopilot(force=false) {
    if (!currentProjectId.value) return null
    if (autopilotStatus.value && !force) return autopilotStatus.value
    return withWorkspace('autopilot', () => frontendPort.queryAutopilotStatus(queryBase('autopilot', 1)), v => {
      if (v.projectId === currentProjectId.value) autopilotStatus.value = v
    })
  }

  async function refreshAutopilotViews() {
    await Promise.allSettled([
      refresh(),
      loadProduction(true),
      loadDecisions('all', true),
      loadAutopilot(true),
    ])
  }

  async function resumePausedChapterIfNeeded() {
    const center = await loadProduction(true)
    const status = center?.jobStatus ?? null
    if (!center || !nextUnitResumable(status)) return
    const paused = status === 'PAUSED'
    const jobId = paused ? center.tasks?.[0]?.id : undefined
    const next = center.nextChapter
    if (!next || (paused && !jobId)) return
    let range = settings.value?.chapterLengthRange ?? null
    if (!range) {
      try { range = (await loadSettings()).chapterLengthRange ?? null } catch { range = null }
    }
    const payload = withChapterLengthRange({
      chapterId: next.id,
      volumeId: next.volumeId,
      executionMode: next.executionMode,
      entityIds: [],
      references: [],
      skillsEnabled: false,
      // A cancelled job is not a retry source: continuing starts a fresh task.
      ...(paused ? { retryOfJobId: jobId } : {}),
    }, next.executionMode === 'LONG_FORM' ? null : range)
    autopilotResumingChapter.value = true
    try {
      await runCommand('autopilot-resume-chapter', {
        type: 'production_start',
        projectId: currentProjectId.value ?? undefined,
        expectedRevision: overview.value?.project.revision,
        payload,
      })
    } finally {
      autopilotResumingChapter.value = false
    }
  }

  function nextUnitResumable(status: string | null | undefined) {
    return status === 'PAUSED' || status === 'CANCELLED'
  }

  function readAutopilotControl(): AutopilotControlState {
    return autopilotControl.value
  }

  /**
   * S1-B: the author's auto-writing loop. Each request runs exactly one
   * autopilot step (maxSteps=1), so the panel can pause/cancel between steps
   * while every projection still comes from the backend. The backend flow
   * stays the single source of truth; this loop only schedules steps.
   */
  async function runAutopilot(options: { targetChapters?: number | null; autoHandoff?: boolean; maxChapterAttempts?: number } = {}) {
    const projectId = currentProjectId.value
    if (!projectId) throw new Error('当前没有打开的作品。')
    if (autopilotRunning.value) return autopilotLastReport.value
    if (options.targetChapters !== undefined) autopilotTargetChapters.value = options.targetChapters
    if (options.autoHandoff !== undefined) autopilotAutoHandoff.value = options.autoHandoff
    if (options.maxChapterAttempts !== undefined) autopilotMaxChapterAttempts.value = options.maxChapterAttempts
    autopilotRunning.value = true
    autopilotControl.value = 'RUNNING'
    autopilotError.value = ''
    autopilotMessage.value = ''
    autopilotLastReport.value = null
    let report: AutopilotRunReport | null = null
    let steps = 0
    const stepCeiling = 400
    try {
      await resumePausedChapterIfNeeded()
      while (currentProjectId.value === projectId && autopilotControl.value === 'RUNNING' && steps < stepCeiling) {
        steps += 1
        report = await frontendPort.runAutopilot({
          projectId,
          maxSteps: 1,
          maxChapterAttempts: autopilotMaxChapterAttempts.value,
          ...(autopilotTargetChapters.value != null ? { targetChapters: autopilotTargetChapters.value } : {}),
          autoHandoff: autopilotAutoHandoff.value,
        })
        if (currentProjectId.value !== projectId) break
        autopilotLastReport.value = report
        await refreshAutopilotViews()
        if (report.status !== 'STEP_LIMIT') break
        await new Promise<void>(resolve => setTimeout(resolve, 0))
      }
      const settled: AutopilotControlState = autopilotControl.value
      if (settled === 'RUNNING') {
        if (steps >= stepCeiling) {
          autopilotControl.value = 'PAUSED'
          autopilotMessage.value = '本次已推进很多步，系统先停下来；确认后可以继续。'
        } else {
          autopilotControl.value = 'IDLE'
        }
      } else if (settled === 'PAUSE_REQUESTED') {
        autopilotControl.value = 'PAUSED'
      } else if (settled === 'CANCEL_REQUESTED') {
        autopilotControl.value = 'CANCELLED'
      }
    } catch {
      autopilotError.value = '自动创作中断了。点击继续会从当前进度接着写，不会重复生成已完成章节。'
      autopilotControl.value = readAutopilotControl() === 'CANCEL_REQUESTED' ? 'CANCELLED' : 'PAUSED'
    } finally {
      autopilotRunning.value = false
      await refreshAutopilotViews()
    }
    return report
  }

  async function freshProductionForControl(projectId: string) {
    try {
      const center = await frontendPort.queryProductionCenter(queryBase('production', 20, projectId))
      if (currentProjectId.value === projectId) production.value = center
      return center
    } catch {
      return currentProjectId.value === projectId ? production.value : null
    }
  }

  async function pauseAutopilot() {
    const projectId = currentProjectId.value
    if (!autopilotRunning.value || autopilotControl.value !== 'RUNNING' || !projectId) return
    autopilotControl.value = 'PAUSE_REQUESTED'
    const center = await freshProductionForControl(projectId)
    const jobId = center?.tasks?.[0]?.id
    if (center?.isActive && jobId && currentProjectId.value === projectId) {
      try {
        await runCommand('autopilot-pause', { type: 'production_pause', projectId, payload: { jobId } })
      } catch { /* the current step ends at its boundary; the loop stops after it */ }
    }
  }

  async function cancelAutopilot() {
    if (!autopilotRunning.value) {
      autopilotControl.value = 'IDLE'
      return
    }
    const projectId = currentProjectId.value
    autopilotControl.value = 'CANCEL_REQUESTED'
    if (!projectId) return
    const center = await freshProductionForControl(projectId)
    const jobId = center?.tasks?.[0]?.id
    if (center?.isActive && jobId && currentProjectId.value === projectId) {
      try {
        await runCommand('autopilot-cancel', { type: 'production_cancel', projectId, payload: { jobId } })
      } catch { /* the loop still stops after the in-flight step returns */ }
    }
  }

  async function switchProjectMode(mode: 'AUTO' | 'DIRECTOR') {
    const projectId = currentProjectId.value
    if (!projectId) return false
    if (autopilotRunning.value) {
      autopilotMessage.value = '自动创作进行中，请先暂停或取消，再切换创作模式。'
      return false
    }
    await runCommand('autopilot-mode', {
      type: 'settings_save',
      projectId,
      expectedRevision: overview.value?.project.revision,
      payload: { settings: { mode } },
    })
    await Promise.allSettled([loadAutopilot(true), loadSettings(true)])
    return true
  }

  async function saveAutopilotBudget(monthlyBudget: number | null, chapterBudget: number | null) {
    const projectId = currentProjectId.value
    if (!projectId) return false
    await runCommand('autopilot-budget', {
      type: 'settings_save',
      projectId,
      expectedRevision: overview.value?.project.revision,
      payload: { settings: { monthlyBudget, chapterBudget } },
    })
    await Promise.allSettled([loadSettings(true), loadProduction(true), loadAutopilot(true)])
    return true
  }

  async function search(text:string) {
    return withWorkspace('search', () => frontendPort.searchFulltext({ ...queryBase('search', 30), text }), v => { searchResults.value=v })
  }

  async function supportSession(question: string, mode: 'INSPECT'|'DIAGNOSE' = 'DIAGNOSE', volumeId?: string) {
    const request = { ...queryBase('assistant', 12), question, mode, volumeId, requestedAt: new Date().toISOString() } as Parameters<FrontendPort['supportSession']>[0]
    assistantCheckpoint.value = null
    return withWorkspace('assistant', () => frontendPort.supportSession(request), value => { assistantSession.value = value })
  }
  async function resumeAssistantCheckpoint() {
    const session = assistantSession.value
    const projectId = currentProjectId.value
    const checkpointId = typeof session?.receipt?.checkpointRef === 'string' ? session.receipt.checkpointRef : ''
    if (!projectId || !checkpointId) return null
    const result = await frontendPort.supportCheckpointResume({ projectId, checkpointId })
    if (currentProjectId.value !== projectId) return null
    assistantCheckpoint.value = result
    return result
  }

  /** FX-22: the current work's backups, newest first. */
  async function loadBackups() {
    return frontendPort.queryBackups(queryBase('backups', 1))
  }

  /** FX-21: how the backend understood a question for one assistant entry. */
  async function classifyAssistantIntent(question: string, entry: 'DIAGNOSE' | 'CHANGE' | 'REPAIR') {
    const request = { ...queryBase('assistant-intent', 1), question, entry, requestedAt: new Date().toISOString() }
    return frontendPort.classifyAssistantIntent(request)
  }

  /** P3/Batch 22: a story bible or plan change drafted from the owner's words (writes nothing). */
  async function draftSetupChange(question: string, targetType: SetupDraftTarget = 'StoryBible') {
    return frontendPort.draftSetupChange({ ...queryBase('assistant-setup-draft', 1), question, targetType, requestedAt: new Date().toISOString() })
  }

  async function queryAssistantRepairPlan(question: string): Promise<AssistantRepairPlan> {
    const request = { ...queryBase('assistant-repair', 1), question, requestedAt: new Date().toISOString() }
    return frontendPort.queryAssistantRepairPlan(request)
  }

  async function prepareAssistantRepair(question: string): Promise<AssistantRepairPlan> {
    const projectId = currentProjectId.value
    if (!projectId) throw new Error('当前没有打开的作品。')
    commandStates.value['assistant-plan'] = { status: 'submitting', message: '正在核对修复范围…' }
    try {
      const plan = await queryAssistantRepairPlan(question)
      if (currentProjectId.value !== projectId || plan.projectId !== projectId) {
        throw new Error('作品已切换，请在当前作品重新核对修复范围。')
      }
      if (plan.action !== 'EXECUTABLE') {
        commandStates.value['assistant-plan'] = {
          status: 'committed',
          message: plan.action === 'PROPOSAL_ONLY' ? '这项请求只能先建立修改提案。' : '当前记录不需要执行修复。',
        }
        return plan
      }
      const receipt = await runCommand('assistant-plan', {
        type: 'repair_plan_create',
        projectId,
        expectedRevision: plan.basedOnProjectRevision,
        payload: {
          findingRefs: plan.findingRefs,
          requestedOperationKinds: plan.proposedOperations.map(operation => String(operation.operation)),
        },
      })
      if (currentProjectId.value !== projectId) throw new Error('作品已切换。')
      if (receipt.finalStatus !== 'committed') throw new Error(receipt.message || '修复方案未保存。')
      const generatedPlan = receipt.result?.repairPlan
      if (!generatedPlan || typeof generatedPlan !== 'object') throw new Error('系统没有返回已保存的修复方案。')
      return generatedPlan as AssistantRepairPlan
    } catch (error) {
      if (currentProjectId.value === projectId) commandStates.value['assistant-plan'] = {
        status: 'failed',
        message: error instanceof Error ? error.message : '无法核对修复范围。',
      }
      throw error
    }
  }

  async function authorizeAssistantRepair(plan: AssistantRepairPlan): Promise<CommandReceipt> {
    if (plan.action !== 'EXECUTABLE') throw new Error('当前方案不可执行。')
    const projectId = currentProjectId.value
    if (!projectId) throw new Error('当前没有打开的作品。')
    if (plan.projectId !== projectId) throw new Error('作品已切换，请重新生成修复方案。')
    const authorizationId = `assistant-authorization:${plan.repairPlanId}`
    const authorizationKey = JSON.stringify([projectId, plan.repairPlanId, plan.operationDigest, plan.basedOnProjectRevision])
    const priorAuthorization = commandStates.value['assistant-authorize']
    if (requestedAssistantAuthorization !== authorizationKey
      || priorAuthorization?.confirmation !== 'confirmed'
      || priorAuthorization.status !== 'committed') {
      requestedAssistantAuthorization = authorizationKey
      const authorization = await runCommand('assistant-authorize', {
        type: 'repair_authorize',
        projectId,
        expectedRevision: plan.basedOnProjectRevision,
        payload: { repairPlanId: plan.repairPlanId, operationDigest: plan.operationDigest },
      })
      if (authorization.finalStatus !== 'committed') throw new Error(authorization.message || '授权未保存。')
    }
    if (currentProjectId.value !== projectId) throw new Error('作品已切换。')
    const receipt = await runCommand('assistant-execute', {
      type: 'repair_execute',
      projectId,
      payload: { repairPlanId: plan.repairPlanId, authorizationId },
    })
    try { await loadProduction(true) } catch { /* preserve the durable repair receipt for the caller */ }
    return receipt
  }

  async function reverifyAssistantRepair(plan: AssistantRepairPlan): Promise<CommandReceipt> {
    if (plan.action !== 'EXECUTABLE') throw new Error('当前方案没有可重新核对的正式修复。')
    const projectId = currentProjectId.value
    if (!projectId) throw new Error('当前没有打开的作品。')
    if (plan.projectId !== projectId) throw new Error('作品已切换，请在原作品核对修复。')
    const authorizationId = `assistant-authorization:${plan.repairPlanId}`
    const receipt = await runCommand('assistant-reverify', {
      type: 'repair_execute',
      projectId,
      payload: { repairPlanId: plan.repairPlanId, authorizationId },
    })
    try { await loadProduction(true) } catch { /* preserve the durable repair receipt for the caller */ }
    return receipt
  }

  async function requeryAssistantRepair(
    plan: AssistantRepairPlan,
    key = 'assistant-execute',
  ): Promise<CommandReceipt | null> {
    if (plan.action !== 'EXECUTABLE') throw new Error('当前方案没有可重新读取的正式修复。')
    const projectId = currentProjectId.value
    if (!projectId) throw new Error('当前没有打开的作品。')
    if (plan.projectId !== projectId) throw new Error('作品已切换，请在原作品核对修复。')
    return requeryRepairOutcome(key, {
      projectId,
      repairPlanId: plan.repairPlanId,
      authorizationId: `assistant-authorization:${plan.repairPlanId}`,
    })
  }

  async function refreshLoadedWorkspaces() {
    const jobs: Promise<unknown>[] = []
    if (marketStrategy.value) jobs.push(loadMarket(true))
    if (directions.value) jobs.push(loadDirections(true))
    if (storySetup.value) jobs.push(loadStorySetup(true))
    if (craftSetup.value) jobs.push(loadCraftSetup(true))
    if (openingReady.value) jobs.push(loadOpeningReady(true))
    if (production.value) jobs.push(loadProduction(true))
    if (volumes.value) jobs.push(loadVolumes(true))
    if (volumeDetail.value) jobs.push(loadVolumeDetail(volumeDetail.value.volume.id, true))
    if (planningRoute.value) jobs.push(loadPlanningRoute(planningRoute.value.volumeId, true))
    if (continuityProjection.value && continuityVolumeId.value) jobs.push(loadContinuity(continuityVolumeId.value, true))
    if (volumeLifecycle.value) jobs.push(loadVolumeLifecycle(volumeLifecycle.value.volumeId, true))
    if (decisions.value) jobs.push(loadDecisions('all', true))
    if (readerVolumes.value) jobs.push(loadReaderVolumes(true))
    if (canon.value) jobs.push(loadCanon(true))
    if (health.value) jobs.push(loadHealth(true))
    if (history.value) jobs.push(loadHistory('all', true))
    if (settings.value) jobs.push(loadSettings(true))
    if (autopilotStatus.value) jobs.push(loadAutopilot(true))
    const results = await Promise.allSettled(jobs)
    const failure = results.find((result): result is PromiseRejectedResult => result.status === 'rejected')
    if (failure) throw failure.reason
  }

  async function confirmCommandResult(key: string) {
    const pending = pendingConfirmations.get(key)
    if (!pending || pending.projectId !== currentProjectId.value) return
    if (pending.repair) {
      await requeryRepairOutcome(key, pending.repair)
      return
    }
    if (pending.idempotencyKey && pending.projectId) {
      const isCurrent = () => pendingConfirmations.get(key) === pending && pending.projectId === currentProjectId.value
      let receipt: CommandReceipt | null = null
      try {
        receipt = await frontendPort.queryCommandReceipt({
          projectId: pending.projectId,
          idempotencyKey: pending.idempotencyKey,
        })
      } catch { /* projection reads below still provide current observable state */ }

      if (receipt
        && receipt.projectId === pending.projectId
        && receipt.idempotencyKey === pending.idempotencyKey
        && (!pending.commandId || receipt.commandId === pending.commandId)) {
        try {
          await refresh()
          if (!isCurrent()) return
          if (loadError.value) throw new Error(loadError.value)
          await refreshLoadedWorkspaces()
        } catch {
          if (!isCurrent()) return
          commandStates.value[key] = {
            status: receipt.finalStatus,
            commandId: receipt.commandId,
            receiptId: receipt.receiptId,
            confirmation: 'pending',
            message: '正式结果记录已找到，但当前作品展示尚未完成重新读取；结果待确认。请只重新读取，不要重复提交。',
          }
          return
        }
        if (!isCurrent()) return
        commandStates.value[key] = {
          status: receipt.finalStatus,
          commandId: receipt.commandId,
          receiptId: receipt.receiptId,
          confirmation: 'confirmed',
          message: '正式结果记录已找到，当前作品展示已重新读取。',
        }
        pendingConfirmations.delete(key)
        return
      }

      try {
        await refresh()
        if (!isCurrent()) return
        await refreshLoadedWorkspaces()
      } catch { /* leave the command pending until a read confirms its outcome */ }
      if (!isCurrent()) return
      commandStates.value[key] = {
        status: pending.receipt?.finalStatus ?? 'processing',
        commandId: pending.commandId ?? pending.receipt?.commandId,
        receiptId: pending.receipt?.receiptId,
        confirmation: 'pending',
        message: '尚未找到匹配的正式结果记录；结果待确认。请只重新读取，系统不会再次提交。',
      }
      return
    }
    if (!pending.receipt) return
    const isCurrent = () => pendingConfirmations.get(key) === pending && pending.projectId === currentProjectId.value
    try {
      await refresh()
      if (!isCurrent()) return
      if (loadError.value) throw new Error(loadError.value)
      await refreshLoadedWorkspaces()
      if (!isCurrent()) return
      commandStates.value[key] = {
        status: pending.receipt.finalStatus, commandId: pending.receipt.commandId,
        receiptId: pending.receipt.receiptId, confirmation: 'confirmed',
        message: '已完成，页面已更新。',
      }
      pendingConfirmations.delete(key)
    } catch {
      if (!isCurrent()) return
      commandStates.value[key] = {
        status: pending.receipt.finalStatus, commandId: pending.receipt.commandId,
        receiptId: pending.receipt.receiptId, confirmation: 'pending',
        message: '正式结果记录已返回，但重新查询未完成，结果待确认。请只重新读取，不要重复提交。',
      }
    }
  }

  async function executeCommand(key: string, request: CommandRequest, attempt = 0) {
    const commandId = request.commandId ?? `CMD-${Date.now()}-${Math.floor(Math.random() * 1000)}`
    const binding: CommandBinding = {
      commandId,
      sourceProjectId: request.projectId ?? currentProjectId.value,
      generation: loadSequence,
    }
    const bindingRevision = project.value?.revision
    const projectScoped = binding.sourceProjectId !== null && !['project_create_from_idea', 'project_create_from_market', 'global_settings_save'].includes(request.type)
    const expectedRevision = request.expectedRevision ?? bindingRevision
    const isCurrentBinding = () => binding.generation === loadSequence && binding.sourceProjectId === currentProjectId.value
    const setStateIfCurrent = (state: CommandUiState) => {
      if (!isCurrentBinding()) return
      const previous = commandStates.value[key]
      if (previous?.commandId && previous.commandId !== binding.commandId) return
      commandStates.value[key] = state
    }

    commandStates.value[key] = { status: 'submitting', message: '正在提交…', commandId }
    if (projectScoped && expectedRevision == null) {
      const error = new Error('PROTOCOL / PROJECT_REVISION_UNAVAILABLE')
      commandStates.value[key] = { status: 'failed', message: error.message, commandId }
      throw error
    }
    const envelope: CommandRequest = {
      ...request,
      commandId,
      idempotencyKey: request.idempotencyKey ?? commandId,
      projectId: request.projectId ?? binding.sourceProjectId ?? project.value?.id,
      expectedRevision,
      requestedAt: request.requestedAt ?? new Date().toISOString()
    }
    let receipt: CommandReceipt
    try {
      receipt = await frontendPort.executeCommand(envelope, (status, message) => {
        setStateIfCurrent({ ...commandStates.value[key], commandId, status: status === 'committed' ? 'processing' : status, message: status === 'committed' ? '结果记录已返回，正在读取当前作品状态。' : message })
      })
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      const contextBudget = parseContextHardBudgetFailure(error)
      // Nothing was written under a revision conflict: read the current
      // revision and re-send the same request once, so a stale page is not a
      // dead end. A second conflict is reported like any other failure.
      if (attempt === 0
        && projectScoped
        && binding.sourceProjectId
        && isCurrentBinding()
        && /\bREVISION_CONFLICT\b/.test(message)) {
        const freshRevision = await refreshProjectRevision(binding.sourceProjectId)
        if (freshRevision !== null) {
          return executeCommand(key, { ...request, expectedRevision: freshRevision }, attempt + 1)
        }
      }
      if (request.type === 'repair_execute') {
        const repairPlanId = request.payload?.repairPlanId
        const authorizationId = request.payload?.authorizationId
        if (typeof repairPlanId === 'string'
          && typeof authorizationId === 'string'
          && binding.sourceProjectId) {
          const recovered = await requeryRepairOutcome(key, {
            projectId: binding.sourceProjectId,
            repairPlanId,
            authorizationId,
          })
          if (recovered) return recovered
        } else {
          pendingConfirmations.set(key, {
            projectId: binding.sourceProjectId,
            commandId,
            commandType: request.type,
            idempotencyKey: envelope.idempotencyKey,
          })
          setStateIfCurrent({ status: 'processing', confirmation: 'pending', message: '修复执行结果待确认；请重新读取正式结果记录，系统不会自动再次执行。', commandId, repairOutcome: 'unknown' })
        }
        throw error
      }
      if (isFormalWriteCommand(request.type) && isTransportFailure(error) && binding.sourceProjectId) {
        pendingConfirmations.set(key, {
          projectId: binding.sourceProjectId,
          commandId,
          commandType: request.type,
          idempotencyKey: envelope.idempotencyKey,
        })
        setStateIfCurrent({
          status: 'processing',
          confirmation: 'pending',
          message: '正式写入结果待确认。请只重新读取；系统不会再次提交。',
          commandId,
        })
      } else if (/\bPROJECT_BUSY\b/.test(message)) {
        // Nothing was written (ADR-032); keep the request so the user can resubmit it.
        const { commandId: _id, idempotencyKey: _key, requestedAt: _at, ...retryRequest } = request
        busyRetryRequests.set(key, retryRequest)
        setStateIfCurrent({ status: 'failed', message, commandId, retryable: true, retryKey: key })
      } else {
        setStateIfCurrent({ status: 'failed', message, commandId, contextBudget })
      }
      if (request.type.startsWith('production_')) {
        try { await loadProduction(true) } catch { /* preserve the original command error */ }
      }
      throw error
    }

    if (receipt.commandId !== binding.commandId || (projectScoped && receipt.projectId !== binding.sourceProjectId)) {
      const error = new Error('PROTOCOL / PROJECT_BINDING_ERROR')
      setStateIfCurrent({ status: 'failed', message: error.message, commandId })
      throw error
    }
    // A route/tab change can invalidate this binding while a long command is
    // still running. Settle the command's own state anyway, otherwise it stays
    // "processing" forever and the write lock can never be released.
    if (!isCurrentBinding()) {
      const stale = commandStates.value[key]
      if (stale?.commandId === commandId && isInFlight(stale.status) && !stale.confirmation) {
        commandStates.value[key] = {
          status: receipt.finalStatus,
          message: receiptSummary(receipt).detail,
          commandId,
          receiptId: receipt.receiptId,
          confirmation: 'confirmed',
        }
      }
      return receipt
    }

    commandStates.value[key] = { status: receipt.finalStatus, message: receiptSummary(receipt).detail, commandId: receipt.commandId }
    if (receipt.finalStatus === 'committed') {
      pendingConfirmations.set(key, { projectId: binding.sourceProjectId, receipt, commandId, commandType: request.type })
      commandStates.value[key] = { status: 'committed', message: '结果记录已返回，正在读取当前作品状态。', commandId: receipt.commandId, receiptId: receipt.receiptId, confirmation: 'pending' }
      await confirmCommandResult(key)
    }
    void useProjectLibraryStore().refresh()
    return receipt
  }

  function inFlightCommandKey(request: CommandRequest): string | null {
    if (!['opening_ready', 'opening_start_creating', 'production_start', 'opening_evaluate', 'signing_confirm', 'book_plan_revise', 'planning_create_volume_intent', 'planning_create_volume_plan', 'planning_prepare_next_chapter', 'planning_compile_chapter_plan'].includes(request.type)) return null
    const projectId = request.projectId ?? currentProjectId.value
    if (!projectId) return null
    const chapterId = request.type === 'production_start' ? request.payload?.chapterId : undefined
    const volumeId = ['planning_create_volume_intent', 'planning_create_volume_plan', 'planning_prepare_next_chapter'].includes(request.type) ? request.payload?.volumeId : undefined
    const chapterIdForPlan = request.type === 'planning_compile_chapter_plan' ? request.payload?.chapterId : undefined
    if (request.type === 'production_start' && typeof chapterId !== 'string') return null
    if (['planning_create_volume_intent', 'planning_create_volume_plan', 'planning_prepare_next_chapter'].includes(request.type) && typeof volumeId !== 'string') return null
    if (request.type === 'planning_compile_chapter_plan' && typeof chapterIdForPlan !== 'string') return null
    return [projectId, request.type, chapterId ?? chapterIdForPlan ?? volumeId ?? ''].join('|')
  }

  async function retryCommand(key: string) {
    const request = busyRetryRequests.get(key)
    if (!request) return undefined
    busyRetryRequests.delete(key)
    return runCommand(key, request)
  }

  async function runCommand(key: string, request: CommandRequest) {
    const projectId = request.projectId ?? currentProjectId.value
    const targetsProject = projectId !== null && !globalCommandTypes.has(request.type)
    const dedupeKey = inFlightCommandKey(request)
    const duplicateInFlightCommand = dedupeKey !== null && inFlightCommands.has(dedupeKey)
    if (targetsProject && isProjectWriteLocked(projectId) && !writeLockAllowed.has(request.type) && !duplicateInFlightCommand) {
      commandStates.value[key] = { status: 'blocked', message: 'PROJECT_WRITE_LOCKED' }
      throw new Error('PROJECT_WRITE_LOCKED')
    }
    if (targetsProject && modelBusyCommandTypes.has(request.type)) {
      return withProjectBusy(() => dispatchCommand(key, request), projectId)
    }
    return dispatchCommand(key, request)
  }

  async function dispatchCommand(key: string, request: CommandRequest) {
    if (request.type === 'repair_execute') {
      const repairPlanId = request.payload?.repairPlanId
      const authorizationId = request.payload?.authorizationId
      const projectId = request.projectId ?? currentProjectId.value
      if (typeof repairPlanId === 'string' && typeof authorizationId === 'string' && projectId) {
        const identity = { projectId, repairPlanId, authorizationId }
        const pending = [...pendingConfirmations.entries()].find(([, value]) =>
          value.repair && sameRepairIdentity(value.repair, identity),
        )
        if (pending) {
          const [pendingKey] = pending
          const recovered = await requeryRepairOutcome(pendingKey, identity)
          const state = commandStates.value[pendingKey]
          commandStates.value[key] = { ...state, commandId: request.commandId ?? state?.commandId }
          if (recovered) return { ...recovered, commandId: request.commandId ?? recovered.commandId }
          if (commandStates.value[key].repairOutcome === 'unknown') {
            pendingConfirmations.set(key, { projectId, repair: identity })
          }
          throw new Error('COMMAND_RESULT_UNCONFIRMED')
        }
      }
    }
    const projectId = request.projectId ?? currentProjectId.value
    const unresolvedWrite = isFormalWriteCommand(request.type)
      && [...pendingConfirmations.entries()].some(([pendingKey, pending]) =>
        pending.projectId === projectId
        && (pendingKey === key || pending.commandType === request.type),
      )
    if (unresolvedWrite || pendingConfirmations.get(key)?.projectId === projectId) {
      commandStates.value[key] = {
        status: 'failed',
        message: '上一条正式写入的结果尚未确认；请先重新读取，系统不会重复提交。',
      }
      throw new Error('COMMAND_RESULT_UNCONFIRMED')
    }
    const dedupeKey = inFlightCommandKey(request)
    if (!dedupeKey) return executeCommand(key, request)
    const active = inFlightCommands.get(dedupeKey)
    if (active) {
      const current = commandStates.value[key]
      commandStates.value[key] = {
        status: 'processing',
        message: '当前操作正在进行，请查看实时进度。',
        commandId: current?.commandId,
      }
      return active
    }
    const promise = executeCommand(key, request)
    inFlightCommands.set(dedupeKey, promise)
    try {
      return await promise
    } finally {
      if (inFlightCommands.get(dedupeKey) === promise) inFlightCommands.delete(dedupeKey)
    }
  }

  async function testProvider(key:string, nextSettings:ProviderSettingsInput) {
    commandStates.value[key]={status:'submitting',message:nextSettings.apiKey?'正在测试模型服务…':'正在等待系统钥匙串授权'}
    try {
      const receipt=await frontendPort.testProvider(nextSettings,(status,message)=>{commandStates.value[key]={...commandStates.value[key],status,message}})
      commandStates.value[key]={status:receipt.finalStatus,message:receipt.message,commandId:receipt.commandId}
      return receipt
    } catch (error) {
      const message=error instanceof Error ? error.message : typeof error === 'string' ? error : error && typeof error === 'object' && 'message' in error ? String(error.message) : JSON.stringify(error) || String(error)
      commandStates.value[key]={status:'failed',message:message || '模型服务测试未完成。'}
      throw error
    }
  }

  function commandState(key:string):CommandUiState { return commandStates.value[key] ?? { status:'idle',message:'' } }
  function clearCommandState(key:string){ if (pendingConfirmations.has(key)) return; commandStates.value[key]={status:'idle',message:''} }
  function isWorkspaceLoading(key:string){ return !!workspaceLoading.value[key] }

  return {
    currentProjectId, overview, marketStrategy, directions, storySetup, craftSetup, openingReady, assistantSession, assistantCheckpoint, production, volumes, volumeDetail, planningRoute, continuityProjection, continuityVolumeId, withdrawRequests, writeLocked, decisions,
    readerVolumes, chapterLists, activeChapter, chapterVersions, chapterVersionDetail, chapterVersionExport, canon, memoryView, health, healthFactorSourcePages, healthError, history, historyKind, settings, searchResults, volumeLifecycle, autopilotStatus, autopilotRunning, autopilotControl, autopilotLastReport, autopilotError, autopilotMessage, autopilotTargetChapters, autopilotAutoHandoff, autopilotMaxChapterAttempts,
    loading, loadError, project, activity, pendingDecisionCount, pendingDecisions, recentOfficialChapters, advancedMode, setAdvancedMode,
    bootstrap, openProject, refresh, refreshProjectRevision, clearProject, loadMarket, loadDirections, loadStorySetup, loadCraftSetup, loadOpeningReady, loadProduction, queryWorkRunReport, exportWorkRunReport, loadVolumes,
    loadVolumeDetail, loadPlanningRoute, loadContinuity, loadWithdrawRequests, decideWithdrawRequest, loadVolumeLifecycle, loadDecisions, loadReaderVolumes, loadChapterList, loadChapter, loadChapterVersions, loadChapterVersion, exportChapterVersion,
    loadExportCapability, createExport, queryExportReceipt, loadLatestExportReceipt,
    queryExportDirectory, setExportDirectory, pickExportDirectory,
    loadCanon, loadMemory, loadHealth, loadHealthFactorSources, loadHistory, queryChangeRequest, queryRetconContext, queryDependencySummaryBootstrap, loadSettings, loadCorrections, loadAutopilot, runAutopilot, pauseAutopilot, cancelAutopilot, switchProjectMode, saveAutopilotBudget, search, supportSession, resumeAssistantCheckpoint, classifyAssistantIntent, draftSetupChange, loadBackups, queryAssistantRepairPlan, prepareAssistantRepair, authorizeAssistantRepair, reverifyAssistantRepair, requeryAssistantRepair, runCommand, retryCommand, withProjectBusy, testProvider, commandState,
    clearCommandState, confirmCommandResult, isWorkspaceLoading
  }
})
