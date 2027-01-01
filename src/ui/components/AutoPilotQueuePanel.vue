<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useProjectLibraryStore } from '../stores/projectLibraryStore'
import type { AutopilotQueueUiRow } from '../stores/projectLibraryStore'
import type { AutopilotQueueItemStatus } from '../../application/contracts'

const store = useProjectLibraryStore()
const selectedIds = ref<string[]>([])
const targetChapters = ref<number | ''>('')
const maxProjects = ref(4)
const autoHandoff = ref(true)

const queueRows = computed(() => store.queueRows ?? [])
const queueControl = computed(() => store.queueControl ?? 'IDLE')
const queueRunning = computed(() => Boolean(store.queueRunning))
const queueError = computed(() => store.queueError ?? '')
const queueMessage = computed(() => store.queueMessage ?? '')
const autoProjects = computed(() => store.activeProjects.filter(item => item.mode === 'AUTO' && item.operational))
const visible = computed(() => autoProjects.value.length > 0 || queueRows.value.length > 0)
const busy = computed(() => queueRunning.value || queueControl.value === 'RUNNING' || queueControl.value === 'PAUSE_REQUESTED' || queueControl.value === 'CANCEL_REQUESTED')
const canResumeQueue = computed(() => !queueRunning.value && queueRows.value.some(row => !row.cancelled && (row.paused || row.continueRun)))

watch(autoProjects, projects => {
  const available = new Set(projects.map(item => item.id))
  selectedIds.value = selectedIds.value.filter(id => available.has(id))
}, { immediate: true })

const selectionRows = computed(() => selectedIds.value.map(id => {
  const project = store.findProject(id)
  return { projectId: id, title: project?.title?.trim() || '未命名作品' }
}))

const statusLabels: Record<AutopilotQueueItemStatus | 'QUEUED', string> = {
  QUEUED: '排队中',
  STEP_LIMIT: '已推进一步，继续排队',
  TARGET_REACHED: '已达成目标',
  COMPLETED: '已完成',
  STOPPED: '已停下',
  WAITING: '等待作者处理',
  PAUSED: '已暂停',
  CANCELLED: '已取消',
  SKIPPED: '已跳过',
  FAILED: '未完成',
  DEFERRED: '本轮顺延',
  UNKNOWN: '已返回结果',
}
const failureLabels: Record<string, string> = {
  AUTO_RETRY: '临时失败重试',
  AUTO_REGENERATE: '质量或扣章重生成',
  AUTO_REPLAN: '章纲重新编译',
  BUDGET_OR_QUOTA_EXHAUSTED: '预算或额度耗尽',
  FACT_OR_PLOT_CHANGE: '事实或剧情变更',
  UNKNOWN_REMOTE_OUTCOME: '远端结果未知',
  CONSECUTIVE_FAILURE_THRESHOLD: '连续失败达到上限',
  AUTHOR_DECISION_REQUIRED: '需要作者决定',
}

function toggleProject(projectId: string) {
  if (busy.value) return
  if (selectedIds.value.includes(projectId)) {
    selectedIds.value = selectedIds.value.filter(id => id !== projectId)
  } else {
    selectedIds.value = [...selectedIds.value, projectId]
  }
}
function moveSelection(projectId: string, direction: 'up' | 'down') {
  if (busy.value) return
  const index = selectedIds.value.indexOf(projectId)
  if (index < 0) return
  const target = direction === 'up' ? index - 1 : index + 1
  if (target < 0 || target >= selectedIds.value.length) return
  const copy = selectedIds.value.slice()
  const [id] = copy.splice(index, 1)
  copy.splice(target, 0, id)
  selectedIds.value = copy
}
function queueOptions() {
  return {
    ...(targetChapters.value !== '' && Number(targetChapters.value) > 0 ? { targetChapters: Number(targetChapters.value) } : {}),
    autoHandoff: autoHandoff.value,
    maxProjects: maxProjects.value,
  }
}
async function startQueue() {
  if (!selectedIds.value.length) return
  await store.startAutopilotQueue(selectedIds.value, queueOptions())
}
async function restartWithCurrentSelection() {
  if (!selectedIds.value.length) return
  await store.startAutopilotQueue(selectedIds.value, queueOptions())
}
function rowStatusLabel(row: AutopilotQueueUiRow) {
  if (row.paused && row.status !== 'PAUSED') return '已暂停'
  return statusLabels[row.status] ?? '已返回结果'
}
function rowStatusClass(row: AutopilotQueueUiRow) {
  if (row.paused || ['WAITING', 'PAUSED', 'CANCELLED', 'DEFERRED'].includes(row.status)) return 'warning'
  if (['STOPPED', 'FAILED'].includes(row.status)) return 'danger'
  if (['TARGET_REACHED', 'COMPLETED'].includes(row.status)) return 'success'
  if (['SKIPPED'].includes(row.status)) return 'muted'
  return 'active'
}
function rowFailureLabel(row: AutopilotQueueUiRow) {
  if (!row.failureClass) return ''
  return failureLabels[row.failureClass] ?? '需要到写作页查看原因'
}
function rowActionLabel(row: AutopilotQueueUiRow) {
  if (row.cancelled) return ''
  if (row.paused) return '恢复排队'
  if (row.continueRun || row.status === 'QUEUED') return '暂停此项'
  return row.status === 'TARGET_REACHED' || row.status === 'COMPLETED' ? '' : '重新排队'
}
function toggleRowPause(row: AutopilotQueueUiRow) {
  if (row.paused) {
    store.resumeAutopilotQueueRow(row.projectId)
    return
  }
  if (row.continueRun || row.status === 'QUEUED') {
    store.pauseAutopilotQueueRow(row.projectId)
    return
  }
  store.resumeAutopilotQueueRow(row.projectId)
}
</script>

<template>
  <section v-if="visible" class="autopilot-queue card" data-autopilot-queue>
    <div class="queue-head">
      <div>
        <h2>多书自动队列</h2>
        <p class="muted">按顺序每次为每部全自动作品推进一步，串行执行；暂停或取消其中一部不会影响其他作品。队列状态来自作品现有进度，不保存额外副本。</p>
      </div>
      <div class="queue-actions">
        <button v-if="!busy && canResumeQueue" class="btn" data-queue-resume @click="store.resumeAutopilotQueue()">继续队列</button>
        <button v-if="busy" class="btn" data-queue-pause @click="store.pauseAutopilotQueue()">暂停队列</button>
        <button v-if="queueRows.length" class="btn" data-queue-cancel :disabled="queueControl === 'CANCEL_REQUESTED'" @click="store.cancelAutopilotQueue()">取消队列</button>
        <button v-if="!busy && queueRows.length" class="btn" @click="store.clearAutopilotQueue()">清空列表</button>
        <button v-if="!busy && selectedIds.length" class="btn primary" data-queue-start @click="startQueue">开始排队</button>
      </div>
    </div>

    <div v-if="autoProjects.length" class="queue-pick">
      <div class="queue-pick-title">选择要排队的全自动作品（勾选顺序即优先级，可调整）</div>
      <div class="queue-pick-list">
        <button
          v-for="item in autoProjects"
          :key="item.id"
          type="button"
          class="queue-pick-item"
          :class="{ selected: selectedIds.includes(item.id) }"
          :disabled="busy"
          data-queue-toggle
          :data-project-id="item.id"
          @click="toggleProject(item.id)"
        >
          <span class="queue-check">{{ selectedIds.includes(item.id) ? '✓' : '+' }}</span>
          <span>{{ item.title?.trim() || '未命名作品' }}</span>
          <small>{{ item.committedChapters }} 章 · 待决定 {{ item.pendingDecisions }}</small>
        </button>
      </div>
      <div v-if="selectionRows.length" class="queue-order">
        <div v-for="(row, index) in selectionRows" :key="row.projectId" class="queue-order-row">
          <span>{{ index + 1 }}. {{ row.title }}</span>
          <span class="queue-order-buttons">
            <button class="btn small" :disabled="busy || index === 0" @click="moveSelection(row.projectId, 'up')">上移</button>
            <button class="btn small" :disabled="busy || index === selectionRows.length - 1" @click="moveSelection(row.projectId, 'down')">下移</button>
          </span>
        </div>
      </div>
      <div class="queue-options">
        <label>目标章数（留空按当前分卷）
          <input v-model.number="targetChapters" type="number" min="1" class="input" :disabled="busy" placeholder="例如 6" />
        </label>
        <label>每轮最多推进
          <input v-model.number="maxProjects" type="number" min="1" max="20" class="input" :disabled="busy" />
          部
        </label>
        <label class="queue-toggle"><input v-model="autoHandoff" type="checkbox" :disabled="busy" /> 卷末自动交接</label>
      </div>
    </div>

    <p v-if="queueError" class="queue-error">{{ queueError }}</p>
    <p v-if="queueMessage" class="queue-message">{{ queueMessage }}</p>

    <div v-if="queueRows.length" class="queue-list">
      <div v-for="row in queueRows" :key="row.projectId" class="queue-row" data-queue-row :data-project-id="row.projectId">
        <div class="queue-row-main">
          <strong>{{ row.title }}</strong>
          <span class="queue-status" :class="rowStatusClass(row)">{{ rowStatusLabel(row) }}</span>
          <small>第 {{ row.priority }} 顺位 · 已提交 {{ row.committedChapters ?? '—' }} 章<template v-if="row.pendingDecisions != null"> · 待决定 {{ row.pendingDecisions }}</template></small>
        </div>
        <div class="queue-row-note">
          {{ row.reason }}<template v-if="rowFailureLabel(row)">（{{ rowFailureLabel(row) }}）</template>
        </div>
        <div v-if="!row.cancelled && !['TARGET_REACHED', 'COMPLETED', 'SKIPPED', 'STOPPED', 'FAILED'].includes(row.status)" class="queue-row-actions">
          <button class="btn small" data-queue-row-pause @click="toggleRowPause(row)">{{ rowActionLabel(row) }}</button>
          <button class="btn small" data-queue-row-cancel @click="store.cancelAutopilotQueueRow(row.projectId)">移出队列</button>
        </div>
      </div>
    </div>
    <div v-if="!busy && queueControl === 'CANCELLED' && selectedIds.length" class="queue-restart">
      <button class="btn" @click="restartWithCurrentSelection">按当前选择重新排队</button>
    </div>
  </section>
</template>

<style scoped>
.autopilot-queue { padding: 16px 18px; margin-top: 16px; display: grid; gap: 12px; }
.queue-head { display: flex; justify-content: space-between; gap: 16px; flex-wrap: wrap; align-items: flex-start; }
.queue-head h2 { margin: 0 0 4px; font-size: 15px; }
.queue-head p { margin: 0; font-size: 12px; max-width: 720px; }
.queue-actions { display: flex; gap: 8px; flex-wrap: wrap; }
.queue-pick-title { font-size: 12px; color: var(--muted); margin-bottom: 6px; }
.queue-pick-list { display: flex; flex-wrap: wrap; gap: 8px; }
.queue-pick-item { display: inline-flex; align-items: center; gap: 6px; padding: 6px 10px; border-radius: 8px; border: 1px solid var(--line); background: var(--surface); color: var(--text); cursor: pointer; font-size: 12px; }
.queue-pick-item.selected { border-color: var(--pine); background: color-mix(in srgb, var(--pine) 10%, var(--surface)); }
.queue-pick-item small { color: var(--muted); }
.queue-check { font-weight: 700; color: var(--pine); }
.queue-order { margin-top: 8px; display: grid; gap: 4px; }
.queue-order-row { display: flex; justify-content: space-between; align-items: center; font-size: 12px; padding: 4px 8px; border-radius: 6px; background: var(--surface-muted, rgba(0, 0, 0, 0.03)); }
.queue-order-buttons { display: inline-flex; gap: 4px; }
.queue-options { display: flex; flex-wrap: wrap; gap: 12px; align-items: center; margin-top: 10px; font-size: 12px; }
.queue-options label { display: inline-flex; align-items: center; gap: 6px; }
.queue-options .input { width: 80px; }
.queue-toggle input { width: auto; }
.queue-error { color: var(--danger); font-size: 12px; margin: 0; }
.queue-message { color: var(--muted); font-size: 12px; margin: 0; }
.queue-list { display: grid; gap: 8px; }
.queue-row { padding: 10px 12px; border: 1px solid var(--line); border-radius: 8px; display: grid; gap: 4px; }
.queue-row-main { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.queue-row-main small { color: var(--muted); }
.queue-row-note { font-size: 12px; color: var(--muted); }
.queue-row-actions { display: flex; gap: 6px; margin-top: 2px; }
.queue-status { font-size: 11px; padding: 1px 6px; border-radius: 999px; background: var(--surface-muted, rgba(0, 0, 0, 0.06)); }
.queue-status.danger { color: var(--danger); }
.queue-status.success { color: var(--pine); }
.queue-status.warning { color: var(--warning, #8a5a00); }
.queue-status.muted { color: var(--muted); }
</style>
