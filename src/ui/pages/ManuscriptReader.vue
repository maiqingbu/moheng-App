<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageHeader from '../components/PageHeader.vue'
import CommandFeedback from '../components/CommandFeedback.vue'
import BaseModal from '../components/BaseModal.vue'
import { useProjectStore } from '../stores/projectStore'
import { displayChapterTitle, productErrorMessage, sanitizeProductText } from '../presentation/productLanguage'
import { formatProgressPercent } from '../presentation/progress'
import { sentenceDiff } from '../presentation/textDiff'
import { buildReaderForwardCommand, buildReaderRevisionCommands } from '../flows/readerRevision'
import type { ExportCapabilityProjection, ExportProgressProjection, ExportReceiptProjection } from '../../application/contracts'

const store = useProjectStore()
const router = useRouter()
const route = useRoute()
const volumeId = ref('')
const chapterId = ref('')
const query = ref('')
const feedback = ref('')
const revisionError = ref('')
const pendingChangeRequestId = ref('')
const exportCapability = ref<ExportCapabilityProjection | null>(null)
const exportProgress = ref<ExportProgressProjection | null>(null)
const exportReceipt = ref<ExportReceiptProjection | null>(null)
const exportError = ref('')
const exporting = ref(false)
let exportPollTimer: ReturnType<typeof setTimeout> | undefined
let exportGeneration = 0
let exportReaderUnmounted = false
const revisionState = computed(() => store.commandState('reader-revision-proposal'))
const revisionImpactState = computed(() => store.commandState('reader-revision-impact'))
const revising = ref(false)
const revisionOutcome = ref('')
const revisionImpactCount = ref(0)
const revisionBudgetBlocked = ref(false)
const quotaBusy = ref(false)
// Owner decision 2026-12-11: one note, two meanings. 「改这一章」rewrites the
// text in hand; 「只影响后面」keeps it and tells the chapters still to be
// written how to go on.
type RevisionIntent = 'REWRITE' | 'FORWARD'
const revisionIntent = ref<RevisionIntent>('REWRITE')
const forwarding = ref(false)
const forwardOutcome = ref('')
const forwardState = computed(() => store.commandState('reader-revision-forward'))
const volumes = computed(() => store.readerVolumes?.items ?? [])
const chapters = computed(() => volumeId.value ? store.chapterLists[volumeId.value]?.items ?? [] : [])
// The version list is the chapter's official texts only.
const versionReason = (value: unknown) => {
  if (value === 'REVISION') return '按修订意见重写后的正式版本'
  if (value === 'FIRST_VERSION') return '最初提交的正式版本'
  return sanitizeProductText(value, '正式版本')
}
// 旧版正文一直保留在版本库里；这里只是把它读出来给作者对照，不会改动任何正文。
const versionOpen = ref(false)
const versionLoading = ref(false)
const versionError = ref('')
const versionMode = ref<'READ' | 'DIFF'>('READ')
const versionExporting = ref(false)
const versionExportError = ref('')
const versionDetail = computed(() => store.chapterVersionDetail)
const versionDiff = computed(() => {
  const detail = versionDetail.value
  if (!detail?.previous) return []
  return sentenceDiff(detail.previous.body, detail.body)
})
const versionTitle = computed(() => {
  const detail = versionDetail.value
  if (!detail) return '这一版的正文'
  const state = detail.current ? '当前正文' : '历史版本，非当前正文'
  return `第 ${detail.chapterNumber} 章 · ${displayChapterTitle(detail.chapterTitle)} · ${detail.label}（${state}）`
})
const zhuqueStatusLabels = {
  PENDING: '待检测', PASS: '已通过', FAIL: '未通过', ERROR: '检测异常', STALE: '旧结果已失效',
} as const
const zhuqueOutcome = ref<'COMPLETED' | 'ERROR'>('COMPLETED')
const zhuqueDigest = ref('')
const zhuqueVerdict = ref('')
const zhuqueEvidence = ref('')
const zhuqueRates = ref({ human: '', suspectedAI: '', ai: '' })
const zhuqueError = ref('')
const zhuqueSaving = ref(false)

async function recordZhuque() {
  const detail = versionDetail.value
  if (!detail?.current || !detail.zhuque || zhuqueSaving.value) return
  zhuqueSaving.value = true
  zhuqueError.value = ''
  try {
    const { human, suspectedAI, ai } = zhuqueRates.value
    const rates = zhuqueOutcome.value === 'ERROR' ? null
      : { human: Number(human), suspectedAI: Number(suspectedAI), ai: Number(ai) }
    await store.runCommand('record-zhuque', {
      type: 'zhuque_result_record',
      payload: {
        chapterId: detail.chapterId, finalChapterRef: detail.zhuque.finalChapterRef,
        bodySha256: zhuqueDigest.value.trim().toLowerCase(), outcome: zhuqueOutcome.value,
        reportedVerdict: zhuqueVerdict.value.trim(), evidence: zhuqueEvidence.value.trim(), rates,
      },
    })
    if (versionOpen.value && versionDetail.value?.id === detail.id) {
      await store.loadChapterVersion(detail.chapterId, detail.id)
    }
  } catch (error) {
    zhuqueError.value = productErrorMessage(error, '朱雀结果未保存，请核对正文版本和报告。')
  } finally {
    zhuqueSaving.value = false
  }
}

async function openVersion(version: { id: string; label: string }) {
  versionOpen.value = true
  versionLoading.value = true
  versionError.value = ''
  versionExportError.value = ''
  zhuqueError.value = ''
  zhuqueOutcome.value = 'COMPLETED'
  zhuqueDigest.value = ''
  zhuqueVerdict.value = ''
  zhuqueEvidence.value = ''
  zhuqueRates.value = { human: '', suspectedAI: '', ai: '' }
  versionMode.value = 'READ'
  try {
    await store.loadChapterVersion(chapterId.value, version.id)
  } catch (error) {
    versionError.value = productErrorMessage(error, '读不到这一版正文，请稍后再试。')
  } finally {
    versionLoading.value = false
  }
}
// Every export first asks where the file should go: the saved default folder
// or a folder picked right now. The first confirmation saves the shown folder
// as the default so App Settings can display its full path.
type ExportDestinationRequest = { kind: 'FINAL'; volumeId?: string } | { kind: 'VERSION' }
const exportDestinationRequest = ref<ExportDestinationRequest | null>(null)
const exportDirectoryInfo = ref<{ defaultDirectory: string; source: 'SAVED' | 'SYSTEM_DEFAULT' } | null>(null)
const exportDirectoryError = ref('')
const exportDirectoryBusy = ref(false)
async function askExportDestination(request: ExportDestinationRequest) {
  exportDirectoryError.value = ''
  exportDirectoryInfo.value = null
  exportDestinationRequest.value = request
  try {
    exportDirectoryInfo.value = await store.queryExportDirectory()
  } catch (error) {
    exportDirectoryError.value = productErrorMessage(error, '读取默认导出位置失败，请重试。')
  }
}
function cancelExportDestination() {
  if (exportDirectoryBusy.value) return
  exportDestinationRequest.value = null
  exportDirectoryError.value = ''
}
async function chooseExportFolder() {
  if (exportDirectoryBusy.value) return
  exportDirectoryError.value = ''
  exportDirectoryBusy.value = true
  try {
    const picked = await store.pickExportDirectory(exportDirectoryInfo.value?.defaultDirectory || undefined)
    if (picked.cancelled || !picked.directory) return
    const saved = await store.setExportDirectory(picked.directory)
    exportDirectoryInfo.value = saved
    await confirmExportDestination(saved.defaultDirectory)
  } catch (error) {
    exportDirectoryError.value = productErrorMessage(error, '选择导出位置失败，请重试。')
  } finally {
    exportDirectoryBusy.value = false
  }
}
async function useDefaultExportDestination() {
  const info = exportDirectoryInfo.value
  if (!info?.defaultDirectory || exportDirectoryBusy.value) return
  exportDirectoryError.value = ''
  exportDirectoryBusy.value = true
  try {
    const directory = info.source === 'SAVED'
      ? info.defaultDirectory
      : (await store.setExportDirectory(info.defaultDirectory)).defaultDirectory
    await confirmExportDestination(directory)
  } catch (error) {
    exportDirectoryError.value = productErrorMessage(error, '保存默认导出位置失败，请重试。')
  } finally {
    exportDirectoryBusy.value = false
  }
}
async function confirmExportDestination(outputDir: string) {
  const request = exportDestinationRequest.value
  if (!request) return
  exportDestinationRequest.value = null
  exportDirectoryError.value = ''
  if (request.kind === 'VERSION') await runVersionExport(outputDir)
  else await runFinalExport(request.volumeId, outputDir)
}
async function runVersionExport(outputDir: string) {
  const detail = versionDetail.value
  if (!detail) return
  versionExporting.value = true
  versionExportError.value = ''
  try {
    await store.exportChapterVersion(detail.chapterId, detail.id, outputDir)
  } catch (error) {
    versionExportError.value = productErrorMessage(error, '这一版暂时没能导出，请稍后再试。')
  } finally {
    versionExporting.value = false
  }
}
const budgetBlocked = (message: unknown) =>
  /B08_PRODUCTION_BUDGET_INSUFFICIENT/.test(String(message ?? ''))
const exportProgressRatio = computed(() => {
  const progress = exportProgress.value
  if (!progress || progress.totalCharacters <= 0) return 0
  return Math.min(1, Math.max(0, progress.completedCharacters / progress.totalCharacters))
})
const exportUnavailableMessage = computed(() => {
  if (!exportCapability.value) return '正在核验正式导出能力…'
  if (exportCapability.value.reason === 'DEMO_ONLY') return '演示模式不支持导出正式成品。'
  if (exportCapability.value.reason === 'NO_CURRENT_FINAL_CHAPTERS') return '当前作品还没有可导出的正式章节。'
  return '当前暂不可导出正式成品。'
})

function exportErrorMessage(error: unknown) {
  const code = error instanceof Error ? error.message : String(error)
  const messages: Record<string, string> = {
    EXPORT_UNAVAILABLE_IN_BROWSER_DEMO: '浏览器演示模式不能导出正式成品。',
    EXPORT_IO_ERROR: '文件写入失败，未生成正式导出结果记录。请检查磁盘空间后重试。',
    EXPORT_SECURITY_SCAN_FAILED: '导出内容触发安全检查，成品和结果记录均未生成。请检查正文中的密钥或内部资料。',
    EXPORT_PATH_INVALID: '导出目录不可用，请检查作品数据目录后重试。',
    EXPORT_SOURCE_READ_FAILED: '读取正式章节失败，未生成导出成品。',
    EXPORT_SOURCE_CHANGED: '正式章节在导出时发生变化，请刷新后重试。',
    EXPORT_SOURCE_NUL_UNSUPPORTED: '正式章节包含当前 TXT 格式无法安全处理的空字符，未生成成品或结果记录。',
    EXPORT_PROJECT_MISMATCH: '导出结果记录与当前作品或请求不匹配，未显示该记录。',
    EXPORT_ALREADY_RUNNING: '这项导出仍在处理中，请稍后查看进度。',
    EXPORT_PROJECT_NOT_READY: '作品当前不可导出，请完成恢复或维护后重试。',
    EXPORT_FILE_UNAVAILABLE: '此前导出的文件已不可用，可以重新导出。',
    EXPORT_FINALIZE_FAILED: '导出文件未能正式完成，请重试。',
    NO_CURRENT_FINAL_CHAPTERS: '当前作品还没有可导出的正式章节。',
  }
  return messages[code] ?? productErrorMessage(error, '导出没有完成，正式结果记录尚未生成。')
}

function clearExportPoll() {
  if (exportPollTimer) clearTimeout(exportPollTimer)
  exportPollTimer = undefined
}

function isCurrentExport(projectId: string, generation: number) {
  return !exportReaderUnmounted && store.currentProjectId === projectId && exportGeneration === generation
}

async function refreshExportCapability(projectId = store.currentProjectId, generation = exportGeneration) {
  if (!projectId) return
  exportError.value = ''
  try {
    const capability = await store.loadExportCapability(projectId)
    if (!isCurrentExport(projectId, generation)) return
    exportCapability.value = capability
    const latest = await store.loadLatestExportReceipt(projectId)
    if (!isCurrentExport(projectId, generation)) return
    if (latest.status === 'COMPLETED' && latest.projectId !== projectId) {
      throw new Error('EXPORT_PROJECT_MISMATCH')
    }
    exportReceipt.value = latest.status === 'COMPLETED' ? latest : null
  } catch (error) {
    if (isCurrentExport(projectId, generation)) exportError.value = exportErrorMessage(error)
  }
}

async function pollExport(requestId: string, projectId: string, generation: number, scopedVolumeId?: string) {
  if (!exporting.value || !isCurrentExport(projectId, generation)) return
  try {
    const status = await store.queryExportReceipt(requestId, projectId)
    if (!isCurrentExport(projectId, generation)) return
    if (status.status !== 'NONE' && status.requestId !== requestId) {
      throw new Error('EXPORT_PROJECT_MISMATCH')
    }
    if (status.status === 'COMPLETED' && (status.projectId !== projectId || status.volumeId !== scopedVolumeId)) {
      throw new Error('EXPORT_PROJECT_MISMATCH')
    }
    if (status.status === 'RUNNING' || status.status === 'FINALIZING') exportProgress.value = status
    if (status.status === 'COMPLETED') {
      exportReceipt.value = status
      exportProgress.value = null
      exporting.value = false
    }
  } catch {
    // The create command may not have published its first progress snapshot yet.
  }
  if (exporting.value && isCurrentExport(projectId, generation)) {
    exportPollTimer = setTimeout(() => void pollExport(requestId, projectId, generation, scopedVolumeId), 450)
  }
}

async function runFinalExport(scopedVolumeId: string | undefined, outputDir: string) {
  if (!exportCapability.value?.available || exporting.value) return
  const projectId = store.currentProjectId
  if (!projectId) return
  const generation = ++exportGeneration
  const isCurrent = () => isCurrentExport(projectId, generation)
  exporting.value = true
  exportError.value = ''
  exportReceipt.value = null
  const requestId = crypto.randomUUID()
  exportPollTimer = setTimeout(() => void pollExport(requestId, projectId, generation, scopedVolumeId), 150)
  try {
    const receipt = await store.createExport(requestId, 'TXT', projectId, scopedVolumeId, outputDir)
    if (!isCurrent()) return
    if (receipt.projectId !== projectId || receipt.requestId !== requestId || receipt.volumeId !== scopedVolumeId) {
      throw new Error('EXPORT_PROJECT_MISMATCH')
    }
    if (receipt.status !== 'COMPLETED') throw new Error('EXPORT_RECEIPT_MISSING')
    exportReceipt.value = receipt
    exportProgress.value = null
  } catch (error) {
    if (!isCurrent()) return
    if (exportReceipt.value?.status === 'COMPLETED') return
    try {
      const recovered = await store.queryExportReceipt(requestId, projectId)
      if (!isCurrent()) return
      if (recovered.status !== 'NONE'
        && (recovered.requestId !== requestId || ('projectId' in recovered && recovered.projectId !== projectId))) {
        throw new Error('EXPORT_PROJECT_MISMATCH')
      }
      if (recovered.status === 'COMPLETED' && recovered.volumeId === scopedVolumeId) {
        exportReceipt.value = recovered
        exportProgress.value = null
        return
      }
    } catch {
      // Report the original typed failure; query errors never imply success.
    }
    exportError.value = exportErrorMessage(error)
  } finally {
    if (isCurrent()) {
      exporting.value = false
      clearExportPoll()
    }
  }
}

watch(() => store.currentProjectId, projectId => {
  exportGeneration += 1
  clearExportPoll()
  exporting.value = false
  exportCapability.value = null
  exportProgress.value = null
  exportReceipt.value = null
  exportError.value = ''
  if (projectId) void refreshExportCapability(projectId, exportGeneration)
}, { flush: 'sync' })

async function pickVolume(id: string) {
  volumeId.value = id
  // Always re-read the list: chapters written after this page was last opened
  // carry their own titles and word counts, and a cached list would still show
  // them as empty planned chapters.
  await store.loadChapterList(id, true)
  // Open on the newest chapter that actually has text: the list is newest
  // first, so an empty planned chapter would otherwise read as if the work had
  // been lost.
  const target = chapters.value.find(chapter => chapter.wordCount > 0) ?? chapters.value[0]
  if (target) await pickChapter(target.id)
}
async function pickChapter(id: string) {
  chapterId.value = id
  await Promise.all([store.loadChapter(id), store.loadChapterVersions(id)])
}
async function openRequestedChapter(id: string) {
  for (const volume of volumes.value) {
    await store.loadChapterList(volume.id, true)
    const items = store.chapterLists[volume.id]?.items ?? []
    if (!items.some(chapter => chapter.id === id)) continue
    volumeId.value = volume.id
    await pickChapter(id)
    return true
  }
  return false
}
async function openHit(hit: { volumeId: string; chapterId: string }) {
  volumeId.value = hit.volumeId
  await store.loadChapterList(hit.volumeId, true)
  await pickChapter(hit.chapterId)
}
async function search() {
  if (!query.value.trim()) return
  await store.search(query.value.trim())
}
async function revise(options: { retry?: boolean } = {}) {
  const projectId = store.currentProjectId
  const chapter = store.activeChapter
  if (!projectId || !chapter || chapter.id !== chapterId.value || !feedback.value.trim()) return
  if (revising.value) return
  revisionError.value = ''
  revisionOutcome.value = ''
  revisionBudgetBlocked.value = false
  if (!options.retry) pendingChangeRequestId.value = ''
  revising.value = true
  try {
    const commands = buildReaderRevisionCommands({
      projectId,
      chapterId: chapter.id,
      chapterNumber: chapter.number,
      chapterTitle: chapter.title,
      feedback: feedback.value,
    }, Date.now(), options.retry ? pendingChangeRequestId.value || undefined : undefined)
    if (!options.retry) {
      const created = await store.runCommand('reader-revision-proposal', commands.proposal)
      if (created.finalStatus !== 'committed') throw new Error(created.message || '修改请求未能保存。')
      pendingChangeRequestId.value = commands.changeRequestId
      const preflight = await store.runCommand('reader-revision-impact', commands.impact)
      if (preflight.finalStatus !== 'committed') {
        throw new Error(preflight.message || '影响预检未完成；正文尚未修改。')
      }
      revisionImpactCount.value = Array.isArray(preflight.result?.items)
        ? preflight.result.items.length
        : 0
    }
    const rewritten = await store.runCommand('reader-revision', commands.revision)
    if (rewritten.finalStatus !== 'committed') {
      revisionBudgetBlocked.value = budgetBlocked(rewritten.message)
      throw new Error(
        revisionBudgetBlocked.value
          ? '本章的模型调用额度已经用完，这次修订还没开始。'
          : rewritten.message || '修订未能提交；原正文保持不变，可到制作中心重试。',
      )
    }
    feedback.value = ''
    revisionOutcome.value = revisionImpactCount.value
      ? `本章已按修订意见重写并提交为新的正文版本（影响预检 ${revisionImpactCount.value} 项），旧版本仍可在版本列表查看。这版改变了哪些剧情事实、后面哪几章的章纲引用了旧原文，都列在「待决定」里，确认后才写入。`
      : '本章已按修订意见重写并提交为新的正文版本，旧版本仍可在版本列表查看。这版改变了哪些剧情事实、后面哪几章的章纲引用了旧原文，都列在「待决定」里，确认后才写入。'
    await Promise.all([
      store.loadChapter(chapter.id),
      store.loadChapterVersions(chapter.id),
    ])
    await store.loadDecisions()
  } catch (error) {
    revisionBudgetBlocked.value = revisionBudgetBlocked.value || budgetBlocked(error instanceof Error ? error.message : error)
    revisionError.value = revisionBudgetBlocked.value
      ? '本章的模型调用额度已经用完，这次修订还没开始。给本章追加一次额度后即可重写。'
      : pendingChangeRequestId.value
        ? productErrorMessage(error, '修订已开始但未完成；原正文保持不变，可到制作中心重试。')
        : productErrorMessage(error, '修订未能开始。')
  } finally {
    revising.value = false
  }
}

// 「只影响后面」: the note becomes a writing requirement for the chapters that
// are still to be written. Nothing already committed is rewritten.
async function applyForward() {
  const projectId = store.currentProjectId
  const chapter = store.activeChapter
  if (!projectId || !chapter || !feedback.value.trim() || forwarding.value) return
  revisionError.value = ''
  forwardOutcome.value = ''
  forwarding.value = true
  try {
    const result = await store.runCommand(
      'reader-revision-forward',
      buildReaderForwardCommand({
        projectId,
        chapterId: chapter.id,
        chapterNumber: chapter.number,
        chapterTitle: chapter.title,
        feedback: feedback.value,
      }),
    )
    if (result.finalStatus !== 'committed') throw new Error(result.message || '这条要求没能保存。')
    forwardOutcome.value = `已记为之后章节的写作要求：往后每一章的规划和写作都会照这条来，第 ${chapter.number} 章已提交的正文没有改动。要撤销，可在设置里的写作规矩删除它。`
    feedback.value = ''
  } catch (error) {
    revisionError.value = productErrorMessage(error, '这条要求没能保存，请稍后重试。')
  } finally {
    forwarding.value = false
  }
}

// A finished chapter spent its allowance on the first text. The author decides
// whether a revision gets one more, and the retry continues from the same note.
async function grantQuotaAndRetry() {
  const projectId = store.currentProjectId
  const chapter = store.activeChapter
  if (!projectId || !chapter || quotaBusy.value) return
  quotaBusy.value = true
  revisionError.value = ''
  try {
    const result = await store.runCommand('reader-revision-quota', {
      type: 'production_reset_chapter_quota',
      projectId,
      payload: { chapterId: chapter.id },
    })
    if (result.finalStatus !== 'committed') throw new Error(result.message || '额度没能追加。')
    revisionBudgetBlocked.value = false
    await revise({ retry: true })
  } catch (error) {
    revisionError.value = productErrorMessage(error, '额度没能追加，请稍后重试。')
  } finally {
    quotaBusy.value = false
  }
}

async function openPendingChangeRequest() {  if (!store.currentProjectId || !pendingChangeRequestId.value) return
  await router.push({
    name: 'history',
    params: { id: store.currentProjectId },
    query: { changeRequestId: pendingChangeRequestId.value },
  })
}

onMounted(async () => {
  await store.loadReaderVolumes()
  await refreshExportCapability(store.currentProjectId, exportGeneration)
  // 评估未通过时，写作页会给一章一个「去修订」入口；这里按章号定位到那一章。
  const requested = typeof route.query.chapterId === 'string' ? route.query.chapterId : ''
  if (requested && await openRequestedChapter(requested)) return
  if (volumes.value[0]) await pickVolume(volumes.value[0].id)
})

onUnmounted(() => {
  exportReaderUnmounted = true
  exportGeneration += 1
  clearExportPoll()
})
</script>

<template>
  <div class="page">
    <PageHeader title="稿件" subtitle="按卷阅读已入库的章节，查看版本、导出成品；人物和线索在“资料库”。">
      <div class="actions"><input v-model="query" class="input" style="width:220px" placeholder="搜索正文 / 人名 / 地点" @keyup.enter="search"><button class="btn" @click="search">搜索</button></div>
    </PageHeader>

    <div v-if="store.searchResults.items.length" class="card pad" style="margin-bottom:14px">
      <strong>搜索结果</strong>
      <button v-for="hit in store.searchResults.items" :key="hit.id" class="chapter-link" @click="openHit(hit)">第 {{ hit.chapterNumber }} 章 · {{ hit.title }} — {{ hit.excerpt }}</button>
    </div>

    <div class="reader-layout">
      <aside class="chapter-nav card pad">
        <select v-model="volumeId" class="select" @change="pickVolume(volumeId)"><option v-for="volume in volumes" :key="volume.id" :value="volume.id">第 {{ volume.number }} 卷 · {{ volume.title }}</option></select>
        <button v-for="chapter in chapters" :key="chapter.id" class="chapter-link" :class="{ active: chapter.id === chapterId, producing: chapter.status === 'producing' }" @click="pickChapter(chapter.id)">第 {{ chapter.number }} 章<template v-if="displayChapterTitle(chapter.title)"> · {{ displayChapterTitle(chapter.title) }}</template></button>
      </aside>

      <article v-if="store.activeChapter" class="manuscript">
        <h1>第 {{ store.activeChapter.number }} 章 {{ displayChapterTitle(store.activeChapter.title) }}</h1>
        <div class="manuscript-meta">{{ store.activeChapter.wordCount.toLocaleString() }} 字 · {{ store.activeChapter.version }}</div>
        <p v-for="(paragraph, index) in store.activeChapter.content" :key="index">{{ paragraph }}</p>
      </article>

      <aside class="reader-tools">
        <section class="card pad">
          <h2 class="card-title">版本</h2>
          <button
            v-for="version in store.chapterVersions.items"
            :key="version.id"
            type="button"
            class="version-row"
            style="width:100%;text-align:left;background:none;border:0;cursor:pointer;padding:0"
            @click="openVersion(version)"
          >
            <strong>{{ version.label }}<span v-if="version.current" class="muted" style="font-weight:400"> · 当前正文</span></strong>
            <div class="muted" style="font-size:11px">{{ versionReason(version.reason) }}</div>
          </button>
          <p class="muted" style="font-size:11px">点任意一版可读全文；旧版只读保留，不会被当前正文覆盖。</p>
          <p v-if="!store.chapterVersions.items.length" class="muted" style="font-size:11px">这一章还没有正式版本。</p>
        </section>

        <section class="card pad">
          <h2 class="card-title">导出正式成品</h2>
          <p class="muted">仅导出已提交并仍处于当前正式版本的章节；格式：TXT。</p>
          <p v-if="!exportCapability?.available" class="muted" aria-live="polite">
            {{ exportUnavailableMessage }}
          </p>
          <div v-if="exportProgress" class="export-progress" aria-live="polite">
            <span>{{ exportProgress.status === 'FINALIZING' ? '正在完成文件并写入结果记录' : `正在导出第 ${exportProgress.currentChapterNumber ?? '—'} 章` }}（{{ formatProgressPercent(exportProgressRatio) }}）</span>
            <progress :value="exportProgressRatio" max="1" aria-label="正式成品导出进度" />
          </div>
          <p v-if="exportError" class="banner warning" role="alert">{{ exportError }}</p>
          <div v-if="exportReceipt?.status === 'COMPLETED'" class="banner success" aria-live="polite">
            <strong>正式成品已生成：{{ exportReceipt.fileName }}</strong>
            <div>{{ exportReceipt.volumeId ? '按卷导出 · ' : '' }}{{ exportReceipt.chapters.length }} 章 · {{ exportReceipt.sourceCharacterCount.toLocaleString() }} 字</div>
            <div class="export-path">{{ exportReceipt.finalPath }}</div>
          </div>
          <button class="btn" style="width:100%;margin-top:8px" :disabled="!exportCapability?.available || exporting" @click="askExportDestination({ kind: 'FINAL' })">
            {{ exporting ? '正在导出…' : '导出正式成品 TXT' }}
          </button>
          <button class="btn" style="width:100%;margin-top:8px" :disabled="exporting || !exportCapability?.available || !volumeId || !chapters.some(chapter => chapter.wordCount > 0)" @click="askExportDestination({ kind: 'FINAL', volumeId })">
            导出当前卷 TXT
          </button>
        </section>

        <section class="card pad">
          <h2 class="card-title">不满意这章？</h2>
          <textarea v-model="feedback" class="textarea" placeholder="例如：节奏更快，主角更主动" />
          <div class="segmented" style="width:100%;margin-top:8px">
            <button :class="{ active: revisionIntent === 'REWRITE' }" @click="revisionIntent = 'REWRITE'">改这一章</button>
            <button :class="{ active: revisionIntent === 'FORWARD' }" @click="revisionIntent = 'FORWARD'">只影响后面</button>
          </div>
          <p class="muted" style="font-size:11px;margin-top:6px">
            {{ revisionIntent === 'REWRITE'
              ? `重写第 ${store.activeChapter?.number ?? 1} 章正文，提交后成为这一章的新版本；后面各章不动。`
              : '这一章已提交的正文不动，这句话作为往后章节的写作要求，之后的规划和写作都会照它来。' }}
          </p>
          <CommandFeedback :state="revisionState" />
          <CommandFeedback :state="revisionImpactState" />
          <CommandFeedback :state="forwardState" />
          <p v-if="revisionError" class="banner warning">{{ revisionError }}</p>
          <p v-if="revisionOutcome" class="banner success">{{ revisionOutcome }}</p>
          <p v-if="forwardOutcome" class="banner success">{{ forwardOutcome }}</p>
          <div v-if="revisionIntent === 'REWRITE' && revisionBudgetBlocked" style="margin-top:8px">
            <button class="btn primary" :disabled="quotaBusy" @click="grantQuotaAndRetry">
              {{ quotaBusy ? '正在追加额度…' : '为本章追加额度并重试' }}
            </button>
            <div class="muted" style="font-size:10px;margin-top:6px">
              第一次写成这一章时已经用掉了本章的调用额度；追加只影响本章，已花费的记录会保留。
            </div>
          </div>
          <button v-if="revisionIntent === 'REWRITE' && pendingChangeRequestId" class="btn" style="margin-top:8px" @click="openPendingChangeRequest">查看已保存的修改请求</button>
          <button
            v-if="revisionIntent === 'REWRITE'"
            class="btn primary"
            style="width:100%;margin-top:8px"
            :disabled="!chapterId || !feedback.trim() || revising"
            @click="revise()"
          >
            {{ revising ? '正在重写本章…' : '按修订意见重写本章' }}
          </button>
          <button
            v-else
            class="btn primary"
            style="width:100%;margin-top:8px"
            :disabled="!chapterId || !feedback.trim() || forwarding"
            @click="applyForward()"
          >
            {{ forwarding ? '正在保存…' : '记为之后章节的写作要求' }}
          </button>
          <p v-if="revising" class="muted" style="font-size:11px;margin-top:6px">
            重写要经过写手与审读，通常需要几分钟；完成后本页会自动换成新正文。
          </p>
          <div class="muted" style="font-size:10px;margin-top:7px">
            <template v-if="revisionIntent === 'REWRITE'">
              改写后的正文要过质量门才成为本章新的正式版本，旧版本保留可对比；这版带来的剧情事实变化、以及后面哪几章引用了旧原文，都会列成待确认项，确认后才写入，后续章节的正文不会被自动改。
            </template>
            <template v-else>
              这条要求会进「设置 · 写作规矩」，随时可以撤销；它不会改动任何已提交的正文，也不会替你决定后面章节的情节。
            </template>
          </div>
        </section>
      </aside>
    </div>
  </div>

  <BaseModal :open="versionOpen" :title="versionTitle" :subtitle="versionDetail?.previous ? '旧版本会一直保留；对照只是看，不会改动任何正文。' : '这一版是这一章唯一的一版正文。'" @close="versionOpen = false">
    <p v-if="versionLoading" class="muted">正在读取这一版…</p>
    <p v-else-if="versionError" class="banner warning">{{ versionError }}</p>
    <template v-else-if="versionDetail">
      <div class="segmented" style="width:100%">
        <button :class="{ active: versionMode === 'READ' }" @click="versionMode = 'READ'">只看这一版</button>
        <button :class="{ active: versionMode === 'DIFF' }" :disabled="!versionDetail.previous" @click="versionMode = 'DIFF'">对照上一版</button>
      </div>
      <div class="muted" style="font-size:11px;margin-top:6px">{{ versionDetail.wordCount.toLocaleString() }} 字 · {{ versionReason(versionDetail.reason) }}</div>
      <div v-if="versionMode === 'READ'" class="version-body">{{ versionDetail.body }}</div>
      <div v-else class="version-body">
        <p v-if="!versionDetail.previous" class="muted">这是本章最早的一版，没有上一版可对照。</p>
        <template v-else>
          <p class="muted" style="font-size:11px">删掉的句子标红划线，新写的句子标绿；未改动的句子照原样。</p>
          <span
            v-for="(segment, index) in versionDiff"
            :key="`${segment.type}:${index}`"
            :class="{ 'diff-removed': segment.type === 'removed', 'diff-added': segment.type === 'added' }"
          >{{ segment.text }}</span>
        </template>
      </div>
      <details v-if="versionDetail.zhuque" class="card pad">
        <summary>朱雀验收 · {{ zhuqueStatusLabels[versionDetail.zhuque.status] }}</summary>
        <p v-if="versionDetail.zhuque.evidence && versionDetail.zhuque.status !== 'STALE'">
          {{ versionDetail.zhuque.evidence.reportedVerdict }}
          <span v-if="versionDetail.zhuque.evidence.rates">
            人工 {{ versionDetail.zhuque.evidence.rates.human }}%
            · 疑似 AI {{ versionDetail.zhuque.evidence.rates.suspectedAI }}%
            · AI 特征 {{ versionDetail.zhuque.evidence.rates.ai }}%
          </span>
        </p>
        <p class="muted">当前正式稿校验码 <code class="export-path">{{ versionDetail.zhuque.bodySha256 }}</code></p>
        <form class="zhuque-form" @submit.prevent="recordZhuque">
          <label>送检正文校验码 <input v-model="zhuqueDigest" required maxlength="64" pattern="[a-fA-F0-9]{64}"></label>
          <label>检测结果
            <select v-model="zhuqueOutcome">
              <option value="COMPLETED">有正式结果</option>
              <option value="ERROR">检测异常</option>
            </select>
          </label>
          <template v-if="zhuqueOutcome === 'COMPLETED'">
            <label>人工特征百分比 <input v-model="zhuqueRates.human" required type="number" min="0" max="100" step="0.01"></label>
            <label>疑似 AI 百分比 <input v-model="zhuqueRates.suspectedAI" required type="number" min="0" max="100" step="0.01"></label>
            <label>AI 特征百分比 <input v-model="zhuqueRates.ai" required type="number" min="0" max="100" step="0.01"></label>
          </template>
          <label>报告判词或异常说明 <input v-model="zhuqueVerdict" required maxlength="160"></label>
          <label>报告编号或截图位置 <input v-model="zhuqueEvidence" required maxlength="1024"></label>
          <button class="btn" type="submit" :disabled="zhuqueSaving">{{ zhuqueSaving ? '正在登记…' : '登记朱雀结果' }}</button>
        </form>
        <p v-if="zhuqueError" class="banner warning" role="alert">{{ zhuqueError }}</p>
      </details>
      <div v-if="store.chapterVersionExport" class="banner success">
        已导出：{{ store.chapterVersionExport.fileName }}
        <div class="export-path">{{ store.chapterVersionExport.finalPath }}</div>
      </div>
      <p v-if="versionExportError" class="banner warning">{{ versionExportError }}</p>
    </template>
    <template #footer>
      <button class="btn" :disabled="!versionDetail || versionExporting" @click="askExportDestination({ kind: 'VERSION' })">{{ versionExporting ? '正在导出…' : '导出这一版 TXT' }}</button>
      <button class="btn primary" @click="versionOpen = false">关闭</button>
    </template>
  </BaseModal>
  <BaseModal :open="exportDestinationRequest !== null" title="选择导出位置" subtitle="每次导出都会先确认位置；选中的文件夹会记为默认导出位置。" @close="cancelExportDestination">
    <div v-if="exportDirectoryError" class="banner warning" role="alert">{{ exportDirectoryError }}</div>
    <div class="field">
      <span class="field-label">默认导出位置</span>
      <div class="export-path" data-export-default-directory style="font-size:13px">{{ exportDirectoryInfo?.defaultDirectory || '正在读取…' }}</div>
      <p v-if="exportDirectoryInfo && exportDirectoryInfo.source !== 'SAVED'" class="muted" style="font-size:11px;margin-top:6px">
        第一次导出需要先确认文件夹；确认后会把这个完整路径保存为默认导出位置，可在「应用设置 → 导出」里查看。
      </p>
      <p v-else class="muted" style="font-size:11px;margin-top:6px">可以导出到默认位置，也可以另选一个文件夹；另选后会更新默认导出位置。</p>
    </div>
    <template #footer>
      <button class="btn primary" :disabled="!exportDirectoryInfo?.defaultDirectory || exportDirectoryBusy" @click="useDefaultExportDestination">{{ exportDirectoryBusy ? '正在处理…' : '导出到默认位置' }}</button>
      <button class="btn" :disabled="exportDirectoryBusy" @click="chooseExportFolder">{{ exportDirectoryBusy ? '正在处理…' : '选择其他文件夹…' }}</button>
      <button class="btn" :disabled="exportDirectoryBusy" @click="cancelExportDestination">取消</button>
    </template>
  </BaseModal>
</template>

<style scoped>
.zhuque-form { display: grid; gap: 8px; margin-top: 8px; }
.zhuque-form label { display: grid; gap: 4px; }
.zhuque-form input, .zhuque-form select { min-width: 0; }
.zhuque-form button { justify-self: start; }

.export-progress { display: grid; gap: 7px; margin: 10px 0; font-size: 12px; }
.export-progress progress { width: 100%; }
.export-path { margin-top: 5px; font-size: 11px; overflow-wrap: anywhere; }
.version-body { margin-top: 10px; max-height: 52vh; overflow: auto; white-space: pre-wrap; line-height: 1.9; font-size: 14px; }
.diff-removed { color: #a33; text-decoration: line-through; background: #fbeaea; }
.diff-added { color: #1f6b3a; background: #eaf5ee; }
</style>
