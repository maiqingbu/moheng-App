<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useProjectLibraryStore } from '../stores/projectLibraryStore'
import type { ProjectLibraryItem, SubmissionBatchItem, SubmissionPlatformReadiness } from '../../application/contracts'

const store = useProjectLibraryStore()
const selectedIds = ref<string[]>([])
const exportDirectory = computed(() => store.batchExportDirectory ?? '')
const exportDirectorySource = computed(() => store.batchExportDirectorySource ?? '')
const batchRunning = computed(() => Boolean(store.batchExportRunning))
const batchError = computed(() => store.batchExportError ?? '')
const batchResult = computed(() => store.batchExportResult ?? null)
const candidates = computed(() => (store.projects ?? []).filter(item =>
  item.lifecycle === 'ACTIVE' && item.operational && item.committedChapters > 0
))
const visible = computed(() => candidates.value.length > 0 || batchResult.value != null || Boolean(batchError.value))

watch(candidates, projects => {
  const available = new Set(projects.map(item => item.id))
  selectedIds.value = selectedIds.value.filter(id => available.has(id))
}, { immediate: true })

onMounted(() => {
  if (typeof store.loadBatchExportDirectory === 'function' && !exportDirectory.value) {
    void store.loadBatchExportDirectory()
  }
})

function toggle(projectId: string) {
  if (batchRunning.value) return
  selectedIds.value = selectedIds.value.includes(projectId)
    ? selectedIds.value.filter(id => id !== projectId)
    : [...selectedIds.value, projectId]
}
function selectAll() {
  if (batchRunning.value) return
  selectedIds.value = candidates.value.map(item => item.id)
}
async function startBatch() {
  if (batchRunning.value || !selectedIds.value.length) return
  await store.runSubmissionBatchExport(selectedIds.value)
}
function projectTitle(item: ProjectLibraryItem) {
  return item.title?.trim() || '未命名作品'
}
function itemStatusLabel(item: SubmissionBatchItem) {
  return item.status === 'EXPORTED' ? '已导出并核对' : '未导出'
}
function platformGateLabel(platform: SubmissionPlatformReadiness) {
  if (!platform.meetsChapterGate) return `已导出 ${platform.exportedChapters} 章，未满 3 章`
  if (!platform.meetsWordGate && platform.minimumWords != null) return `还差 ${platform.missingWords} 字达到首投门槛`
  return '字数与章节门槛已满足'
}
function platformReadyLabel(platform: SubmissionPlatformReadiness) {
  if (!platform.consistent) return '与投稿清单不一致'
  if (platform.readyForSubmission) return '可投稿'
  if (!platform.checklistReady) return '清单仍有待办项'
  return '暂未满足'
}
function manifestFileName(path: string) {
  return path.split(/[\\/]/).pop() || 'submission-batch.json'
}
</script>

<template>
  <section v-if="visible" class="submission-batch card" data-submission-batch>
    <div class="batch-head">
      <div>
        <h2>批量导出与投稿清单</h2>
        <p class="muted">把所选作品的全书正文导出到默认导出位置，并把导出结果的章数、字数逐项对照投稿清单；不会改动正文或投稿清单本身。</p>
      </div>
      <div class="batch-actions">
        <button v-if="!batchRunning" class="btn" @click="selectAll">全选可导出作品</button>
        <button v-if="batchRunning" class="btn" disabled>正在导出…</button>
        <button class="btn primary" data-submission-batch-start :disabled="batchRunning || !selectedIds.length" @click="startBatch">导出所选作品并核对清单</button>
      </div>
    </div>

    <p class="batch-directory">
      导出位置：<span>{{ exportDirectory || '正在读取默认导出位置…' }}</span>
      <small v-if="exportDirectory && exportDirectorySource === 'SYSTEM_DEFAULT'">（尚未在设置中保存导出目录，当前使用默认位置）</small>
    </p>

    <div v-if="candidates.length" class="batch-pick-list">
      <button
        v-for="item in candidates"
        :key="item.id"
        type="button"
        class="batch-pick-item"
        :class="{ selected: selectedIds.includes(item.id) }"
        :disabled="batchRunning"
        :data-project-id="item.id"
        @click="toggle(item.id)"
      >
        <span class="batch-check">{{ selectedIds.includes(item.id) ? '✓' : '+' }}</span>
        <span>{{ projectTitle(item) }}</span>
        <small>{{ item.committedChapters }} 章 · {{ item.totalWords?.toLocaleString?.() ?? item.totalWords }} 字</small>
      </button>
    </div>
    <p v-else-if="!batchResult" class="muted">还没有可导出的作品；至少正式提交 1 章后即可批量导出。</p>

    <p v-if="batchError" class="batch-error">{{ batchError }}</p>

    <div v-if="batchResult" class="batch-results" data-submission-batch-result>
      <p class="batch-summary">
        {{ batchResult.status === 'COMPLETED' ? '全部导出完成' : batchResult.status === 'PARTIAL' ? '部分导出完成' : '本次未能导出' }}：
        成功 {{ batchResult.exportedCount }} 部，未完成 {{ batchResult.failedCount }} 部；
        批次清单 <span>{{ manifestFileName(batchResult.manifestPath) }}</span> 已写入导出位置。
      </p>
      <article v-for="item in batchResult.items" :key="item.projectId" class="batch-result" :data-project-id="item.projectId">
        <div class="batch-result-head">
          <strong>{{ item.title }}</strong>
          <span class="batch-status" :class="item.status === 'EXPORTED' ? 'success' : 'danger'">{{ itemStatusLabel(item) }}</span>
        </div>
        <template v-if="item.status === 'EXPORTED' && item.export">
          <p class="batch-path">文件：{{ item.export.finalPath }}</p>
          <p class="batch-note">共 {{ item.export.chapters.length }} 章、{{ item.export.sourceCharacterCount.toLocaleString() }} 字；文件校验值 {{ item.export.sha256.slice(0, 12) }}…</p>
          <div v-if="item.submission" class="batch-submission">
            <p class="batch-note" :class="{ 'batch-mismatch': !item.submission.consistent }">
              {{ item.submission.note }}
            </p>
            <div v-for="(platform, index) in item.submission.platforms" :key="`${item.projectId}:${platform.platformId}:${index}`" class="batch-platform">
              <strong>{{ platform.displayName || '投稿平台' }}</strong>
              <span class="batch-platform-gate">{{ platformGateLabel(platform) }}</span>
              <span class="batch-platform-ready" :class="platform.readyForSubmission ? 'success' : 'warning'">{{ platformReadyLabel(platform) }}</span>
              <small v-if="platform.minimumWords != null">首投门槛约 {{ platform.minimumWords.toLocaleString() }} 字，导出 {{ platform.exportedWords.toLocaleString() }} 字</small>
              <small v-else>导出 {{ platform.exportedWords.toLocaleString() }} 字，该平台无硬性字数门槛</small>
            </div>
          </div>
        </template>
        <p v-else class="batch-note batch-mismatch">{{ item.reason || '导出未完成。' }}</p>
      </article>
    </div>
  </section>
</template>

<style scoped>
.submission-batch { padding: 16px 18px; margin-top: 16px; display: grid; gap: 12px; }
.batch-head { display: flex; justify-content: space-between; gap: 16px; flex-wrap: wrap; align-items: flex-start; }
.batch-head h2 { margin: 0 0 4px; font-size: 15px; }
.batch-head p { margin: 0; font-size: 12px; max-width: 720px; }
.batch-actions { display: flex; gap: 8px; flex-wrap: wrap; }
.batch-directory { margin: 0; font-size: 12px; color: var(--muted); word-break: break-all; }
.batch-pick-list { display: flex; flex-wrap: wrap; gap: 8px; }
.batch-pick-item { display: inline-flex; align-items: center; gap: 6px; padding: 6px 10px; border-radius: 8px; border: 1px solid var(--line); background: var(--surface); color: var(--text); cursor: pointer; font-size: 12px; }
.batch-pick-item.selected { border-color: var(--pine); background: color-mix(in srgb, var(--pine) 10%, var(--surface)); }
.batch-pick-item small { color: var(--muted); }
.batch-check { font-weight: 700; color: var(--pine); }
.batch-error { color: var(--danger); font-size: 12px; margin: 0; }
.batch-summary { margin: 0; font-size: 12px; }
.batch-result { margin-top: 8px; padding: 10px 12px; border: 1px solid var(--line); border-radius: 8px; display: grid; gap: 4px; }
.batch-result-head { display: flex; align-items: center; gap: 8px; }
.batch-status { font-size: 11px; padding: 1px 6px; border-radius: 999px; background: var(--surface-muted, rgba(0, 0, 0, 0.06)); }
.batch-status.success { color: var(--pine); }
.batch-status.danger { color: var(--danger); }
.batch-path { margin: 0; font-size: 12px; word-break: break-all; }
.batch-note { margin: 0; font-size: 12px; color: var(--muted); }
.batch-mismatch { color: var(--danger); }
.batch-submission { display: grid; gap: 6px; margin-top: 4px; }
.batch-platform { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 6px 8px; border-radius: 6px; background: var(--surface-muted, rgba(0, 0, 0, 0.03)); font-size: 12px; }
.batch-platform small { color: var(--muted); }
.batch-platform-ready.success { color: var(--pine); }
.batch-platform-ready.warning { color: var(--warning, #8a5a00); }
</style>
