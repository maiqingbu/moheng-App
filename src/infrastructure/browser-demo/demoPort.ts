/**
 * DEMO ONLY.
 *
 * The browser demo port is selected only when VITE_BROWSER_DEMO === 'true';
 * the formal Tauri path throws instead. Its sample volumes below are demo
 * fixtures, not product defaults or canonical works.
 */
import type {
  ArtifactSummary,
  AssistantRepairPlan,
  AssistantIntentResolution,
  AutopilotQueueReport,
  AutopilotQueueRequest,
  SubmissionBatchReport,
  AutopilotRunInput,
  AutopilotRunReport,
  AutopilotStatusProjection,
  WorkRunReport,
  WorkRunReportExport,
  ProviderModelList,
  SetupChangeDraftResult,
  SetupDraftTarget,
  BackupEntry,
  BookHealthProjection,
  ChapterListItem,
  ChapterProjection,
  ChapterVersionDetail,
  ChapterVersionExport,
  ExportCapabilityProjection,
  ExportQueryProjection,
  ExportReceiptProjection,
  CommandReceipt,
  CommandRequest,
  CommandStatus,
  DecisionItem,
  FrontendPort,
  HistoryEntry,
  HistoryProjection,
  MarketDiscoveryProjection,
  MarketStrategyProjection,
  OpeningReadyProjection,
  PageRequest,
  PageResult,
  ProductionCenterProjection,
  ProjectBundle,
  ProjectLibraryItem,
  ProjectLibraryProjection,
  ProjectOverviewProjection,
  ProjectQueryRequest,
  PendingWithdrawRequestsProjection,
  DependencySummaryBootstrapProjection,
  RetconContextProjection,
  SearchHit,
  SettingsProjection,
  StoryDirectionProjection,
  StorySetupProjection,
  CraftSetupProjection,
  OwnerCorrection,
  WorkMemoryView,
  SupportSessionProjection,
  SupportCheckpointProjection,
  VersionProjection,
  VolumeDetailProjection,
  VolumeSummary,
  VolumeLifecycleProjection,
  CompletionStatusProjection,
  EndgameMappingWorkflowProjection,
  SoftCreativeAdviceProjection
} from '../../application/contracts'

type BrowserDemoCommandRequest = Omit<CommandRequest, 'type'> & {
  type: CommandRequest['type'] | 'signing_retry' | 'signing_demo_pass' | 'signing_demo_revise' | 'signing_demo_reject'
}
import { demoBundle, demoProjectRecords, starterMarket, type DemoProjectRecord } from './fixtures'

const wait = (ms: number) => new Promise(resolve => setTimeout(resolve, ms))
const clone = <T>(value: T): T => structuredClone(value)
const nowLabel = () => new Date().toLocaleString('zh-CN', { hour12: false })

function completionEvidenceMode() {
  if (typeof location === 'undefined') return 'm01'
  return new URLSearchParams(location.search).get('completionEvidence') ?? 'm01'
}

function completionDemo(mode: string): CompletionStatusProjection {
  const status = ['m07','m09','m11'].includes(mode) ? 'READY' : mode === 'm12' ? 'NEEDS_RECHECK' : mode === 'm01' || mode === 'm03' ? 'NEEDS_DECISION' : 'BLOCKED'
  const blocked = status === 'READY' || status === 'NEEDS_DECISION' ? 0 : mode === 'm13' ? 50 : 1
  const checks = [
    ['OBLIGATION', mode === 'm02' ? 'BLOCKED' : 'READY'], ['MYSTERY', mode === 'm03' ? 'NEEDS_DECISION' : 'READY'],
    ['PAYOFF', ['m04','m16','m17'].includes(mode) ? 'BLOCKED' : 'READY'], ['REQUESTED_ENDING', mode === 'm01' ? 'NEEDS_DECISION' : 'READY'],
    ['CHANGE_STALE', mode === 'm05' || mode === 'm12' ? 'BLOCKED' : 'READY'], ['EXPORT_INTEGRITY', mode === 'm06' ? 'BLOCKED' : 'READY'],
  ].map(([kind, checkStatus]) => ({ kind, status: checkStatus as CompletionStatusProjection['status'], summary: checkStatus === 'READY' ? '当前条件已满足。' : '还有必须解决的问题。', blockerCount: checkStatus === 'READY' || checkStatus === 'NEEDS_DECISION' ? 0 : 1, advisoryCount: kind === 'PAYOFF' && mode === 'm04' ? 1 : 0, sourceRefs: [] }))
  return { projectId: 'proj-moheng-demo', projectRevision: 1, status, checks, blockerCount: blocked, advisoryCount: mode === 'm04' ? 1 : 0, relevantStateDigest: 'demo', sourceAvailable: true, requestedEndingConfirmed: mode !== 'm01', completed: mode === 'm11', hasHistoricalCompletion: mode === 'm12' }
}

function page<T>(items: T[], request: PageRequest, defaultSize = 30): PageResult<T> {
  const start = Math.max(0, Number(request.cursor ?? 0) || 0)
  const pageSize = Math.max(1, Math.min(request.pageSize ?? defaultSize, 100))
  const slice = items.slice(start, start + pageSize)
  const next = start + slice.length < items.length ? String(start + slice.length) : null
  return { items: clone(slice), nextCursor: next, total: items.length }
}

function chapterVolumeId(projectId: string, chapterNumber: number) {
  if (projectId === 'proj-river-archive') return chapterNumber <= 30 ? 'vol-1' : chapterNumber <= 60 ? 'vol-2' : 'vol-3'
  return 'vol-1'
}

function chapterListItem(projectId: string, chapter: ProjectBundle['chapters'][number]): ChapterListItem {
  return {
    id: chapter.id,
    volumeId: chapterVolumeId(projectId, chapter.number),
    number: chapter.number,
    title: chapter.title,
    status: chapter.status,
    version: chapter.version,
    wordCount: chapter.wordCount,
    updatedAt: chapter.updatedAt
  }
}

function libraryItem(record: DemoProjectRecord): ProjectLibraryItem {
  const bundle = record.bundle
  return {
    id: bundle.project.id,
    title: bundle.project.title,
    subtitle: bundle.project.subtitle,
    platform: bundle.project.platform,
    genre: bundle.project.genre,
    mode: bundle.project.mode,
    phase: bundle.project.phase,
    runState: bundle.project.runState,
    blockReason: bundle.project.blockReason,
    signingStatus: bundle.project.signingStatus,
    lifecycle: record.lifecycle,
    progress: bundle.project.progress,
    totalCost: bundle.project.totalCost,
    totalWords: bundle.chapters.filter(chapter => chapter.status === 'official').reduce((sum, chapter) => sum + chapter.wordCount, 0),
    committedChapters: bundle.project.committedChapters,
    candidateChapters: bundle.project.candidateChapters,
    pendingDecisions: bundle.decisions.filter(item => item.status === 'pending').length,
    revision: bundle.project.revision,
    generatedRevision: bundle.project.revision,
    createdAt: record.createdAt,
    updatedAt: bundle.project.updatedAt,
    lastOpenedAt: record.lastOpenedAt,
    operational: true
  }
}

function emptySigning(): ProjectBundle['signing'] {
  return {
    status: 'NOT_STARTED',
    score: 0,
    verdict: '尚未进入开篇评估。',
    dimensions: (demoBundle.signing.dimensions ?? []).map(item => ({ ...item, score: 0, note: '等待评估' }))
  }
}

function newProjectBundle(request: BrowserDemoCommandRequest, id: string): ProjectBundle {
  const payload = request.payload ?? {}
  const bundle = clone(demoBundle)
  const idea = String(payload.idea ?? '新的小说计划')
  const title = String(payload.title ?? '').trim() || '未命名作品'
  const selectedMarket = starterMarket.find(item => item.id === payload.marketOpportunityId)
  const platformInput = String(payload.platform ?? '')
  const platform = selectedMarket?.platform ?? (platformInput && platformInput !== 'AI 推荐' ? platformInput : '待 AI 推荐')
  const tags = Array.isArray(payload.tags) ? payload.tags.map(String) : []
  const genre = selectedMarket?.direction ?? (tags.length ? tags.join(' · ') : '待确定题材')

  bundle.project = {
    id,
    title,
    subtitle: idea.length > 52 ? `${idea.slice(0, 52)}…` : idea,
    platform,
    genre,
    mode: payload.mode === 'AUTO' ? 'AUTO' : 'DIRECTOR',
    phase: 'PITCHING',
    runState: 'IDLE',
    blockReason: null,
    signingStatus: 'NOT_STARTED',
    progress: 0.1,
    totalCost: 0.24,
    totalElapsed: '1 分钟',
    committedChapters: 0,
    candidateChapters: 0,
    latestReceiptId: `RCP-${Date.now()}`,
    revision: 1,
    updatedAt: nowLabel()
  }
  bundle.market = clone(starterMarket)
  bundle.timeline = bundle.timeline.map((item, index) => ({
    ...item,
    status: index === 0 ? 'active' : 'locked',
    description: index === 0 ? '等待你从三份故事方向中选择或组合。' : item.description,
    receipt: undefined,
    elapsed: undefined
  }))
  bundle.tasks = []
  bundle.artifacts = [{
    id: 'art-brief',
    title: '创作要求',
    kind: 'Creative Brief',
    version: 'v1',
    status: 'official',
    summary: `目标平台：${platform}；偏好：${tags.join('、') || '由 AI 推断'}；禁区：${String(payload.forbidden ?? '未设置')}`,
    updatedAt: nowLabel()
  }]
  bundle.decisions = []
  bundle.chapters = []
  bundle.versions = []
  bundle.signing = emptySigning()
  bundle.canon = { characters: [], relations: [], timeline: [], foreshadows: [], knowledge: [] }
  return bundle
}

function deriveVolumes(record: DemoProjectRecord): VolumeSummary[] {
  const p = record.bundle.project
  if (p.id === 'proj-river-archive') {
    return [
      { id:'vol-1', number:1, title:'水灯照骨', status:'CLOSED', chapterStart:1, chapterEnd:30, committedChapters:30, plannedChapters:30, wordCount:106800, targetWords:105000, progress:1, goal:'建立沿江十二镇与第一批旧案规则。', health:'healthy', updatedAt:'2026-07-05 21:10' },
      { id:'vol-2', number:2, title:'十二镇回声', status:'CLOSED', chapterStart:31, chapterEnd:60, committedChapters:30, plannedChapters:30, wordCount:112420, targetWords:110000, progress:1, goal:'让分散旧案汇聚为同一条历史因果链。', health:'healthy', updatedAt:'2026-07-29 18:40' },
      { id:'vol-3', number:3, title:'河灯归岸', status:'CLOSED', chapterStart:61, chapterEnd:86, committedChapters:26, plannedChapters:26, wordCount:96840, targetWords:95000, progress:1, goal:'回收核心谜团并完成群像终局。', health:'healthy', updatedAt:p.updatedAt }
    ]
  }
  const status: VolumeSummary['status'] = p.signingStatus !== 'PASS' && p.phase !== 'COMPLETED'
    ? 'LOCKED'
    : p.phase === 'VOLUME_PRODUCTION'
      ? (p.runState === 'PAUSED' ? 'PAUSED' : 'PRODUCING')
      : 'PLANNING'
  const planned = Math.max(36, p.committedChapters || 0)
  const committed = Math.min(p.committedChapters, planned)
  return [{
    id:'vol-1', number:1, title:'真名旧案', status, chapterStart:1, chapterEnd:planned,
    committedChapters: committed, plannedChapters: planned,
    wordCount: record.bundle.chapters.filter(ch => ch.status === 'official').reduce((sum, ch) => sum + ch.wordCount, 0),
    targetWords: 125000, progress: planned ? committed / planned : 0,
    goal:'确认玉符与寒江剑派旧案的联系，击穿第一层身份骗局。',
    health: record.bundle.decisions.some(d => d.priority === 'blocking' && d.status === 'pending') ? 'attention' : 'healthy',
    updatedAt:p.updatedAt
  }]
}

type DemoHealthSummaryIssue = {
  severity: 'info' | 'attention' | 'risk'
  [key: string]: unknown
}

function healthIssues(record: DemoProjectRecord): DemoHealthSummaryIssue[] {
  if (record.bundle.project.id === 'proj-river-archive') return []
  if (!record.bundle.project.committedChapters) return [
    { id:'health-start', category:'主线', severity:'info', title:'长篇健康将在正式章节产生后开始积累', detail:'当前仍处于战略或开篇阶段，没有足够正文样本判断长期漂移。', location:'全书', suggestedAction:'继续完成开篇准入与首卷规划。' }
  ]
  return [
    { id:'health-f1', category:'伏笔', severity:'attention', title:'半枚玉符需要在首卷中段获得第一次回报', detail:'该线索已经连续承担悬疑功能，如果长期只增加问题而没有局部答案，会降低读者信任。', location:'第 2 章起', suggestedAction:'在第 8–12 章安排一次可验证的小回收。', advanced:{ obligationId:'obl-foreshadow-003', dependencyType:'REVIEW_REQUIRED' } },
    { id:'health-char', category:'角色', severity:'info', title:'柳青堂需要更稳定地参与主线推进', detail:'当前角色功能清楚，但尚未形成独立行动目标。', location:'第一卷前段', suggestedAction:'让其在下一阶段主动提供一次错误但有价值的判断。', advanced:{ obligationId:'obl-char-011' } },
    { id:'health-repeat', category:'重复', severity:'attention', title:'“陌生人抛出身份谜语”模式已连续出现', detail:'悬疑钩子有效，但若继续使用同构揭示，会让惊奇感递减。', location:'第 1–3 章', suggestedAction:'下一次信息升级改为行动后果，而不是再次口头揭密。', advanced:{ dependencyType:'SOFT' } },
    { id:'health-impact', category:'修改影响', severity:'risk', title:'改动“玄机子知道真实姓名”会影响多处后文', detail:'这项设定同时连接师徒关系、断剑线和后续身份骗局，建议先做影响预览。', location:'故事规则 / 第一卷', suggestedAction:'从“版本 / 修改 / Retcon”创建变更请求。', advanced:{ dependencyType:'HARD', affectedEstimate:'12–18 个后续节点' } }
  ]
}

const DEMO_FACTOR_CODES = [
  'OBLIGATION_OVERDUE', 'FORESHADOW_AGING', 'ROUTE_DRIFT', 'TASK_BLOCKAGE',
  'CONTEXT_GROWTH', 'MODEL_COST_DRIFT', 'READER_DESIRE', 'QUALITY_DRIFT',
] as const

function demoHealthProjection(record: DemoProjectRecord): BookHealthProjection {
  const hasChapters = record.bundle.project.committedChapters > 0
  const hasAttention = record.bundle.project.id !== 'proj-river-archive'
  type DemoFactor = BookHealthProjection['factors'][number]
  const factorDefinitions: Array<[string, DemoFactor['truthClass'], DemoFactor['severity'], string]> = [
    ['剧情义务', 'DETERMINISTIC_RUNTIME', hasAttention ? 'attention' : 'healthy', '卷工作区'],
    ['伏笔节奏', 'DETERMINISTIC_RUNTIME', hasAttention ? 'attention' : 'healthy', '卷工作区'],
    ['规划路线', 'DETERMINISTIC_RUNTIME', hasChapters ? (hasAttention ? 'attention' : 'healthy') : 'healthy', '卷工作区'],
    ['任务推进', 'DETERMINISTIC_RUNTIME', 'healthy', '卷工作区'],
    ['上下文规模', 'DETERMINISTIC_RUNTIME', hasChapters ? 'healthy' : 'attention', '创作中心'],
    ['模型与成本', 'DETERMINISTIC_RUNTIME', hasChapters ? 'healthy' : 'attention', '创作中心'],
    ['读者期待', 'SOFT_ADVISORY', hasChapters && hasAttention ? 'attention' : 'healthy', '卷工作区'],
    ['质量趋势', 'SOFT_ADVISORY', hasChapters ? 'healthy' : 'attention', '创作中心'],
  ]
  const factors: DemoFactor[] = factorDefinitions.map(([label, truthClass, severity, destination], index) => {
    const code = DEMO_FACTOR_CODES[index]
    const insufficient = !hasChapters && ['CONTEXT_GROWTH', 'MODEL_COST_DRIFT', 'QUALITY_DRIFT'].includes(code)
    const status: DemoFactor['status'] = insufficient ? 'INSUFFICIENT_DATA' : 'EVALUATED'
    return {
      factorCode: code,
      truthClass,
      status,
      severity,
      summary: insufficient ? `${label}样本仍在积累` : `${label}已完成检查`,
      detail: insufficient ? '完成更多正式章节后再判断长期趋势。' : '当前记录已完成确定性检查。',
      sourceRefs: [],
      recommendedDestination: destination,
    }
  })
  const issues: BookHealthProjection['issues']['items'] = hasChapters && hasAttention ? [{
    issueId: 'demo-health:foreshadow:1', factorCode: 'FORESHADOW_AGING', severity: 'attention',
    title: '伏笔需要安排回收', detail: '请在卷工作区核对下一次有效回收的位置。', location: '第一卷中段', dueChapter: 12,
    recommendedDestination: '卷工作区', sourceRefs: [],
  }] : []
  const evaluated = factors.filter(factor => factor.status === 'EVALUATED')
  const score = evaluated.length ? Math.round(evaluated.reduce((sum, factor) => sum + (factor.severity === 'risk' ? 20 : factor.severity === 'attention' ? 60 : 100), 0) / evaluated.length) : 100
  const level = factors.some(factor => factor.truthClass === 'DETERMINISTIC_RUNTIME' && factor.status === 'EVALUATED' && factor.severity === 'risk')
    ? 'risk'
    : factors.some(factor => factor.status === 'EVALUATED' && factor.severity !== 'healthy')
      ? 'attention'
      : 'healthy'
  return clone({
    payloadSchema: 'long-form-health-projection.r1',
    projectId: record.bundle.project.id,
    projectRevision: record.bundle.project.revision,
    checkedAt: record.bundle.project.updatedAt,
    score,
    level,
    coverage: {
      totalFactors: 8,
      evaluatedFactors: evaluated.length,
      insufficientFactors: factors.filter(factor => factor.status === 'INSUFFICIENT_DATA').length,
      unavailableFactors: 0,
    },
    factors,
    issues: { items: issues, nextCursor: null, total: issues.length },
    counters: {
      openObligations: hasChapters ? 12 : 0,
      overdueObligations: 0,
      openForeshadows: hasChapters ? 3 : 0,
      overdueForeshadows: hasChapters ? 1 : 0,
      blockedRequiredTasks: 0,
      blockedOptionalTasks: 0,
      overdueReaderDesires: 0,
      qualitySamples: hasChapters ? 20 : 0,
      comparableContextRuns: hasChapters ? 16 : 0,
      comparableCostRuns: hasChapters ? 8 : 0,
    },
    provenance: { queryMode: 'ON_DEMAND', cacheMode: 'NO_CACHE', sourceRevision: record.bundle.project.revision, bounded: true, fullManuscriptScan: false, factorSources: {} },
  })
}

function historyEntries(record: DemoProjectRecord): HistoryEntry[] {
  const fromVersions: HistoryEntry[] = record.bundle.versions.map((v: VersionProjection) => ({
    id:`hist-${v.id}`, kind:'VERSION', title:`章节版本 ${v.label}`, status:v.current ? 'applied' : 'approved', createdAt:v.createdAt,
    summary:v.reason, impact:'仅影响该章节的正文实现；历史版本保持不可变。', scope:`章节 ${v.chapterId}`, receipt:v.current ? record.bundle.project.latestReceiptId : undefined
  }))
  if (record.bundle.project.id !== 'proj-moheng-demo') return fromVersions
  return [
    { id:'chg-001', kind:'CHANGE_REQUEST', title:'增强第三章主角主动性', status:'impact_ready', createdAt:'2026-08-23 23:20', summary:'保持身份信息不变，调整主角在雨夜来客场景中的主动试探与反击。', impact:'预计只影响第 3 章与开篇评估，不改变已经确认的正式事实。', scope:'第 3 章 / Opening', receipt:undefined },
    { id:'retcon-001', kind:'RETCON', title:'示例：调整玄机子掌握真名的时间点', status:'draft', createdAt:'2026-08-23 22:52', summary:'这是尚未应用的事实修订方案示例，重大正式事实不能普通保存覆盖。', impact:'预计影响师徒关系、断剑证据与第一卷后段伏笔。', scope:'正式事实 / 第一卷' },
    ...fromVersions
  ]
}

/**
 * In-memory UI demonstration adapter only. It deliberately exposes the same scoped query boundary
 * as the production adapter, but never acts as durable authority.
 */
export class BrowserDemoPort implements FrontendPort {
  private globalSettings: SettingsProjection = clone(demoBundle.settings)
  private records = new Map<string, DemoProjectRecord>(demoProjectRecords.map(record => [record.bundle.project.id, clone(record)]))
  private receipts = new Map<string, CommandReceipt>()
  private repairPlans = new Map<string, AssistantRepairPlan>()

  private record(projectId: string) {
    const record = this.records.get(projectId)
    if (!record) throw new Error('项目不存在，可能已经被删除。')
    record.lastOpenedAt = nowLabel()
    return record
  }

  async queryProjectLibrary(): Promise<ProjectLibraryProjection> {
    await wait(45)
    const projects = [...this.records.values()].map(libraryItem).sort((a, b) => b.lastOpenedAt.localeCompare(a.lastOpenedAt))
    return clone({
      projects,
      totals: {
        all: projects.length,
        active: projects.filter(item => item.lifecycle === 'ACTIVE').length,
        archived: projects.filter(item => item.lifecycle === 'ARCHIVED').length,
        producing: projects.filter(item => item.lifecycle === 'ACTIVE' && item.runState === 'ACTIVE').length,
        waitingDecision: projects.filter(item => item.lifecycle === 'ACTIVE' && item.pendingDecisions > 0).length,
        completed: projects.filter(item => item.lifecycle === 'ACTIVE' && item.phase === 'COMPLETED').length,
        totalCost: projects.reduce((sum, item) => sum + item.totalCost, 0)
      }
    })
  }

  async queryProjectOverview(request: ProjectQueryRequest): Promise<ProjectOverviewProjection> {
    await wait(45)
    const record = this.record(request.projectId)
    const volumes = deriveVolumes(record)
    const recentChapters = record.bundle.chapters.filter(ch => ch.status === 'official').slice(-4).reverse().map(ch => chapterListItem(request.projectId, ch))
    const pendingDecisionCount = record.bundle.decisions.filter(item => item.status === 'pending').length
    return clone({
      project: record.bundle.project,
      pendingDecisionCount,
      recentChapters,
      recentArtifacts: record.bundle.artifacts.slice(0, 5),
      currentVolume: volumes.find(v => !['CLOSED'].includes(v.status)) ?? volumes.at(-1),
      healthSummary: healthIssues(record).some(i => i.severity === 'risk')
        ? { level:'risk', label:'有高影响项待处理', note:'建议在继续大规模生产前查看长篇健康。' }
        : healthIssues(record).some(i => i.severity === 'attention')
          ? { level:'attention', label:'总体稳定，有少量关注项', note:'当前没有硬阻断，但存在需要规划层处理的长期风险。' }
          : { level:'healthy', label:'长期状态稳定', note:'当前未发现需要立即处理的长期风险。' }
    })
  }

  async queryCommandReceipt(request: { projectId: string; idempotencyKey: string }): Promise<CommandReceipt | null> {
    const receipt = [...this.receipts.values()].find(item =>
      item.projectId === request.projectId && item.idempotencyKey === request.idempotencyKey,
    )
    return receipt ? clone(receipt) : null
  }

  async queryMarketStrategy(request: ProjectQueryRequest): Promise<MarketStrategyProjection> {
    await wait(45)
    const record = this.record(request.projectId)
    return clone({
      projectId: request.projectId,
      status: 'DEMO_ONLY',
      sourceStatus: 'DEMO_ONLY',
      policyStatus: 'DEMO_ONLY',
      targetPlatform: record.bundle.project.platform,
      strategyTitle: '悬疑身份线优先 · 保持成长回报',
      readerPromise: record.bundle.pitches.find(p => p.recommended)?.promise ?? '等待确认故事方向后编译市场策略。',
      platformPolicyVersion: 'FQ-2026.08',
      snapshotCollectedAt: '2026-08-22', confidence: 86, lastPulseAt: '2026-08-22 09:10', nextReview: '下一卷规划前',
      snapshotCollectedAtEpochMs: Date.parse('2026-08-22T09:10:00Z'),
      opportunities: record.bundle.market,
      selectedOpportunityId: null,
      source: { sourceId:'browser-demo', sourceUrl:'demo://market', digest:'demo', observedAtEpochMs:Date.parse('2026-08-22T09:10:00Z'), sampleCount:record.bundle.market.length, metricsBasis:'DEMO_ONLY' },
      sourceDigest: 'demo',
      policyReferences: [],
      sourceAttempt: { observedAt:'2026-08-22T09:10:00Z', errorCode:null },
      signals: [
        { label:'题材需求', value:'较强', trend:'up', note:'悬疑元素在跨题材内容中的互动信号继续上升。' },
        { label:'同质化压力', value:'中等', trend:'flat', note:'宗门成长供给高，身份谜局提供差异空间。' },
        { label:'长篇承载力', value:'高', trend:'flat', note:'卷级谜局与成长线适合多卷推进。' }
      ],
      guardrails:['市场只决定约束与机会，不复制具体作品情节。','低置信度证据不得自动改写作品核心方向。','卷间 MarketPulse 只能在授权范围内调整节奏与包装。']
    })
  }

  async queryStoryDirections(request: ProjectQueryRequest): Promise<StoryDirectionProjection> {
    await wait(45)
    const record = this.record(request.projectId)
    return clone({
      pitches: record.bundle.pitches,
      selectedPitchId: record.bundle.project.phase === 'PITCHING' ? undefined : (record.bundle.pitches.find(p => p.recommended)?.id ?? record.bundle.pitches[0]?.id),
      strategy: {
        storyPromise: record.bundle.pitches.find(p => p.recommended)?.promise ?? '等待选择立项方向。',
        protagonistDirection: '主角必须主动追索真实身份，不能被动接受终局真相。',
        endingBoundary: '终局必须让“名字与真实经历”的权力冲突得到明确解决。',
        lengthBudget: '120–180 万字', currentBookPlanVersion:'全书战略 v1', currentMainContractVersion:'全书约束 v1'
      }
    })
  }

  async queryCraftSetup(request: ProjectQueryRequest): Promise<CraftSetupProjection> {
    await wait(35)
    this.record(request.projectId)
    // The browser demo has no model: it shows an empty craft setup.
    return { storyBible: { candidates: [], confirmed: null }, styleCard: { candidates: [], confirmed: null }, sample: null, archetypes: [] }
  }

  async queryOwnerCorrections(request: ProjectQueryRequest): Promise<{ items: OwnerCorrection[] }> {
    await wait(35)
    this.record(request.projectId)
    // The browser demo keeps no corrections.
    return { items: [] }
  }

  async queryMemoryView(request: ProjectQueryRequest): Promise<WorkMemoryView> {
    await wait(35)
    this.record(request.projectId)
    const memories = [
      { chapter: 1, subject: '沈砚', kind: 'HABIT', memoryType: 'DETAIL', detail: '把工牌带子绕在手指上', established: true },
      { chapter: 2, subject: '沈砚', kind: 'HABIT', memoryType: 'DETAIL', detail: '紧张时会摸工牌带子', established: true },
      { chapter: 3, subject: '旧码头', kind: 'PLACE', memoryType: 'DETAIL', detail: '仓库铁门生锈发响', established: false },
    ]
    return {
      memories,
      worn: ['沈砚：反复摩挲工牌'],
      corrections: [],
      events: [{ chapterNo: 3, eventType: 'DISCOVERY', subject: '沈砚', outcome: '在旧码头找到失物簿' }],
      counts: { memories: memories.length, established: 2, staging: 1, worn: 1, events: 1 },
    }
  }

  async queryStorySetup(request: ProjectQueryRequest): Promise<StorySetupProjection> {
    await wait(35)
    const record = this.record(request.projectId)
    const selected = record.bundle.project.phase === 'PITCHING' ? null : (record.bundle.pitches.find(p => p.recommended)?.id ?? record.bundle.pitches[0]?.id ?? null)
    return clone({
      projectId: request.projectId,
      status: selected ? (record.bundle.project.phase === 'OPENING_PRODUCTION' ? 'SETUP_SAVED' : 'SELECTED') : 'NOT_SELECTED',
      selectedPitchId: selected,
      selectedPitchIds: selected ? [selected] : [],
      storyCore: selected ? { protagonist: '等待你确认的主角', desire: '等待你确认的核心欲望', mechanism: '等待你确认的核心机制', conflict: '等待你确认的核心冲突', readerPromise: '等待你确认的读者承诺' } : null,
      openingReady: record.bundle.project.phase === 'OPENING_PRODUCTION',
    })
  }

  async queryOpeningReady(request: ProjectQueryRequest): Promise<OpeningReadyProjection> {
    await wait(35)
    const ready = this.record(request.projectId).bundle.project.phase === 'OPENING_PRODUCTION'
    return clone({
      projectId: request.projectId,
      ready,
      firstChapterPlan: ready ? { artifactId: 'demo-chapter-plan', version: 1, payloadHash: 'd'.repeat(64), owner: 'B07::PlanningOwner' } : null,
      firstChapter: ready ? { bookId: 'demo-book', volumeId: 'demo-volume', chapterId: 'demo-chapter' } : null,
      firstChapterGoal: '让主角面对一个必须主动回应的异常',
      firstThreeChapterPromise: '兑现一次局部回报并留下更深的问题',
      forbiddenReveals: ['前三章不揭开机制来源'],
      readerDesire: '看见主角如何用自己的选择承担代价。',
    })
  }

  async queryBackups(request: ProjectQueryRequest): Promise<{ projectId: string; backups: BackupEntry[] }> {
    await wait(10)
    return { projectId: request.projectId, backups: [] }
  }

  async draftSetupChange(_request: ProjectQueryRequest & { question: string; targetType?: SetupDraftTarget; requestedAt?: string }): Promise<SetupChangeDraftResult> {
    await wait(10)
    // The demo has no model: the words are proposed as they are.
    return { draft: null, reason: 'DEMO_NO_MODEL' }
  }

  async classifyAssistantIntent(request: ProjectQueryRequest & { question: string; entry: 'DIAGNOSE' | 'CHANGE' | 'REPAIR' }): Promise<AssistantIntentResolution> {
    await wait(10)
    // The demo has no model: keyword routing only.
    const intent = request.entry === 'CHANGE'
      ? (/以后|记住|别再|不要再|从不|永远不/.test(request.question) ? 'REMEMBER' : /事实|改成|原来|没有死|其实/.test(request.question) ? 'RETCON' : 'CHANGE')
      : request.entry === 'REPAIR' ? (/搜索|索引/.test(request.question) ? 'REBUILD_FTS' : 'NO_ACTION')
      : (/知道/.test(request.question) ? 'KNOWLEDGE' : 'PROJECT_OVERVIEW')
    return { intent, source: 'KEYWORD', subjects: [], attribute: null, modelRunId: null, fallbackReason: 'DEMO_NO_MODEL' }
  }

  async queryAssistantRepairPlan(request: ProjectQueryRequest & { question: string }): Promise<AssistantRepairPlan> {
    await wait(30)
    const revision = this.record(request.projectId).bundle.project.revision
    const executable = /修复|重新整理|重建/.test(request.question)
    const findingRef = `demo-finding:${request.projectId}:${revision}`
    const plan: AssistantRepairPlan = {
      action: executable ? 'EXECUTABLE' : 'PROPOSAL_ONLY',
      repairPlanId: `demo-repair-${revision}`,
      projectId: request.projectId,
      basedOnProjectRevision: revision,
      diagnosis: { claim: executable ? '当前作品展示需要重新整理。' : '这项请求会改变已经确认的作品事实，需要先建立正式提案。', supportStatus: 'SUPPORTED' },
      findingRefs: [findingRef],
      targetAuthorityOwner: 'B04::ProjectionOwner',
      proposedOperations: [{ operation: 'rebuild_projection', target: '项目展示', params: {}, postconditions: {} }],
      affectedArtifacts: ['项目展示'],
      affectedScopes: ['当前作品'],
      riskLevel: 'LOW',
      requiresBackup: false,
      expectedPostconditions: [{ kind: 'projection_current', expected: true }],
      operationDigest: 'e'.repeat(64),
      createdAt: new Date().toISOString(),
    }
    if (executable) this.repairPlans.set(findingRef, clone(plan))
    return plan
  }

  async queryProductionCenter(request: ProjectQueryRequest): Promise<ProductionCenterProjection> {
    await wait(45)
    const record = this.record(request.projectId)
    return clone({
      timeline: record.bundle.timeline,
      tasks: record.bundle.tasks,
      artifacts: page(record.bundle.artifacts, request, 12),
      signing: record.bundle.signing,
      activeWork: { label: record.bundle.tasks.find(t => t.status === 'active')?.title ?? '当前没有运行中的制作步骤', detail: record.bundle.tasks.find(t => t.status === 'active')?.description ?? '可以从当前阶段继续。', chapterNumber: record.bundle.project.committedChapters + 1, progress: record.bundle.tasks.find(t => t.status === 'active')?.progress },
      costSummary: { currentVolume: Math.min(record.bundle.project.totalCost, 48.2), projectTotal: record.bundle.project.totalCost, budgetRemaining: record.bundle.settings.monthlyBudget == null ? null : Math.max(0, record.bundle.settings.monthlyBudget - record.bundle.project.totalCost) }
    })
  }

  async queryVolumeList(request: ProjectQueryRequest): Promise<PageResult<VolumeSummary>> {
    await wait(45)
    return page(deriveVolumes(this.record(request.projectId)), request, 20)
  }

  async queryVolumeDetail(request: ProjectQueryRequest & { volumeId: string }): Promise<VolumeDetailProjection> {
    await wait(45)
    const record = this.record(request.projectId)
    const volume = deriveVolumes(record).find(v => v.id === request.volumeId)
    if (!volume) throw new Error('卷不存在。')
    const chapters = record.bundle.chapters.map(ch => chapterListItem(request.projectId, ch)).filter(ch => ch.volumeId === request.volumeId)
    return clone({
      volume,
      planVersion:'VolumePlan v1', contractVersion:'VolumeContract v1', stateLedgerVersion:'PlanningStateLedger v1',
      arcs:[
        { id:'arc-1', title:'入局', chapterRange:`${volume.chapterStart}–${Math.min(volume.chapterStart + 7, volume.chapterEnd)} 章`, status: volume.progress > 0.22 ? 'done' : 'active', goal:'建立本卷主要问题与人物站位。' },
        { id:'arc-2', title:'真假证据', chapterRange:`${Math.min(volume.chapterStart + 8, volume.chapterEnd)}–${Math.min(volume.chapterStart + 22, volume.chapterEnd)} 章`, status: volume.progress > 0.55 ? 'active' : 'waiting', goal:'让局部线索互相冲突并产生一次中段回报。' },
        { id:'arc-3', title:'卷终回收', chapterRange:`${Math.min(volume.chapterStart + 23, volume.chapterEnd)}–${volume.chapterEnd} 章`, status: volume.status === 'CLOSED' ? 'done' : 'waiting', goal:'完成本卷主问题，并形成下一卷可消费的退出状态。' }
      ],
      chapters: page(chapters, request, 30),
      openObligations: volume.status === 'CLOSED' ? 0 : 7,
      overdueForeshadows: volume.status === 'CLOSED' ? 0 : 1,
      exitEligibility: volume.status === 'CLOSED' ? { ready:true, blockers:[] } : { ready:false, blockers:['本卷主线尚未完成','仍有 1 个关键伏笔未到回收条件','Volume Gate 尚未运行'] },
      nextVolumeEligibility: volume.status === 'CLOSED' ? '已解锁下一卷规划' : '本卷关闭并提交 VolumeExitState 后解锁'
    })
  }

  async queryDecisions(request: ProjectQueryRequest & { status?: 'pending' | 'resolved' | 'all' }): Promise<PageResult<DecisionItem>> {
    await wait(35)
    const items = this.record(request.projectId).bundle.decisions.filter(d => !request.status || request.status === 'all' || d.status === request.status)
    return page(items, request, 40)
  }

  async queryReaderVolumes(request: ProjectQueryRequest): Promise<PageResult<VolumeSummary>> {
    return this.queryVolumeList(request)
  }

  async queryChapterList(request: ProjectQueryRequest & { volumeId: string }): Promise<PageResult<ChapterListItem>> {
    await wait(35)
    const record = this.record(request.projectId)
    const items = record.bundle.chapters.map(ch => chapterListItem(request.projectId, ch)).filter(ch => ch.volumeId === request.volumeId)
    return page(items, request, 30)
  }

  async queryChapterFinal(request: ProjectQueryRequest & { chapterId: string }): Promise<ChapterProjection> {
    await wait(35)
    const record = this.record(request.projectId)
    const chapter = record.bundle.chapters.find(ch => ch.id === request.chapterId)
    if (!chapter) throw new Error('章节不存在。')
    return clone({ ...chapter, volumeId: chapterVolumeId(request.projectId, chapter.number) })
  }

  async queryChapterVersions(request: ProjectQueryRequest & { chapterId: string }): Promise<PageResult<VersionProjection>> {
    await wait(30)
    const items = this.record(request.projectId).bundle.versions.filter(v => v.chapterId === request.chapterId)
    return page(items, request, 20)
  }

  async queryChapterVersion(request: ProjectQueryRequest & { chapterId: string; versionId: string }): Promise<ChapterVersionDetail> {
    await wait(25)
    const record = this.record(request.projectId)
    const chapter = record.bundle.chapters.find(ch => ch.id === request.chapterId)
    if (!chapter) throw new Error('章节不存在。')
    const versions = record.bundle.versions.filter(v => v.chapterId === request.chapterId)
    const index = versions.findIndex(v => v.id === request.versionId)
    if (index < 0) throw new Error('这一版不存在。')
    const version = versions[index]
    const previous = index > 0 ? versions[index - 1] : null
    const body = chapter.content.join('\n\n')
    return clone({
      id: version.id,
      chapterId: chapter.id,
      chapterNumber: chapter.number,
      chapterTitle: chapter.title,
      label: version.label,
      version: index + 1,
      reason: version.reason,
      createdAt: version.createdAt,
      body,
      wordCount: body.replace(/\s/g, '').length,
      current: version.current,
      previous: previous ? { id: previous.id, label: previous.label, version: index, reason: previous.reason, body: previous.excerpt } : null
    })
  }

  async exportChapterVersion(): Promise<ChapterVersionExport> {
    throw new Error('EXPORT_UNAVAILABLE_IN_BROWSER_DEMO')
  }

  async queryExportCapability(): Promise<ExportCapabilityProjection> {
    return { available: false, reason: 'DEMO_ONLY', supportedFormats: [], currentFinalChapterCount: 0 }
  }

  async createExport(): Promise<ExportReceiptProjection> {
    throw new Error('EXPORT_UNAVAILABLE_IN_BROWSER_DEMO')
  }

  async queryExportDirectory() {
    return { defaultDirectory: '', source: 'SYSTEM_DEFAULT' as const }
  }

  async setExportDirectory(): Promise<{ defaultDirectory: string; source: 'SAVED' }> {
    throw new Error('EXPORT_UNAVAILABLE_IN_BROWSER_DEMO')
  }

  async pickExportDirectory() {
    return { cancelled: true, directory: null }
  }

  async queryExportReceipt(): Promise<ExportQueryProjection> {
    throw new Error('EXPORT_RECEIPT_NOT_FOUND')
  }

  async queryLatestExportReceipt(): Promise<ExportQueryProjection> {
    return { status: 'NONE' }
  }

  async queryCanon(request: ProjectQueryRequest) {
    await wait(40)
    const canon = this.record(request.projectId).bundle.canon
    return clone({
      characters: page(canon.characters, request, 60),
      relations: page(canon.relations, request, 80),
      timeline: page(canon.timeline, request, 80),
      foreshadows: page(canon.foreshadows, request, 80),
      knowledge: page(canon.knowledge, request, 80)
    })
  }

  async queryRetconContext(request: ProjectQueryRequest & { query?: string }): Promise<RetconContextProjection> {
    await wait(35)
    const record = this.record(request.projectId)
    const fact = record.bundle.canon.characters[0]
    return clone({
      facts: fact ? [{ factId: `fact:${fact.id}`, label: `当前作品：${fact.name}的正式状态`, current: true, predicate: '正式状态', source: '当前作品记录' }] : [],
      evidence: fact ? [{ artifactId: 'artifact:demo:evidence', version: 1, payloadHash: 'e'.repeat(64), label: '当前作品的已核验依据', kind: 'ReviewReport', supportsFactId: `fact:${fact.id}`, relationship: 'FACT_SOURCE', sourceArtifactId: 'artifact:demo:evidence', sourceVersion: 1 }] : []
    })
  }

  async queryDependencySummaryBootstrap(request: ProjectQueryRequest): Promise<DependencySummaryBootstrapProjection> {
    await wait(25)
    return { projectId: request.projectId, summary: { summaryStatus: 'READY', totalEdges: 0, mutationEpoch: 0, computedEpoch: 0 }, job: null, owner: 'B12::ChangeRetconOwner' }
  }

  async queryBookHealth(request: ProjectQueryRequest): Promise<BookHealthProjection> {
    await wait(45)
    const record = this.record(request.projectId)
    const projection = demoHealthProjection(record)
    return clone({
      ...projection,
      issues: page(projection.issues.items, request, 30),
    })
  }

  async queryBookHealthFactorSources(request: ProjectQueryRequest & { factorCode: string }) {
    await wait(25)
    const projection = demoHealthProjection(this.record(request.projectId))
    const factor = projection.factors.find(candidate => candidate.factorCode === request.factorCode)
    const sourcePage = page(factor?.sourceRefs ?? [], request, 50)
    return {
      items: sourcePage.items,
      total: sourcePage.total,
      truncated: sourcePage.nextCursor !== null,
      nextCursor: sourcePage.nextCursor,
    }
  }

  async queryHistory(request: ProjectQueryRequest & { kind?: 'all' | 'VERSION' | 'CHANGE_REQUEST' | 'RETCON' | 'AUTOPILOT' }): Promise<HistoryProjection> {
    await wait(40)
    const all = historyEntries(this.record(request.projectId))
    const filtered = !request.kind || request.kind === 'all' ? all : all.filter(e => e.kind === request.kind)
    return clone({
      entries: page(filtered, request, 30),
      stats:{ versions:all.filter(e=>e.kind==='VERSION').length, changes:all.filter(e=>e.kind==='CHANGE_REQUEST').length, retcons:all.filter(e=>e.kind==='RETCON').length, pending:all.filter(e=>['draft','impact_ready'].includes(e.status)).length, autopilot:all.filter(e=>e.kind==='AUTOPILOT').length }
    })
  }

  async queryAutopilotStatus(request: ProjectQueryRequest): Promise<AutopilotStatusProjection> {
    await wait(30)
    const record = this.record(request.projectId)
    const project = record.bundle.project
    const pending = record.bundle.decisions
      .filter(item => item.status === 'pending' && item.decisionType !== 'AUDIT_REMINDER')
      .map(item => ({ id:item.id, title:item.title, summary:item.summary, decisionType:item.decisionType, status:item.status }))
    const mode = (record.bundle.settings.mode ?? project.mode ?? 'DIRECTOR').toUpperCase()
    return clone({
      projectId: request.projectId,
      mode,
      runState: project.runState,
      phase: project.phase,
      signingStatus: project.signingStatus,
      committedChapters: project.committedChapters,
      nextChapter: null,
      productionStage: null,
      waiting: project.runState === 'ACTIVE',
      canResume: mode === 'AUTO' && !['PAUSED', 'CANCELLED'].includes(project.runState),
      pendingDecisions: pending,
      requiresAuthor: pending.length > 0,
      actions: [],
      lastFailure: null,
    })
  }

  async exportSubmissionBatch(request: { requestId: string; projectIds: string[]; outputDir: string }): Promise<SubmissionBatchReport> {
    const items: SubmissionBatchReport['items'] = request.projectIds.map(projectId => {
      const record = this.record(projectId)
      const title = record.bundle.project.title || '未命名作品'
      const words = record.bundle.chapters.reduce((total, chapter) => total + (chapter.wordCount || 0), 0)
      const chapters = record.bundle.chapters.length
      if (!chapters) {
        return { projectId, title, status: 'FAILED', reason: '导出未完成：作品还没有正式提交的章节。' }
      }
      const fileName = `墨衡-${title}.txt`
      const finalPath = `${request.outputDir}/${fileName}`
      return {
        projectId,
        title,
        status: 'EXPORTED',
        export: {
          schema: 'export-receipt.r1',
          status: 'COMPLETED',
          receiptId: `demo-${request.requestId}-${projectId}`,
          requestId: request.requestId,
          projectId,
          format: 'TXT',
          fileName,
          finalPath,
          createdAtEpochMs: Date.now(),
          elapsedMs: 1,
          sourceProjectRevision: 1,
          chapters: [],
          sourceCharacterCount: words,
          outputCharacterCount: words,
          outputByteCount: words,
          sha256: 'demo',
          maxChunkCharacters: 120000,
          maxWorkingBufferBytes: 1024,
        },
        submission: {
          available: true,
          committedChapters: chapters,
          committedWords: words,
          exportedChapters: chapters,
          exportedWords: words,
          chaptersMatch: true,
          wordsMatch: true,
          consistent: true,
          platforms: [{
            platformId: 'mainstream',
            displayName: '主流平台（演示）',
            mainstream: true,
            minimumWords: 20000,
            checklistWords: words,
            exportedWords: words,
            exportedChapters: chapters,
            missingWords: Math.max(0, 20000 - words),
            meetsWordGate: words >= 20000,
            meetsChapterGate: chapters >= 3,
            checklistReady: true,
            wordsMatch: true,
            chaptersMatch: true,
            consistent: true,
            readyForSubmission: words >= 20000 && chapters >= 3,
          }],
          note: '导出章节数与字数和投稿清单一致。',
        },
      }
    })
    const exportedCount = items.filter(item => item.status === 'EXPORTED').length
    const failedCount = items.length - exportedCount
    return {
      schema: 'submission-batch.r1',
      source: 'EXISTING_EXPORT_AND_SUBMISSION_PROJECTIONS',
      requestId: request.requestId,
      requestedAt: new Date().toISOString(),
      outputDir: request.outputDir,
      status: failedCount === 0 ? 'COMPLETED' : exportedCount > 0 ? 'PARTIAL' : 'FAILED',
      items,
      exportedCount,
      failedCount,
      manifestPath: `${request.outputDir}/submission-batch.json`,
      manifestSha256: 'demo',
    }
  }

  async runAutopilotQueue(request: AutopilotQueueRequest): Promise<AutopilotQueueReport> {
    const ordered = request.items.slice().sort((a, b) => (b.priority ?? 0) - (a.priority ?? 0))
    const paused = new Set(request.pausedProjectIds ?? [])
    const cancelled = new Set(request.cancelledProjectIds ?? [])
    const maxProjects = Math.max(1, Math.min(20, request.maxProjects ?? 4))
    const items: AutopilotQueueReport['items'] = []
    let executed = 0
    for (const item of ordered) {
      const base = { projectId: item.projectId, title: this.record(item.projectId).bundle.project.title, priority: item.priority ?? 0 }
      if (cancelled.has(item.projectId)) {
        items.push({ ...base, status: 'CANCELLED', executed: false, continue: false, reason: '作者已取消这部作品的队列项。' })
        continue
      }
      if (paused.has(item.projectId)) {
        items.push({ ...base, status: 'PAUSED', executed: false, continue: false, reason: '作者已暂停这部作品的队列项。' })
        continue
      }
      const project = this.record(item.projectId).bundle.project
      if ((project.mode ?? 'DIRECTOR').toUpperCase() !== 'AUTO') {
        items.push({ ...base, status: 'SKIPPED', executed: false, continue: false, reason: '导演模式不会自动推进，请切换到全自动模式。' })
        continue
      }
      if (executed >= maxProjects) {
        items.push({ ...base, status: 'DEFERRED', executed: false, continue: true, reason: '本轮队列名额已满，下一轮继续推进这部作品。' })
        continue
      }
      executed += 1
      try {
        const report = await this.runAutopilot({
          projectId: item.projectId,
          maxSteps: 1,
          requestedAt: request.requestedAt,
          ...(item.targetChapters != null ? { targetChapters: item.targetChapters } : {}),
          ...(item.autoHandoff != null ? { autoHandoff: item.autoHandoff } : {}),
          ...(item.maxChapterAttempts != null ? { maxChapterAttempts: item.maxChapterAttempts } : {}),
        })
        items.push({
          ...base,
          status: report.status,
          executed: true,
          continue: report.status === 'STEP_LIMIT',
          reason: report.reason || '自动推进已返回结果。',
          failureClass: report.failureClass ?? null,
        })
      } catch {
        items.push({ ...base, status: 'FAILED', executed: true, continue: false, reason: '这一步未能完成，队列已跳过这部作品并继续下一部。' })
      }
    }
    return {
      schema: 'autopilot-queue.r1',
      source: 'EXISTING_PROJECTIONS',
      requestedAt: request.requestedAt ?? new Date().toISOString(),
      items,
      hasMore: items.some(item => item.continue),
      executed,
    }
  }

  async runAutopilot(request: AutopilotRunInput): Promise<AutopilotRunReport> {
    await wait(40)
    if (!request.projectId) throw new Error('演示模式不执行新建作品自动创作，请在正式桌面端使用。')
    const record = this.record(request.projectId)
    const project = record.bundle.project
    const mode = (record.bundle.settings.mode ?? project.mode ?? 'DIRECTOR').toUpperCase()
    if (mode !== 'AUTO') {
      return clone({ projectId:request.projectId, status:'STOPPED' as const, failureClass:'AUTHOR_DECISION_REQUIRED', reason:'当前作品是全导演模式，切换到全自动后才能开始自动创作。', stepsExecuted:1, actions:[] })
    }
    const pending = record.bundle.decisions.filter(item => item.status === 'pending' && item.decisionType !== 'AUDIT_REMINDER')
    if (pending.length > 0) {
      return clone({ projectId:request.projectId, status:'STOPPED' as const, failureClass:'AUTHOR_DECISION_REQUIRED', reason:`还有 ${pending.length} 项决定需要你确认，处理后再继续自动创作。`, stepsExecuted:1, actions:[] })
    }
    return clone({ projectId:request.projectId, status:'STOPPED' as const, failureClass:'AUTHOR_DECISION_REQUIRED', reason:'浏览器演示模式不会调用真实模型；自动创作请在正式桌面端运行。', stepsExecuted:1, actions:[] })
  }

  async queryWorkRunReport(request: ProjectQueryRequest): Promise<WorkRunReport> {
    await wait(25)
    const project = this.record(request.projectId).bundle.project
    const chapters: WorkRunReport['chapters'] = []
    return clone({
      schema: 'work-run-report.r1',
      source: 'LOCAL_READ_ONLY_PROJECTION',
      projectId: request.projectId,
      summary: {
        committedChapters: project.committedChapters,
        committedWords: 0,
        receiptChapters: 0, firstPassChapters: 0, firstPassRate: 0, actualCostCents: 0,
        calls: 0, failedCalls: 0, qualityAverage: null, reviewChapters: 0,
        humanityAverage: null, humanityNoncompliantChapters: 0, humanityRewriteChapters: 0,
        failureClasses: {}, selfHealActionCount: 0, pendingDecisionCount: 0, pendingChangeRequestCount: 0,
      },
      chapters,
      qualityTrend: [],
      autopilot: { actions: [], selfHealActions: [], failures: [], stops: [] },
      manualInterventions: { pendingDecisions: [], pendingDecisionCount: 0, changeRequestTotal: 0, pendingChangeRequestCount: 0 },
    })
  }

  async exportWorkRunReport(request: { projectId: string; outputDir?: string }): Promise<WorkRunReportExport> {
    await wait(20)
    return clone({
      fileName: 'work-run-report.json',
      finalPath: '演示模式不写出文件',
      schema: 'work-run-report.r1',
      projectId: request.projectId,
    })
  }

  async queryChangeRequest(request: ProjectQueryRequest & { changeRequestId: string }): Promise<Record<string, unknown>> {
    await wait(40)
    const entry = historyEntries(this.record(request.projectId)).find(item => item.id === request.changeRequestId)
    if (!entry) throw new Error('变更记录不存在。')
    return clone({ changeRequestId: entry.id, summary: entry.summary, status: entry.status, impact: { scopeClass: entry.scope, items: [], bounded: true, paged: true } })
  }

  async queryProjectSettings(request: ProjectQueryRequest): Promise<SettingsProjection> {
    await wait(30)
    return clone(this.record(request.projectId).bundle.settings)
  }

  async searchFulltext(request: ProjectQueryRequest & { text: string }): Promise<PageResult<SearchHit>> {
    await wait(40)
    const q = request.text.trim().toLowerCase()
    if (!q) return { items:[], nextCursor:null, total:0 }
    const record = this.record(request.projectId)
    const hits: SearchHit[] = []
    for (const chapter of record.bundle.chapters) {
      const hay = `${chapter.title}\n${chapter.content.join('\n')}`.toLowerCase()
      if (!hay.includes(q)) continue
      const paragraph = chapter.content.find(p => p.toLowerCase().includes(q)) ?? chapter.content[0] ?? ''
      hits.push({ id:`hit-${chapter.id}`, chapterId:chapter.id, chapterNumber:chapter.number, volumeId:chapterVolumeId(request.projectId, chapter.number), title:chapter.title, excerpt:paragraph, matchedBy:'keyword' })
    }
    for (const character of record.bundle.canon.characters) {
      if (character.name.toLowerCase().includes(q) && !hits.some(h => h.chapterId === record.bundle.chapters[0]?.id)) {
        const ch = record.bundle.chapters[0]
        if (ch) hits.push({ id:`hit-alias-${character.id}`, chapterId:ch.id, chapterNumber:ch.number, volumeId:chapterVolumeId(request.projectId, ch.number), title:ch.title, excerpt:`人物索引命中：${character.name} · ${character.note}`, matchedBy:'alias' })
      }
    }
    return page(hits, request, 30)
  }

  async queryMarketOpportunities(): Promise<MarketDiscoveryProjection> {
    await wait(40)
    return clone({
      status:'DEMO_ONLY',
      source:{sourceId:'browser-demo',sourceUrl:'demo://market',digest:'demo',observedAtEpochMs:Date.parse('2026-08-22T09:10:00Z'),sampleCount:starterMarket.length,metricsBasis:'DEMO_ONLY'},
      policyStatus:'DEMO_ONLY',
      policySourceUrl:'demo://policy',
      policyDigest:'demo',
      policyObservedAtEpochMs:Date.parse('2026-08-22T09:10:00Z'),
      policyReferences:[],
      opportunities:starterMarket,
      limitations:['浏览器演示数据，不是正式市场来源或平台表现数据。']
    })
  }

  async queryGlobalSettings(): Promise<SettingsProjection> {
    await wait(30)
    return clone(this.globalSettings)
  }

  async queryContinuity(): Promise<never> { throw new Error('IPC_UNSUPPORTED:query_continuity') }
  async queryPendingWithdrawRequests(request: ProjectQueryRequest): Promise<PendingWithdrawRequestsProjection> { return { projectId: request.projectId, projectRevision: 0, items: [], truncated: false } }
  async queryPlanRoute(): Promise<never> { throw new Error('IPC_UNSUPPORTED:query_plan_route') }
  async queryVolumeLifecycle(_request: ProjectQueryRequest & { volumeId: string }): Promise<VolumeLifecycleProjection> { throw new Error('IPC_UNSUPPORTED:query_volume_lifecycle') }
  async queryCompletionStatus(_request: ProjectQueryRequest): Promise<CompletionStatusProjection> { return clone(completionDemo(completionEvidenceMode())) }
  async queryEndgameMappingOptions(_request: ProjectQueryRequest): Promise<EndgameMappingWorkflowProjection> { return clone({ mysteries:[{key:'mystery:demo',id:'mystery:demo',label:'身份谜团'}], reservations:[{key:'reservation:demo',id:'reservation:demo',label:'最终承诺'}], hardPayoffs:[{key:'payoff:demo',id:'P1',label:'关键回报'}], responsibilityCandidates:[{ref:'obligation:demo',label:'主角身份责任'}], fulfillmentCandidates:[{ref:'final:demo',label:'终章：选择与回应'}], reservationCandidates:{'reservation:demo':[{ref:'final:demo',label:'终章：选择与回应'}]}, hardPayoffCandidates:{'payoff:P1':[{ref:'final:demo',label:'终章：选择与回应'}]} }) }
  async queryEndgameAdvice(_request: ProjectQueryRequest): Promise<SoftCreativeAdviceProjection> { return clone({ softOnly:true, proposal:{summary:'可将最后的选择与前文承诺形成呼应。',suggestions:['先确认硬性条件，再比较不同收束方案。']}, projectRevision:1, sourceAvailable:true, runtimeCheckRequests:[], userAction:'demo' }) }
  async queryCompletionQuality(_request: ProjectQueryRequest): Promise<SoftCreativeAdviceProjection> { return clone({ softOnly:true, review:{summary:'回报层次仍可加强，但不改变当前正式结论。',suggestions:['检查人物选择与读者期待是否同时得到回应。']}, projectRevision:1, sourceAvailable:true, runtimeCheckRequests:[], userAction:'demo' }) }
  async supportSession(request: { projectId: string; question: string; mode?: 'INSPECT' | 'DIAGNOSE'; scope?: string }): Promise<SupportSessionProjection> {
    await wait(45)
    const supported = !request.question.includes('没有')
    return clone({
      plan: { status: 'READY', steps: [{ capabilityId: 'query_project_meta', status: 'DONE' }] },
      calls: [{ capabilityId: 'query_project_meta', result: supported ? { summary: '项目记录已查询' } : {} }],
      evidenceLedger: supported ? [{ sourceRefs: ['demo:project-record'], truncated: false }] : [],
      finding: { claim: supported ? '当前项目记录已完成查询。' : '现有记录不足以确认这件事。', supportStatus: supported ? 'SUPPORTED' : 'INSUFFICIENT', sourceRefs: supported ? ['demo:project-record'] : [] },
      receipt: { projectId: request.projectId, projectRevision: this.record(request.projectId).bundle.project.revision, checkpointRef: 'checkpoint:demo' },
    })
  }
  async supportCheckpointResume(request: { projectId: string; checkpointId: string }): Promise<SupportCheckpointProjection> {
    const record = this.record(request.projectId)
    return { checkpointId: request.checkpointId, projectId: request.projectId, projectRevision: record.bundle.project.revision, status: 'SAFE' }
  }

  async executeCommand(request: BrowserDemoCommandRequest, onStatus?: (status: CommandStatus, message: string) => void): Promise<CommandReceipt> {
    const commandId = request.commandId ?? `CMD-${Date.now()}-${Math.floor(Math.random() * 1000)}`
    const prior = this.receipts.get(commandId)
    if (prior) return clone(prior)
    const emit = (status: CommandStatus, message: string) => onStatus?.(status, message)

    emit('submitting', '正在提交指令…')
    await wait(55)
    emit('accepted', '指令已接收，正在进入处理队列…')
    await wait(65)
    emit('processing', '正在处理，并等待作品状态刷新…')
    await wait(90)

    let finalStatus: CommandReceipt['finalStatus'] = 'committed'
    let message = '操作已完成。'
    const receiptId = `RCP-${Date.now()}`
    let resultProjectId = request.projectId
    let result: Record<string, unknown> | undefined

    if (request.type === 'project_create_from_idea' || request.type === 'project_create_from_market') {
      const id = `proj-${Date.now().toString(36)}-${Math.floor(Math.random() * 999).toString(36)}`
      const bundle = newProjectBundle(request, id)
      this.records.set(id, { lifecycle:'ACTIVE', createdAt:nowLabel(), lastOpenedAt:nowLabel(), bundle })
      resultProjectId = id
      message = '新作品已经建立，三份故事方向已生成。'
    } else if (request.type === 'market_refresh') {
      message = '市场数据刷新任务已完成，推荐结果已重新投影。'
    } else if (request.type === 'global_settings_save') {
      if (request.payload?.settings) this.globalSettings = clone(request.payload.settings as unknown as SettingsProjection)
      message = '应用级设置已保存。各作品仍保留自己的项目预算与目标平台投影。'
    } else if (request.type === 'project_duplicate') {
      const source = request.projectId ? this.records.get(request.projectId) : undefined
      if (!source) { finalStatus='failed'; message='复制失败：原作品不存在。' }
      else {
        const id = `proj-copy-${Date.now().toString(36)}`
        const record = clone(source)
        record.bundle.project.id=id; record.bundle.project.title=`${source.bundle.project.title} · 副本`; record.bundle.project.runState='IDLE'; record.bundle.project.blockReason=null; record.bundle.project.revision=1; record.bundle.project.latestReceiptId=receiptId; record.bundle.project.updatedAt=nowLabel()
        record.lifecycle='ACTIVE'; record.createdAt=nowLabel(); record.lastOpenedAt=nowLabel(); this.records.set(id,record); resultProjectId=id
        message='作品副本已创建。副本默认处于未运行状态，不继承活动任务。'
      }
    } else if (request.type === 'project_archive' || request.type === 'project_restore' || request.type === 'project_delete' || request.type === 'project_rename') {
      const record = request.projectId ? this.records.get(request.projectId) : undefined
      if (!record) { finalStatus='failed'; message='操作失败：作品不存在。' }
      else if (request.expectedRevision != null && request.expectedRevision !== record.bundle.project.revision) { finalStatus='blocked'; message='作品状态已变化，请刷新后重试。' }
      else if (request.type === 'project_archive') {
        if (record.bundle.project.runState === 'ACTIVE') { finalStatus='blocked'; message='作品正在生产，请先暂停生产后再归档。' }
        else { record.lifecycle='ARCHIVED'; record.bundle.project.updatedAt=nowLabel(); message='作品已归档。正文、图谱、版本与生产回执均保留。' }
      } else if (request.type === 'project_restore') { record.lifecycle='ACTIVE'; record.bundle.project.updatedAt=nowLabel(); message='作品已从归档恢复。' }
      else if (request.type === 'project_delete') { this.records.delete(record.bundle.project.id); message='作品已删除。正式实现中必须同时执行项目级安全清理策略。' }
      else {
        const title=String(request.payload?.title ?? '').trim(); if(!title){finalStatus='failed';message='重命名失败。'} else {record.bundle.project.title=title;record.bundle.project.updatedAt=nowLabel();record.bundle.project.revision+=1;message='作品名称已更新。'}
      }
    } else {
      const record = request.projectId ? this.records.get(request.projectId) : undefined
      if (!record) { finalStatus='failed'; message='操作失败：没有找到目标作品。' }
      else if (request.expectedRevision != null && request.expectedRevision !== record.bundle.project.revision) { finalStatus='blocked'; message='作品状态已变化，请刷新当前工作区后重试。' }
      else {
        const bundle = record.bundle
        switch (request.type) {
          case 'production_start': bundle.project.runState='ACTIVE'; bundle.project.blockReason=null; message='制作任务已启动。'; break
          case 'production_pause': bundle.project.runState='PAUSED'; bundle.project.blockReason='USER_PAUSE'; message='制作已暂停，正式进度不受影响。'; break
          case 'production_resume': bundle.project.runState='ACTIVE'; bundle.project.blockReason=null; message='制作已恢复。'; break
          case 'production_cancel': bundle.project.runState='FAILED'; bundle.project.blockReason=null; message='本次生产已取消；正式提交内容保持不变。'; break
          case 'pitch_regenerate': bundle.project.phase='PITCHING'; bundle.project.runState='IDLE'; bundle.project.blockReason=null; message='三份故事方向已根据新约束重新生成。'; break
          case 'pitch_select': bundle.project.phase='STORY_BLUEPRINT'; bundle.project.runState='ACTIVE'; bundle.project.blockReason=null; bundle.project.progress=Math.max(bundle.project.progress,0.16); message='故事方向已确认，系统将继续建立书级战略。'; break
          case 'story_setup_save': bundle.project.phase='OPENING_CONTRACT'; bundle.project.runState='IDLE'; bundle.project.progress=Math.max(bundle.project.progress,0.28); message='故事核心已保存，等待你批准开篇准备。'; break
          case 'opening_ready': bundle.project.phase='OPENING_PRODUCTION'; bundle.project.runState='IDLE'; bundle.project.progress=Math.max(bundle.project.progress,0.36); message='开篇准备已完成，已生成第一章的最小规划。'; break
          case 'opening_start_creating': bundle.project.phase='OPENING_PRODUCTION'; bundle.project.runState='ACTIVE'; bundle.project.progress=Math.max(bundle.project.progress,0.4); message='已进入正式创作中心。'; break
          case 'book_plan_revise': bundle.project.phase='BOOK_PLANNING'; message='书级战略修订已进入影响分析。'; break
          case 'volume_close': message='卷关闭检查已提交；只有 Volume Gate 通过后才会生成 VolumeExitState。'; break
          case 'decision_submit': {
            const id=String(request.payload?.decisionId ?? ''); const target=bundle.decisions.find(item=>item.id===id); if(target) target.status='resolved'
            if(id==='dec-opening'){bundle.project.runState='ACTIVE';bundle.project.blockReason=null;bundle.tasks=bundle.tasks.map(task=>task.id==='task-review'?{...task,status:'done' as const,progress:1}:task.id==='task-repair'?{...task,status:'active' as const,progress:0.24}:task)}
            message='你的选择已记录，系统将按新的正式约束继续。'; break
          }
          case 'change_request_create': message='变更请求已创建，正在计算类型化影响范围；尚未改写正式状态。'; break
          case 'change_request_apply': message='已批准的变更请求已提交，受影响投影将按依赖规则刷新。'; break
          case 'retcon_plan_create': message='事实修订方案已建立；正式事实仍保持不变，等待影响确认。'; break
          case 'retcon_apply': message='Retcon 已按批准计划提交，并保留原正式历史与审计回执。'; break
          case 'backup_create': message='项目备份已创建并完成快速校验。'; break
          case 'integrity_check_run': message='完整性检查已完成，未发现作品数据断链。'; break
          case 'settings_save': if(request.payload?.settings) {
            const patch = request.payload.settings as Partial<SettingsProjection> & { mode?: string }
            const next = { ...bundle.settings, ...patch }
            if (patch.mode === 'AUTO' || patch.mode === 'DIRECTOR') {
              next.mode = patch.mode
              bundle.project.mode = patch.mode
            }
            bundle.settings = clone(next)
            message='项目设置已保存。'
          } break
          case 'repair_plan_create': {
            const findingRef = (request.payload?.findingRefs as string[] | undefined)?.[0]
            const plan = findingRef ? this.repairPlans.get(findingRef) : undefined
            if (plan) result = { repairPlan: clone(plan) }
            else { finalStatus='failed'; message='演示适配器没有匹配的诊断记录。'; break }
            message='修改方案已保存，等待你的明确授权。'; break
          }
          case 'repair_authorize': message='授权已记录，等待责任方执行并回传结果。'; break
          case 'repair_execute': message='修改已执行，并已重新核对结果。'; break
          case 'signing_retry': bundle.signing.status='IN_REVIEW';bundle.project.signingStatus='IN_REVIEW';bundle.signing.verdict='正在重新执行完整开篇评估。';bundle.project.runState='ACTIVE';bundle.project.blockReason=null;message='开篇评估已重新启动。';break
          case 'signing_demo_pass':
            bundle.signing={status:'PASS',score:87,verdict:'开篇评估通过：平台匹配、连续升级和原创差异均达到当前门槛，后续生产已解锁。',dimensions:(demoBundle.signing.dimensions ?? []).map((d,i)=>({...d,score:82+(i%7)*2,note:'演示评估已通过。'})),receipt:{id:'SIGN-RCP-0001',signedAt:nowLabel(),platformPolicyVersion:'FQ-2026.08',pitchVersion:'pitch-b@v1',constitutionVersion:'constitution@v3',namingVersion:'naming@v2',openingContractVersion:'opening@v2',chapterHashes:['sha256:ch1…','sha256:ch2…','sha256:ch3…'],reviewReportId:'SIGN-REPORT-001',receiptHash:'sha256:sign…a71'}}
            bundle.project.phase='POST_SIGNING_PLANNING';bundle.project.signingStatus='PASS';bundle.project.runState='ACTIVE';bundle.project.blockReason=null;message='开篇评估已通过，并生成正式签约回执。';break
          case 'signing_demo_revise': bundle.signing.status='REVISE';bundle.signing.score=74;bundle.signing.verdict='需要修订：第三章主角主动性未达到门槛。';bundle.project.phase='OPENING_PRODUCTION';bundle.project.signingStatus='REVISE';bundle.project.runState='BLOCKED';bundle.project.blockReason='SIGNING_REQUIRED';message='评估要求修订，第四章仍保持锁定。';break
          case 'signing_demo_reject': bundle.signing.status='REJECTED';bundle.signing.score=51;bundle.signing.verdict='未通过：核心故事承诺与目标平台不匹配。';bundle.project.signingStatus='REJECTED';bundle.project.runState='BLOCKED';bundle.project.blockReason='SIGNING_REQUIRED';message='评估未通过，需要重新调整故事方向。';break
          default: finalStatus='failed'; message='当前演示环境不支持这个操作，请在桌面端完成；未提交任何正式变更。'
        }
        if(finalStatus==='committed' && !['repair_plan_create', 'repair_authorize'].includes(request.type)){bundle.project.revision+=1;bundle.project.latestReceiptId=receiptId;bundle.project.updatedAt=nowLabel()}
      }
    }

    // Match the Rust contract: projectId is the command source; resultProjectId
    // is the produced/target project. Create has no source, so this demo follows
    // the current Rust shape and uses the created project for both fields.
    const sourceProjectId = request.projectId ?? resultProjectId
    const receipt: CommandReceipt = { commandId, projectId:sourceProjectId, resultProjectId, idempotencyKey: request.idempotencyKey, acceptedAt:new Date().toISOString(), finalStatus, message, receiptId, result }
    this.receipts.set(commandId, clone(receipt))
    emit(finalStatus,message)
    return receipt
  }

  async listProviderModels(_settings: SettingsProjection): Promise<ProviderModelList> {
    await wait(10)
    // The demo has no provider: the model names are typed.
    return { models: [], reason: 'DEMO_NO_PROVIDER' }
  }

  async testProvider(_settings: SettingsProjection, onStatus?: (status: CommandStatus, message: string) => void): Promise<CommandReceipt> {
    const commandId=`DIAG-${Date.now()}`
    onStatus?.('submitting','正在提交连接诊断…'); await wait(60); onStatus?.('processing','正在检查服务可达性与模型配置…'); await wait(80)
    const receipt: CommandReceipt={commandId,acceptedAt:new Date().toISOString(),finalStatus:'committed',message:'连接诊断完成：演示适配器返回可用。',receiptId:`RCP-${Date.now()}`}
    onStatus?.('committed',receipt.message); return receipt
  }
}

export const frontendPort = new BrowserDemoPort()
