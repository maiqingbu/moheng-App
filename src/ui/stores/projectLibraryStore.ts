import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type {
  AutopilotQueueItemStatus,
  AutopilotQueueReport,
  CommandRequest,
  CommandStatus,
  MarketDiscoveryProjection,
  ProjectLibraryProjection,
  SettingsProjection,
  ProviderSettingsInput,
  SubmissionBatchReport
} from '../../application/contracts'
import { getFrontendPort } from '../../app/providers/runtimePort'
import { receiptSummary } from '../presentation/productLanguage'

const frontendPort = getFrontendPort()

export interface LibraryCommandUiState {
  status: CommandStatus
  message: string
  commandId?: string
}

export type AutopilotQueueControl = 'IDLE' | 'RUNNING' | 'PAUSE_REQUESTED' | 'PAUSED' | 'CANCEL_REQUESTED' | 'CANCELLED'

export interface AutopilotQueueUiRow {
  projectId: string
  title: string
  priority: number
  status: AutopilotQueueItemStatus | 'QUEUED'
  reason: string
  failureClass?: string | null
  committedChapters?: number | null
  pendingDecisions?: number | null
  runState?: string | null
  paused: boolean
  cancelled: boolean
  continueRun: boolean
}

export interface AutopilotQueueOptions {
  targetChapters?: number
  autoHandoff?: boolean
  maxChapterAttempts?: number
  maxProjects?: number
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message
  if (typeof error === 'string') return error
  if (error && typeof error === 'object' && 'message' in error) return String(error.message)
  return '操作未完成。'
}

export const useProjectLibraryStore = defineStore('project-library-projection', () => {
  const projection = ref<ProjectLibraryProjection | null>(null)
  const market = ref<MarketDiscoveryProjection>({
    status: 'NOT_CONFIGURED',
    policyStatus: 'NOT_CONFIGURED',
    policyReferences: [],
    opportunities: [],
    limitations: []
  })
  const globalSettings = ref<SettingsProjection | null>(null)
  const loading = ref(false)
  const marketLoading = ref(false)
  const loadError = ref('')
  const commandStates = ref<Record<string, LibraryCommandUiState>>({})
  const queueRows = ref<AutopilotQueueUiRow[]>([])
  const queueRunning = ref(false)
  const queueControl = ref<AutopilotQueueControl>('IDLE')
  const queueError = ref('')
  const queueMessage = ref('')
  const queueOptions = ref<AutopilotQueueOptions>({})
  const batchExportRunning = ref(false)
  const batchExportError = ref('')
  const batchExportResult = ref<SubmissionBatchReport | null>(null)
  const batchExportDirectory = ref('')
  const batchExportDirectorySource = ref<'SAVED' | 'SYSTEM_DEFAULT' | ''>('')

  const projects = computed(() => projection.value?.projects ?? [])
  const activeProjects = computed(() => projects.value.filter(item => item.lifecycle === 'ACTIVE'))
  const archivedProjects = computed(() => projects.value.filter(item => item.lifecycle === 'ARCHIVED'))
  const recentProjects = computed(() => activeProjects.value.slice().sort((a, b) => b.lastOpenedAt.localeCompare(a.lastOpenedAt)).slice(0, 6))

  async function bootstrap() {
    if (projection.value || loading.value) return
    await refresh()
  }

  async function refresh() {
    loading.value = true
    loadError.value = ''
    try {
      projection.value = await frontendPort.queryProjectLibrary()
    } catch (error) {
      loadError.value = error instanceof Error ? error.message : '无法读取作品库。'
    } finally {
      loading.value = false
    }
  }

  async function loadGlobalSettings() {
    if (globalSettings.value) return
    globalSettings.value = await frontendPort.queryGlobalSettings()
  }

  async function refreshGlobalSettings() {
    globalSettings.value = await frontendPort.queryGlobalSettings()
  }

  /** P4: the models the provider lists; empty when it cannot be read. */
  async function listProviderModels(settings: ProviderSettingsInput) {
    return frontendPort.listProviderModels(settings)
  }

  async function testProvider(key: string, settings: ProviderSettingsInput) {
    commandStates.value[key] = {
      status: 'submitting',
      message: settings.apiKey ? '正在测试 Provider…' : '正在等待系统钥匙串授权',
    }
    try {
      const receipt = await frontendPort.testProvider(settings, (status, message) => {
        commandStates.value[key] = { ...commandStates.value[key], status, message }
      })
      commandStates.value[key] = { status: receipt.finalStatus, message: receiptSummary(receipt).detail, commandId: receipt.commandId }
      return receipt
    } catch (error) {
      const message = error instanceof Error ? error.message : typeof error === 'string' ? error : error && typeof error === 'object' && 'message' in error ? String(error.message) : JSON.stringify(error) || String(error)
      commandStates.value[key] = { status: 'failed', message: message || 'Provider 测试未完成。' }
      throw error
    }
  }

  async function loadMarket(force = false) {
    if ((!force && market.value.status !== 'NOT_CONFIGURED') || marketLoading.value) return
    marketLoading.value = true
    try {
      market.value = await frontendPort.queryMarketOpportunities()
    } catch (error) {
      market.value = {
        ...market.value,
        status: 'SOURCE_UNAVAILABLE',
        policyStatus: 'SOURCE_UNAVAILABLE',
        opportunities: [],
        errorCode: error instanceof Error ? error.message : 'MARKET_QUERY_FAILED'
      }
    } finally {
      marketLoading.value = false
    }
  }

  async function runCommand(key: string, request: CommandRequest) {
    const commandId = request.commandId ?? `CMD-${Date.now()}-${Math.floor(Math.random() * 1000)}`
    const envelope: CommandRequest = {
      ...request,
      commandId,
      idempotencyKey: request.idempotencyKey ?? commandId,
      requestedAt: request.requestedAt ?? new Date().toISOString()
    }
    const projectScoped = envelope.projectId != null && !['project_create_from_idea', 'project_create_from_market', 'global_settings_save'].includes(envelope.type)
    commandStates.value[key] = { status: 'submitting', message: '正在提交…', commandId }
    let receipt: Awaited<ReturnType<typeof frontendPort.executeCommand>>
    try {
      receipt = await frontendPort.executeCommand(envelope, (status, message) => {
        if (commandStates.value[key]?.commandId !== commandId) return
        commandStates.value[key] = { ...commandStates.value[key], commandId, status, message }
      })
    } catch (error) {
      if (commandStates.value[key]?.commandId === commandId) {
        commandStates.value[key] = { status: 'failed', message: errorMessage(error), commandId }
      }
      throw error
    }
    if (receipt.commandId !== commandId || (projectScoped && receipt.projectId !== envelope.projectId)) {
      const error = new Error('PROTOCOL / PROJECT_BINDING_ERROR')
      if (commandStates.value[key]?.commandId === commandId) {
        commandStates.value[key] = { status: 'failed', message: error.message, commandId }
      }
      throw error
    }
    if (commandStates.value[key]?.commandId !== commandId) return receipt
    commandStates.value[key] = { status: receipt.finalStatus, message: receipt.message, commandId: receipt.commandId }
    // The project slot this receipt targets: for a duplicate the result is a
    // brand-new project (resultProjectId) added to the library, never an implicit
    // replacement of the active project unless the caller explicitly switches.
    if (receipt.finalStatus === 'committed') void refresh()
    return receipt
  }

  function commandState(key: string): LibraryCommandUiState {
    return commandStates.value[key] ?? { status: 'idle', message: '' }
  }

  function clearCommandState(key: string) {
    commandStates.value[key] = { status: 'idle', message: '' }
  }

  function findProject(projectId: string) {
    return projects.value.find(item => item.id === projectId)
  }

  function reindexQueuePriorities() {
    const total = queueRows.value.length
    queueRows.value.forEach((row, index) => { row.priority = total - index })
  }

  const lastQueueStep = new Map<string, number>()
  let queueStepNumber = 0

  function prepareAutopilotQueue(projectIds: string[], options: AutopilotQueueOptions = {}) {
    if (queueRunning.value) return
    const seen = new Set<string>()
    lastQueueStep.clear()
    queueStepNumber = 0
    queueOptions.value = { ...options }
    queueRows.value = projectIds
      .filter(id => {
        if (seen.has(id)) return false
        seen.add(id)
        return true
      })
      .map(id => {
        const project = findProject(id)
        return {
          projectId: id,
          title: project?.title?.trim() || '未命名作品',
          priority: 0,
          status: 'QUEUED' as const,
          reason: '等待队列推进。',
          paused: false,
          cancelled: false,
          continueRun: true,
        }
      })
    reindexQueuePriorities()
    queueError.value = ''
    queueMessage.value = ''
    queueControl.value = 'IDLE'
  }

  function moveAutopilotQueueRow(projectId: string, direction: 'up' | 'down') {
    if (queueRunning.value) return
    const index = queueRows.value.findIndex(row => row.projectId === projectId)
    if (index < 0) return
    const target = direction === 'up' ? index - 1 : index + 1
    if (target < 0 || target >= queueRows.value.length) return
    const copy = queueRows.value.slice()
    const [row] = copy.splice(index, 1)
    copy.splice(target, 0, row)
    queueRows.value = copy
    reindexQueuePriorities()
  }

  function pauseAutopilotQueueRow(projectId: string) {
    const row = queueRows.value.find(item => item.projectId === projectId)
    if (!row || row.cancelled) return
    row.paused = true
    row.status = 'PAUSED'
    row.reason = '作者已暂停这部作品的队列项。'
  }

  function resumeAutopilotQueueRow(projectId: string) {
    const row = queueRows.value.find(item => item.projectId === projectId)
    if (!row || row.cancelled) return
    row.paused = false
    row.continueRun = true
    row.status = 'QUEUED'
    row.reason = '等待队列继续推进。'
  }

  function cancelAutopilotQueueRow(projectId: string) {
    const row = queueRows.value.find(item => item.projectId === projectId)
    if (!row) return
    row.cancelled = true
    row.paused = false
    row.continueRun = false
    row.status = 'CANCELLED'
    row.reason = '作者已取消这部作品的队列项。'
  }

  function cancelQueueRows() {
    for (const row of queueRows.value) {
      if (row.cancelled || ['TARGET_REACHED', 'COMPLETED', 'STOPPED', 'SKIPPED', 'FAILED'].includes(row.status)) continue
      row.cancelled = true
      row.paused = false
      row.continueRun = false
      row.status = 'CANCELLED'
      row.reason = '作者已取消队列项。'
    }
  }

  function queueActiveItemsForRound() {
    return queueRows.value.filter(row => {
      if (row.cancelled || row.paused) return false
      return row.continueRun && !['TARGET_REACHED', 'COMPLETED', 'STOPPED', 'SKIPPED', 'FAILED', 'CANCELLED'].includes(row.status)
    })
  }

  function applyQueueReport(report: AutopilotQueueReport) {
    for (const item of report.items) {
      const row = queueRows.value.find(entry => entry.projectId === item.projectId)
      if (!row) continue
      if (item.committedChapters != null) row.committedChapters = item.committedChapters
      if (item.pendingDecisions != null) row.pendingDecisions = item.pendingDecisions
      if (item.runState != null) row.runState = item.runState
      if (row.cancelled || row.paused) continue
      row.status = item.status
      row.reason = item.reason
      row.failureClass = item.failureClass ?? null
      row.continueRun = item.continue
    }
  }

  function queueControlNow(): AutopilotQueueControl {
    return queueControl.value
  }

  async function runQueueLoop() {
    if (queueRunning.value) return
    queueRunning.value = true
    queueControl.value = 'RUNNING'
    queueError.value = ''
    try {
      for (let round = 0; round < 200; round += 1) {
        if (queueControlNow() === 'PAUSE_REQUESTED') { queueControl.value = 'PAUSED'; break }
        if (queueControlNow() === 'CANCEL_REQUESTED') { cancelQueueRows(); queueControl.value = 'CANCELLED'; break }
        const activeRows = queueActiveItemsForRound()
        if (!activeRows.length) {
          queueControl.value = 'IDLE'
          queueMessage.value = '队列已处理完当前可推进的作品。'
          break
        }
        const options = queueOptions.value
        const limit = Math.max(1, Math.min(20, Math.trunc(options.maxProjects ?? 4) || 1))
        activeRows.sort((left, right) =>
          (lastQueueStep.get(left.projectId) ?? 0) - (lastQueueStep.get(right.projectId) ?? 0) ||
          right.priority - left.priority,
        )
        let executed = 0
        for (const row of activeRows.slice(0, limit)) {
          if (queueControlNow() !== 'RUNNING') break
          if (row.paused || row.cancelled) continue
          // Submit only the step that is about to start. Later books must
          // observe the author's current pause/cancel state.
          const report = await frontendPort.runAutopilotQueue({
            items: [{
              projectId: row.projectId,
              priority: row.priority,
              ...(options.targetChapters != null ? { targetChapters: options.targetChapters } : {}),
              ...(options.autoHandoff != null ? { autoHandoff: options.autoHandoff } : {}),
              ...(options.maxChapterAttempts != null ? { maxChapterAttempts: options.maxChapterAttempts } : {}),
            }],
            maxProjects: 1,
            requestedAt: new Date().toISOString(),
          })
          lastQueueStep.set(row.projectId, ++queueStepNumber)
          applyQueueReport({ ...report, items: report.items.filter(item => item.projectId === row.projectId) })
          executed += report.executed
        }
        try { await refresh() } catch { /* completed steps already returned their receipts */ }
        queueMessage.value = queueActiveItemsForRound().length
          ? `本轮推进 ${executed} 部作品，队列还有后续步骤。`
          : '队列已处理完当前可推进的作品。'
        if (queueControlNow() === 'PAUSE_REQUESTED') { queueControl.value = 'PAUSED'; break }
        if (queueControlNow() === 'CANCEL_REQUESTED') { cancelQueueRows(); queueControl.value = 'CANCELLED'; break }
        if (!queueActiveItemsForRound().length) { queueControl.value = 'IDLE'; break }
      }
      if (queueControlNow() === 'RUNNING') {
        queueControl.value = 'PAUSED'
        queueMessage.value = '已达到本次队列步数上限，可继续队列。'
      }
    } catch (error) {
      queueError.value = errorMessage(error) || '队列推进未完成，请稍后重试。'
      queueControl.value = 'PAUSED'
    } finally {
      queueRunning.value = false
    }
  }

  async function startAutopilotQueue(projectIds?: string[], options?: AutopilotQueueOptions) {
    if (queueRunning.value) return
    if (projectIds) prepareAutopilotQueue(projectIds, options ?? {})
    else if (options) queueOptions.value = { ...options }
    if (!queueRows.value.length) {
      queueError.value = '请先选择至少一部全自动作品加入队列。'
      return
    }
    if (queueRows.value.length > 20) {
      queueError.value = '一次最多排队 20 部作品。'
      return
    }
    await runQueueLoop()
  }

  function pauseAutopilotQueue() {
    if (!queueRunning.value) {
      if (queueControl.value !== 'IDLE') queueControl.value = 'PAUSED'
      return
    }
    queueControl.value = 'PAUSE_REQUESTED'
    queueMessage.value = '当前这一步结束后暂停队列。'
  }

  async function resumeAutopilotQueue() {
    if (queueRunning.value) return
    if (!queueRows.value.length) return
    await runQueueLoop()
  }

  function cancelAutopilotQueue() {
    cancelQueueRows()
    if (queueRunning.value) {
      queueControl.value = 'CANCEL_REQUESTED'
    } else {
      queueControl.value = 'CANCELLED'
      queueMessage.value = '队列已取消。'
    }
  }

  function clearAutopilotQueue() {
    if (queueRunning.value) return
    queueRows.value = []
    lastQueueStep.clear()
    queueStepNumber = 0
    queueControl.value = 'IDLE'
    queueError.value = ''
    queueMessage.value = ''
    queueOptions.value = {}
  }

  async function loadBatchExportDirectory() {
    try {
      const info = await frontendPort.queryExportDirectory()
      batchExportDirectory.value = info.defaultDirectory
      batchExportDirectorySource.value = info.source
      return info
    } catch (error) {
      batchExportError.value = errorMessage(error) || '读取导出位置失败，请稍后重试。'
      return null
    }
  }

  async function runSubmissionBatchExport(projectIds: string[], requestId?: string) {
    if (batchExportRunning.value) return null
    const ids = projectIds.map(id => id.trim()).filter(Boolean)
    if (!ids.length) {
      batchExportError.value = '请先选择至少一部有正式提交章节的作品。'
      return null
    }
    batchExportRunning.value = true
    batchExportError.value = ''
    try {
      if (!batchExportDirectory.value) {
        const info = await loadBatchExportDirectory()
        if (!info?.defaultDirectory) return null
      }
      const report = await frontendPort.exportSubmissionBatch({
        requestId: requestId || `batch-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
        projectIds: ids,
        outputDir: batchExportDirectory.value,
      })
      batchExportResult.value = report
      await refresh().catch(() => undefined)
      return report
    } catch (error) {
      batchExportError.value = errorMessage(error) || '批量导出未完成，请稍后重试。'
      return null
    } finally {
      batchExportRunning.value = false
    }
  }

  function clearSubmissionBatchResult() {
    if (batchExportRunning.value) return
    batchExportResult.value = null
    batchExportError.value = ''
  }

  return {
    projection,
    market,
    globalSettings,
    loading,
    marketLoading,
    loadError,
    projects,
    activeProjects,
    archivedProjects,
    recentProjects,
    bootstrap,
    refresh,
    loadMarket,
    loadGlobalSettings,
    refreshGlobalSettings,
    testProvider,
    listProviderModels,
    runCommand,
    commandState,
    clearCommandState,
    findProject,
    queueRows,
    queueRunning,
    queueControl,
    queueError,
    queueMessage,
    queueOptions,
    prepareAutopilotQueue,
    moveAutopilotQueueRow,
    pauseAutopilotQueueRow,
    resumeAutopilotQueueRow,
    cancelAutopilotQueueRow,
    startAutopilotQueue,
    pauseAutopilotQueue,
    resumeAutopilotQueue,
    cancelAutopilotQueue,
    clearAutopilotQueue,
    batchExportRunning,
    batchExportError,
    batchExportResult,
    batchExportDirectory,
    batchExportDirectorySource,
    loadBatchExportDirectory,
    runSubmissionBatchExport,
    clearSubmissionBatchResult
  }
})
