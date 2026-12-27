<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageHeader from '../components/PageHeader.vue'
import MetricCard from '../components/MetricCard.vue'
import CommandFeedback from '../components/CommandFeedback.vue'
import ChapterLengthPicker from '../components/ChapterLengthPicker.vue'
import { withChapterLengthRange, type ChapterLengthRange } from '../presentation/chapterLength'
import { useProjectStore } from '../stores/projectStore'
import ContinuityPanel from '../components/ContinuityPanel.vue'
import type { ContinuityThreadViewProjection, VolumeDetailProjection } from '../../application/contracts'
import { productErrorMessage, sanitizeProductText, statusLabel as productStatusLabel } from '../presentation/productLanguage'
import VolumePlanningProgress from '../components/VolumePlanningProgress.vue'
import { createVolumePlanningRuntimePoller } from '../runtime/volumePlanningRuntimeSync'

const store = useProjectStore()
const route = useRoute()
const router = useRouter()
const volumeId = computed(() => String(route.params.volumeId ?? ''))
const detail = computed(() => store.volumeDetail?.volume.id === volumeId.value ? store.volumeDetail : null)
const workspaceError = ref('')
const needsVolumeRoute = ref(false)
const planRoute = computed(() => store.planningRoute?.volumeId === volumeId.value ? store.planningRoute : null)
const continuity = computed(() => store.continuityVolumeId === volumeId.value ? store.continuityProjection : null)
const continuityError = ref('')
const lifecycle = computed(() => store.volumeLifecycle?.volumeId === volumeId.value ? store.volumeLifecycle : null)
const planningState = computed(() => lifecycle.value?.planningState ?? {})
const tasks = computed(() => planRoute.value?.tasks ?? [])
const state = computed(() => store.commandState('volume-build'))
const interruptedState = computed(() => store.commandState('chapter-plan-interrupted'))
const closeState = computed(() => store.commandState('volume-close'))
const handoffState = computed(() => store.commandState('volume-handoff'))
const replanState = computed(() => store.commandState('volume-replan'))
const replanOpen = ref(false)
const replanReason = ref('')
const replanAdditionalChapters = ref<number | null>(null)
const capacityExhausted = computed(() => {
  const remaining = Number(planningState.value.remainingChapterCapacity ?? Number.NaN)
  return Number.isFinite(remaining) && remaining <= 0 && !closeReady.value
})
const directionState = computed(() => store.commandState('volume-retry-direction'))
const handoffDestinationId = computed(() => {
  const handoff = lifecycle.value?.latestHandoff
  return handoff?.fromVolumeId === volumeId.value && typeof handoff.toVolumeId === 'string'
    ? handoff.toVolumeId
    : null
})
const nextVolumePlan = computed(() => {
  const volume = detail.value?.volume
  if (!volume) return null
  const span = Math.max(1, volume.chapterEnd - volume.chapterStart + 1)
  const chapterStart = volume.chapterEnd + 1
  return {
    number: volume.number + 1,
    chapterStart,
    chapterEnd: chapterStart + span - 1,
    targetWords: volume.targetWords || 120000,
  }
})
const locked = computed(() => detail.value?.volume.status === 'LOCKED')
const chapterActionsAvailable = computed(() => !!detail.value && !locked.value && detail.value.volume.status !== 'CLOSED' && !workspaceError.value && planRoute.value?.truncated !== true)
const taskReality = computed(() => planRoute.value?.taskReality ?? [])
const realityStatus = (taskId: unknown) => { const value = taskReality.value.find(item => String(item.stateId) === String(taskId))?.value as Record<string, unknown> | undefined; return typeof value?.status === 'string' ? value.status : 'UNKNOWN' }
const tasksByClass = (taskClass: string) => tasks.value.filter(task => String(task.class) === taskClass)
const closeReady = computed(() => planningState.value.closeReadiness === 'READY')
const handoffReadiness = computed(() => {
  const close = lifecycle.value?.latestClose
  if (!close) return '待关闭'
  return closeReady.value ? statusLabel(close.nextVolumeEligibility ?? '待关闭') : '待复核'
})
const remainingTasks = computed(() => Array.isArray(planningState.value.remainingTaskIds) ? planningState.value.remainingTaskIds as string[] : [])
const responsibilities = computed(() => Array.isArray(planningState.value.unresolvedResponsibilities) ? planningState.value.unresolvedResponsibilities as Array<Record<string, unknown>> : [])
const routeReplans = computed(() => lifecycle.value?.routeReplans ?? [])
const runtimeOperation = computed(() => detail.value?.runtimeOperation ?? null)
const routeInvariants = computed(() => planRoute.value?.routeInvariants ?? [])
const exitConditions = computed(() => planRoute.value?.requiredExitConditions ?? [])
const capacityBudget = computed(() => planRoute.value?.capacityBudget ?? {})
function exitConditionLabel(condition: Record<string, unknown>) {
  const kind = String(condition.kind ?? '')
  if (kind === 'TASK_SATISFIED') return '完成本卷的关键任务'
  if (kind === 'CHAPTER_REACHED') return `写到第 ${String(condition.value ?? '—')} 章`
  if (kind === 'GOAL_SATISFIED') return '达成这一卷的目标'
  return '满足设定条件'
}
const chapterPrepareState = computed(() => store.commandState('chapter-prepare'))
const chapterPlanState = computed(() => store.commandState('chapter-plan-compile'))
const nextChapter = computed(() => detail.value?.chapters.items
  .filter(chapter => chapter.status !== 'official')
  .sort((left, right) => left.number - right.number)[0] ?? null)
const currentChapterPlan = computed(() => planRoute.value?.currentChapterPlan ?? null)
const unfinishedChapterPlan = computed(() =>
  lifecycle.value?.unfinishedChapterPlans?.find(item => item.chapterId === nextChapter.value?.id) ?? null,
)
const chapterPlanningBusy = (status: string) => ['submitting', 'accepted', 'processing'].includes(status)
type ScopeBudgetGroup = { key: string; kind: string; ref: string; estimatedTokens: number; serializedBytes: number }
const chapterBudgetFailure = computed(() => {
  const chapterScope = nextChapter.value?.id ? 'CHAPTER:' + nextChapter.value.id : ''
  return [
    store.commandState('chapter-plan-compile').contextBudget,
    store.commandState('production-start').contextBudget,
  ].find(report => report && (!chapterScope || report.scope === chapterScope))
})
function groupBudgetSources(report: typeof chapterBudgetFailure.value): ScopeBudgetGroup[] {
  const groups = new Map<string, ScopeBudgetGroup>()
  for (const source of report?.sourceSizes ?? []) {
    if (!source.adjustable || !source.selectionKind || !source.selectionRef) continue
    const key = source.selectionKind + ':' + source.selectionRef
    const group = groups.get(key) ?? {
      key,
      kind: source.selectionKind,
      ref: source.selectionRef,
      estimatedTokens: 0,
      serializedBytes: 0,
    }
    group.estimatedTokens += source.estimatedTokens
    group.serializedBytes += source.serializedBytes
    groups.set(key, group)
  }
  return [...groups.values()].sort((left, right) => left.kind.localeCompare(right.kind) || left.ref.localeCompare(right.ref))
}
const scopeBudgetGroups = computed(() => groupBudgetSources(chapterBudgetFailure.value))
const selectedScopeKeys = ref<string[]>([])
watch(chapterBudgetFailure, () => {
  selectedScopeKeys.value = scopeBudgetGroups.value.map(group => group.key)
}, { immediate: true })
const workspaceRuntimePoller = createVolumePlanningRuntimePoller({
  query: async () => {
    const value = await store.loadVolumeDetail(volumeId.value, true)
    if (!value) throw new Error('当前卷状态暂不可用。')
    return value
  },
  onProjection: (_projection: VolumeDetailProjection) => {},
  onError: () => { workspaceError.value = '卷状态暂时无法更新，请重新读取后再操作。' },
})
let workspaceMounted = false
const statusLabel = (value: unknown) => productStatusLabel(value, '待确认')
const taskClassLabel = (value: string) => ({ REQUIRED: '必须完成', OPTIONAL: '可选安排', FLEXIBLE: '弹性安排', CLIMAX: '高潮任务', RESERVED: '预留任务', BLOCKED: '当前阻塞' } as Record<string, string>)[value] ?? '任务'
const taskObjective = (taskId: unknown) => {
  const target = tasks.value.find(task => String(task.taskId) === String(taskId))
  return target ? String(target.objective ?? '').trim() : ''
}
const taskDependencies = (task: Record<string, unknown>) => {
  const refs = Array.isArray(task.dependsOnTaskIds) ? task.dependsOnTaskIds : []
  if (!refs.length) return '无前置任务'
  const names = refs.map(taskObjective).filter(Boolean)
  return names.length ? names.join('、') : '需先完成已记录的前置任务'
}
const predicateLabel = (kind: string) => ({
  TASK_EVIDENCE_RECORDED: '本章正文留下这项进展的记录',
  CANON_FACT_MATCH: '本章正文出现对应的事实',
  CANON_EVENT_EXISTS: '本章正文发生对应的事件',
  RELATION_STATE_MATCH: '人物关系达到对应状态',
  KNOWLEDGE_STATE_MATCH: '对应人物知道了这项信息',
  FUTURE_RESERVATION_STATUS: '后续安排达到对应状态',
  OBLIGATION_STATUS: '剧情责任达到对应状态',
} as Record<string, string>)[kind] ?? '按已记录的条件判断'
const advancedText = (value: unknown, fallback = '未提供') => String(value ?? fallback)
const taskPredicate = (task: Record<string, unknown>) => {
  const predicate = task.completionPredicate
  if (!predicate || typeof predicate !== 'object') return '未记录'
  return predicateLabel(String((predicate as Record<string, unknown>).kind ?? ''))
}
const taskCost = (task: Record<string, unknown>) => {
  const cost = task.estimatedChapterCost
  if (!cost || typeof cost !== 'object') return '—'
  return String((cost as Record<string, unknown>).preferred ?? '—')
}
const realityEvidence = (task: Record<string, unknown>) => {
  const value = task.value as Record<string, unknown> | undefined
  const refs = value?.evidenceRefs ?? task.evidenceRefs
  const count = Array.isArray(refs) ? refs.length : 0
  return count ? `${count} 条记录` : '尚无依据'
}
const scopeKindLabel = (kind: string) => ({
  TASK: '任务资料',
  RESPONSIBILITY: '剧情线资料',
  RESERVATION: '预留安排资料',
  ENTITY: '人物与设定资料',
} as Record<string, string>)[kind] ?? '资料'
const scopeGroupLabel = (group: { kind: string; ref: string }) => {
  const name = group.kind === 'TASK' ? taskObjective(group.ref) : ''
  return name ? `${scopeKindLabel(group.kind)} · ${name}` : scopeKindLabel(group.kind)
}
const invariantLabels = computed(() => routeInvariants.value.map(routeInvariantLabel).filter(Boolean))
function routeInvariantLabel(text: string) {
  if (text.includes('Goal Contract')) return '每项任务都要服从已经确认的总纲与硬性约束'
  if (text.includes('Task Reality')) return '任务的实际进展以写作记录为准，计划不会改写已经发生的事'
  return /^[\x20-\x7e\s·]+$/.test(text) ? '' : text
}

async function retryVolumeDirection() {
  if (!lifecycle.value?.volumeDirectionRetryAvailable || chapterPlanningBusy(directionState.value.status)) return
  const id = volumeId.value
  try {
    await store.runCommand('volume-retry-direction', {
      type: 'volume_retry_direction', payload: { volumeId: id },
    })
  } finally {
    if (id === volumeId.value) await loadWorkspace(true)
  }
}

async function closeVolume() {
  if (!closeReady.value || !chapterActionsAvailable.value || chapterPlanningBusy(closeState.value.status)) return
  await store.runCommand('volume-close', {
    type: 'volume_close',
    projectId: store.currentProjectId ?? undefined,
    payload: { volumeId: volumeId.value, reason: '用户在卷工作区确认关闭；退出条件已由 B09 projection 复核。' }
  })
  await store.loadVolumeLifecycle(volumeId.value, true)
}

async function handoffNextVolume() {
  const next = nextVolumePlan.value
  if (!next || !lifecycle.value?.latestClose || handoffDestinationId.value || chapterPlanningBusy(handoffState.value.status)) return
  const bytes = crypto.getRandomValues(new Uint8Array(12))
  const nextVolumeId = 'vol:' + Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('')
  await store.runCommand('volume-handoff', {
    type: 'volume_handoff',
    projectId: store.currentProjectId ?? undefined,
    payload: {
      currentVolumeId: volumeId.value,
      nextVolumeId,
      title: `第${next.number}卷`,
      chapterStart: next.chapterStart,
      chapterEnd: next.chapterEnd,
      targetWords: next.targetWords,
    },
  })
  await store.loadVolumeLifecycle(volumeId.value, true)
  await store.loadVolumes(true)
}

async function replanVolumeRoute() {
  const routePlan = planRoute.value
  if (!routePlan || !replanReason.value.trim() || chapterPlanningBusy(replanState.value.status)) return
  const evidenceRefs = [routePlan.volumeIntentRef?.artifactId, routePlan.volumePlanRef?.artifactId]
    .filter((ref): ref is string => typeof ref === 'string' && ref.length > 0)
  const payload: Record<string, unknown> = {
    volumeId: volumeId.value,
    reason: replanReason.value.trim(),
    evidenceRefs,
  }
  const extra = Number(replanAdditionalChapters.value ?? 0)
  if (Number.isFinite(extra) && extra > 0) payload.additionalChapters = Math.trunc(extra)
  const digest = planningState.value.stateDigest
  if (typeof digest === 'string' && digest) payload.expectedRealityDigest = digest
  const acknowledged = responsibilities.value
    .map(item => item.threadRef)
    .filter((ref): ref is string => typeof ref === 'string' && ref.length > 0)
  if (acknowledged.length) payload.acknowledgedResponsibilityRefs = acknowledged
  await store.runCommand('volume-replan', {
    type: 'volume_replan_route',
    projectId: store.currentProjectId ?? undefined,
    payload,
  })
  replanOpen.value = false
  replanReason.value = ''
  replanAdditionalChapters.value = null
  await store.loadVolumeLifecycle(volumeId.value, true)
  await store.loadPlanningRoute(volumeId.value, true)
}

async function prepareNextChapter() {
  if (!chapterActionsAvailable.value || chapterPlanningBusy(chapterPrepareState.value.status)) return
  await store.runCommand('chapter-prepare', {
    type: 'planning_prepare_next_chapter',
    projectId: store.currentProjectId ?? undefined,
    payload: { volumeId: volumeId.value },
  })
  const refreshed = await store.loadVolumeDetail(volumeId.value, true)
  const chapter = refreshed?.chapters.items
    .filter(item => item.status !== 'official')
    .sort((left, right) => left.number - right.number)[0]
  if (chapter) await store.loadPlanningRoute(volumeId.value, true)
}

async function confirmInterruptedPlan() {
  const run = unfinishedChapterPlan.value
  if (!run || chapterPlanningBusy(interruptedState.value.status)) return
  await store.runCommand('chapter-plan-interrupted', {
    type: 'planning_confirm_interrupted',
    payload: { chapterId: run.chapterId, modelRunId: run.modelRunId },
  })
  await store.loadVolumeLifecycle(volumeId.value, true)
  await store.loadDecisions('pending', true)
  await router.push(`/projects/${store.currentProjectId}/decisions`)
}

// FX-18: a long-form chapter's length range is fixed when its plan is made.
const chapterLengthRange = ref<ChapterLengthRange | null>(null)
const chapterGoalHint = ref('')
async function compileNextChapterPlan(adjustScope = false) {
  const chapter = nextChapter.value
  if (!chapterActionsAvailable.value || !chapter || chapterPlanningBusy(chapterPlanState.value.status)) return
  const scopeSelection = adjustScope ? {
    taskRefs: scopeBudgetGroups.value.filter(group => group.kind === 'TASK' && selectedScopeKeys.value.includes(group.key)).map(group => group.ref),
    responsibilityRefs: scopeBudgetGroups.value.filter(group => group.kind === 'RESPONSIBILITY' && selectedScopeKeys.value.includes(group.key)).map(group => group.ref),
    reservationRefs: scopeBudgetGroups.value.filter(group => group.kind === 'RESERVATION' && selectedScopeKeys.value.includes(group.key)).map(group => group.ref),
    entityRefs: scopeBudgetGroups.value.filter(group => group.kind === 'ENTITY' && selectedScopeKeys.value.includes(group.key)).map(group => group.ref),
  } : undefined
  await store.runCommand('chapter-plan-compile', {
    type: 'planning_compile_chapter_plan',
    projectId: store.currentProjectId ?? undefined,
    payload: withChapterLengthRange({
      chapterId: chapter.id,
      chapterGoalHint: chapterGoalHint.value.trim() || '推进当前卷任务，并让真实选择产生可核对后果。',
      ...(scopeSelection ? { scopeSelection } : {}),
    }, chapterLengthRange.value),
  })
  await store.loadPlanningRoute(volumeId.value, true)
  chapterGoalHint.value = ''
}

async function loadWorkspace(force = false) {
  workspaceError.value = ''
  needsVolumeRoute.value = false
  continuityError.value = ''
  workspaceRuntimePoller.stop()
  const requestedVolumeId = volumeId.value
  void store.loadContinuity(requestedVolumeId, true).then(() => {
    if (workspaceMounted && requestedVolumeId === volumeId.value) continuityError.value = ''
  }).catch(() => {
    if (workspaceMounted && requestedVolumeId === volumeId.value) continuityError.value = '暂时无法读取已记录的剧情线，请重新读取。'
  })
  try {
    const [initial] = await Promise.all([
      force ? store.loadVolumeDetail(requestedVolumeId, true) : store.loadVolumeDetail(requestedVolumeId),
      store.loadVolumeLifecycle(requestedVolumeId, true),
    ])
    if (!workspaceMounted || requestedVolumeId !== volumeId.value) return
    await store.loadPlanningRoute(requestedVolumeId, true)
    if (!workspaceMounted || requestedVolumeId !== volumeId.value) return
    if (initial?.runtimeOperation?.active === true) workspaceRuntimePoller.start()
  } catch (error) {
    if (!workspaceMounted || requestedVolumeId !== volumeId.value) return
    const message = error instanceof Error ? error.message : String(error)
    needsVolumeRoute.value = /\bVOLUME_(INTENT|PLAN)_NOT_FOUND\b/.test(message)
    workspaceError.value = needsVolumeRoute.value
      ? '这一卷还没有可用的路线。先建立卷目标和路线，再准备下一章。'
      : '卷工作区查询未完成，当前结果可能不完整，请重新读取。'
  }
}

function requestContinuityChange(thread: ContinuityThreadViewProjection) {
  const projectId = store.currentProjectId
  if (!projectId) return
  void router.push({
    name: 'history',
    params: { id: projectId },
    query: {
      createChangeRequest: '1',
      continuityThreadRef: thread.threadId,
      continuityDescription: thread.description,
    },
  })
}

async function performAction(action: () => Promise<void>) {
  try { await action() } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    workspaceError.value = productErrorMessage(message, '操作结果尚待核对，请重新读取当前卷确认。')
  }
}

onMounted(() => { workspaceMounted = true; void loadWorkspace() })
watch(volumeId, () => { void loadWorkspace(true) })
onUnmounted(() => {
  workspaceMounted = false
  workspaceRuntimePoller.stop()
})
</script>

<template>
  <div v-if="detail" id="volume-workspace" class="page">
    <PageHeader :title="`第 ${detail.volume.number} 卷 · ${detail.volume.title}`" :subtitle="detail.volume.goal"><button class="btn" @click="loadWorkspace(true)">重新读取</button>
    </PageHeader>
    <section class="card pad section"><span class="badge">本卷计划</span><h2 class="card-title" style="margin-top:8px">本卷目标</h2><p class="card-subtitle">{{ detail.volume.goal }}</p></section>
    <CommandFeedback :state="state" @confirm="store.confirmCommandResult('volume-build')" />
    <div v-if="workspaceError || planRoute?.truncated" class="banner warning" role="alert">
      <span>{{ workspaceError || '当前卷查询结果已截断，不能据此确认必需信息完整。' }}</span>
      <RouterLink v-if="needsVolumeRoute && store.currentProjectId" class="btn" :to="{ name: 'volumes', params: { id: store.currentProjectId } }">去分卷页建立卷目标</RouterLink>
    </div>

    <p v-if="continuityError" class="banner warning section" role="alert">{{ continuityError }}</p>
    <ContinuityPanel
      v-else-if="continuity"
      :threads="continuity.threads"
      :truncated="continuity.truncated"
      :advanced="store.advancedMode"
      @request-change="requestContinuityChange"
    />

    <VolumePlanningProgress :operation="runtimeOperation" />

    <section v-if="chapterActionsAvailable" class="card pad section" data-next-chapter-actions>
      <div class="card-head"><div><h2 class="card-title">下一章正式生产</h2><p class="card-subtitle">先准备当前章节并生成计划，再到“创作”页检查和开始生产。</p></div><span class="badge">当前章计划</span></div>
      <CommandFeedback :state="chapterPrepareState" @confirm="store.confirmCommandResult('chapter-prepare')" />
      <CommandFeedback :state="chapterPlanState" @confirm="store.confirmCommandResult('chapter-plan-compile')" />
      <div v-if="capacityExhausted" class="banner warning section" data-volume-capacity-exhausted>
        <span>本卷原定 {{ detail.volume.chapterEnd - detail.volume.chapterStart + 1 }} 章已经全部写完，但还有 {{ String(planningState.requiredTasksRemaining ?? 0) }} 项任务没有完成。请在下方“重新规划本卷路线”里填写要增加的章数，再准备下一章。</span>
      </div>
      <ChapterLengthPicker v-if="nextChapter" v-model="chapterLengthRange" allow-default :default-range="store.settings?.chapterLengthRange ?? null" :label="`第 ${nextChapter.number} 章字数区间（生成计划时生效）`" style="margin-top:14px" />
      <div v-if="!nextChapter" class="actions" style="margin-top:14px"><button class="btn primary" data-action="prepare" :disabled="chapterPlanningBusy(chapterPrepareState.status)" @click="performAction(prepareNextChapter)">准备下一章</button><span class="muted" style="font-size:12px">以正式提交的章节为起点，准备当前章。</span></div>
      <div v-else-if="unfinishedChapterPlan" class="banner warning section">
        <div>
          <strong>上次第 {{ unfinishedChapterPlan.chapterNumber }} 章的章纲请求尚无结果</strong>
          <p v-if="unfinishedChapterPlan.status === 'RUNNING'">如果此前生成已经中断，请确认后到待决定处理结果，再重新生成章纲。</p>
          <p v-else>请先到待决定处理此前未确认的结果。</p>
          <CommandFeedback :state="interruptedState" />
          <button v-if="unfinishedChapterPlan.status === 'RUNNING'" class="btn" :disabled="chapterPlanningBusy(interruptedState.status)" @click="performAction(confirmInterruptedPlan)">确认此前生成已中断</button>
          <RouterLink v-else class="btn" :to="`/projects/${store.currentProjectId}/decisions`">去处理待决定</RouterLink>
        </div>
      </div>
      <div v-else-if="!currentChapterPlan" class="actions" style="margin-top:14px"><div><strong>第 {{ nextChapter.number }} 章 · {{ nextChapter.title }}</strong><div class="muted" style="font-size:12px;margin-top:4px">章节已准备，尚未生成当前章计划。</div></div><input v-model="chapterGoalHint" class="input" data-chapter-goal-hint style="min-width:280px" placeholder="本章目标提示（可选）：例如这一章要让主角完成什么、要收束哪些事情" :disabled="chapterPlanningBusy(chapterPlanState.status)" /><button class="btn primary" data-action="compile" :disabled="chapterPlanningBusy(chapterPlanState.status)" @click="performAction(compileNextChapterPlan)">生成当前章节计划</button></div>
      <div v-else class="actions" style="margin-top:14px"><div><strong>第 {{ nextChapter.number }} 章计划已绑定</strong><div class="muted" style="font-size:12px;margin-top:4px"><template v-if="store.advancedMode">第 {{ currentChapterPlan.version }} 版 · </template>生产前会自动再核对一次是否仍适用</div></div><span class="muted" style="font-size:12px">请在“创作”页从正式 UI 启动本章生产。</span></div>
      <section v-if="chapterBudgetFailure" class="section-subgroup" data-hard-budget-scope-adjustment aria-labelledby="hard-budget-scope-title">
        <h3 id="hard-budget-scope-title">减少本章要带的资料后重新生成计划</h3>
        <p class="muted">必须遵守的目标不会改变。取消本章不需要的任务、剧情线、预留或人物设定后，由你手动重新生成；系统不会自动删掉来源、降低硬性要求或提高预算。</p>
        <fieldset v-if="scopeBudgetGroups.length" class="context-budget-scope-list">
          <legend>可调整的本章资料</legend>
          <label v-for="group in scopeBudgetGroups" :key="group.key" class="context-budget-scope-option">
            <input v-model="selectedScopeKeys" type="checkbox" :value="group.key">
            <span>{{ scopeGroupLabel(group) }}<code v-if="store.advancedMode"> · 约 {{ group.estimatedTokens }} 用量单位 / {{ group.serializedBytes }} 字节</code></span>
          </label>
        </fieldset>
        <p v-else class="muted">超出的部分都属于必须保留的约定或约束。请先在作品记录里调整，再重新读取并生成计划。</p>
        <button v-if="scopeBudgetGroups.length" class="btn primary" data-action="recompile-narrowed-scope" :disabled="chapterPlanningBusy(chapterPlanState.status)" @click="performAction(() => compileNextChapterPlan(true))">按所选范围重新生成</button>
      </section>
    </section>

    <section v-if="lifecycle" id="volume-closing-conditions" class="card pad section">
      <div class="card-head"><div><h2 class="card-title">卷生命周期</h2><p class="card-subtitle">状态来自当前作品记录，关闭与下一卷安排会在同一流程中核对。</p></div><span class="badge" :class="closeReady ? 'success' : 'warning'">{{ closeReady ? '可关闭' : '待完成' }}</span></div>
      <div class="metric-grid compact-grid">
        <MetricCard label="关闭准入" :value="closeReady ? '可关闭' : '条件未满足'" :note="`待补条件 ${String(planningState.exitConditionGap ?? 0)} 项`" />
        <MetricCard label="待完成重点" :value="String(planningState.requiredTasksRemaining ?? '—')" note="来自当前实际进展" />
        <MetricCard label="下一卷" :value="handoffReadiness" note="按当前退出条件判断" data-handoff-readiness />
        <MetricCard v-if="store.advancedMode" label="记录版本" :value="String(planningState.generatedRevision ?? lifecycle.projectRevision)" note="可重新生成的当前记录" />
      </div>
      <div v-if="remainingTasks.length" class="muted" style="margin-top:10px">还有 {{ remainingTasks.length }} 项任务待完成。</div>
      <div v-if="responsibilities.length" class="section-subgroup" style="margin-top:14px"><strong>未完成的跨卷事项</strong><div class="timeline"><div v-for="item in responsibilities" :key="String(item.threadRef)" class="timeline-item"><div class="timeline-marker">线</div><div><strong>相关剧情线</strong><div class="muted" style="font-size:12px">{{ statusLabel(item.status ?? 'OPEN') }} · 需要在后续卷继续核对</div></div></div></div></div>
      <div v-if="routeReplans.length" class="section-subgroup" style="margin-top:14px"><strong>规划调整记录</strong><div class="timeline"><div v-for="item in routeReplans" :key="String(item.replanId)" class="timeline-item"><div class="timeline-marker">调</div><div><strong>第 {{ String(item.newVersion) }} 次调整 · {{ statusLabel(item.validationStatus ?? 'UNKNOWN') }}</strong><div class="muted" style="font-size:12px">{{ sanitizeProductText(item.reason, '调整原因已记录。') }}</div></div></div></div></div>
      <div class="section-subgroup" style="margin-top:14px">
        <strong>下一卷交接</strong>
        <div v-if="handoffDestinationId" class="muted">
          {{ statusLabel(lifecycle.latestHandoff?.handoffStatus ?? 'UNKNOWN') }} · 下一卷安排已记录
          <RouterLink v-if="store.currentProjectId" :to="{ name: 'volume-workspace', params: { id: store.currentProjectId, volumeId: handoffDestinationId } }">打开下一卷</RouterLink>
        </div>
        <div v-else class="muted">当前卷尚无向下一卷的交接记录。关闭并满足条件后可以创建。</div>
      </div>
      <div v-if="detail.volume.status === 'CLOSED' && lifecycle.latestClose && !handoffDestinationId && nextVolumePlan" class="actions" style="margin-top:14px">
        <button class="btn primary" type="button" :disabled="chapterPlanningBusy(handoffState.status)" @click="performAction(handoffNextVolume)">创建下一卷（第 {{ nextVolumePlan.number }} 卷 · 第 {{ nextVolumePlan.chapterStart }}–{{ nextVolumePlan.chapterEnd }} 章）</button>
        <span class="muted" style="font-size:12px">沿用本卷章节容量，创建后到分卷页建立新卷目标与计划。</span>
      </div>
      <CommandFeedback :state="handoffState" @confirm="store.confirmCommandResult('volume-handoff')" />
      <button v-if="lifecycle.volumeDirectionRetryAvailable && directionState.confirmation !== 'pending'" class="btn" type="button"
        :disabled="chapterPlanningBusy(directionState.status)" @click="performAction(retryVolumeDirection)">重新生成本卷方向</button>
      <div v-if="!closeReady && store.currentProjectId" class="banner info" style="margin-top:12px" data-close-author-exit>
        <div><div class="banner-title">本卷还不能关闭</div><div class="banner-copy">逐项完成待办任务并在写作页提交正式正文；需要调整本卷路线时，可在下方「本卷任务路线」中重新规划。未达条件时系统不会跳过检查。</div></div>
        <div class="actions">
          <button class="btn primary" @click="router.push({ name: 'production', params: { id: store.currentProjectId } })">继续写作下一章</button>
          <button class="btn" @click="router.push({ name: 'volumes', params: { id: store.currentProjectId } })">查看分卷规划</button>
        </div>
      </div>
      <CommandFeedback :state="directionState" @confirm="store.confirmCommandResult('volume-retry-direction')" />
      <CommandFeedback :state="closeState" @confirm="store.confirmCommandResult('volume-close')" />
      <div class="actions" style="margin-top:14px"><button class="btn primary" :disabled="!closeReady || !chapterActionsAvailable || chapterPlanningBusy(closeState.status)" @click="performAction(closeVolume)">生成本卷退出记录并关闭本卷</button><span class="muted" style="font-size:12px">关闭与退出记录会在同一流程中提交；失败会完整回滚。</span></div>
    </section>

    <div v-if="locked" class="banner warning section"><div><div class="banner-title">当前卷仍处于准入锁定</div><div class="banner-copy">开篇评估通过前可以查看全书战略中的卷意图，但不能创建详细卷计划或启动后续正文生产。</div></div></div>

    <div v-if="planRoute" class="metric-grid section">
      <MetricCard label="剩余容量" :value="String(planRoute.planningPressure.remainingChapterCapacity ?? '—')" note="根据当前卷安排推算" />
      <MetricCard v-if="store.advancedMode" label="规划压力" :value="String(planRoute.planningPressure.priorityScore ?? '—')" note="由待完成事项和退出条件共同判断" />
      <MetricCard v-if="store.advancedMode" label="规划版本" :value="String(planRoute.routeVersion)" note="当前卷的安排版本" />
      <MetricCard label="任务数" :value="String(tasks.length)" note="状态来自实际进展" />
    </div>

    <section v-if="planRoute" class="card pad section">
      <div class="card-head"><div><h2 class="card-title">任务实际进展</h2><p class="card-subtitle">这里显示已经发生的进展，不用计划内容代替实际状态。</p></div><span class="badge">实际进展</span></div>
      <div v-for="taskClass in ['REQUIRED', 'OPTIONAL', 'FLEXIBLE', 'CLIMAX', 'RESERVED', 'BLOCKED']" :key="taskClass" class="section-subgroup"><strong>{{ taskClassLabel(taskClass) }}</strong><div class="timeline"><div v-for="task in taskClass === 'BLOCKED' ? tasks.filter(item => realityStatus(item.taskId) === 'BLOCKED') : tasksByClass(taskClass)" :key="String(task.taskId)" class="timeline-item"><div class="timeline-marker">进</div><div><strong>{{ String(task.objective ?? '当前任务') }}</strong><div class="muted" style="font-size:12px">{{ realityStatus(task.taskId) === 'UNKNOWN' ? '实际状态尚未提供' : statusLabel(realityStatus(task.taskId)) }} · 依据：{{ realityEvidence(taskReality.find(item => String(item.stateId) === String(task.taskId)) ?? {}) }}</div></div></div></div></div>
    </section>

    <section v-if="planRoute" class="card pad section">
      <div class="card-head"><div><h2 class="card-title">前后连贯与后续安排</h2><p class="card-subtitle">这些内容用于规划参考，不会改变正式作品事实或已经发生的进展。</p></div><span class="badge">系统推算</span></div>
      <dl class="pitch-kv"><div><dt>预留安排</dt><dd>{{ planRoute.futureReservations?.length ?? '未提供' }}</dd></div><div><dt>当前章节规划</dt><dd>{{ planRoute.currentChapterPlan ? '已生成' : '未生成' }}</dd></div><div><dt>后续预览</dt><dd>{{ planRoute.horizonPreview == null ? '尚未提供预览' : planRoute.horizonPreview.length ? `${planRoute.horizonPreview.length} 项暂定安排` : '暂无后续预览' }}</dd></div></dl>
    </section>

    <section v-if="planRoute" class="card pad section" data-rolling-horizon>
      <div class="card-head"><div><h2 class="card-title">后续章节预览</h2><p class="card-subtitle">仅为暂定安排，不代表未来事实或可执行计划；卷末或书末允许为空。</p></div><span class="badge">暂定安排</span></div>
      <p v-if="!planRoute.horizonPreview" class="muted">尚未提供预览。</p>
      <p v-else-if="!planRoute.horizonPreview.length" class="muted">暂无后续预览。不需要补齐占位章节。</p>
      <div v-for="(slot, index) in planRoute.horizonPreview ?? []" :key="index" class="task-row"><strong>暂定 {{ index + 1 }}</strong><span>{{ sanitizeProductText(slot.chapterGoal ?? slot.possibleConflict ?? slot.preparationDirection, '当前预览未提供可展示的安排说明。') }}</span></div>
    </section>

    <section v-if="planRoute" class="card pad section">
      <div class="card-head"><div><h2 class="card-title">本卷任务路线</h2><p class="card-subtitle">规划与实际进展分开记录；不会用静态章表或百分比替代作品事实。</p></div><span class="badge">任务路线</span></div>
      <div class="timeline">
        <div v-for="task in tasks" :key="String(task.taskId)" class="timeline-item">
          <div class="timeline-marker">{{ taskClassLabel(String(task.class)).slice(0, 1) }}</div>
          <div style="width:100%"><strong>{{ String(task.objective) }}</strong><div class="muted" style="font-size:12px">{{ taskClassLabel(String(task.class)) }} · 完成条件已记录</div><dl class="pitch-kv" style="margin-top:8px"><div><dt>依赖任务</dt><dd>{{ taskDependencies(task) }}</dd></div><div><dt>完成条件</dt><dd>{{ taskPredicate(task) }}</dd></div><div><dt>预计章节成本</dt><dd>{{ taskCost(task) }}</dd></div></dl></div>
        </div>
      </div>
      <div class="section-subgroup" style="margin-top:14px"><strong>路线约束</strong><ul class="muted"><li v-for="invariant in invariantLabels" :key="invariant">{{ invariant }}</li><li v-if="!invariantLabels.length">暂无路线约束</li></ul></div>
      <div class="section-subgroup" style="margin-top:14px"><strong>退出条件</strong><ul class="muted"><li v-for="condition in exitConditions" :key="String(condition.kind) + String(condition.value)">{{ exitConditionLabel(condition) }}</li><li v-if="!exitConditions.length">暂无退出条件</li></ul></div>
      <div v-if="store.advancedMode" class="section-subgroup" style="margin-top:14px"><strong>容量预算</strong><div class="muted">最少 {{ String(capacityBudget.minChapters ?? '—') }} 章 · 预计 {{ String(capacityBudget.preferredChapters ?? '—') }} 章 · 最多 {{ String(capacityBudget.maxChapters ?? '—') }} 章</div></div>
      <div class="section-subgroup" style="margin-top:14px" data-volume-route-replan>
        <strong>原路线和实际进展不一致？</strong>
        <p class="muted" style="font-size:12px">重新规划会根据已经提交的正文和事实，重新整理本卷后面的任务安排；旧版本保留在调整记录里。</p>
        <div v-if="!replanOpen" class="actions"><button class="btn" type="button" :disabled="!chapterActionsAvailable" @click="replanOpen=true">重新规划本卷路线</button></div>
        <template v-else>
          <label class="field"><span>调整原因</span><textarea v-model="replanReason" class="textarea" rows="2" placeholder="例如：实际进展和原路线差异较大，需要调整后面的任务安排" :disabled="chapterPlanningBusy(replanState.status)" /></label>
          <label class="field" data-replan-additional-chapters><span>本卷增加章数（可选）</span><input v-model.number="replanAdditionalChapters" class="input" type="number" min="1" max="100" step="1" placeholder="例如：2（本卷原定章数已写完时填写）" :disabled="chapterPlanningBusy(replanState.status)" /><span class="help">本卷按第 {{ detail.volume.chapterStart }}–{{ detail.volume.chapterEnd }} 章安排。如果原定章数写完还有任务没完成，在这里填写要增加的章数（1–100），本卷会按新的章数上限继续安排后面的章节。</span></label>
          <div class="actions">
            <button class="btn primary" type="button" :disabled="!replanReason.trim() || chapterPlanningBusy(replanState.status)" @click="performAction(replanVolumeRoute)">确认重新规划</button>
            <button class="btn" type="button" :disabled="chapterPlanningBusy(replanState.status)" @click="replanOpen=false">取消</button>
          </div>
        </template>
        <CommandFeedback :state="replanState" @confirm="store.confirmCommandResult('volume-replan')" />
      </div>
    </section>

    <section v-if="store.advancedMode" class="card pad section">
      <h2 class="card-title">高级详情</h2>
      <dl v-if="planRoute" class="pitch-kv"><div><dt>本卷目标记录</dt><dd>已记录 · 第 {{ planRoute.volumeIntentRef.version }} 版</dd></div><div><dt>本卷规划版本</dt><dd>第 {{ planRoute.volumePlanRef.version }} 版</dd></div><div><dt>作品记录版本</dt><dd>{{ advancedText(planRoute.projectRevision) }}</dd></div><div><dt>生成依据版本 / 状态校验值</dt><dd>{{ planRoute.compiledFromProjectRevision ?? '未提供' }} / {{ planRoute.semanticDigest ?? '未提供' }}</dd></div><div><dt>来源依据</dt><dd>{{ planRoute.sourceEvidenceRefs?.length ? `${planRoute.sourceEvidenceRefs.length} 条` : '未提供' }}</dd></div></dl>
    </section>
  </div>
  <div v-else id="volume-workspace" class="page"><PageHeader title="卷工作区" subtitle="读取当前卷的正式记录。" /><p role="status">{{ workspaceError || '正在读取当前卷…' }}</p><button class="btn" @click="loadWorkspace(true)">重新读取</button></div>
</template>
