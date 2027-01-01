<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useProjectStore } from '../stores/projectStore'
import { useProjectLibraryStore } from '../stores/projectLibraryStore'
import { assistantHeading, draftValueText, presentAssistantSession, repairRiskLabel } from '../presentation/assistantPresentation'
import { assistantProductionNextStep, type HomeNextStep } from '../presentation/homeNextStep'
import { areaOf, tabName } from '../presentation/workspaceAreas'
import { setupChangeRequest, setupPathLabel } from '../presentation/assistantIntent'
import { productErrorMessage, repairExecutionLabel, sanitizeProductText } from '../presentation/productLanguage'
import { buildJarvisBriefing, carryJarvisReply, clearJarvisReplyCarry, jarvisContextFromProject, resolveJarvisIntent, takeJarvisReply, type JarvisAction, type JarvisContext, type JarvisGlobalSummary, type JarvisOperation, type JarvisReply } from '../presentation/jarvis'
import type { AssistantPresentation } from '../presentation/assistantPresentation'
import type { AssistantRepairPlan, SetupChangeDraft } from '../../application/contracts'

type AssistantPhase = 'PROPOSAL_READY' | 'AWAITING_AUTHORIZATION' | 'EXECUTING' | 'EXECUTED' | 'POST_VERIFYING' | 'VERIFY_INCOMPLETE' | 'OUTCOME_UNKNOWN' | 'OUTCOME_NOT_EXECUTED' | 'VERIFICATION_FAILED' | 'VERIFIED' | 'FAILED'

const props = withDefaults(defineProps<{ collapsed: boolean; scope?: 'project' | 'global'; globalSummary?: JarvisGlobalSummary | null }>(), { scope: undefined, globalSummary: null })
const emit = defineEmits<{ toggle: [] }>()
const route = useRoute()
const router = useRouter()
const store = useProjectStore()
const question = ref('')
const lastQuestion = ref('')
const sending = ref(false)
const evidenceOpen = ref(false)
const presentation = ref<AssistantPresentation | null>(null)
const productionStep = ref<HomeNextStep | null>(null)
const runReportSummary = ref<JarvisContext['runReport']>(null)
let runReportRequestId = 0
function carryReply(reply: JarvisReply) {
  carryJarvisReply(reply)
}
const jarvisReply = ref<JarvisReply | null>(takeJarvisReply())
let dockMounted = true
onUnmounted(() => { dockMounted = false })
const proposal = ref<AssistantRepairPlan | null>(null)
const proposalOpen = ref(false)
const proposalMessage = ref('')
const assistantError = ref('')
const assistantPhase = ref<AssistantPhase>('PROPOSAL_READY')
const executionBeforeRevision = ref<number | null>(null)
const unknownCommandKey = ref<'assistant-execute' | 'assistant-reverify'>('assistant-execute')
const checkpointBusy = ref(false)
const checkpointNotice = computed(() => {
  const status = store.assistantCheckpoint?.status
  if (status === 'CHECKPOINT_STALE') return '作品记录在这次回答后有了新的变化，下面的依据可能已经过时。请按最新记录重新提问。'
  if (status === 'SAFE') return '已核对：作品记录自这份回答以来没有变化，回答仍然有效。'
  return ''
})
async function verifyCheckpoint() {
  if (checkpointBusy.value) return
  checkpointBusy.value = true
  assistantError.value = ''
  try {
    const result = await store.resumeAssistantCheckpoint()
    if (!result) assistantError.value = '这份回答没有可核对的记录存档，请重新提问。'
  } catch (error) {
    assistantError.value = productErrorMessage(error, '暂时无法核对这份回答是否仍然有效，请稍后重试。')
  } finally {
    checkpointBusy.value = false
  }
}
async function reaskFromLatest() {
  if (!lastQuestion.value || sending.value) return
  question.value = lastQuestion.value
  await send()
}
const draftOpen = ref(false)
const draftBusy = ref(false)
const draftError = ref('')
const draftTarget = ref<'BookPlan' | 'VolumePlan'>('BookPlan')
const planDraft = ref<{ generated: SetupChangeDraft, words: string, changeId: string } | null>(null)

const volumeId = computed(() => typeof route.params.volumeId === 'string' ? route.params.volumeId : undefined)
const displayedVolumeId = ref<string>()
function showClosingConditions() {
  const target = document.getElementById('volume-closing-conditions') ?? document.getElementById('volume-workspace')
  target?.scrollIntoView({ block: 'start' })
}

const projectScope = computed(() => {
  const metaScope = route.meta?.scope
  if (props.scope) return props.scope === 'project'
  if (metaScope) return metaScope === 'project'
  return Boolean(store.currentProjectId)
})
const globalPageLabel = computed(() => {
  if (route.name === 'projects') return '作品库'
  if (route.name === 'new-project') return '新建作品'
  if (route.name === 'settings') return '应用设置'
  return '全应用总控'
})
const context = computed(() => {
  if (!projectScope.value) return globalPageLabel.value
  if (route.name === 'project-settings') return '作品设置'
  const place = areaOf(route.name)
  if (!place) return '当前作品'
  return place.area.label === place.tab.label ? place.area.label : `${place.area.label} · ${place.tab.label}`
})
const projectTitle = computed(() => projectScope.value ? (store.project?.title?.trim() || '当前作品') : '全应用')
const jarvisContext = computed<JarvisContext>(() => {
  if (!projectScope.value) return { scope: 'global', global: props.globalSummary ?? null, page: globalPageLabel.value }
  const overview = store.overview
  return jarvisContextFromProject(store.project, {
    pendingDecisionCount: store.pendingDecisionCount ?? overview?.pendingDecisionCount ?? 0,
    latestChapter: overview?.recentChapters?.[0]?.number ?? null,
    currentVolume: overview?.currentVolume ? { number: overview.currentVolume.number, title: overview.currentVolume.title } : null,
    health: overview?.healthSummary ? { label: overview.healthSummary.label, note: overview.healthSummary.note } : null,
    monthlyBudget: store.settings?.monthlyBudget ?? null,
    page: context.value,
    global: props.globalSummary ?? null,
    runReport: runReportSummary.value,
  })
})
watch([projectScope, () => store.currentProjectId], async ([scope, projectId]) => {
  const requestId = ++runReportRequestId
  runReportSummary.value = null
  if (!scope || !projectId || typeof store.queryWorkRunReport !== 'function') return
  const requestedProjectId = projectId
  try {
    const report = await store.queryWorkRunReport()
    if (requestId !== runReportRequestId || store.currentProjectId !== requestedProjectId || !dockMounted) return
    const summary = report.summary
    runReportSummary.value = {
      calls: summary.calls,
      failedCalls: summary.failedCalls,
      actualCostCents: summary.actualCostCents,
      firstPassRate: summary.firstPassRate,
      firstPassChapters: summary.firstPassChapters,
      receiptChapters: summary.receiptChapters,
      qualityAverage: summary.qualityAverage,
      humanityAverage: summary.humanityAverage,
      selfHealActionCount: summary.selfHealActionCount,
      pendingDecisionCount: summary.pendingDecisionCount,
      failureClasses: summary.failureClasses,
    }
  } catch { /* assistant answers with navigation when the report is unavailable */ }
}, { immediate: true })
const jarvisBriefing = computed(() => buildJarvisBriefing(jarvisContext.value))
// 概览页只带作品进度与费用，不带月预算；进入作品后按需读取一次只读设置，
// 让 Jarvis 的费用/预算回答与设置页保持一致，读取失败不影响其他信息。
watch([projectScope, () => store.currentProjectId], async ([scope, projectId]) => {
  if (!scope || !projectId || store.settings || typeof store.loadSettings !== 'function') return
  try { await store.loadSettings() } catch { /* 预算未知时保留费用信息 */ }
}, { immediate: true })
const placeholder = computed(() => {
  if (!projectScope.value) return '问 Jarvis：打开作品库、切换作品、新建作品……'
  const name = tabName(route.name)
  return name === 'volumes' ? '问问这一卷还缺什么、为什么卡住……' : name === 'production' ? '问问这一章的设定、冲突或修改建议……' : '问问这部作品的进展、问题或下一步……'
})
async function executeJarvisOperation(operation: JarvisOperation, base: JarvisReply): Promise<JarvisReply> {
  try {
    if (operation.kind === 'create_work') {
      const library = useProjectLibraryStore()
      const receipt = await library.runCommand('jarvis-create-work', {
        type: 'project_create_from_idea',
        payload: {
          title: operation.title,
          idea: operation.idea,
          mode: operation.mode,
          platform: operation.platform,
          length: operation.length,
          forbidden: operation.forbidden,
          tags: operation.tags,
        },
      })
      if (receipt.finalStatus !== 'committed' || !receipt.projectId) {
        return { title: 'Jarvis · 作品未创建', answer: receipt.message || '创建未完成，请查看新建作品页的提示。', actions: [{ label: '打开新建作品', to: '/projects/new' }] }
      }
      const projectId = receipt.projectId
      const done: JarvisReply = {
        title: 'Jarvis · 作品已创建',
        answer: `已创建《${operation.title || '未命名作品'}》（${operation.platform} · ${operation.mode === 'AUTO' ? '全自动' : '导演'}模式），正在打开故事方向并生成三份候选。`,
        points: [`故事想法：${operation.idea.slice(0, 80)}`, operation.forbidden ? `不希望出现：${operation.forbidden}` : '未设置额外排除项'],
        actions: [{ label: '打开故事方向', to: `/projects/${projectId}/directions` }],
      }
      carryReply(done)
      await router.push(`/projects/${projectId}/directions?generate=1`)
      return done
    }
    const projectId = store.currentProjectId
    if (!projectId) return { title: 'Jarvis · 需要先打开作品', answer: '请先打开或新建一部作品，再执行这项创作动作。', actions: [{ label: '打开作品库', to: '/projects' }] }
    if (operation.kind === 'generate_directions') {
      const receipt = await store.runCommand('jarvis-directions', { type: 'story_directions_generate', projectId, payload: {} })
      if (receipt.finalStatus !== 'committed') return { title: 'Jarvis · 故事方向未生成', answer: receipt.message || '生成未完成，请查看故事方向页的提示。', actions: [{ label: '打开故事方向', to: `/projects/${projectId}/directions` }] }
      try { await store.loadDirections(true) } catch { /* the receipt already proves generation succeeded */ }
      const count = store.directions?.pitches?.length ?? 0
      const done: JarvisReply = {
        title: 'Jarvis · 故事方向已生成',
        answer: `已生成${count ? ` ${count} 份` : ''}故事方向，可以在故事方向页选择一份，或直接说“采用第 1 个方向”。`,
        actions: [{ label: '打开故事方向', to: `/projects/${projectId}/directions` }],
      }
      carryReply(done)
      await router.push(`/projects/${projectId}/directions`)
      return done
    }
    if (operation.kind === 'select_pitch') {
      await store.loadDirections(true)
      const pitches = store.directions?.pitches ?? []
      if (!pitches.length) return { title: 'Jarvis · 还没有故事方向', answer: '这部作品还没有可用的故事方向，先说“生成故事方向”。', actions: [{ label: '打开故事方向', to: `/projects/${projectId}/directions` }] }
      const target = typeof operation.choice === 'number'
        ? pitches[operation.choice - 1]
        : (pitches.find(pitch => pitch.recommended) ?? pitches[0])
      if (!target) return { title: 'Jarvis · 没有这个方向', answer: `当前只有 ${pitches.length} 份故事方向，请说第 1 到第 ${pitches.length} 个。`, actions: [{ label: '打开故事方向', to: `/projects/${projectId}/directions` }] }
      const receipt = await store.runCommand('jarvis-pitch-select', { type: 'pitch_select', projectId, payload: { pitchIds: [target.id], mode: 'single' } })
      if (receipt.finalStatus !== 'committed') return { title: 'Jarvis · 方向未采用', answer: receipt.message || '选择未完成，请查看故事方向页的提示。', actions: [{ label: '打开故事方向', to: `/projects/${projectId}/directions` }] }
      const done: JarvisReply = {
        title: 'Jarvis · 已采用故事方向',
        answer: `已采用《${target.name}》，并进入故事核心。`,
        actions: [{ label: '打开故事核心', to: `/projects/${projectId}/setup` }],
      }
      carryReply(done)
      await router.push(`/projects/${projectId}/setup`)
      return done
    }
    if (operation.kind === 'approve_opening') {
      const receipt = await store.runCommand('jarvis-opening-ready', { type: 'opening_ready', payload: { approved: true } })
      if (receipt.finalStatus !== 'committed') return { title: 'Jarvis · 开篇未确认', answer: receipt.message || '确认未完成，请查看开篇准备页的提示。', actions: [{ label: '打开开篇准备', to: `/projects/${projectId}/opening` }] }
      try { await store.loadOpeningReady(true) } catch { /* the receipt already proves confirmation succeeded */ }
      return { title: 'Jarvis · 开篇准备已确认', answer: '已确认开篇准备并生成第一章最小规划。下一步可以说“进入正式创作”。', actions: [{ label: '打开开篇准备', to: `/projects/${projectId}/opening` }] }
    }
    const receipt = await store.runCommand('jarvis-opening-start', { type: 'opening_start_creating', payload: {} })
    if (receipt.finalStatus !== 'committed') return { title: 'Jarvis · 未进入正式创作', answer: receipt.message || '启动未完成，请查看开篇准备页的提示。', actions: [{ label: '打开开篇准备', to: `/projects/${projectId}/opening` }] }
    const done: JarvisReply = { title: 'Jarvis · 已进入正式创作', answer: '已进入正式创作，正在打开写作页。', actions: [{ label: '打开写作页', to: `/projects/${projectId}/production` }] }
    carryReply(done)
    await router.push(`/projects/${projectId}/production`)
    return done
  } catch (error) {
    return { ...base, title: 'Jarvis · 操作未完成', answer: productErrorMessage(error, '这项操作未完成，请稍后重试。'), points: undefined, operation: undefined }
  }
}

async function tryJarvis(text: string) {
  const resolution = resolveJarvisIntent(text, jarvisContext.value)
  if (!resolution.handled || !resolution.reply) return false
  productionStep.value = null
  presentation.value = null
  jarvisReply.value = resolution.reply
  question.value = ''
  assistantError.value = ''
  if (resolution.reply.navigateTo) {
    const nextId = resolution.reply.navigateTo.match(/^\/projects\/([^/]+)/)?.[1]
    const currentId = typeof route.params.id === 'string' ? route.params.id : undefined
    const crossesDockKey = Boolean(nextId && nextId !== 'new' && nextId !== currentId)
    if (crossesDockKey) carryReply(resolution.reply)
    await router.push(resolution.reply.navigateTo)
    if (crossesDockKey && dockMounted) clearJarvisReplyCarry()
  }
  if (resolution.reply.operation) {
    jarvisReply.value = await executeJarvisOperation(resolution.reply.operation, resolution.reply)
  }
  return true
}
async function askJarvis(command: string) {
  if (sending.value || draftBusy.value) return
  question.value = command
  await send()
}
function openJarvisAction(action: JarvisAction) {
  void router.push(action.to)
}
const proposalState = computed(() => store.commandState('assistant-plan'))
const authorizationState = computed(() => store.commandState('assistant-authorize'))
const executionState = computed(() => store.commandState('assistant-execute'))
const displayScopes = (values: unknown) => Array.isArray(values)
  ? values.map(value => sanitizeProductText(value, '当前作品')).filter(Boolean).join('、') || '当前作品'
  : '当前作品'

async function send() {
  const text = question.value.trim()
  if (!text || sending.value) return
  sending.value = true
  lastQuestion.value = text
  productionStep.value = null
  jarvisReply.value = null
  assistantError.value = ''
  const projectId = store.currentProjectId
  try {
    if (projectScope.value && projectId && /该写哪一?章|该写第几章|现在写哪一?章|下一章怎么开始|怎么继续写|如何继续创作|写作为什么停|当前为什么停|这章为什么停/.test(text)) {
      const [revision, production] = await Promise.all([store.refreshProjectRevision(projectId), store.loadProduction(true)])
      if (projectId !== store.currentProjectId) return
      if (revision == null || !store.overview) throw new Error('当前无法核对最新创作进度。')
      productionStep.value = assistantProductionNextStep(store.overview, production)
      presentation.value = null
      question.value = ''
      return
    }
    if (await tryJarvis(text)) return
    if (!projectScope.value || !projectId) {
      jarvisReply.value = {
        title: 'Jarvis · 全应用总控',
        answer: '先打开或新建一部作品，我就能够继续查看它的进度、卡点、记忆和决定。',
        actions: [{ label: '打开作品库', to: '/projects' }, { label: '新建作品', to: '/projects/new' }],
      }
      question.value = ''
      return
    }
    const requestedVolumeId = volumeId.value
    const session = await store.supportSession(text, 'DIAGNOSE', requestedVolumeId)
    if (projectId !== store.currentProjectId || requestedVolumeId !== volumeId.value) return
    if (session) {
      presentation.value = presentAssistantSession(session)
      displayedVolumeId.value = requestedVolumeId
      evidenceOpen.value = false
    }
    question.value = ''
    assistantError.value = ''
  } catch (error) {
    assistantError.value = productErrorMessage(error, '暂时无法核对当前作品，请稍后重试。')
  } finally {
    sending.value = false
  }
}

async function prepareProposal() {
  const text = lastQuestion.value || question.value.trim()
  if (!text || proposalState.value.status === 'submitting') return
  proposalMessage.value = ''
  assistantError.value = ''
  try {
    proposal.value = await store.prepareAssistantRepair(text)
    assistantPhase.value = proposal.value.action === 'EXECUTABLE' ? 'AWAITING_AUTHORIZATION' : 'PROPOSAL_READY'
    proposalOpen.value = true
  } catch (error) {
    proposal.value = null
    proposalOpen.value = true
    assistantPhase.value = 'FAILED'
    proposalMessage.value = productErrorMessage(error, '暂时无法核对修改范围，请刷新当前作品后重试。')
  }
}

async function authorizeProposal() {
  if (assistantPhase.value !== 'AWAITING_AUTHORIZATION' || !proposal.value || proposal.value.action !== 'EXECUTABLE' || ['submitting','accepted','processing'].includes(authorizationState.value.status)) return
  executionBeforeRevision.value = store.project?.revision ?? null
  assistantPhase.value = 'EXECUTING'
  unknownCommandKey.value = 'assistant-execute'
  proposalMessage.value = '正在执行修改。'
  try {
    const receipt = await store.authorizeAssistantRepair(proposal.value)
    if (receipt.receipt?.status === 'REPAIR_VERIFICATION_INCOMPLETE') {
      assistantPhase.value = 'VERIFY_INCOMPLETE'
      proposalMessage.value = '修复已执行，但核对不完整。你可以重新核对现有结果记录；系统不会再次执行修复。'
      return
    }
    if (receipt.finalStatus !== 'committed') {
      const label = receipt.receipt?.status === 'REPAIR_VERIFICATION_FAILED'
        ? repairExecutionLabel(receipt.receipt)
        : ''
      assistantPhase.value = label === '已执行，核验未通过' ? 'VERIFICATION_FAILED' : 'FAILED'
      proposalMessage.value = label
        ? `${label}；请查看修复结果记录。`
        : '修复执行未完成，请先刷新当前作品后再试。'
      return
    }
    assistantPhase.value = 'EXECUTED'
    proposalMessage.value = '修改已执行，正在重新核对结果。'
    await new Promise(resolve => setTimeout(resolve, 800))
    assistantPhase.value = 'POST_VERIFYING'
    await store.refresh()
    const afterRevision = store.project?.revision ?? null
    const formalReceiptVerified = receipt.receipt?.status === 'REPAIR_VERIFIED'
    if (afterRevision == null || !formalReceiptVerified) {
      assistantPhase.value = 'VERIFY_INCOMPLETE'
      proposalMessage.value = '正式修改已经提交，但当前无法确认核对结果。请重新核对现有结果记录，不会再次执行修改。'
      return
    }
    assistantPhase.value = 'VERIFIED'
    proposalMessage.value = '修改已完成，并已重新核对结果。'
  } catch (error) {
    const authorization = store.commandState('assistant-authorize')
    if (authorization.confirmation === 'pending') {
      assistantPhase.value = 'AWAITING_AUTHORIZATION'
      proposalMessage.value = authorization.message
      return
    }
    const outcome = store.commandState('assistant-execute')
    if (outcome.repairOutcome === 'unknown') {
      assistantPhase.value = 'OUTCOME_UNKNOWN'
      proposalMessage.value = outcome.message
      return
    }
    if (outcome.repairOutcome === 'not_executed') {
      assistantPhase.value = 'OUTCOME_NOT_EXECUTED'
      proposalMessage.value = outcome.message
      return
    }
    assistantPhase.value = 'FAILED'
    proposalMessage.value = productErrorMessage(error, '修改没有完成，请先刷新当前作品后再试。')
  }
}

async function requeryAuthorization() {
  proposalMessage.value = '正在重新读取授权结果记录；不会再次提交授权。'
  await store.confirmCommandResult('assistant-authorize')
  const state = store.commandState('assistant-authorize')
  proposalMessage.value = state.confirmation === 'confirmed'
    ? '授权结果记录已确认；你可以继续执行这项一次性修复。'
    : state.message
}

async function reverifyProposal() {
  if (assistantPhase.value !== 'VERIFY_INCOMPLETE' || !proposal.value || proposal.value.action !== 'EXECUTABLE') return
  assistantPhase.value = 'POST_VERIFYING'
  unknownCommandKey.value = 'assistant-reverify'
  proposalMessage.value = '正在重新读取正式结果记录并核对；不会再次执行修改。'
  try {
    const receipt = await store.reverifyAssistantRepair(proposal.value)
    if (receipt.receipt?.status === 'REPAIR_VERIFICATION_INCOMPLETE') {
      assistantPhase.value = 'VERIFY_INCOMPLETE'
      proposalMessage.value = '修复已执行，但核对仍不完整。可以稍后重新核对现有结果记录。'
      return
    }
    if (receipt.finalStatus === 'committed' && receipt.receipt?.status === 'REPAIR_VERIFIED') {
      assistantPhase.value = 'VERIFIED'
      proposalMessage.value = '修改已完成，并已重新核对结果。'
      return
    }
    const label = receipt.receipt?.status === 'REPAIR_VERIFICATION_FAILED'
      ? repairExecutionLabel(receipt.receipt)
      : ''
    assistantPhase.value = label === '已执行，核验未通过' ? 'VERIFICATION_FAILED' : 'FAILED'
    proposalMessage.value = label
      ? `${label}；请查看修复结果记录。`
      : '结果记录核对暂不可用；请重新读取当前作品，不要重新提交正式修改。'
  } catch (error) {
    const outcome = store.commandState('assistant-reverify')
    if (outcome.repairOutcome === 'unknown') {
      assistantPhase.value = 'OUTCOME_UNKNOWN'
      proposalMessage.value = outcome.message
      return
    }
    if (outcome.repairOutcome === 'not_executed') {
      assistantPhase.value = 'OUTCOME_NOT_EXECUTED'
      proposalMessage.value = outcome.message
      return
    }
    assistantPhase.value = 'VERIFY_INCOMPLETE'
    proposalMessage.value = productErrorMessage(error, '结果记录核对暂不可用；可稍后重新读取当前作品，不会再次执行正式修改。')
  }
}

async function requeryProposalOutcome() {
  if (!proposal.value || proposal.value.action !== 'EXECUTABLE') return
  assistantPhase.value = 'POST_VERIFYING'
  proposalMessage.value = '正在重新读取现有正式结果记录；不会再次提交修改。'
  try {
    const receipt = await store.requeryAssistantRepair(proposal.value, unknownCommandKey.value)
    if (receipt?.receipt?.status === 'REPAIR_VERIFICATION_INCOMPLETE') {
      assistantPhase.value = 'VERIFY_INCOMPLETE'
      proposalMessage.value = '修复已执行，但核对不完整。可以重新核对现有结果记录；不会再次执行正式修改。'
      return
    }
    if (receipt?.receipt?.status === 'REPAIR_VERIFIED') {
      assistantPhase.value = 'VERIFIED'
      proposalMessage.value = '修改已完成，并已从正式结果记录核对通过。'
      return
    }
    if (receipt?.receipt?.status === 'REPAIR_VERIFICATION_FAILED') {
      assistantPhase.value = repairExecutionLabel(receipt.receipt) === '已执行，核验未通过' ? 'VERIFICATION_FAILED' : 'FAILED'
      proposalMessage.value = `${repairExecutionLabel(receipt.receipt)}；请查看修复结果记录。`
      return
    }
  } catch {
    // Keep the outcome unknown until the durable projection can be read.
  }
  const outcome = store.commandState(unknownCommandKey.value)
  if (outcome.repairOutcome === 'not_executed') {
    assistantPhase.value = 'OUTCOME_NOT_EXECUTED'
    proposalMessage.value = outcome.message
  } else {
    assistantPhase.value = 'OUTCOME_UNKNOWN'
    proposalMessage.value = outcome.message || '修复结果仍待确认。请重新读取现有正式结果记录；系统不会自动再次执行。'
  }
}

const assistantPhaseLabel = computed(() => ({
  PROPOSAL_READY: '修改方案已生成',
  AWAITING_AUTHORIZATION: '等待你的确认',
  EXECUTING: '正在执行修改',
  EXECUTED: '修改已执行',
  POST_VERIFYING: '正在重新核对',
  VERIFY_INCOMPLETE: '已执行，验证不完整',
  OUTCOME_UNKNOWN: '结果待确认',
  OUTCOME_NOT_EXECUTED: '已确认尚未执行',
  VERIFICATION_FAILED: '已执行，核验未通过',
  VERIFIED: '修改已完成并核对通过',
  FAILED: '修改未完成',
}[assistantPhase.value]))

async function draftPlanningChange() {
  const projectId = store.currentProjectId
  const words = question.value.trim() || lastQuestion.value
  if (!projectId || !words || draftBusy.value) return
  draftBusy.value = true
  draftError.value = ''
  planDraft.value = null
  try {
    const result = await store.draftSetupChange(words, draftTarget.value)
    if (store.currentProjectId !== projectId) return
    if (!result.draft) {
      draftError.value = result.reason === 'BOOK_PLAN_NOT_CONFIRMED'
        ? '请先确认全书规划，再起草修改。'
        : result.reason === 'VOLUME_PLAN_NOT_CONFIRMED'
          ? '请先确认本卷规划，再起草修改。'
          : '没有得到可核对的规划草案，请补充具体的修改要求。'
      return
    }
    planDraft.value = {
      generated: result.draft,
      words,
      changeId: `change:${projectId}:${crypto.randomUUID()}`,
    }
  } catch (error) {
    if (store.currentProjectId === projectId) {
      draftError.value = productErrorMessage(error, '暂时无法起草规划修改，请重试。')
    }
  } finally {
    draftBusy.value = false
  }
}

async function submitPlanningDraft() {
  const projectId = store.currentProjectId
  const draft = planDraft.value
  if (!projectId || !draft || draftBusy.value) return
  draftBusy.value = true
  draftError.value = ''
  try {
    const receipt = await store.runCommand('assistant-change-proposal', {
      type: 'change_request_create',
      projectId,
      payload: setupChangeRequest(draft.changeId, draft.generated, draft.words),
    })
    if (store.currentProjectId !== projectId) return
    if (receipt.finalStatus !== 'committed') {
      draftError.value = '修改申请尚未确认，请在版本与变更记录核对。'
      return
    }
    draftOpen.value = false
    planDraft.value = null
    router.push({ path: `/projects/${projectId}/history`, query: { changeRequestId: draft.changeId } })
  } catch (error) {
    if (store.currentProjectId === projectId) {
      draftError.value = productErrorMessage(error, '暂时无法确认修改申请，请核对当前作品后重试。')
    }
  } finally {
    draftBusy.value = false
  }
}

function startConversation() {
  if (draftBusy.value) return
  draftOpen.value = false
  draftError.value = ''
  planDraft.value = null
  presentation.value = null
  productionStep.value = null
  jarvisReply.value = null
  proposal.value = null
  proposalOpen.value = false
  proposalMessage.value = ''
  assistantError.value = ''
  assistantPhase.value = 'PROPOSAL_READY'
  executionBeforeRevision.value = null
  evidenceOpen.value = false
  lastQuestion.value = ''
}
</script>

<template>
  <aside class="prototype-assistant" :class="{ collapsed }" aria-label="项目助手" :data-assistant-state="assistantPhase">
    <div class="prototype-assistanthead">
      <div class="prototype-logo" style="width:30px;height:30px;border-radius:9px">墨</div>
      <div class="prototype-atitle"><strong>Jarvis</strong><small v-if="projectScope">当前作品：{{ projectTitle }} · 正在看：{{ context }}</small><small v-else>全应用总控 · 正在看：{{ context }}</small></div>
      <div class="prototype-assistanttools"><button class="prototype-iconbtn" type="button" title="新对话" @click="startConversation">＋</button></div>
      <button class="prototype-iconbtn" type="button" :title="collapsed ? '展开助手' : '折叠助手'" :aria-label="collapsed ? '展开助手' : '折叠助手'" @click="emit('toggle')">{{ collapsed ? '‹' : '›' }}</button>
    </div>

    <div class="prototype-messages">
      <template v-if="productionStep && store.currentProjectId">
        <div class="prototype-msg user">{{ lastQuestion }}</div>
        <div class="prototype-msg assistantmsg">
          <div class="prototype-answercard">
            <h4>{{ productionStep.title }}</h4>
            <p>{{ productionStep.note }}</p>
            <RouterLink class="prototype-btn" :to="`/projects/${store.currentProjectId}${productionStep.path}`">{{ productionStep.action }}</RouterLink>
          </div>
        </div>
      </template>
      <template v-else-if="presentation && (!presentation.showVolumeClose || displayedVolumeId === volumeId)">
        <div class="prototype-msg user">{{ lastQuestion }}</div>
        <div class="prototype-msg assistantmsg"><div class="prototype-answercard"><h4>{{ assistantHeading(presentation.status) }}</h4><p>{{ presentation.answer }}</p><button v-if="presentation.showVolumeClose && volumeId && displayedVolumeId === volumeId" class="prototype-btn" type="button" @click="showClosingConditions">查看本卷关闭条件</button><details v-if="presentation.steps?.length" class="prototype-steps"><summary>查了哪几步</summary><ol><li v-for="(step, index) in presentation.steps" :key="index">{{ step }}</li></ol></details><div v-if="presentation.evidence.length" class="prototype-evidence"><span>依据来自当前作品记录</span><button class="prototype-link" type="button" @click="evidenceOpen = !evidenceOpen">{{ evidenceOpen ? '收起依据' : '查看依据' }}</button></div><div v-if="evidenceOpen" class="prototype-proposal"><strong>已核对的依据</strong><p v-for="item in presentation.evidence" :key="`${item.label}-${item.source ?? ''}`">{{ item.label }} · {{ item.detail }}</p></div><div class="prototype-proposal"><strong>这份回答是否仍然有效</strong><p v-if="checkpointNotice">{{ checkpointNotice }}</p><p v-else>作品改动后，这份回答的依据可能过时，可以现在核对。</p><button v-if="!store.assistantCheckpoint" class="prototype-btn" type="button" :disabled="checkpointBusy" @click="verifyCheckpoint">{{ checkpointBusy ? '正在核对…' : '核对记录是否有更新' }}</button><button v-if="store.assistantCheckpoint?.status === 'CHECKPOINT_STALE'" class="prototype-btn primary" type="button" @click="reaskFromLatest">按最新记录重新提问</button></div><div class="prototype-proposal"><strong>需要修改时</strong><p>我可以整理一份修改方案，但不会直接改动已经确认的故事事实。</p><button class="prototype-btn" type="button" @click="prepareProposal">查看修改方案</button></div></div></div>
      </template>
      <template v-else-if="jarvisReply">
        <div v-if="lastQuestion" class="prototype-msg user">{{ lastQuestion }}</div>
        <div class="prototype-msg assistantmsg">
          <div class="prototype-answercard" data-jarvis-reply>
            <h4>{{ jarvisReply.title }}</h4>
            <p>{{ jarvisReply.answer }}</p>
            <ul v-if="jarvisReply.points?.length" style="margin:8px 0 0;padding-left:18px;color:var(--prototype-muted);font-size:13px;line-height:1.6"><li v-for="point in jarvisReply.points" :key="point">{{ point }}</li></ul>
            <div v-if="jarvisReply.actions?.length" class="prototype-composerbar" style="margin-top:10px"><button v-for="action in jarvisReply.actions" :key="action.label + action.to" class="prototype-btn" type="button" @click="openJarvisAction(action)">{{ action.label }}</button></div>
          </div>
        </div>
      </template>
      <div v-else class="prototype-msg assistantmsg"><div class="prototype-answercard" data-jarvis-briefing><h4>{{ jarvisBriefing.title }}</h4><p v-for="line in jarvisBriefing.lines" :key="line">{{ line }}</p><p v-if="jarvisBriefing.next"><strong>{{ jarvisBriefing.next.title }}</strong> {{ jarvisBriefing.next.note }}</p><p>可以直接让我带你去页面，或者问当前状态和下一步；涉及正式修改时，我会先给方案并等你确认。</p><div v-if="jarvisBriefing.next" class="prototype-composerbar" style="margin-top:8px"><button class="prototype-btn primary" type="button" @click="openJarvisAction({ label: jarvisBriefing.next.action, to: jarvisBriefing.next.to })">{{ jarvisBriefing.next.action }}</button></div><div class="prototype-evidence"><span>你正在看：{{ context }}</span><span>Jarvis 在线</span></div><div style="display:flex;flex-wrap:wrap;gap:6px;margin-top:10px"><button v-for="command in jarvisBriefing.suggestions" :key="command" class="prototype-btn" type="button" :disabled="sending" @click="askJarvis(command)">{{ command }}</button></div></div></div>
      <div v-if="assistantError" class="prototype-msg assistantmsg" role="alert"><div class="prototype-answercard"><h4>暂时无法完成查询</h4><p>{{ assistantError }}</p><button class="prototype-btn" type="button" @click="assistantError = ''">知道了</button></div></div>
    </div>

    <div v-if="proposalOpen" class="prototype-assistant-plan">
      <div v-if="proposal" class="prototype-answercard">
        <div class="prototype-plan-title"><strong>修改方案</strong><span class="prototype-badge" :class="assistantPhase === 'VERIFIED' ? 'brand' : ['FAILED','VERIFY_INCOMPLETE','OUTCOME_UNKNOWN','OUTCOME_NOT_EXECUTED','VERIFICATION_FAILED'].includes(assistantPhase) ? 'warn' : 'brand'">{{ assistantPhaseLabel }}</span></div>
        <p>{{ sanitizeProductText(proposal.diagnosis?.claim, '已完成当前作品记录核对。') }}</p>
        <div class="prototype-plan-grid"><span>影响范围</span><strong>{{ displayScopes(proposal.affectedScopes) }}</strong><span>风险</span><strong>{{ repairRiskLabel(proposal.riskLevel) }}</strong><span>执行前备份</span><strong>{{ proposal.requiresBackup ? '需要' : '不需要' }}</strong></div>
        <p v-if="proposalMessage" class="prototype-plan-message">{{ proposalMessage }}</p>
        <div class="prototype-composerbar"><button class="prototype-btn" type="button" @click="proposalOpen = false">暂不处理</button><button v-if="proposal.action === 'EXECUTABLE' && assistantPhase === 'AWAITING_AUTHORIZATION' && authorizationState.confirmation === 'pending'" class="prototype-btn primary" type="button" @click="requeryAuthorization">重新读取授权结果</button><button v-else-if="proposal.action === 'EXECUTABLE' && assistantPhase === 'AWAITING_AUTHORIZATION'" class="prototype-btn primary" type="button" :disabled="proposalState.status !== 'committed' || ['submitting','accepted','processing'].includes(authorizationState.status) || executionState.status === 'submitting'" @click="authorizeProposal">{{ authorizationState.confirmation === 'confirmed' ? '继续执行已授权修复' : '确认执行' }}</button><button v-else-if="proposal.action === 'EXECUTABLE' && assistantPhase === 'VERIFY_INCOMPLETE'" class="prototype-btn primary" type="button" @click="reverifyProposal">重新核对现有结果记录</button><button v-else-if="proposal.action === 'EXECUTABLE' && assistantPhase === 'OUTCOME_UNKNOWN'" class="prototype-btn primary" type="button" @click="requeryProposalOutcome">重新读取现有结果记录</button><button v-else-if="proposal.action === 'EXECUTABLE' && assistantPhase === 'OUTCOME_NOT_EXECUTED'" class="prototype-btn" type="button" @click="router.push(`/projects/${store.currentProjectId}/production`)">前往写作页核对执行状态</button><button v-else-if="proposal.action !== 'EXECUTABLE'" class="prototype-btn" type="button" @click="router.push(`/projects/${store.currentProjectId}/history`)">进入变更记录</button></div>
      </div>
      <p v-else class="prototype-plan-message">{{ proposalMessage }}</p>
    </div>

    <div v-if="draftOpen" class="prototype-assistant-plan" aria-label="规划修改草案">
      <div class="prototype-answercard">
        <div class="prototype-plan-title"><strong>规划修改草案</strong></div>
        <label class="field">
          <span class="field-label">起草目标</span>
          <select v-model="draftTarget" class="select" :disabled="draftBusy" @change="planDraft = null; draftError = ''">
            <option value="BookPlan">全书规划</option>
            <option value="VolumePlan">本卷规划</option>
          </select>
        </label>
        <div v-for="item in planDraft?.generated.items ?? []" :key="item.path" class="field">
          <strong>{{ setupPathLabel(item.path) }}</strong>
          <span class="muted">原来 {{ draftValueText(item.before) }}</span>
          <label v-if="typeof item.after === 'string'">改成<textarea v-model="item.after" class="textarea" rows="2" :disabled="draftBusy" /></label>
          <span v-else>改成 {{ draftValueText(item.after) }}</span>
        </div>
        <p v-if="draftError" role="alert">{{ draftError }}</p>
        <div class="prototype-composerbar">
          <button class="prototype-btn" type="button" :disabled="draftBusy" @click="draftOpen = false">关闭</button>
          <button v-if="planDraft" class="prototype-btn primary" type="button" :disabled="draftBusy" @click="submitPlanningDraft">提交修改申请</button>
          <button v-else class="prototype-btn primary" type="button" :disabled="draftBusy || (!question.trim() && !lastQuestion)" @click="draftPlanningChange">生成草案</button>
        </div>
        <p v-if="draftBusy" role="status">正在处理规划修改。</p>
      </div>
    </div>

    <div class="prototype-composer">
      <button v-if="projectScope" class="prototype-btn" type="button" :aria-expanded="draftOpen" :disabled="draftBusy || sending" @click="draftOpen = !draftOpen">起草规划修改</button>
      <div class="prototype-inputbox"><textarea v-model="question" aria-label="向项目助手提问" :placeholder="placeholder" :disabled="sending || draftBusy" @keydown.enter.exact.prevent="send" /><div class="prototype-composerbar"><span class="prototype-hint">Shift + Enter 换行</span><button class="prototype-btn primary" type="button" :disabled="!question.trim() || sending || draftBusy" @click="send">{{ sending ? '核对中…' : '发送' }}</button></div></div></div>
  </aside>
</template>
