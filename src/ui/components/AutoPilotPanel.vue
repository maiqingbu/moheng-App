<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import CommandFeedback from './CommandFeedback.vue'
import { useProjectStore } from '../stores/projectStore'
import { projectModeLabel } from '../presentation/projectLabels'
import { sanitizeProductText } from '../presentation/productLanguage'
import type { AutopilotRunReport } from '../../application/contracts'

const store = useProjectStore()
const router = useRouter()

const status = computed(() => store.autopilotStatus)
const production = computed(() => store.production)
const projectId = computed(() => store.currentProjectId ?? '')
const mode = computed<'AUTO' | 'DIRECTOR'>(() => {
  const raw = String(status.value?.mode ?? store.settings?.mode ?? store.project?.mode ?? 'DIRECTOR').toUpperCase()
  return raw === 'AUTO' ? 'AUTO' : 'DIRECTOR'
})
const isAuto = computed(() => mode.value === 'AUTO')
const modeLabel = computed(() => projectModeLabel(mode.value))
const modeHelp = computed(() => isAuto.value
  ? '系统会从当前进度自动推进故事方向、开篇、章纲和逐章写作；遇到需要你决定的事会停下来。'
  : '导演模式下由你逐章点击推进；切到全自动后可以由系统连续写下去。')
function readCommandState(key: string) {
  return typeof store.commandState === 'function'
    ? store.commandState(key)
    : { status: 'idle' as const, message: '' }
}
const modeState = computed(() => readCommandState('autopilot-mode'))
const modeBusy = computed(() => ['submitting', 'accepted', 'processing'].includes(modeState.value.status))
const budgetState = computed(() => readCommandState('autopilot-budget'))
const budgetBusy = computed(() => ['submitting', 'accepted', 'processing'].includes(budgetState.value.status))
function confirmMode() { if (typeof store.confirmCommandResult === 'function') void store.confirmCommandResult('autopilot-mode') }
function confirmBudget() { if (typeof store.confirmCommandResult === 'function') void store.confirmCommandResult('autopilot-budget') }

const targetDraft = ref(store.autopilotTargetChapters == null ? '' : String(store.autopilotTargetChapters))
const attemptsDraft = ref(String(store.autopilotMaxChapterAttempts))
const autoHandoffDraft = ref(store.autopilotAutoHandoff)
const configError = ref('')

const budgetOpen = ref(false)
const monthlyDraft = ref('')
const chapterDraft = ref('')
const budgetError = ref('')

const committed = computed(() => status.value?.committedChapters ?? production.value?.committedChapters ?? store.project?.committedChapters ?? 0)
const decisionCount = computed(() => status.value?.pendingDecisions?.length ?? store.pendingDecisionCount ?? 0)
const chapterNumber = computed(() => status.value?.nextChapter?.number ?? production.value?.nextChapter?.number ?? null)
const stageCode = computed(() => status.value?.productionStage ?? production.value?.productionStage ?? '')
const stageText = computed(() => stageLabel(stageCode.value))
const chapterProgress = computed(() => chapterNumber.value == null
  ? '按当前进度继续推进'
  : `第 ${chapterNumber.value} 章 · ${stageText.value}`)
const quotaText = computed(() => {
  const quota = production.value?.isActive
    ? production.value?.activeChapterQuota ?? production.value?.nextChapter?.quota
    : production.value?.nextChapter?.quota ?? production.value?.activeChapterQuota
  return quota ? `${quota.used} / ${quota.limit} 次` : '尚无本章调用'
})
const costs = computed(() => production.value?.costSummary ?? null)
const spentText = computed(() => costs.value ? `¥${(costs.value.monthUsed ?? 0).toFixed(2)}` : '—')
const monthCapText = computed(() => costs.value?.monthlyBudget == null ? '不设上限' : `¥${costs.value.monthlyBudget.toFixed(2)}`)
const chapterCapText = computed(() => costs.value?.chapterBudget == null ? '不设上限' : `¥${costs.value.chapterBudget.toFixed(2)}`)
const totalCostText = computed(() => costs.value
  ? `¥${(costs.value.projectTotal ?? 0).toFixed(2)}`
  : store.project ? `¥${store.project.totalCost.toFixed(2)}` : '—')

type StopAction = 'start' | 'continue' | 'decisions' | 'budget' | null
interface StopInfo { tone: 'info' | 'warning' | 'success'; title: string; copy: string; action: StopAction }

const stopInfo = computed<StopInfo | null>(() => {
  if (store.autopilotRunning) return null
  if (store.autopilotControl === 'PAUSED') {
    return { tone: 'warning', title: '自动创作已暂停', copy: '再点继续就从这个进度接着写，已经完成的章节不会重写。', action: 'continue' }
  }
  if (store.autopilotControl === 'CANCELLED') {
    return { tone: 'info', title: '已取消本次自动创作', copy: '已经写好的章节会保留，重新开始会从这里继续。', action: 'start' }
  }
  if (store.autopilotError) {
    return { tone: 'warning', title: '自动创作中断了', copy: store.autopilotError, action: 'continue' }
  }
  if (store.autopilotMessage) {
    return { tone: 'info', title: '先停一下', copy: store.autopilotMessage, action: 'continue' }
  }
  const report = store.autopilotLastReport
  if (report) {
    const mapped = describeReport(report)
    if (mapped) return mapped
  }
  if (status.value?.requiresAuthor && decisionCount.value > 0) {
    return { tone: 'warning', title: '有决定需要你确认', copy: `还有 ${decisionCount.value} 项决定在等你，处理完才能继续自动创作。`, action: 'decisions' }
  }
  const failure = status.value?.lastFailure
  const arrested = ['PAUSED', 'BLOCKED', 'FAILED', 'WAITING_DECISION'].includes(String(status.value?.runState ?? '').toUpperCase())
  if (failure?.failureClass && arrested) return describeFailure(String(failure.failureClass), failure.reason ? String(failure.reason) : '')
  return null
})

const startButtonLabel = computed(() => {
  if (store.autopilotLastReport?.status === 'TARGET_REACHED') return '继续写更多'
  if (store.autopilotControl === 'CANCELLED') return '重新开始自动创作'
  if (committed.value > 0) return '继续自动创作'
  return '开始自动创作'
})

const actionLabels: Record<string, string> = {
  CREATE_PROJECT: '新建作品',
  GENERATE_DIRECTIONS: '生成故事方向',
  SELECT_PITCH: '选定故事方向',
  SAVE_STORY_SETUP: '保存故事设定',
  OPENING_READY: '确认开篇就绪',
  OPENING_START_CREATING: '开始写开篇三章',
  PRODUCE_OPENING_CHAPTER: '写开篇章节',
  OPENING_EVALUATE: '评估开篇',
  CONFIRM_SIGNING_PLATFORM: '确认签约平台',
  REVISE_BOOK_PLAN: '修订全书规划',
  CREATE_VOLUME_INTENT: '确定本卷方向',
  CREATE_VOLUME_PLAN: '制定本卷路线',
  PREPARE_NEXT_CHAPTER: '准备下一章',
  COMPILE_CHAPTER_PLAN: '编译章纲',
  RECOMPILE_CHAPTER_PLAN: '重新编译章纲',
  PRODUCE_CHAPTER: '写下一章',
  RETRY_CHAPTER: '重试本章',
  REGENERATE_CHAPTER: '重新生成本章',
  ACKNOWLEDGE_AUDIT_REMINDER: '确认常规提醒',
  CLOSE_VOLUME: '收束本卷',
  VOLUME_HANDOFF: '交接下一卷',
  ENDGAME_CONTRACT_CREATE: '建立结局约定',
  COMPLETE_BOOK: '完成全书',
  EXPORT_FINAL: '导出成品',
}

const recentActions = computed(() => {
  const list = status.value?.actions ?? []
  return list
    .map((item, index) => ({ item, index }))
    .filter(({ item }) => !!actionLabels[item.action])
    .slice(-6)
    .reverse()
    .map(({ item, index }) => ({
      key: `${index}-${item.commandId ?? item.action}`,
      label: actionLabels[item.action] ?? '自动推进',
      outcome: item.replayed ? '沿用已完成结果' : item.finalStatus === 'committed' || item.finalStatus === 'ok' ? '已完成' : '已记录',
      time: timeText(item.at),
    }))
})

function stageLabel(code: string) {
  const labels: Record<string, string> = {
    CONTEXT: '准备上下文',
    PLAN: '编写章纲',
    RENDER: '写正文',
    CANDIDATE: '生成候选稿',
    AUDIT: '质量与连续性审核',
    GATE: '提交前核对',
    COMMIT: '正式入库',
    COMPLETED: '本章完成',
    IDLE: '等待开始',
  }
  return labels[code] ?? '准备中'
}

function sanitizeReason(value: string) {
  const cleaned = value
    .replace(/\s*[（(][A-Z][A-Z0-9_]{2,}[）)]/g, '')
    .replace(/\b[A-Z][A-Z0-9_]{3,}\b/g, '')
    .trim()
  return sanitizeProductText(cleaned, '这一步需要先确认后再继续。')
}

function describeFailure(failureClass: string, reason?: string): StopInfo {
  const decisions = decisionCount.value
  switch (failureClass) {
    case 'BUDGET_OR_QUOTA_EXHAUSTED':
      return { tone: 'warning', title: '预算或本章调用额度用完了', copy: '按约定，自动创作不会自己加额度。你可以调整预算或手动处理本章额度后再继续。', action: 'budget' }
    case 'FACT_OR_PLOT_CHANGE':
      return { tone: 'warning', title: '需要你确认事实或剧情变更', copy: '这类改动会影响已经写好的正文，必须由你决定后才会继续。', action: decisions > 0 ? 'decisions' : 'continue' }
    case 'UNKNOWN_REMOTE_OUTCOME':
      return { tone: 'warning', title: '上一次模型调用结果还没确认', copy: '为避免重复扣费，自动创作已停下。请先到写作页查看这一章的状态，确认没有遗留请求后再继续。', action: 'continue' }
    case 'CONSECUTIVE_FAILURE_THRESHOLD':
      return { tone: 'warning', title: '同一章连续重写达到上限', copy: '系统已经自动重试到上限，避免继续消耗额度。请核对这一章的问题后再决定是否继续。', action: decisions > 0 ? 'decisions' : 'continue' }
    case 'AUTHOR_DECISION_REQUIRED':
      return decisions > 0
        ? { tone: 'warning', title: '有决定需要你确认', copy: `还有 ${decisions} 项决定在等你确认，处理完才能继续自动创作。`, action: 'decisions' }
        : { tone: 'info', title: '自动创作停下来等你确认', copy: reason ? sanitizeReason(reason) : '这一步需要你先确认，确认后可以继续自动创作。', action: 'continue' }
    case 'PAUSED_OR_CANCELLED':
      return { tone: 'info', title: '当前运行已暂停或取消', copy: '可以继续自动创作，系统会从当前进度接着写。', action: 'continue' }
    default:
      return { tone: 'warning', title: '自动创作停下来等你确认', copy: reason ? sanitizeReason(reason) : '当前进度已经保留，确认后可以继续自动创作。', action: 'continue' }
  }
}

function describeReport(report: AutopilotRunReport): StopInfo | null {
  if (report.status === 'TARGET_REACHED') {
    return { tone: 'success', title: '已达到目标章数', copy: `已经完成 ${committed.value} 章；想继续写可以调高目标章数后再开始。`, action: null }
  }
  if (report.status === 'COMPLETED') {
    return { tone: 'success', title: '作品已完成', copy: '结果已经导出，可以在作品库查看或继续修订。', action: null }
  }
  if (report.status === 'STEP_LIMIT') return null
  if (report.status === 'WAITING') {
    return { tone: 'info', title: '自动创作在等当前步骤收尾', copy: sanitizeReason(report.reason ?? '当前步骤完成后可以继续自动创作。'), action: 'continue' }
  }
  if (report.status === 'STOPPED') {
    const mapped = describeFailure(report.failureClass ?? 'AUTHOR_DECISION_REQUIRED', report.reason)
    if (mapped.action === 'decisions' && decisionCount.value === 0) {
      return { tone: 'info', title: '上次自动创作停在这里', copy: '需要你确认的事项已经处理完；点继续会自动从当前进度接着写。', action: 'continue' }
    }
    return mapped
  }
  return null
}

function timeText(value?: string) {
  if (!value) return ''
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return ''
  return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`
}

async function chooseMode(next: 'AUTO' | 'DIRECTOR') {
  if (next === mode.value || modeBusy.value) return
  try {
    await store.switchProjectMode(next)
  } catch { /* CommandFeedback shows the typed result for the user */ }
}

function openBudget() {
  budgetOpen.value = true
  monthlyDraft.value = store.settings?.monthlyBudget == null ? '' : String(store.settings.monthlyBudget)
  chapterDraft.value = store.settings?.chapterBudget == null ? '' : String(store.settings.chapterBudget)
  budgetError.value = ''
}

function parseBudget(value: string): number | null | 'invalid' {
  const trimmed = value.trim()
  if (!trimmed) return null
  const num = Number(trimmed)
  if (!Number.isFinite(num) || num < 0) return 'invalid'
  return Math.round(num * 100) / 100
}

async function submitBudget() {
  const monthly = parseBudget(monthlyDraft.value)
  const chapter = parseBudget(chapterDraft.value)
  if (monthly === 'invalid' || chapter === 'invalid') {
    budgetError.value = '预算请填写不小于 0 的数字，留空表示不设上限。'
    return
  }
  budgetError.value = ''
  try {
    await store.saveAutopilotBudget(monthly, chapter)
    budgetOpen.value = false
  } catch { /* CommandFeedback shows the typed result for the user */ }
}

function parseTarget(): number | null | 'invalid' {
  const trimmed = targetDraft.value.trim()
  if (!trimmed) return null
  const num = Number(trimmed)
  if (!Number.isInteger(num) || num < 1 || num > 999) return 'invalid'
  return num
}

async function startAutopilot() {
  if (!isAuto.value || store.autopilotRunning || decisionCount.value > 0) return
  if (modeBusy.value) return
  const target = parseTarget()
  if (target === 'invalid') {
    configError.value = '目标章数请填写 1 以上的整数，留空表示按当前分卷一直写。'
    return
  }
  const attempts = Number(attemptsDraft.value)
  configError.value = ''
  await store.runAutopilot({
    targetChapters: target,
    autoHandoff: autoHandoffDraft.value,
    maxChapterAttempts: Number.isInteger(attempts) && attempts >= 1 ? attempts : 3,
  })
}

async function followStop() {
  const info = stopInfo.value
  if (!info) return
  if (info.action === 'decisions') {
    if (projectId.value) await router.push(`/projects/${projectId.value}/decisions`)
    return
  }
  if (info.action === 'budget') {
    openBudget()
    return
  }
  await startAutopilot()
}

let timer: ReturnType<typeof setInterval> | null = null
onMounted(() => {
  if (typeof store.loadAutopilot === 'function') void store.loadAutopilot(true).catch(() => undefined)
  if (typeof store.loadSettings === 'function') void store.loadSettings().catch(() => undefined)
  if (typeof store.loadProduction === 'function') void store.loadProduction(true).catch(() => undefined)
  timer = setInterval(() => {
    if (!store.autopilotRunning && store.currentProjectId && typeof store.loadAutopilot === 'function') {
      void store.loadAutopilot(true).catch(() => undefined)
    }
  }, 5000)
})
onBeforeUnmount(() => {
  if (timer) clearInterval(timer)
  timer = null
})
</script>

<template>
  <section class="card pad section" data-autopilot-panel>
    <div class="card-head">
      <div>
        <h2 class="card-title">自动创作</h2>
        <p class="card-subtitle">全自动模式下，系统会从当前进度继续往下写；遇到必须由你决定的事、预算或额度用完、远端结果无法确认时会停下来。</p>
      </div>
      <span class="badge" :class="{ success: isAuto }">{{ modeLabel }}</span>
    </div>

    <div class="task-row" style="align-items:center;gap:12px;flex-wrap:wrap">
      <span class="muted">创作模式</span>
      <div class="segmented" role="group" aria-label="创作模式">
        <button :class="{ active: isAuto }" :disabled="modeBusy || store.autopilotRunning" :aria-pressed="isAuto" @click="chooseMode('AUTO')">全自动</button>
        <button :class="{ active: !isAuto }" :disabled="modeBusy || store.autopilotRunning" :aria-pressed="!isAuto" @click="chooseMode('DIRECTOR')">导演模式</button>
      </div>
      <span class="help">{{ modeHelp }}</span>
    </div>
    <CommandFeedback :state="modeState" @confirm="confirmMode" />

    <template v-if="isAuto">
      <div class="metric-grid" style="margin-top:12px">
        <div class="metric-card"><div class="metric-label">已写正式章</div><div class="metric-value">{{ committed }} 章</div></div>
        <div class="metric-card"><div class="metric-label">当前进度</div><div class="metric-value" style="font-size:16px">{{ chapterProgress }}</div></div>
        <div class="metric-card"><div class="metric-label">本章调用</div><div class="metric-value" style="font-size:16px">{{ quotaText }}</div></div>
        <div class="metric-card"><div class="metric-label">本月花费 / 上限</div><div class="metric-value" style="font-size:16px">{{ spentText }} / {{ monthCapText }}</div></div>
        <div class="metric-card"><div class="metric-label">作品累计花费</div><div class="metric-value" style="font-size:16px">{{ totalCostText }}</div></div>
      </div>

      <div class="banner info" v-if="store.autopilotRunning" role="status" aria-live="polite">
        <div>
          <div class="banner-title">自动创作进行中</div>
          <div class="banner-copy">{{ chapterProgress }}，系统正在按步骤推进；需要接手时可以随时暂停或取消。</div>
        </div>
      </div>
      <div v-else-if="stopInfo" class="banner" :class="stopInfo.tone" role="status" data-autopilot-stop>
        <div>
          <div class="banner-title">{{ stopInfo.title }}</div>
          <div class="banner-copy">{{ stopInfo.copy }}</div>
        </div>
      </div>

      <div class="actions" style="margin-top:10px;justify-content:flex-start;flex-wrap:wrap">
        <template v-if="store.autopilotRunning">
          <button class="btn" :disabled="store.autopilotControl === 'PAUSE_REQUESTED'" @click="store.pauseAutopilot()">{{ store.autopilotControl === 'PAUSE_REQUESTED' ? '正在暂停…' : '暂停自动创作' }}</button>
          <button class="btn" :disabled="store.autopilotControl === 'CANCEL_REQUESTED'" @click="store.cancelAutopilot()">{{ store.autopilotControl === 'CANCEL_REQUESTED' ? '正在取消…' : '取消本次自动创作' }}</button>
        </template>
        <template v-else>
          <button v-if="stopInfo" class="btn primary" :disabled="store.autopilotRunning" @click="followStop">{{ stopInfo.action === 'decisions' ? `去处理待决定（${decisionCount}）` : stopInfo.action === 'budget' ? '调整预算' : startButtonLabel }}</button>
          <button v-if="!stopInfo || stopInfo.action === 'decisions' || stopInfo.action === 'budget'" class="btn" :class="{ primary: !stopInfo }" :disabled="decisionCount > 0 || modeBusy" @click="startAutopilot">{{ startButtonLabel }}</button>
        </template>
      </div>

      <div v-if="!store.autopilotRunning" class="autopilot-config" style="margin-top:12px;display:grid;gap:10px;grid-template-columns:repeat(auto-fit,minmax(180px,1fr))">
        <label class="field">
          <span class="field-label">目标章数（留空表示按当前分卷一直写）</span>
          <input v-model="targetDraft" class="input" type="number" min="1" step="1" placeholder="例如 10" />
        </label>
        <label class="field">
          <span class="field-label">同一章自动重写上限</span>
          <select v-model="attemptsDraft" class="input">
            <option value="1">1 次</option>
            <option value="2">2 次</option>
            <option value="3">3 次</option>
            <option value="4">4 次</option>
            <option value="5">5 次</option>
          </select>
        </label>
        <label class="field" style="justify-content:flex-end">
          <span class="field-label">写满本卷后</span>
          <span class="help"><input v-model="autoHandoffDraft" type="checkbox" /> 自动交接下一卷继续写</span>
        </label>
      </div>
      <p v-if="configError" class="banner warning" role="alert">{{ configError }}</p>

      <div class="autopilot-budget" style="margin-top:10px;display:grid;gap:4px">
        <div class="task-row"><span>单章预算上限</span><strong>{{ chapterCapText }}</strong></div>
        <div class="task-row"><span>调整预算</span><span><button class="btn small" @click="budgetOpen ? (budgetOpen = false) : openBudget()">{{ budgetOpen ? '收起预算设置' : '调整预算' }}</button></span></div>
      </div>
      <div v-if="budgetOpen" class="card pad" style="margin-top:8px;display:grid;gap:10px;grid-template-columns:repeat(auto-fit,minmax(180px,1fr))">
        <label class="field">
          <span class="field-label">预算上限（¥，留空表示不设上限）</span>
          <input v-model="monthlyDraft" class="input" type="number" min="0" step="0.01" placeholder="不设上限" />
        </label>
        <label class="field">
          <span class="field-label">单章预算上限（¥，留空表示不设上限）</span>
          <input v-model="chapterDraft" class="input" type="number" min="0" step="0.01" placeholder="不设上限" />
        </label>
        <div class="actions" style="align-items:flex-end">
          <button class="btn primary" :disabled="budgetBusy" @click="submitBudget">{{ budgetBusy ? '正在保存…' : '保存预算' }}</button>
        </div>
        <p v-if="budgetError" class="banner warning" role="alert" style="grid-column:1/-1">{{ budgetError }}</p>
        <div style="grid-column:1/-1"><CommandFeedback :state="budgetState" @confirm="confirmBudget" /></div>
      </div>

      <div v-if="recentActions.length" class="autopilot-actions" style="margin-top:12px">
        <div class="card-title" style="font-size:14px">最近自动动作</div>
        <div v-for="item in recentActions" :key="item.key" class="task-row">
          <span>{{ item.label }}<span v-if="item.time" class="muted"> · {{ item.time }}</span></span>
          <span class="muted">{{ item.outcome }}</span>
        </div>
      </div>
      <div v-else class="muted" style="margin-top:10px">还没有自动推进记录；开始后，每一步动作和停下原因都会记在这里和版本与变更记录里。</div>
    </template>
    <p v-else class="muted" style="margin-top:10px">切到全自动后，这里会出现自动创作的进度、花费和开始按钮。</p>
  </section>
</template>
