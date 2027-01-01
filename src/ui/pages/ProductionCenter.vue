<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import PageHeader from '../components/PageHeader.vue'
import AutoPilotPanel from '../components/AutoPilotPanel.vue'
import MetricCard from '../components/MetricCard.vue'
import RuntimeBanner from '../components/RuntimeBanner.vue'
import NarrativeValidation from '../components/NarrativeValidation.vue'
import CommandFeedback from '../components/CommandFeedback.vue'
import ResumeConditionFields from '../components/ResumeConditionFields.vue'
import ChapterLengthPicker from '../components/ChapterLengthPicker.vue'
import { withChapterLengthRange, type ChapterLengthRange } from '../presentation/chapterLength'
import { chapterQuotaResetRequest, isChapterQuotaExhausted } from '../presentation/chapterQuota'
import { useProjectStore } from '../stores/projectStore'
import type { ProductionCenterProjection, WorkRunReport, WorkRunReportExport } from '../../application/contracts'
import { displayChapterTitle, isInFlight, isProductUxEvidenceDemoEnabled, productErrorMessage, productTimeLabel, receiptSummary, repairExecutionLabel, sanitizeProductText, scopeLabel as productScopeLabel, statusLabel as productStatusLabel } from '../presentation/productLanguage'
import { productionRunStateForJob } from '../presentation/productionRunState'
import { createProductionRuntimePoller, isProductionJobTerminal } from '../runtime/productionRuntimeSync'
import { buildResponsibilityEvidence, createResumeConditionDraft, serializeResumeCondition, type ResumeConditionDraft } from '../flows/resumeCondition'
import { resumeConditionLabel } from '../presentation/continuity'

const store = useProjectStore()
const route = useRoute()
const router = useRouter()
const project = computed(() => store.project)
const production = computed(() => store.production)
const productionLoadError = ref('')
const runReport = ref<WorkRunReport | null>(null)
const runReportLoading = ref(false)
const runReportError = ref('')
const runReportExport = ref<WorkRunReportExport | null>(null)
const runReportExporting = ref(false)
const runReportExportError = ref('')
const lastCommand = ref('none')
const selectedSigningPlatform = ref('')
const repairReverifyInFlight = ref(false)
const commandState = computed(() => store.commandState(lastCommand.value))
const repairExecutionPending = computed(() => {
  const state = store.commandState('repair-execute')
  return state.confirmation === 'pending' || state.repairOutcome === 'unknown' || state.repairOutcome === 'receipt'
})
const productionStartState = computed(() => store.commandState('production-start'))
const evaluationCommandState = computed(() => store.commandState('opening-evaluate'))
const signingConfirmationCommandState = computed(() => store.commandState('signing-confirm'))
const bookPlanCommandState = computed(() => store.commandState('book-plan-revise'))
const qualityDimensions = computed(() => Object.entries(production.value?.quality?.dimensions ?? {}))
const qualityFindings = computed(() => production.value?.quality?.findings ?? [])
const qualityVerdictReasons = computed(() => production.value?.quality?.verdictReasons ?? [])
const qualityPolicyLabel = computed(() => production.value?.quality?.qualityPolicy === 'balanced' ? '平衡' : '严格')
const qualityFindingEvidence = (finding: Record<string, unknown>) => {
  const evidence = finding.evidence
  return Array.isArray(evidence) ? evidence.map(item => sanitizeProductText(item, '')).filter(Boolean).join('；') : sanitizeProductText(evidence, '')
}
const qualityRepairScope = computed(() => production.value?.quality?.repair?.scope ?? [])
const repairAffectedScopes = computed(() => production.value?.repair?.affectedScopes ?? [])
const openingProgress = computed(() => production.value?.openingProgress)
const signing = computed(() => production.value?.signing)
const bookPlan = computed(() => production.value?.bookPlan)
const passingSigningPlatforms = computed(() => signing.value?.platformMatrix?.filter(item => item.mainstream && item.status === 'PASS') ?? [])
// 开篇评估未通过时，把失败项按章归拢。作者要知道改哪一章，而不是只看到一串规则编号。
type SigningRemediationChapter = { chapterId: string; chapterNo: number; itemLabels: string[]; quotes: string[] }
const signingFailed = computed(() => ['FAIL', 'NOT_VERIFIED', 'REJECTED', 'REVISE'].includes(String(signing.value?.status)))
const signingRemediationChapters = computed<SigningRemediationChapter[]>(() => {
  if (!signingFailed.value) return []
  const groups = new Map<string, SigningRemediationChapter>()
  for (const item of signing.value?.itemResults ?? []) {
    if (item.result === 'PASS') continue
    for (const evidence of item.evidence ?? []) {
      const group = groups.get(evidence.chapterId) ?? { chapterId: evidence.chapterId, chapterNo: evidence.chapterNo, itemLabels: [], quotes: [] }
      const label = signingItemLabel(item.itemId)
      if (!group.itemLabels.includes(label)) group.itemLabels.push(label)
      if (evidence.exactQuote && !group.quotes.includes(evidence.exactQuote)) group.quotes.push(evidence.exactQuote)
      groups.set(evidence.chapterId, group)
    }
  }
  return [...groups.values()].sort((a, b) => a.chapterNo - b.chapterNo)
})
const signingUnverifiedItems = computed(() => {
  if (!signingFailed.value) return []
  return (signing.value?.itemResults ?? [])
    .filter(item => item.result === 'NOT_VERIFIED' && !(item.evidence ?? []).length)
    .map(item => signingItemLabel(item.itemId))
    .filter((label, index, labels) => labels.indexOf(label) === index)
})
const signingWordGap = computed(() => {
  if (!signingFailed.value) return null
  const entry = (signing.value?.platformMatrix ?? []).find(item => item.mainstream && (item.submissionWords?.distance ?? 0) > 0)
  if (!entry?.submissionWords) return null
  return {
    platform: entry.displayName,
    current: entry.submissionWords.current,
    distance: entry.submissionWords.distance ?? 0,
  }
})
// 回执评测的三章就是现在这三章：再点一次评估只会得到同样的结论。
const signingOpeningUnchanged = computed(() => signingFailed.value && signing.value?.openingChanged === false)
const signingOpeningChanged = computed(() => signing.value?.openingChanged === true)
const newResponsibilities = computed(() => production.value?.newResponsibilities ?? [])
// Owner decision 2026-11-03: open foreshadows the owner can rewrite or abandon.
const openForeshadows = computed(() => production.value?.openForeshadows ?? [])
const foreshadowIntentDraft = reactive<Record<string, string>>({})
const foreshadowPayoffDraft = reactive<Record<string, string>>({})
const newHardConstraintCount = computed(() => newResponsibilities.value.filter(item =>
  ['A', 'B'].includes(item.authorityLevel) && !['ABANDONED', 'RESOLVED', 'SUPERSEDED'].includes(item.lifecycle),
).length)
// What the consistency check looks at, in the author's words.
const gateCheckLabels = computed(() => {
  const labels: Record<string, string> = {
    alive: '人物生死',
    location: '人物所在地点',
    faction: '所属阵营',
    identity: '身份',
    realm: '境界或实力',
    power: '能力与境界',
    status: '人物状态',
  }
  const seen: string[] = []
  for (const rule of production.value?.gatePolicy?.rules ?? []) {
    const label = labels[String(rule.predicate)] ?? ''
    if (label && !seen.includes(label)) seen.push(label)
  }
  return seen
})
const responsibilityAdjustmentInFlight = ref<string | null>(null)
const gatePolicyUpdateInFlight = ref(false)
const fulfillmentObjectDraft = reactive<Record<string, string>>({})
const resumeConditionDraft = reactive<Record<string, ResumeConditionDraft>>({})
const advancedResumeConditionDraft = reactive<Record<string, string>>({})
const responsibilityFormError = ref('')
const evidenceStartDraft = reactive<Record<string, number | undefined>>({})
const evidenceEndDraft = reactive<Record<string, number | undefined>>({})
const evidenceQuoteDraft = reactive<Record<string, string>>({})
const selectedSigningPlatformId = computed(() => passingSigningPlatforms.value.some(item => item.platformId === selectedSigningPlatform.value)
  ? selectedSigningPlatform.value
  : passingSigningPlatforms.value[0]?.platformId ?? '')
const signingPlatformLabel = (platformId: unknown) => {
  const id = String(platformId ?? '')
  return signing.value?.platformMatrix?.find(item => String(item.platformId) === id)?.displayName || '所选平台'
}
const stageLabel = (value: unknown) => ({ CONTEXT: '准备创作上下文', PLAN: '编译章节计划', RENDER: '生成正文', CANDIDATE: '整理正文候选', AUDIT: '核对与事实整理', GATE: '提交前一致性检查', COMMIT: '正式提交',  COMPLETED: '本章完成', OPENING: '开篇准备', OPENING_PRODUCTION: '开篇创作', VOLUME_PRODUCTION: '长篇创作', IDLE: '等待开始' } as Record<string, string>)[String(value)] ?? '进行中'
const executionModeLabel = (value: unknown) => ({ OPENING_BOOTSTRAP: '开篇三章', LONG_FORM: '正文' } as Record<string, string>)[String(value)] ?? '正文'
const gateLabel = (value: unknown) => ({ PASS: '已通过', BLOCKED: '暂时阻断', PENDING: '等待检查', FAIL: '未通过' } as Record<string, string>)[String(value)] ?? '等待检查'
const reconciliationLabel = (value: unknown) => ({ NO_ACTION: '无需处理', RECOMPILE_NEXT_CHAPTER: '需要重新规划下一章', RECOMPILE_ROLLING_WINDOW: '需要更新后续预览', REPLAN_VOLUME_ROUTE: '需要调整本卷路线', CHANGE_REQUEST: '需要正式变更确认' } as Record<string, string>)[String(value)] ?? '等待判断'
const capabilityLabel = (value: unknown) => ({ RENDER_CHAPTER: '撰写章节', AUDIT_EXTRACT: '检查章节', QUALITY_EVALUATION: '评估叙事质量' } as Record<string, string>)[String(value)] ?? '创作步骤'
const timelineLabel = (value: unknown) => ({ CONTEXT: '准备创作上下文', PLAN: '编译章节计划', RENDER: '生成正文', CANDIDATE: '整理正文候选', AUDIT: '核对与事实整理', GATE: '提交前一致性检查', COMMIT: '正式提交',  COMPLETED: '本章完成' } as Record<string, string>)[String(value)] ?? '创作步骤'
const timelineDescription = (item: { title?: unknown; description?: unknown; status?: unknown }) => {
  if (item.status === 'pending' || item.status === 'waiting') return '等待执行。'
  if (item.status === 'blocked' || item.status === 'failed') return sanitizeProductText(item.description, '本步骤未完成，请核对阻断原因。')
  if (item.status === 'done') return sanitizeProductText(item.description, '本步骤已完成。')
  const title = String(item.title ?? '')
  if (title === 'CONTEXT') return '正在整理当前作品记录和本章所需上下文。'
  if (title === 'PLAN') return '正在建立本章目标、冲突和结构安排。'
  if (title === 'RENDER') return '正在生成正文候选，完成后还需检查和确认。'
  if (title === 'CANDIDATE') return '正在检查正文候选与当前作品约束。'
  if (title === 'AUDIT') return '正在核对连续性、质量和正式准入条件。'
  if (title === 'GATE') return '正式确认前的一致性与准入校验正在进行。'
  if (title === 'COMMIT') return '正在把正文、事实和结果记录正式写入作品。'
  if (item.status === 'blocked' && production.value?.jobStatus === 'CANCELLED') return '当前任务已取消，未伪装为完成。'
  return sanitizeProductText(item.description, '当前步骤状态待确认。')
}
const statusLabel = (value: unknown) => productStatusLabel(value, '待检查')
const modelRunDetail = (run: { model?: unknown; status?: unknown }) => store.advancedMode
  ? `${sanitizeProductText(run.model, '模型信息已记录')} · ${statusLabel(run.status)}`
  : statusLabel(run.status)
const detailLabel = (value: unknown, fallback = '当前状态已查询。') => sanitizeProductText(value, fallback)
const scopeLabel = (value: unknown) => /^[A-Z_]+$/.test(String(value)) ? productScopeLabel(value) : sanitizeProductText(value, '当前作品')
const dimensionLabel = (value: unknown) => ({ agency: '主角主动性', desire: '主角欲望', hook: '开篇吸引力', pacing: '节奏', voice: '叙事声音', dialogue: '对话', subtext: '潜台词', repetition: '重复风险', exposition: '信息呈现', emotionalPayoff: '情绪回报', plan_fulfilled: '计划兑现', continuity: '连续性', style: '风格目标' } as Record<string, string>)[String(value)] ?? '叙事维度'
const qualityVerdictLabel = (value: unknown) => ({ PASS: '无自动问题', REVIEW: '建议人工复核', BLOCK: '需人工复核' } as Record<string, string>)[String(value)] ?? '待确认'
const historicalB10Terms = ['ReaderDesire', 'SOFT 质量评估', 'HARD Gate']
const productUxEvidenceMode = computed(() => isProductUxEvidenceDemoEnabled() ? String(route.query.productUxEvidence ?? '') : '')
const productUxReceipt = computed(() => receiptSummary({ finalStatus: 'committed', result: { status: 'VERIFIED' } }))
const productUxStateTitle = computed(() => productUxEvidenceMode.value === 'm14-stale' ? '需要重新确认'
  : productUxEvidenceMode.value === 'm14-blocked' ? '暂时无法继续'
    : '操作未完成')
const productUxStateMessage = computed(() => {
  if (productUxEvidenceMode.value === 'm14-stale') return productErrorMessage('PLAN_STALE')
  if (productUxEvidenceMode.value === 'm14-blocked') return productStatusLabel('BLOCKED', '暂时无法继续')
  if (productUxEvidenceMode.value === 'm14-error') return productErrorMessage('当前 Rust Runtime 处理异常，请刷新。', '操作未完成，请刷新当前作品后重试。')
  return ''
})
const productionStatus = computed(() => production.value?.jobStatus ?? null)
const productionIsActive = computed(() => production.value?.isActive === true)
const canRetryProduction = computed(() => production.value?.canRetry === true)
const productionStartInFlight = computed(() => isInFlight(productionStartState.value.status))
const evaluationInFlight = computed(() => isInFlight(evaluationCommandState.value.status))
const bookPlanInFlight = computed(() => isInFlight(bookPlanCommandState.value.status))
const canEvaluateOpening = computed(() => openingProgress.value?.completed === openingProgress.value?.total
  && openingProgress.value?.total === 3
  && signing.value?.status !== 'PASS')
const canFinalizeBookPlan = computed(() => signing.value?.status === 'PASS'
  && signing.value?.confirmation?.confirmed === true
  && (bookPlan.value?.status !== 'APPROVED' || bookPlan.value?.reapprovalRequired === true || bookPlan.value?.firstVolumeDirectionMissing === true))
const canConfirmSigning = computed(() => signing.value?.status === 'PASS'
  && signing.value?.confirmation?.confirmed !== true
  && passingSigningPlatforms.value.length > 0)
const longFormStartBlocker = computed(() => {
  const next = production.value?.nextChapter
  if (next?.executionMode !== 'LONG_FORM') return ''
  if (bookPlan.value?.reapprovalRequired) return '签约结果已更新，请先更新正式总纲。'
  if (next.planReady === false) return '下一章的章计划尚未编译，请先在卷工作区编译。'
  return ''
})
const canStartProduction = computed(() => {
  const current = production.value
  if (productionLoadError.value || current?.validation?.canExecute === false
    || current?.stale?.status === 'PLAN_STALE' || !current?.nextChapter) return false
  if (productionIsActive.value) return true
  const status = current.jobStatus
  return !longFormStartBlocker.value && (!status || ['COMPLETED', 'CANCELLED'].includes(status) || canRetryProduction.value)
})
const activeStep = computed(() => {
  const item = production.value?.timeline?.find(entry => entry.status === 'active')
  return item ? `正在${timelineLabel(item.title)}` : ''
})
// Batch 71: a chapter stopped by a review is shown where the author works,
// with what stopped it and the one action that clears it. A hold used to
// leave the page with a "production stopped" banner and no button at all.
const heldReviewCard = computed(() => {
  const held = production.value?.heldReview
  if (!held) return null
  const review = production.value?.heldDraft?.review ?? null
  const reason = ({
    continuityReview: '这一章和前面已经提交的内容对不上（人物、地点或时间）。',
    hardFactReview: '这一章的写法和已经定下的事实冲突。',
    establishedFactReview: '这一章的写法和正式设定冲突。',
    bodyIntegrity: '这一章的正文有残缺，不能作为正式正文。',
    planReview: '这一章没有把章纲里的落地动作写进正文，和章纲对不上。',
    textIntegrity: '这一章的正文没有通过完整性检查（引号、标点或句子残缺）。',
    qualityReview: '这一章没有通过质量核对，下面列出了没有达标的地方。',
  } as Record<string, string>)[review ?? ''] ?? '这一章没有直接入库，需要你核对后再写一次。'
  const qualityReport = production.value?.heldDraft?.qualityReport
  const qualityReason = review === 'qualityReview' && qualityReport
    ? `这一章没有通过质量核对（${qualityReport.qualityPolicy === 'balanced' ? '平衡' : '严格'}策略，${qualityReport.overallScore ?? 0} 分），下面列出了没有达标的地方。`
    : reason
  return {
    chapterNumber: production.value?.activeChapterNumber ?? production.value?.nextChapter?.number ?? null,
    reason: qualityReason,
    findings: production.value?.heldDraft?.findings ?? [],
    body: production.value?.heldDraft?.body ?? '',
  }
})
const authoritativeRunState = computed(() =>
  productionRunStateForJob(production.value?.jobStatus, project.value?.runState ?? 'IDLE'),
)

const runtimePoller = createProductionRuntimePoller({
  query: async () => {
    const value = await store.loadProduction(true)
    if (!value) throw new Error('生产状态暂不可用。')
    return value
  },
  onProjection: () => { productionLoadError.value = '' },
  onError: () => { productionLoadError.value = '创作状态暂时无法更新；当前展示为上次查询结果，请重新读取后再操作。' },
  isActiveProjection: projection => projection.runtimeOperation?.active === true || projection.isActive === true,
  isTerminalProjection: projection => {
    if (projection.runtimeOperation) return ['COMPLETED', 'FAILED', 'BLOCKED', 'CANCELLED'].includes(projection.runtimeOperation.status)
    return isProductionJobTerminal(projection.jobStatus)
  },
})

onMounted(() => {
  void loadProductionProjection()
  void loadWorkRunReport()
  void maybeStartAutopilotFromQuery()
})

onUnmounted(() => runtimePoller.stop())

async function maybeStartAutopilotFromQuery() {
  if (String(route.query.autostart ?? '') !== '1' || store.autopilotRunning) return
  const projectId = String(route.params.id ?? '')
  if (!projectId) return
  try {
    await store.loadAutopilot(true)
    const mode = String(store.autopilotStatus?.mode ?? store.project?.mode ?? '').toUpperCase()
    if (mode !== 'AUTO') return
    const rawTarget = String(route.query.targetChapters ?? '').trim()
    const targetNumber = Number(rawTarget)
    const target = rawTarget && Number.isInteger(targetNumber) && targetNumber >= 1 && targetNumber <= 999 ? targetNumber : null
    const autoHandoff = String(route.query.autoHandoff ?? '1') !== '0'
    await router.replace({ path: route.path, query: { ...route.query, autostart: undefined, targetChapters: undefined, autoHandoff: undefined } })
    const authorDecisions = store.autopilotStatus?.pendingDecisions?.length ?? 0
    if (store.autopilotStatus?.requiresAuthor && authorDecisions > 0) return
    void store.runAutopilot({ targetChapters: target, autoHandoff, maxChapterAttempts: 3 })
  } catch {
    // The autopilot panel keeps its manual start button available.
  }
}

async function loadProductionProjection() {
  productionLoadError.value = ''
  try {
    const value = await store.loadProduction(true)
    if (!value) throw new Error('生产状态暂不可用。')
    if (value.runtimeOperation?.active || (value.jobStatus && !isProductionJobTerminal(value.jobStatus))) runtimePoller.start()
  } catch (error) {
    productionLoadError.value = productErrorMessage(error, '暂时无法读取创作状态，请稍后重试。')
  }
}

const FAILURE_CLASS_LABELS: Record<string, string> = {
  AUTO_RETRY: '临时失败重试',
  AUTO_REGENERATE: '质量或扣章重生成',
  AUTO_REPLAN: '章纲重新编译',
  BUDGET_OR_QUOTA_EXHAUSTED: '预算或额度耗尽',
  FACT_OR_PLOT_CHANGE: '事实或剧情变更',
  UNKNOWN_REMOTE_OUTCOME: '远端结果未知',
  CONSECUTIVE_FAILURE_THRESHOLD: '连续失败达到上限',
  AUTHOR_DECISION_REQUIRED: '需要作者决定',
  PROVIDER_TIMEOUT: '模型响应超时',
  PROVIDER_RATE_LIMITED: '模型限流',
  PROVIDER_UNAVAILABLE: '模型服务不可用',
  OUTPUT_CONTRACT: '输出格式不符',
  QUALITY_REJECTED: '质量未通过',
}
const AUTOPILOT_ACTION_LABELS: Record<string, string> = {
  PRODUCE_CHAPTER: '推进当前章',
  PREPARE_CHAPTER: '准备当前章',
  RETRY_CHAPTER: '重试当前章',
  REGENERATE_CHAPTER: '重新生成当前章',
  RESUME_CHAPTER: '续跑当前章',
  VOLUME_HANDOFF: '卷末交接',
  COMPLETE_BOOK: '完结整理',
  EXPORT_BOOK: '导出作品',
}
function failureClassLabel(key: string) { return FAILURE_CLASS_LABELS[key] ?? '其他失败原因' }
function autopilotActionLabel(action: string) { return AUTOPILOT_ACTION_LABELS[action] ?? '自动处理' }
function runReportVerdictLabel(value: string | null | undefined) {
  return ({ PASS: '通过', REVIEW: '需复核', FAIL: '未通过' } as Record<string, string>)[value ?? ''] ?? '未生成'
}
function humanityStatusLabel(value: string | null | undefined) {
  return ({ ok: '达标', attention: '需关注', risk: '风险' } as Record<string, string>)[value ?? ''] ?? '暂无'
}

async function loadWorkRunReport() {
  if (typeof store.queryWorkRunReport !== 'function') return
  runReportLoading.value = true
  runReportError.value = ''
  try {
    runReport.value = await store.queryWorkRunReport()
  } catch (error) {
    runReportError.value = productErrorMessage(error, '暂时无法读取运行报告，请稍后重试。')
  } finally {
    runReportLoading.value = false
  }
}

async function exportRunReport() {
  if (runReportExporting.value || typeof store.exportWorkRunReport !== 'function') return
  runReportExporting.value = true
  runReportExportError.value = ''
  try {
    runReportExport.value = await store.exportWorkRunReport()
  } catch (error) {
    runReportExportError.value = productErrorMessage(error, '运行报告导出失败，请稍后重试。')
  } finally {
    runReportExporting.value = false
  }
}

function focusProductionProgress() {
  document.querySelector<HTMLElement>('[data-production-progress]')?.scrollIntoView({ behavior: 'smooth', block: 'nearest' })
}

function focusOpeningEvaluationProgress() {
  document.querySelector<HTMLElement>('[data-opening-evaluation-progress]')?.scrollIntoView({ behavior: 'smooth', block: 'nearest' })
}

type ResponsibilityItem = NonNullable<ProductionCenterProjection['newResponsibilities']>[number]

function responsibilityLevelLabel(level: string) {
  return ({ A: '全书必须交代', B: '后面必须接着写', C: '先记下' } as Record<string, string>)[level] ?? '待确认'
}

function resumeConditionForm(item: ResponsibilityItem): ResumeConditionDraft {
  return resumeConditionDraft[item.threadRef] ?? createResumeConditionDraft(item.resumeCondition)
}

function updateResumeConditionForm(item: ResponsibilityItem, value: ResumeConditionDraft) {
  resumeConditionDraft[item.threadRef] = value
}

type ForeshadowItem = NonNullable<ProductionCenterProjection['openForeshadows']>[number]
async function adjustForeshadow(item: ForeshadowItem, action: 'EDIT' | 'DELETE') {
  if (responsibilityAdjustmentInFlight.value) return
  const key = `foreshadow-${item.threadRef}`
  const payload: Record<string, unknown> = { threadRef: item.threadRef, action }
  if (action === 'EDIT') {
    const intent = foreshadowIntentDraft[item.threadRef]?.trim()
    const payoff = foreshadowPayoffDraft[item.threadRef]?.trim()
    if (!intent && !payoff) return
    if (intent) payload.intent = intent
    if (payoff) payload.fulfillmentObject = payoff
  }
  responsibilityAdjustmentInFlight.value = item.threadRef
  lastCommand.value = key
  try {
    await store.runCommand(key, {
      type: 'thread_responsibility_adjust',
      projectId: project.value?.id,
      expectedRevision: project.value?.revision,
      payload,
    })
    await store.loadProduction(true)
  } catch {
    // CommandFeedback keeps the typed result for the user.
  } finally {
    responsibilityAdjustmentInFlight.value = null
  }
}

async function adjustResponsibility(
  item: NonNullable<ProductionCenterProjection['newResponsibilities']>[number],
  action: 'DOWNGRADE' | 'UPGRADE' | 'DELETE',
  authorityLevel?: 'A' | 'B',
) {
  if (responsibilityAdjustmentInFlight.value) return
  responsibilityFormError.value = ''
  const key = `thread-responsibility-${item.threadRef}`
  const payload: Record<string, unknown> = { threadRef: item.threadRef, action }
  if (action === 'UPGRADE') {
    let resumeCondition: Record<string, unknown> | null = null
    const rawAdvancedCondition = store.advancedMode ? advancedResumeConditionDraft[item.threadRef]?.trim() : ''
    if (rawAdvancedCondition) {
      try {
        const parsed: unknown = JSON.parse(rawAdvancedCondition)
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) throw new Error('invalid condition')
        resumeCondition = parsed as Record<string, unknown>
      } catch {
        responsibilityFormError.value = '兑现条件格式不正确，请按提示的分行方式填写。'
        return
      }
    } else {
      resumeCondition = serializeResumeCondition(resumeConditionDraft[item.threadRef] ?? createResumeConditionDraft(item.resumeCondition))
    }
    if (!resumeCondition) {
      responsibilityFormError.value = '请补全兑现条件所需的信息。'
      return
    }
    payload.resumeCondition = resumeCondition
    const fulfillmentObject = fulfillmentObjectDraft[item.threadRef]?.trim() || item.fulfillmentObject
    if (fulfillmentObject) payload.fulfillmentObject = fulfillmentObject
    if (item.evidence) {
      payload.evidence = item.evidence
    } else {
      const evidence = buildResponsibilityEvidence(
        evidenceQuoteDraft[item.threadRef] ?? '',
        evidenceStartDraft[item.threadRef],
        evidenceEndDraft[item.threadRef],
        store.advancedMode,
      )
      if (evidence) payload.evidence = evidence
    }
  }
  responsibilityAdjustmentInFlight.value = item.threadRef
  lastCommand.value = key
  try {
    await store.runCommand(key, {
      type: 'thread_responsibility_adjust',
      projectId: project.value?.id,
      expectedRevision: project.value?.revision,
      payload: { ...payload, ...(authorityLevel ? { authorityLevel } : {}) },
    })
    await store.loadProduction(true)
  } catch {
    // CommandFeedback keeps the typed result for the user.
  } finally {
    responsibilityAdjustmentInFlight.value = null
  }
}

async function adoptDefaultGatePolicy() {
  if (gatePolicyUpdateInFlight.value) return
  const commandKey = `gate-policy-adopt-${Date.now()}`
  gatePolicyUpdateInFlight.value = true
  lastCommand.value = commandKey
  try {
    await store.runCommand(commandKey, {
      type: 'gate_policy_update',
      payload: { action: 'ADOPT_DEFAULT' },
    })
    await store.loadProduction(true)
  } catch {
    // CommandFeedback displays the typed backend result.
  } finally {
    gatePolicyUpdateInFlight.value = false
  }
}

// FX-18: an opening chapter is planned at production start, so its length
// range can be chosen here; long-form chapters choose it when the plan is made.
const chapterLengthRange = ref<ChapterLengthRange | null>(null)
async function startProduction() {
  if (!canStartProduction.value) return
  const chapter = production.value?.nextChapter
  if (!chapter) throw new Error('B08_CHAPTER_REQUIRED')
  if (productionStartInFlight.value || productionIsActive.value) {
    focusProductionProgress()
    return
  }
  lastCommand.value = 'production-start'
  const retryOfJobId = production.value?.heldDraft?.jobId
    ?? production.value?.heldReview?.jobId
    ?? production.value?.tasks[0]?.id
  runtimePoller.start({ waitForActive: true })
  try {
    await store.runCommand(lastCommand.value, {
      type: 'production_start',
      payload: withChapterLengthRange({
        chapterId: chapter.id,
        volumeId: chapter.volumeId,
        executionMode: chapter.executionMode,
        entityIds: [],
        references: [],
        ...(canRetryProduction.value && retryOfJobId
          ? { retryOfJobId }
          : {}),
      }, chapter.executionMode === 'LONG_FORM' ? null : chapterLengthRange.value),
    })
  } catch {
    // The store has already placed the typed failure in CommandFeedback.
  } finally {
    if (!productionIsActive.value || isProductionJobTerminal(production.value?.jobStatus)) runtimePoller.stop()
  }
}

// Owner decision 2026-12-11: a revision that stopped is resumed with the note
// the author already wrote, on the chapter that note is about.
async function resumeRevisionRun() {
  const resume = resumeRevision.value
  if (!resume || productionStartInFlight.value) return
  lastCommand.value = 'production-start'
  // Only a failed or paused attempt may be resumed from its checkpoints; a
  // blocked one starts the revision over with the same note — but a chapter
  // held for review must still name the job it is retried from.
  const status = String(production.value?.jobStatus)
  const retryOfJobId = ['FAILED', 'PAUSED'].includes(status)
    ? production.value?.tasks[0]?.id
    : status === 'BLOCKED'
      // Only a chapter held for review is retried from its job; a plan-stale
      // block starts the revision over with the same note (no retryOfJobId).
      ? production.value?.heldReview?.jobId
      : undefined
  runtimePoller.start({ waitForActive: true })
  try {
    await store.runCommand(lastCommand.value, {
      type: 'production_start',
      payload: {
        chapterId: resume.chapterId,
        entityIds: [],
        references: [],
        revision: {
          instruction: resume.revision.instruction,
          changeRequestId: resume.revision.changeRequestId,
          ofFinalRef: resume.revision.ofFinalRef,
          sceneDrafts: resume.revision.sceneDrafts,
        },
        ...(retryOfJobId ? { retryOfJobId } : {}),
      },
    })
  } catch {
    // The store has already placed the typed failure in CommandFeedback.
  } finally {
    if (!productionIsActive.value || isProductionJobTerminal(production.value?.jobStatus)) runtimePoller.stop()
  }
}

// Owner decision 2026-10-17: a chapter whose model-run quota is used up can
// be given a fresh allowance by hand, after a second confirmation.
// A revision works on a chapter that is already in the book, so the page has
// to describe the chapter the running job belongs to — not the next one.
const revisingChapter = computed(() => {
  const value = production.value
  if (!value?.activeChapterId || !value.activeChapterNumber) return null
  // A finished revision leaves its job as the latest one; the page then goes
  // back to describing the chapter that is still to be written.
  if (value.jobStatus === 'COMPLETED') return null
  if (value.activeChapterNumber === value.nextChapter?.number) return null
  return {
    number: value.activeChapterNumber,
    title: value.activeChapterTitle ?? '',
    executionMode: value.nextChapter?.executionMode ?? 'LONG_FORM',
  }
})
const heroChapter = computed(() => revisingChapter.value ?? production.value?.nextChapter ?? null)
// A revision that stopped keeps the author's note. Its retry must rewrite the
// chapter that note is about, not the next chapter in the book.
const resumeRevision = computed(() => {
  const value = production.value
  const chapter = revisingChapter.value
  if (!value || !chapter || !value.activeChapterId || !value.activeRevision?.instruction) return null
  if (productionIsActive.value) return null
  const status = String(value.jobStatus)
  const resumable = ['FAILED', 'PAUSED', 'CANCELLED'].includes(status)
    // A revision blocked for a recompiled plan is not a dead end: it reuses
    // the plan it was committed with, so the same note can go again.
    || (status === 'BLOCKED' && (value.jobError === 'PLAN_STALE' || value.jobError === 'B08_NARRATIVE_REVIEW_REQUIRED'))
  if (!resumable) return null
  return { chapterId: value.activeChapterId, chapter, revision: value.activeRevision }
})
const canResumeRevision = computed(() => resumeRevision.value !== null)
const progressChapterNumber = computed(
  () => production.value?.activeChapterNumber ?? production.value?.nextChapter?.number ?? null,
)
// A revision spends the allowance of the chapter it rewrites, so the quota
// shown and reset here belongs to that chapter — not to the next one.
const quotaChapterId = computed(() =>
  revisingChapter.value
    ? production.value?.activeChapterId ?? null
    : production.value?.nextChapter?.id ?? null,
)
const chapterQuota = computed(() =>
  revisingChapter.value
    ? production.value?.activeChapterQuota ?? null
    : production.value?.nextChapter?.quota ?? null,
)
const chapterQuotaExhausted = computed(() => isChapterQuotaExhausted(chapterQuota.value))
const quotaSubject = computed(() => revisingChapter.value ? `第 ${revisingChapter.value.number} 章` : '本章')
// The details are drawn only once opened.
const detailsOpen = ref(false)
const quotaResetPending = ref(false)
async function resetChapterQuota() {
  const chapterId = quotaChapterId.value
  if (!chapterId) return
  // A revision that stopped for budget continues from the author's note as
  // soon as its chapter has room again.
  const resume = resumeRevision.value
  quotaResetPending.value = false
  lastCommand.value = 'chapter-quota-reset'
  try {
    await store.runCommand(lastCommand.value, chapterQuotaResetRequest(chapterId))
    if (resume) {
      await resumeRevisionRun()
      return
    }
    await store.loadProduction(true)
  } catch {
    // CommandFeedback displays the typed backend result.
  }
}

function evaluationStatusLabel() {
  if (signing.value?.status === 'STALE') return '签约规则已更新，请重新评估'
  if (signing.value?.evaluation?.status === 'FAILED') return '评估未完成'
  if (evaluationInFlight.value || signing.value?.evaluation?.status === 'IN_REVIEW') return '正在评估'
  if (['PASS', 'FAIL', 'NOT_VERIFIED', 'REVISE', 'REJECTED'].includes(String(signing.value?.status))) return '评估完成'
  return '等待三章完成'
}

function signingVerdictLabel() {
  if (signing.value?.status === 'STALE') return '需要重新评估'
  if (signing.value?.evaluation?.status === 'FAILED') return '评估失败，尚无有效结论'
  if (signing.value?.status === 'PASS') return '通过'
  if (signing.value?.status === 'FAIL') return '未通过'
  if (signing.value?.status === 'NOT_VERIFIED') return '无法验证，不能确认签约'
  if (signing.value?.status === 'REVISE') return '未通过（历史评估）'
  if (signing.value?.status === 'REJECTED') return '未通过'
  return '尚未评估'
}

function signingItemLabel(itemId: string) {
  const labels: Record<string, string> = {
    'C0-2': '内容禁区', 'C0-3': '原创性', 'F1-1': '章节字数与标题', 'F1-2': '标点与排版',
    'F1-3': '提纲式写文', 'F1-4': '剧情复述', 'F1-5': '句式重复',
    'R2-1': '注水', 'R2-2': '流水账', 'R2-3': '逻辑连贯', 'R2-4': '语言机械', 'R2-5': '表述清晰', 'R2-6': '风格统一',
    'E3-1': '主线清晰', 'E3-2': '情绪与代入', 'E3-3': '情节流畅', 'E3-4': '开篇切入', 'E3-5': '核心看点', 'E3-6': '情绪回报',
    'E3-7': '章末钩子', 'E3-8': '人物辨识度', 'E3-9': '长篇可扩展', 'E3-11': '危机感',
  }
  if (itemId.startsWith('E3-10:')) return '平台定位匹配'
  return labels[itemId] ?? '其他检查项'
}

function aiDetectionLabel(status?: string) {
  if (status === 'HUMAN_LIKE') return '人工特征明显'
  if (status === 'SUSPECTED_AI') return '疑似 AI 特征'
  if (status === 'AI_LIKE') return 'AI 特征明显'
  return '样本不足'
}
function itemResultLabel(result: unknown) {
  return ({ PASS: '通过', FAIL: '未通过', NOT_VERIFIED: '无法验证' } as Record<string, string>)[String(result)] ?? '待检查'
}

function authorStepLabel(step: { id?: unknown; label?: unknown }) {
  if (String(step?.id ?? '') === 'COMMIT_RECEIPT') return '提交正式签约结果'
  return String(step?.label ?? '').replaceAll('回执', '结果记录')
}
function evaluationStepClass(status: unknown) {
  return status === 'active' ? 'active' : status === 'done' ? 'done' : status === 'failed' ? 'failed' : 'pending'
}

function evaluationActionLabel() {
  return evaluationInFlight.value || signing.value?.evaluation?.status === 'IN_REVIEW'
    ? '查看开篇评估进度'
    : '开始开篇评估'
}

function bookPlanActionLabel() {
  if (bookPlan.value?.firstVolumeDirectionMissing === true) return '重新生成全书方向'
  if (bookPlan.value?.reapprovalRequired === true) return '更新正式总纲'
  const operation = production.value?.runtimeOperation
  if (bookPlanInFlight.value || (operation?.kind === 'B02::BOOK_PLAN' && operation.active)) {
    return '查看正式总纲进度'
  }
  return operation?.kind === 'B02::BOOK_PLAN' && operation.status === 'FAILED'
    ? '重新生成正式总纲'
    : '生成正式总纲'
}

async function evaluateOpening() {
  if (!canEvaluateOpening.value) return
  if (evaluationInFlight.value || signing.value?.evaluation?.status === 'IN_REVIEW') {
    focusOpeningEvaluationProgress()
    return
  }
  lastCommand.value = 'opening-evaluate'
  runtimePoller.start({ waitForActive: true })
  try {
    await store.runCommand(lastCommand.value, { type: 'opening_evaluate', payload: {} })
  } catch {
    // Store-owned command feedback keeps the typed failure visible.
  } finally {
    if (!store.production?.runtimeOperation?.active) runtimePoller.stop()
  }
}

async function confirmSigning() {
  if (!canConfirmSigning.value || !selectedSigningPlatformId.value) return
  lastCommand.value = 'signing-confirm'
  try {
    await store.runCommand(lastCommand.value, {
      type: 'signing_confirm',
      payload: { platformId: selectedSigningPlatformId.value },
    })
    await store.loadProduction(true)
  } catch {
    // Store-owned command feedback keeps the typed failure visible.
  }
}

const planValidityLabel = computed(() => {
  // A revision reuses the plan the chapter was committed with, so a plan that
  // would need recompiling for a new chapter is still the right plan here.
  if (revisingChapter.value) return '沿用这一章提交时的章纲'
  switch (production.value?.stale?.status) {
    case 'VALID': return '当前依据已确认有效'
    case 'PLAN_STALE': return '需要重新确认'
    case 'NO_PLAN': return '当前没有可执行章节计划'
    default: return '等待相关状态复核'
  }
})

async function finalizeBookPlan() {
  if (!canFinalizeBookPlan.value) return
  if (bookPlanInFlight.value || production.value?.runtimeOperation?.kind === 'B02::BOOK_PLAN' && production.value.runtimeOperation.active) {
    focusOpeningEvaluationProgress()
    return
  }
  lastCommand.value = 'book-plan-revise'
  runtimePoller.start({ waitForActive: true })
  try {
    await store.refresh()
    await store.loadProduction(true)
    if (!canFinalizeBookPlan.value) return
    await store.runCommand(lastCommand.value, { type: 'book_plan_revise', payload: {} })
  } catch {
    // Store-owned command feedback keeps the typed failure visible.
  } finally {
    if (!store.production?.runtimeOperation?.active) runtimePoller.stop()
  }
}

// FX-15: pause/cancel only take effect at the next step boundary, so a model
// call already in flight can take minutes to return. Say so instead of leaving
// the user clicking a button that appears to do nothing.
const controlRequested = ref<'PAUSE' | 'CANCEL' | null>(null)
watch(productionIsActive, active => {
  if (!active) controlRequested.value = null
})

async function controlProduction(type: 'production_pause' | 'production_resume' | 'production_cancel') {
  lastCommand.value = type
  controlRequested.value = type === 'production_pause' ? 'PAUSE' : 'CANCEL'
  try {
    await store.runCommand(lastCommand.value, {
      type,
      payload: production.value?.tasks[0]?.id ? { jobId: production.value.tasks[0].id } : {},
    })
  } catch {
    controlRequested.value = null
    // The store has already placed the typed failure in CommandFeedback.
  }
}

async function authorizeRepair() {
  const repair = production.value?.repair
  if (!repair || repair.status !== 'PROPOSED') return
  lastCommand.value = 'repair-authorize'
  await store.runCommand(lastCommand.value, {
    type: 'repair_authorize',
    payload: { repairPlanId: repair.repairPlanId, operationDigest: repair.operationDigest },
  })
}

async function executeRepair() {
  const repair = production.value?.repair
  if (!repair?.authorizationId || repair.status !== 'AUTHORIZED') return
  lastCommand.value = 'repair-execute'
  if (repairExecutionPending.value) {
    await store.confirmCommandResult(lastCommand.value)
    return
  }
  try {
    await store.runCommand(lastCommand.value, {
      type: 'repair_execute',
      payload: { repairPlanId: repair.repairPlanId, authorizationId: repair.authorizationId },
    })
  } catch {
    // The command feedback shows the durable result or its pending state.
  } finally {
    try {
      await store.loadProduction(true)
      if (store.commandState(lastCommand.value).repairOutcome === 'unknown') {
        await store.confirmCommandResult(lastCommand.value)
      }
    } catch { /* preserve the command result and allow a read retry */ }
  }
}

async function reverifyRepair() {
  const repair = production.value?.repair
  if (repairReverifyInFlight.value
    || !repair?.authorizationId
    || repair.executionReceipt?.status !== 'REPAIR_VERIFICATION_INCOMPLETE'
    || !repair.consumedAt) return
  repairReverifyInFlight.value = true
  lastCommand.value = 'repair-reverify'
  try {
    await store.runCommand(lastCommand.value, {
      type: 'repair_execute',
      payload: { repairPlanId: repair.repairPlanId, authorizationId: repair.authorizationId },
    })
  } catch {
    // The command feedback shows the durable result or its pending state.
  } finally {
    try {
      await store.loadProduction(true)
      if (store.commandState(lastCommand.value).repairOutcome === 'unknown') {
        await store.confirmCommandResult(lastCommand.value)
      }
    } catch { /* preserve the command result and allow a read retry */ }
    repairReverifyInFlight.value = false
  }
}

function costText(value: number | null | undefined) {
  return value == null ? '未设上限' : `¥${value.toFixed(2)}`
}
</script>

<template>
  <div v-if="project && production" class="page">
    <PageHeader title="写作" subtitle="当前章写到哪一步、下一步做什么；费用和检查细节在页面底部的“生产详情”里。" />
    <AutoPilotPanel />
    <section v-if="heroChapter" class="production-hero" data-production-hero>
      <span class="muted">{{ revisingChapter ? '正在修订' : heroChapter.executionMode === 'OPENING_BOOTSTRAP' ? '开篇三章' : '正文' }}</span>
      <h2>第 {{ heroChapter.number }} 章<template v-if="displayChapterTitle(heroChapter.title)"> · {{ displayChapterTitle(heroChapter.title) }}</template></h2>
      <p v-if="revisingChapter && canResumeRevision">这一章的修订停在了半途，按作者原来的意见继续即可，不用重新写下一章。</p>
      <p v-else-if="revisingChapter">正在按作者的修订意见重写这一章，完成后会成为这一章新的正式版本。</p>
      <p v-else-if="production.chapterPlan?.chapterGoal">这一章的方向：{{ production.chapterPlan.chapterGoal }}</p>
      <p v-else class="muted">开始写这一章时会先定好方向。</p>
    </section>
    <RuntimeBanner :state="authoritativeRunState" :reason="project.blockReason" :step="activeStep" :chapter-number="production.activeChapterNumber ?? production.nextChapter?.number ?? null">
      <button v-if="canResumeRevision && productionStartState.confirmation !== 'pending'" class="btn primary large" :aria-busy="productionStartInFlight" @click="resumeRevisionRun">按原意见继续修订第 {{ resumeRevision?.chapter.number }} 章</button>
      <button v-else-if="canStartProduction && productionStartState.confirmation !== 'pending'" class="btn primary large" :aria-busy="productionStartInFlight" @click="startProduction">{{ productionStartInFlight || productionIsActive ? '查看第' : (canRetryProduction ? (productionStatus === 'PAUSED' ? '继续生成' : '重新生成') : '开始') }}{{ productionStartInFlight || productionIsActive ? ` ${progressChapterNumber} 章进度` : `第 ${production.nextChapter?.number} 章` }}</button>
      <button v-if="productionIsActive" class="btn" :disabled="controlRequested === 'PAUSE'" @click="controlProduction('production_pause')">{{ controlRequested === 'PAUSE' ? '暂停中…' : '暂停' }}</button>
      <button v-if="productionIsActive" class="btn" :disabled="controlRequested === 'CANCEL'" @click="controlProduction('production_cancel')">{{ controlRequested === 'CANCEL' ? '正在取消…' : '取消本章生成' }}</button>
      <p v-if="controlRequested" class="muted" data-production-control-pending>已收到{{ controlRequested === 'CANCEL' ? '取消' : '暂停' }}请求，会在当前模型调用返回后的下一个步骤边界生效（最长约 5 分钟）。</p>
      <RouterLink v-if="store.pendingDecisionCount > 0" class="btn" :class="{ primary: !canStartProduction }" :to="`/projects/${project.id}/decisions`">去处理 {{ store.pendingDecisionCount }} 项决定</RouterLink>
    </RuntimeBanner>
    <section v-if="heldReviewCard && !productionIsActive" class="card pad section" data-held-review>
      <div class="card-head">
        <div>
          <span class="eyebrow">这一章被扣下了</span>
          <h2 class="card-title">第 {{ heldReviewCard.chapterNumber }} 章还没有入库</h2>
          <p class="card-subtitle">{{ sanitizeProductText(heldReviewCard.reason, '这一章未通过检查，需要处理后才能重新生成。') }}</p>
        </div>
        <button v-if="canResumeRevision" class="btn primary" :aria-busy="productionStartInFlight" @click="resumeRevisionRun">按原意见继续修订第 {{ heldReviewCard.chapterNumber }} 章</button>
        <button v-else-if="canStartProduction" class="btn primary" :aria-busy="productionStartInFlight" @click="startProduction">重新生成第 {{ production.nextChapter?.number }} 章</button>
      </div>
      <ul v-if="heldReviewCard.findings.length" class="held-review-findings">
        <li v-for="(finding, index) in heldReviewCard.findings" :key="index">
          <strong>{{ sanitizeProductText(finding.problem, '这一处需要核对。') }}</strong>
          <blockquote v-if="finding.quote">原文：{{ sanitizeProductText(finding.quote, '原文片段已记录。') }}</blockquote>
        </li>
      </ul>
      <details v-if="heldReviewCard.body">
        <summary>看这一章的草稿</summary>
        <p style="white-space: pre-wrap">{{ heldReviewCard.body }}</p>
      </details>
      <p v-if="!canResumeRevision && !canStartProduction" class="muted">上面还有需要先处理的检查或决定；处理完这里就会出现重新生成的按钮。</p>
    </section>
    <div v-if="longFormStartBlocker && !productionIsActive" class="banner warning" role="status">{{ longFormStartBlocker }}</div>
    <div v-if="canStartProduction && !productionIsActive && production.nextChapter && production.nextChapter.executionMode !== 'LONG_FORM'" class="section" data-chapter-length-override>
      <ChapterLengthPicker v-model="chapterLengthRange" allow-default :default-range="store.settings?.chapterLengthRange ?? null" :label="`第 ${production.nextChapter.number} 章字数区间`" />
    </div>
    <div v-if="chapterQuota && chapterQuotaExhausted && !productionIsActive" class="banner warning" data-chapter-quota>
      <span>{{ quotaSubject }}已用模型调用 {{ chapterQuota.used }} / {{ chapterQuota.limit }} 次{{ chapterQuota.used >= chapterQuota.limit ? '，额度已用完' : `，只剩 ${chapterQuota.limit - chapterQuota.used} 次，不够再写一次` }}。追加后可再调用 {{ chapterQuota.allowance }} 次，已花费的记录会保留。</span>
      <button v-if="!quotaResetPending" class="btn" @click="quotaResetPending = true">{{ canResumeRevision ? '追加额度并继续修订' : '重置本章额度' }}</button>
      <template v-else>
        <button class="btn primary" @click="resetChapterQuota">{{ canResumeRevision ? '确认追加并继续' : '确认重置' }}</button>
        <button class="btn" @click="quotaResetPending = false">取消</button>
      </template>
    </div>
    <CommandFeedback :state="commandState" @confirm="store.confirmCommandResult(lastCommand)" />
    <div v-if="productionLoadError" class="banner warning" role="alert"><span>{{ productionLoadError }}</span><button class="btn" @click="loadProductionProjection">重新读取</button></div>
    <!-- Only a check that stops writing is shown up here; the full check is in 生产详情. -->
    <NarrativeValidation v-if="production.validation && !production.validation.canExecute" :validation="production.validation" :advanced="store.advancedMode" />

    <section class="card pad section opening-evaluation-panel" data-opening-evaluation>
      <div class="card-head">
        <div>
          <span class="eyebrow">开篇三章 · 签约评估</span>
          <h2 class="card-title" style="margin-top:6px">开篇评估</h2>
          <p class="card-subtitle">只看已经提交的前三章正文和作品记录；结果以正式评估记录为准。</p>
        </div>
        <span class="badge" :class="signing?.status === 'PASS' ? 'success' : signing?.status === 'FAIL' || signing?.status === 'NOT_VERIFIED' || signing?.status === 'STALE' || signing?.status === 'REVISE' || signing?.status === 'REJECTED' ? 'warning' : 'info'">{{ evaluationStatusLabel() }}</span>
      </div>
      <CommandFeedback :state="evaluationCommandState" @confirm="store.confirmCommandResult('opening-evaluate')" />
      <CommandFeedback :state="signingConfirmationCommandState" @confirm="store.confirmCommandResult('signing-confirm')" />
      <CommandFeedback :state="bookPlanCommandState" @confirm="store.confirmCommandResult('book-plan-revise')" />
      <div class="evaluation-steps" v-if="signing?.evaluation?.steps?.length" data-opening-evaluation-progress>
        <div v-for="step in signing.evaluation.steps" :key="step.id" class="evaluation-step" :class="evaluationStepClass(step.status)">
          <span class="evaluation-step-marker">{{ step.status === 'done' ? '✓' : step.status === 'active' ? '…' : '·' }}</span>
          <span>{{ authorStepLabel(step) }}</span>
        </div>
      </div>
      <div class="task-row" aria-live="polite"><strong>评估结果</strong><span>{{ signingVerdictLabel() }} · {{ sanitizeProductText(signing?.verdict, '等待三章正式提交后开始评估。') }}</span></div>
      <div v-if="signing?.coreStatus" class="task-row"><strong>通用核心</strong><span>{{ itemResultLabel(signing.coreStatus) }}</span></div>
      <div v-if="signing?.platformMatrix?.length" class="signing-matrix" aria-label="平台适配矩阵">
        <h3 class="section-title">平台适配矩阵</h3>
        <article v-for="platform in signing.platformMatrix" :key="platform.platformId" class="signing-platform">
          <div class="task-row"><strong>{{ platform.displayName }}</strong><span>{{ itemResultLabel(platform.status) }}<span v-if="platform.submissionWords?.minimum !== null && platform.submissionWords?.minimum !== undefined"> · 距投稿门槛约 {{ platform.submissionWords.distance }} 字</span></span></div>
          <div v-for="item in platform.items" :key="`${platform.platformId}:${item.itemId}`" class="signing-item-detail">
            <strong>{{ signingItemLabel(item.itemId) }} · {{ itemResultLabel(item.result) }}</strong>
            <span>{{ sanitizeProductText(item.reason, '评估意见暂未记录。') }}</span>
          </div>
        </article>
      </div>
      <div v-if="signing?.aiDetection" class="task-row" data-signing-ai-detection>
        <strong>AI 文风检测（仅供参考）</strong>
        <span>{{ aiDetectionLabel(signing.aiDetection.status) }}<template v-if="signing.aiDetection.chapters?.length">：{{ signing.aiDetection.chapters.map(chapter => `第${chapter.chapterNo}章 ${aiDetectionLabel(chapter.status)}`).join(' · ') }}</template>。只记录文本信号和改写线索，不作为签约通过与否的判断条件。</span>
      </div>
      <div v-if="signing?.submissionChecklist?.platforms?.length" class="signing-results" data-submission-checklist>
        <h3 class="section-title">平台投稿清单（参考）</h3>
        <p class="muted" style="font-size:12px">全书已正式提交 {{ signing.submissionChecklist.committedChapters }} 章、共 {{ signing.submissionChecklist.committedWords.toLocaleString() }} 字；首投字数门槛按全书累计计算。</p>
        <article v-for="platform in signing.submissionChecklist.platforms" :key="`checklist:${platform.platformId}`" class="signing-item-detail">
          <strong>{{ signingPlatformLabel(platform.platformId) }} · {{ platform.ready ? '清单已就绪' : '仍有待办' }}</strong>
          <span v-for="item in platform.items" :key="`${platform.platformId}:${item.id}`">
            {{ item.status === 'PASS' ? '✓' : item.status === 'FAIL' ? '✕' : item.status === 'NOTICE' ? '·' : '…' }} {{ item.label }}：{{ item.detail }}
          </span>
        </article>
      </div>
      <div v-if="production?.productionMetrics" class="task-row" data-production-metrics>
        <strong>成本与首次过闸</strong>
        <span>实际费用 ¥{{ (production.productionMetrics.actualCostCents / 100).toFixed(2) }} · 已提交 {{ production.productionMetrics.committedChapters }} 章 / {{ production.productionMetrics.committedWords.toLocaleString() }} 字 · 首次过闸率 {{ Math.round(production.productionMetrics.firstPassRate * 100) }}%（{{ production.productionMetrics.firstPassChapters }}/{{ production.productionMetrics.receiptChapters }} 章，{{ production.productionMetrics.firstPassDefinition }}）</span>
      </div>
      <section class="signing-results" data-work-run-report aria-label="运行报告">
        <div class="card-head">
          <div>
            <h3 class="section-title">运行报告</h3>
            <p class="muted" style="font-size:12px">只读汇总：调用与费用、失败分类、质量与人味趋势、自愈动作、待人工处理项；数据来自既有正式记录，不另存一份。</p>
          </div>
          <div>
            <button class="btn" :disabled="runReportLoading" @click="loadWorkRunReport">{{ runReportLoading ? '读取中…' : '刷新运行报告' }}</button>
            <button class="btn" :disabled="runReportExporting" data-export-work-run-report @click="exportRunReport">{{ runReportExporting ? '导出中…' : '导出运行报告' }}</button>
          </div>
        </div>
        <div v-if="runReportError" class="banner warning" role="alert">{{ runReportError }}</div>
        <div v-if="runReportExportError" class="banner warning" role="alert">{{ runReportExportError }}</div>
        <p v-if="runReportExport" class="muted" data-work-run-report-exported style="font-size:12px">已导出：{{ runReportExport.fileName }} · {{ runReportExport.finalPath }}</p>
        <template v-if="runReport">
          <div class="task-row">
            <strong>总览</strong>
            <span>已提交 {{ runReport.summary.committedChapters }} 章 / {{ runReport.summary.committedWords.toLocaleString() }} 字 · 调用 {{ runReport.summary.calls }} 次（失败 {{ runReport.summary.failedCalls }}） · 实际费用 ¥{{ (runReport.summary.actualCostCents / 100).toFixed(2) }} · 首次过闸率 {{ Math.round(runReport.summary.firstPassRate * 100) }}%（{{ runReport.summary.firstPassChapters }}/{{ runReport.summary.receiptChapters }} 章）</span>
          </div>
          <div class="task-row">
            <strong>质量与人味趋势</strong>
            <span>质量均分 {{ runReport.summary.qualityAverage ?? '—' }} · 需复核章 {{ runReport.summary.reviewChapters }} · 人味均分 {{ runReport.summary.humanityAverage ?? '—' }} · 人味未达标章 {{ runReport.summary.humanityNoncompliantChapters }} · 触发人味改写章 {{ runReport.summary.humanityRewriteChapters }}</span>
          </div>
          <div v-if="runReport.qualityTrend.length" class="signing-item-detail" data-work-run-report-trend>
            <span v-for="item in runReport.qualityTrend" :key="item.chapterId">
              第 {{ item.chapterNo }} 章：{{ runReportVerdictLabel(item.verdict) }} / {{ item.overall ?? '—' }} 分 · 人味 {{ item.humanityScore ?? '—' }}（{{ humanityStatusLabel(item.humanityStatus) }}）{{ item.humanityRewriteAttempted ? ' · 已定向改写' : '' }}
            </span>
          </div>
          <div class="task-row">
            <strong>失败分类与自愈</strong>
            <span>
              <template v-if="Object.keys(runReport.summary.failureClasses).length">{{ Object.entries(runReport.summary.failureClasses).map(([key, value]) => `${failureClassLabel(key)} ${value} 次`).join(' · ') }}</template>
              <template v-else>暂无失败分类记录</template>
              · 自愈动作 {{ runReport.summary.selfHealActionCount }} 次
              <template v-if="runReport.autopilot.selfHealActions.length">（{{ runReport.autopilot.selfHealActions.slice(-3).map(action => autopilotActionLabel(action.action)).join('、') }}）</template>
              · 暂停等人工 {{ runReport.autopilot.stops.length }} 次
            </span>
          </div>
          <div class="task-row">
            <strong>待人工处理</strong>
            <span>待确认决定 {{ runReport.manualInterventions.pendingDecisionCount }} 项 · 变更申请 {{ runReport.manualInterventions.pendingChangeRequestCount }} / {{ runReport.manualInterventions.changeRequestTotal }} 项</span>
          </div>
        </template>
      </section>
      <div v-if="signing?.itemResults?.length" class="signing-results" aria-label="逐项评估结果">
        <h3 class="section-title">逐项评估与原文依据</h3>
        <article v-for="item in signing.itemResults" :key="item.itemId" class="signing-item-detail">
          <strong>{{ signingItemLabel(item.itemId) }} · {{ itemResultLabel(item.result) }}</strong>
          <span>{{ sanitizeProductText(item.reason, '评估意见暂未记录。') }}</span>
          <blockquote v-for="(evidence, index) in item.evidence ?? []" :key="`${item.itemId}:${index}`">
            第 {{ evidence.chapterNo }} 章：{{ evidence.exactQuote }}
          </blockquote>
        </article>
      </div>
      <div v-if="signingFailed && (signingRemediationChapters.length || signingUnverifiedItems.length || signingWordGap)" class="signing-remediation" data-signing-remediation>
        <h3 class="section-title">这次没通过，先改这几处再评估</h3>
        <div v-if="signingOpeningChanged" class="banner info" role="status">开篇正文已经变化，旧评估结果不再描述现在的三章；重新评估后会生成新结论。</div>
        <article v-for="chapter in signingRemediationChapters" :key="chapter.chapterId" class="signing-item-detail">
          <strong>第 {{ chapter.chapterNo }} 章 · {{ chapter.itemLabels.join('、') }}</strong>
          <span v-for="quote in chapter.quotes" :key="quote">原文：{{ quote }}</span>
          <RouterLink class="btn" :to="{ path: `/projects/${store.currentProjectId}/read`, query: { chapterId: chapter.chapterId } }">去修订第 {{ chapter.chapterNo }} 章</RouterLink>
        </article>
        <div v-if="signingWordGap" class="signing-item-detail">
          <strong>三章字数还不够</strong>
          <span>当前开篇三章共 {{ signingWordGap.current.toLocaleString() }} 字；{{ signingWordGap.platform }}首投门槛约 {{ (signingWordGap.current + signingWordGap.distance).toLocaleString() }} 字，按全书已提交字数计算（见下方投稿清单）。修订时可以把该展开的情节写足。</span>
        </div>
        <div v-if="signingUnverifiedItems.length" class="signing-item-detail">
          <strong>无法验证的项</strong>
          <span>{{ signingUnverifiedItems.join('、') }}：这次没有拿到可核验的原文依据；改完正文后重新评估会重新核验。</span>
        </div>
      </div>
      <div class="task-row"><strong>评估依据概览</strong><span>三章 {{ signing?.summary?.chapters ?? '未提供' }} · 事实 {{ signing?.summary?.canonRefs ?? '未提供' }} 条 · 原文依据 {{ signing?.summary?.evidenceRefs ?? '未提供' }} 条</span></div>
      <div class="task-row"><strong>正式签约结果</strong><span>{{ signing?.receipt?.id ? '已完成 · 已提交' : '尚未生成' }}</span></div>
      <div v-if="signing?.confirmation?.confirmed" class="task-row"><strong>签约确认</strong><span>已确认 {{ signingPlatformLabel(signing.confirmation.platformId) }} · {{ productTimeLabel(signing.confirmation.confirmedAt) }}</span></div>
      <div v-if="signing?.declarationPrompt" class="task-row"><strong>AI 生成声明提示</strong><span>{{ signing.declarationPrompt }}</span></div>
      <div class="task-row"><strong>正式总纲</strong><span>{{ signing?.status === 'STALE' ? '历史版本保留，等待依据复核' : bookPlan?.reapprovalRequired ? '新的签约结果可生成新版本，旧版本仍保留' : bookPlan?.status === 'APPROVED' ? '已生成正式版本' : '等待评估通过后生成' }}<span v-if="bookPlan?.seedPreserved"> · 开篇草稿历史已保留</span></span></div>
      <div v-if="bookPlan?.steps?.length" class="evaluation-steps" aria-label="正式总纲运行步骤">
        <div v-for="step in bookPlan.steps" :key="step.id" class="evaluation-step" :class="evaluationStepClass(step.status)">
          <span class="evaluation-step-marker">{{ step.status === 'done' ? '✓' : step.status === 'active' ? '…' : '·' }}</span>
          <span>{{ authorStepLabel(step) }}</span>
        </div>
      </div>
      <p v-if="signingOpeningUnchanged" class="muted" data-signing-unchanged>三章正文和上次评估时一样，直接重评会得到同样的结论；先按上面的清单改一章，再回来评估。</p>
      <div class="actions" style="margin-top:14px">
        <button v-if="canEvaluateOpening" class="btn primary" :aria-busy="evaluationInFlight" @click="evaluateOpening">{{ evaluationActionLabel() }}</button>
        <label v-if="canConfirmSigning" class="field signing-platform-select">
          <span class="field-label">确认签约平台</span>
          <select :value="selectedSigningPlatformId" class="select" @change="selectedSigningPlatform = ($event.target as HTMLSelectElement).value">
            <option v-for="platform in passingSigningPlatforms" :key="platform.platformId" :value="platform.platformId">{{ platform.displayName }}</option>
          </select>
        </label>
        <button v-if="canConfirmSigning" class="btn primary" @click="confirmSigning">确认签约</button>
        <button v-if="canFinalizeBookPlan" class="btn primary" :aria-busy="bookPlanInFlight" @click="finalizeBookPlan">{{ bookPlanActionLabel() }}</button>
      </div>
    </section>

    <section v-if="productUxEvidenceMode === 'm13'" class="card pad section" data-product-ux-state="receipt">
      <div class="card-head"><div><h2 class="card-title">修复执行结果</h2><p class="card-subtitle">{{ productUxReceipt.title }}</p></div><span class="badge success">{{ productUxReceipt.title }}</span></div>
      <div class="task-row"><strong>执行结果</strong><span>已按确认范围完成修复。</span></div>
      <div class="task-row"><strong>重新检查</strong><span>{{ productUxReceipt.detail }}</span></div>
      <div class="task-row"><strong>下一步</strong><span>可以继续创作。</span></div>
    </section>

    <section v-if="productUxEvidenceMode === 'm14-stale' || productUxEvidenceMode === 'm14-blocked' || productUxEvidenceMode === 'm14-error'" class="card pad section" data-product-ux-state="error-state">
      <div class="card-head"><div><h2 class="card-title">当前状态</h2><p class="card-subtitle">{{ productUxStateTitle }}</p></div><span class="badge warning">需要处理</span></div>
      <p>{{ productUxStateMessage }}</p>
      <div class="task-row"><strong>建议</strong><span>请刷新当前作品后重新核对，再决定下一步。</span></div>
    </section>

    <div class="metric-grid section">
      <MetricCard label="当前阶段" :value="production.jobStatus === 'FAILED' ? '生成失败' : stageLabel(production.productionStage)" :note="detailLabel(production.activeWork.detail)" />
      <MetricCard label="正式章节" :value="project.committedChapters" note="只有正式确认的正文会计入这里" />
      <MetricCard label="黄金三章" :value="`第 ${openingProgress?.completed ?? '—'} / ${openingProgress?.total ?? 3} 章`" :note="openingProgress?.currentChapter ? `当前第 ${openingProgress.currentChapter} 章` : '当前章信息尚未提供'" />
      <MetricCard label="准入检查" :value="gateLabel(production.gate?.status)" :note="productErrorMessage(production.gate?.reason, '等待检查结果。')" />
      <MetricCard label="后续安排" :value="reconciliationLabel(production.reconciliation)" note="系统会根据当前记录给出下一步" />
    </div>

    <section v-if="openForeshadows.length" class="card pad section" data-open-foreshadows>
      <div class="card-head"><div><h2 class="card-title">还没回收的伏笔 {{ openForeshadows.length }} 条</h2><p class="muted">可以改写伏笔的说法和要回收的东西，或者放弃这条伏笔；原始记录都会保留。</p></div></div>
      <div v-for="item in openForeshadows" :key="item.threadRef" class="section" style="display:grid;gap:6px;border-top:1px solid var(--line);padding-top:10px">
        <strong>{{ item.intent }}</strong>
        <span v-if="item.payoff" class="muted">要回收的：{{ item.payoff }}</span>
        <label class="muted">改写说法<input v-model="foreshadowIntentDraft[item.threadRef]" class="input" /></label>
        <label class="muted">改写要回收的<input v-model="foreshadowPayoffDraft[item.threadRef]" class="input" /></label>
        <div class="actions">
          <button class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustForeshadow(item, 'EDIT')">保存改写</button>
          <button class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustForeshadow(item, 'DELETE')">放弃这条伏笔</button>
        </div>
      </div>
    </section>

    <section v-if="newResponsibilities.length" class="card pad section" data-new-responsibilities>
      <div class="card-head">
        <div>
          <h2 class="card-title">本章新发现 {{ newResponsibilities.length }} 件需要延续的事</h2>
          <p class="card-subtitle">其中 {{ newHardConstraintCount }} 件后面必须接着写；其余的只是先记下，不约束正文。</p>
        </div>
      </div>
      <div v-for="item in newResponsibilities" :key="item.threadRef" class="task-row" style="align-items:flex-start;flex-wrap:wrap">
        <div style="flex:1;min-width:240px">
          <strong>{{ responsibilityLevelLabel(item.authorityLevel) }}：{{ detailLabel(item.description, '这件事需要你确认怎么处理。') }}</strong>
          <p v-if="item.evidence?.quote" class="muted" style="margin:6px 0">出自正文：“{{ sanitizeProductText(item.evidence.quote, '原文片段已记录。') }}”</p>
          <p v-if="item.fulfillmentObject" class="muted" style="margin:6px 0">下次要出现：{{ item.fulfillmentObject }}</p>
          <p v-if="item.authorityLevel === 'B'" class="muted" style="margin:6px 0">什么时候出现：{{ resumeConditionLabel(item.resumeCondition) }}</p>
        </div>
        <div v-if="!['ABANDONED', 'RESOLVED', 'SUPERSEDED'].includes(item.lifecycle)" class="actions">
          <template v-if="item.authorityLevel === 'B'">
            <button class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustResponsibility(item, 'DOWNGRADE')">改为只记下</button>
            <button class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustResponsibility(item, 'DELETE')">不再跟踪</button>
          </template>
          <template v-else-if="item.authorityLevel === 'A'">
            <button class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustResponsibility(item, 'DELETE')">不再跟踪</button>
          </template>
          <template v-else-if="item.authorityLevel === 'C'">
            <div class="responsibility-upgrade-fields" style="display:grid;gap:8px;flex-basis:100%;min-width:260px">
              <label style="display:grid;gap:4px">下次要出现的人或物
                <input v-model="fulfillmentObjectDraft[item.threadRef]" :placeholder="item.fulfillmentObject ?? '例如：商会执事'" />
              </label>
              <label style="display:grid;gap:4px">什么情况下要出现
                <ResumeConditionFields :model-value="resumeConditionForm(item)" @update:model-value="updateResumeConditionForm(item, $event)" />
              </label>
              <label v-if="store.advancedMode" style="display:grid;gap:4px">高级：直接填写条件
                <textarea v-model="advancedResumeConditionDraft[item.threadRef]" placeholder="按条件格式填写" rows="2" />
              </label>
              <div v-if="!item.evidence" class="responsibility-evidence-fields">
                <small class="muted">粘贴正文里的原句，系统会在本章正文中定位它。</small>
                <input v-model="evidenceQuoteDraft[item.threadRef]" placeholder="正文原句" />
                <template v-if="store.advancedMode">
                  <small class="muted">高级模式：手动指定字符范围。</small>
                  <input v-model.number="evidenceStartDraft[item.threadRef]" type="number" min="0" placeholder="起点" />
                  <input v-model.number="evidenceEndDraft[item.threadRef]" type="number" min="0" placeholder="终点" />
                </template>
              </div>
              <p v-if="responsibilityFormError" class="banner warning" role="alert">{{ responsibilityFormError }}</p>
            </div>
            <button class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustResponsibility(item, 'UPGRADE', 'B')">要求后文接着写</button>
            <button class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustResponsibility(item, 'UPGRADE', 'A')">定为全书必须交代</button>
            <button class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustResponsibility(item, 'DELETE')">不再跟踪</button>
          </template>
          <button v-else class="btn" :disabled="responsibilityAdjustmentInFlight !== null" @click="adjustResponsibility(item, 'DELETE')">不再跟踪</button>
        </div>
        <small v-else class="muted">这件事已经结束；记录仍可查询。</small>
      </div>
    </section>

    <div class="production-layout section">
      <section class="card pad" data-production-progress>
        <div class="card-head"><div><h2 class="card-title">生产时间线</h2><p class="card-subtitle">上下文 → 规划 → 撰写 → 检查 → 准入 → 提交 → 后续安排</p></div></div>
        <div v-if="openingProgress" class="task-row"><strong>黄金三章：第 {{ openingProgress.completed }} / {{ openingProgress.total }} 章</strong><span>当前第 {{ openingProgress.currentChapter ?? '—' }} 章 · 上一章{{ openingProgress.previousCommitted ? '已正式提交' : '尚无' }} · 下一章{{ openingProgress.nextPrepared ? '已准备' : '未准备' }}</span></div>
        <div class="timeline">
          <div v-for="item in production.timeline" :key="item.id" class="timeline-item" :class="item.status">
            <div class="timeline-marker">{{ item.status === 'done' ? '✓' : item.order }}</div>
            <div><strong>{{ timelineLabel(item.title) }}</strong><div class="muted" style="font-size:12px">{{ timelineDescription(item) }}</div></div>
          </div>
        </div>
      </section>
      <aside style="display:grid;gap:16px">
        <section class="card pad">
          <h2 class="card-title">当前章节规划</h2>
          <template v-if="production.chapterPlan">
            <p><strong>{{ production.chapterPlan.chapterGoal }}</strong></p>
            <p class="muted">规划状态：{{ planValidityLabel }}<span v-if="production.stale?.reason"> · {{ productErrorMessage(production.stale.reason, '当前规划需要重新确认。') }}</span></p>
            <div v-for="item in production.triggeredContinuity" :key="item.threadRef" class="task-row"><strong>相关剧情线</strong><small>{{ detailLabel(item.bridge, '这条剧情线需要继续核对。') }}</small></div>
          </template>
          <p v-else-if="production.nextChapter" class="muted">这一章还没有计划。开始写时会先定好这一章的方向。</p>
          <p v-else class="muted">当前没有要写的章节。</p>
        </section>
        <section class="card pad">
          <h2 class="card-title">这一章的稿子</h2>
          <details v-if="production.heldDraft">
            <summary>查看待复核草稿</summary>
            <ul>
              <li v-for="finding in production.heldDraft.findings" :key="finding.quote">{{ sanitizeProductText(finding.problem, '这一处需要核对。') }}</li>
            </ul>
            <p style="white-space: pre-wrap">{{ production.heldDraft.body }}</p>
          </details>
          <p v-else class="muted">制作稿：{{ production.candidateRef ? '已生成，等待检查' : '无' }}</p>
          <p class="muted">正式正文：{{ production.finalChapterRef ? '已提交' : '无' }}</p>
        </section>
      </aside>
    </div>

    <section v-if="production.repair" class="card pad section">
      <div class="card-head">
        <div><h2 class="card-title">需要确认的修复</h2><p class="card-subtitle">系统会先说明影响范围；只有你明确确认后才会执行，并在完成后重新核对。</p></div>
        <button v-if="production.repair.status === 'PROPOSED'" class="btn primary" @click="authorizeRepair">明确授权</button>
        <button v-if="production.repair.status === 'AUTHORIZED' && !production.repair.consumedAt && !repairExecutionPending" class="btn primary" @click="executeRepair">执行一次性修复</button>
        <button v-if="production.repair.executionReceipt?.status === 'REPAIR_VERIFICATION_INCOMPLETE' && production.repair.authorizationId && production.repair.consumedAt" class="btn primary" :disabled="repairReverifyInFlight" :aria-busy="repairReverifyInFlight" @click="reverifyRepair">{{ repairReverifyInFlight ? '正在重新核对…' : '重新核对结果' }}</button>
      </div>
      <div class="metric-grid">
        <MetricCard label="状态" :value="statusLabel(production.repair.status)" :note="production.repair.authorizationId ? '已获得本次确认' : '尚未确认'" />
        <MetricCard label="影响等级" :value="production.repair.riskLevel === 'LOW' ? '较低' : '需要关注'" :note="production.repair.requiresBackup ? '执行前需要备份' : '无需备份'" />
        <MetricCard label="核对范围" :value="repairAffectedScopes.map(scopeLabel).join('、') || '当前作品'" note="执行后会再次核对" />
      </div>
      <p><strong>影响范围：</strong>{{ repairAffectedScopes.map(scopeLabel).join('、') || '无' }}</p>
      <p><strong>处理方式：</strong>重新整理并核对当前作品展示。</p>
      <div v-if="production.repair.executionReceipt" class="task-row">
        <strong>{{ repairExecutionLabel(production.repair.executionReceipt) }}</strong><small class="muted">{{ production.repair.executionReceipt.status === 'REPAIR_VERIFICATION_INCOMPLETE' ? '重新核对只检查现有结果记录，不会再次执行正式操作。' : production.repair.executionReceipt.status === 'REPAIR_VERIFICATION_FAILED' ? '请查看结果记录中的验证项；系统不会自动重试正式操作。' : production.repair.executionReceipt.status === 'REPAIR_VERIFIED' ? '正式操作及其预期结果已核对。' : '请根据结果记录状态核对结果。' }}</small>
      </div>
    </section>
    <details class="card pad section production-details" data-production-details @toggle="detailsOpen = ($event.target as HTMLDetailsElement).open">
      <summary class="card-title">生产详情 <span class="muted production-details-hint">费用、检查规则、模型调用、创作建议</span></summary>
      <template v-if="detailsOpen">
      <p class="card-subtitle">日常写作不用看这里；章节卡住、费用异常或想知道为什么这样写时再展开。</p>
      <NarrativeValidation v-if="!production.validation || production.validation.canExecute" :validation="production.validation" :advanced="store.advancedMode" />
      <section v-if="production.modelRuns?.length" class="card pad section" data-model-runs>
        <h2 class="card-title">模型调用记录</h2>
        <div v-for="run in production.modelRuns" :key="run.modelRunId" class="task-row"><strong>{{ capabilityLabel(run.capability) }}</strong><small class="muted">{{ modelRunDetail(run) }}</small></div>
      </section>
      <section v-if="production.costSummary" class="card pad section" data-cost-summary aria-label="模型成本与预算">
        <div class="card-head"><div><h2 class="card-title">模型成本与预算</h2><p class="card-subtitle">预算按作品设置。已设置的上限会在发送前校验并预留预测成本。</p></div></div>
        <div class="setting-grid">
          <div class="task-row"><span>本章已用 / 预留</span><strong>{{ costText(production.costSummary.chapterUsed ?? 0) }}</strong></div>
          <div class="task-row"><span>本章上限 / 剩余</span><strong>{{ costText(production.costSummary.chapterBudget) }}<template v-if="production.costSummary.chapterRemaining != null"> · 剩余 {{ costText(production.costSummary.chapterRemaining) }}</template></strong></div>
          <div class="task-row"><span>本月已用 / 预留</span><strong>{{ costText(production.costSummary.monthUsed ?? 0) }}</strong></div>
          <div class="task-row"><span>本月上限 / 剩余</span><strong>{{ costText(production.costSummary.monthlyBudget) }}<template v-if="production.costSummary.monthRemaining != null"> · 剩余 {{ costText(production.costSummary.monthRemaining) }}</template></strong></div>
        </div>
      </section>
      <section v-if="production.gatePolicy" class="card pad section" data-gate-policy>
        <div class="card-head">
          <div>
            <span class="eyebrow">写作一致性</span>
            <h2 class="card-title" style="margin-top:6px">系统会自动核对这一章有没有前后矛盾</h2>
            <p class="card-subtitle">核对项目：{{ gateCheckLabels.join('、') || '人物生死、地点、阵营、身份和境界' }}。检查自动进行，不需要你设置。</p>
          </div>
          <span class="badge" :class="production.gatePolicy.needsUpgrade ? 'warning' : 'success'">{{ production.gatePolicy.needsUpgrade ? '需要更新' : '已开启' }}</span>
        </div>
        <div v-if="production.gatePolicy.needsUpgrade" class="task-row" style="align-items:flex-start;flex-wrap:wrap">
          <span>这部作品还在用旧版的一致性检查。更新后会按现在的故事设定核对，旧记录仍可查询。</span>
          <button class="btn primary" :disabled="gatePolicyUpdateInFlight" @click="adoptDefaultGatePolicy">{{ gatePolicyUpdateInFlight ? '正在更新…' : '更新检查规则' }}</button>
        </div>
        <p v-else class="muted">发现矛盾时会先停下，等你决定怎么改；系统不会自动改写正文。</p>
      </section>
      <section v-if="store.advancedMode" class="card pad section">
        <h2 class="card-title">规划与签约来源</h2>
        <dl class="pitch-kv">
          <div><dt>执行模式</dt><dd>{{ production.nextChapter ? executionModeLabel(production.nextChapter.executionMode) : '无当前执行章' }}</dd></div>
          <div><dt>规划依据版本 / 状态校验值</dt><dd>{{ production.chapterPlan?.compiledFromProjectRevision ?? '未提供' }} / {{ production.chapterPlan?.compiledFromStateDigest ?? '未提供' }}</dd></div>
          <div><dt>写作上下文记录</dt><dd>{{ production.chapterPlan?.contextManifestRef?.version ? `第 ${production.chapterPlan.contextManifestRef.version} 版` : '未提供' }}</dd></div>
          <div><dt>受评章节校验值</dt><dd>{{ signing?.receipt?.chapterHashes?.join('、') || '未提供' }}</dd></div>
          <div><dt>开篇约定 / 平台要求</dt><dd>{{ signing?.receipt?.openingContractVersion ?? '未提供' }} / {{ signing?.receipt?.platformPolicyVersion ?? '未提供' }}</dd></div>
          <div><dt>签约依据记录</dt><dd>{{ signing?.signingEvidenceRefs?.join('、') || '未提供' }}</dd></div>
        </dl>
      </section>
      <section v-if="production.creativeSkills || production.quality" class="card pad section">
        <div class="card-head">
          <div><h2 class="card-title">创作建议与叙事质量</h2><p class="card-subtitle">建议用于改善正文表现；正式提交仍以作品记录和系统核对结果为准。</p></div>
          <span class="muted">{{ production.quality?.verdict ? `自动核对（${qualityPolicyLabel}策略）${qualityVerdictLabel(production.quality.verdict)} · ${production.quality.overallScore ?? 0} 分` : '等待自动核对' }}</span>
        </div>
        <div v-if="production.creativeSkills" class="metric-grid">
          <MetricCard label="创作建议状态" value="已加载" note="使用当前作品的受限建议" />
          <MetricCard label="主要建议" :value="production.creativeSkills.selection?.primary?.nameZh || '无'" note="辅助参考" />
          <MetricCard label="补充建议数" :value="String(production.creativeSkills.selection?.support?.length || 0)" note="只展示当前任务需要的内容" />
          <MetricCard label="方法注入" :value="String(production.creativeSkills.methodInjectionProvenance?.length || 0)" note="已关联正文生成记录" />
        </div>
        <div v-if="production.creativeSkills" class="task-row">
          <strong>已按当前作品记录整理</strong>
          <small class="muted">已选择 {{ production.creativeSkills.context?.boundedRefs?.length || 0 }} 项必要记录 · 本次使用 {{ production.creativeSkills.context?.budget?.modelCalls || 0 }} 次创作调用</small>
        </div>
        <div v-if="production.quality" class="quality-grid">
          <div v-for="([dimension, item]) in qualityDimensions" :key="dimension" class="task-row">
            <strong>{{ dimensionLabel(dimension) }}</strong><span>{{ item.score }} 分 · {{ item.severity === 'risk' ? '需重点关注' : item.severity === 'attention' ? '建议关注' : '稳定' }}</span>
          </div>
        </div>
        <div v-if="production.quality" class="task-row">
          <strong>质量评分：{{ production.quality.softAssessment?.qualityScore ?? production.quality.overallScore ?? '-' }} 分</strong>
          <small class="muted">自动核对：{{ production.quality.planFulfillmentStatus === 'OBSERVATION_ONLY' ? '（连续性 / 重复 / 风格 / 节奏），计划落点单独观察' : '（计划兑现 / 连续性 / 重复 / 风格 / 节奏）' }} · 正文质量仍以人工复核结论为准</small>
        </div>
        <div v-if="production.quality?.repair" class="task-row">
          <strong>{{ production.quality.repair.status === 'ADVISORY_ESCALATION' ? '质量提示待复核' : `局部修订 ${production.quality.repair.run}/${production.quality.repair.limit}` }}</strong>
          <small class="muted">影响范围：{{ qualityRepairScope.map(scopeLabel).join('、') || '无' }} · {{ production.quality.repair.status === 'ADVISORY_ESCALATION' ? '正文未修改，建议进一步复核' : detailLabel(production.quality.repair.escalation, '未升级') }}</small>
        </div>
        <div v-for="(reason, index) in qualityVerdictReasons" :key="`reason:${index}`" class="task-row">
          <strong>{{ reason.blocking ? '需要处理' : '已记录' }}</strong><small class="muted">{{ sanitizeProductText(reason.evidence, '这一项需要核对。') }}</small>
        </div>
        <div v-for="finding in qualityFindings" :key="finding.findingId" class="task-row">
          <strong>{{ dimensionLabel(finding.dimension) }}</strong>
          <small class="muted">{{ qualityFindingEvidence(finding) || (finding.repairable ? '建议复核' : '仅供查看') }}{{ finding.blocking ? ' · 需要处理' : '' }}</small>
        </div>
      </section>
      </template>
    </details>
  </div>
  <div v-else-if="project" class="page">
    <PageHeader title="写作" subtitle="正在读取这部作品的写作状态…" />
    <div class="banner warning"><div><div class="banner-title">暂时无法读取创作状态</div><div class="banner-copy">{{ productionLoadError || '正在读取当前作品记录…' }}</div></div></div>
    <div class="actions" style="margin-top:14px"><button class="btn primary" @click="loadProductionProjection">重试读取</button></div>
  </div>
</template>
