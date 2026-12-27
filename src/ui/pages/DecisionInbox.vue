<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import PageHeader from '../components/PageHeader.vue'
import CommandFeedback from '../components/CommandFeedback.vue'
import { RouterLink } from 'vue-router'
import { useProjectStore } from '../stores/projectStore'
import LoadingBlock from '../components/LoadingBlock.vue'
import { decisionWorkspaces } from '../presentation/decisionWorkspaces'
import { displayChapterTitle, isInFlight, sanitizeProductText } from '../presentation/productLanguage'

const store = useProjectStore()
type DecisionFilter = 'pending' | 'resolved' | 'all'
const filters: { value: DecisionFilter; label: string }[] = [
  { value: 'pending', label: '待处理' },
  { value: 'resolved', label: '已处理' },
  { value: 'all', label: '全部' }
]
const categoryLabels: Record<string, string> = {
  BookPlan: '全书规划',
  Retcon: '事实修订',
  'AI 推断确认': '推断确认',
  '模拟签约': '签约评估',
  '大规模修复': '较大修复',
  '完结冲突': '完结核对',
  '审计提醒': '提醒'
}
function decisionCategoryLabel(value: unknown) {
  return categoryLabels[String(value ?? '')] ?? sanitizeProductText(value, '待处理事项')
}
const filter = ref<DecisionFilter>('pending')
const selectedId = ref('')
const note = ref('')
const items = computed(() => store.decisions?.items ?? [])
const selected = computed(() => items.value.find(item => item.id === selectedId.value) ?? items.value[0])
const commandKey = computed(() => `decision-${selected.value?.id ?? 'none'}`)
const state = computed(() => store.commandState(commandKey.value))
const staleNotice = ref('')
const staleChapterId = ref('')
const isStale = computed(() => selected.value?.supersededByRevision === true)

async function load() {
  await store.loadDecisions(filter.value, true)
  selectedId.value = items.value[0]?.id ?? ''
}
function selectDecision(id: string) {
  selectedId.value = id
  staleNotice.value = ''
  staleChapterId.value = ''
}
function setFilter(next: DecisionFilter) {
  filter.value = next
  staleNotice.value = ''
  staleChapterId.value = ''
}
function readerLink(chapterId?: string) {
  if (!store.project) return ''
  return `/projects/${store.project.id}/read${chapterId ? `?chapterId=${encodeURIComponent(chapterId)}` : ''}`
}
const staleBanner = computed(() => {
  if (staleNotice.value) {
    return {
      title: '刚才处理的是旧稿',
      message: staleNotice.value,
      link: readerLink(staleChapterId.value || selected.value?.chapterId),
    }
  }
  if (isStale.value) {
    return {
      title: '这是旧稿记录',
      message: '这版正文已经被更新的修订取代，不能再确认或放弃，也不会写入任何事实。历史仍可查看；请回当前稿核对，或查看最新待决定。',
      link: readerLink(selected.value?.chapterId),
    }
  }
  return null
})
async function showLatestPending() {
  staleNotice.value = ''
  staleChapterId.value = ''
  if (filter.value === 'pending') await load()
  else filter.value = 'pending'
}
const actionLabels = {
  RETRY_REMOTE: '重新尝试',
  MARK_FAILED: '标记失败',
  CANCEL_JOB: '取消任务',
  ACKNOWLEDGE: '知道了',
  CONFIRM: '确认写入事实',
  DISCARD: '保持原样'
} as const
const allowedActions = computed(() => selected.value?.allowedActions ?? [])
// 「已比对过、都没有引用」和「后面还没有章纲、暂时没法比对」是两种不同的
// 情况。分开说，作者才知道要不要等规划之后再看这一章。
function comparisonSummary(summary: { laterChapters: number; plannedLaterChapters?: number; affected: number }) {
  const later = summary.laterChapters
  if (later === 0) return '这一章后面还没有其他章节，这次修订不会影响别的章。'
  if (summary.plannedLaterChapters === undefined) {
    return `后面 ${later} 章目前没有列出与这一章原文冲突的内容；后续章节的正文不会被自动改。`
  }
  if (summary.plannedLaterChapters === 0) return `后面 ${later} 章都还没有章纲，暂时没有可比对的内容；开始规划和写作这些章时会按修订后的正文来。`
  return `后面 ${later} 章里，已有章纲的 ${summary.plannedLaterChapters} 章都没有引用这一章改前的原文；后续章节的正文不会被自动改。`
}
function unplannedLater(summary?: { laterChapters: number; plannedLaterChapters?: number } | null) {
  if (!summary) return 0
  return Math.max(0, summary.laterChapters - (summary.plannedLaterChapters ?? summary.laterChapters))
}
// Only actions on a remote job take a note; closing a reminder does not.
const takesNote = computed(() => allowedActions.value.some(action => !['ACKNOWLEDGE', 'CONFIRM', 'DISCARD'].includes(action)))
const inFlight = computed(() => isInFlight(state.value.status))
const workspace = computed(() => selected.value ? decisionWorkspaces[selected.value.category] : undefined)
// WM-2a: a plan or continuity reminder can be kept as an owner correction,
// worded by the owner, for the person or thing it names.
const remembering = ref(false)
const correction = ref('')
const subject = ref('')
const rememberKey = computed(() => `remember-${selected.value?.id ?? 'none'}`)
const rememberState = computed(() => store.commandState(rememberKey.value))
function startRemember() {
  correction.value = selected.value?.summary ?? ''
  subject.value = ''
  remembering.value = true
}
async function remember() {
  if (!selected.value || !correction.value.trim()) return
  try {
    await store.runCommand(rememberKey.value, {
      type: 'memory_correction_add',
      payload: { decisionId: selected.value.id, content: correction.value, subject: subject.value }
    })
  } catch {
    // CommandFeedback shows what went wrong.
  }
  if (rememberState.value.status === 'committed') remembering.value = false
}
watch(selectedId, () => { remembering.value = false })
// The revision's fact list is its own commit: it writes the facts the prose
// already changed, or leaves canon untouched.
const revisionFactDecision = 'CHAPTER_REVISION_FACT_REVIEW'
async function submit(choice: keyof typeof actionLabels) {
  if (!selected.value || isStale.value) return
  const decisionId = selected.value.id
  const chapterId = selected.value.chapterId
  staleNotice.value = ''
  try {
    await store.runCommand(commandKey.value, selected.value.decisionType === revisionFactDecision
      ? { type: 'chapter_revision_confirm', payload: { decisionId, choice } }
      : { type: 'decision_submit', payload: { decisionId, choice, note: note.value } })
    note.value = ''
    await load()
  } catch (error) {
    const message = error instanceof Error ? error.message : typeof error === 'string' ? error : ''
    if (!message.includes('B08_REVISION_DECISION_STALE')) throw error
    staleChapterId.value = chapterId ?? ''
    staleNotice.value = '你刚才点击的是旧稿对应的决定：对应正文已被更新的修订取代，这次没有写入任何事实。已刷新待决定，请回当前稿核对。'
    note.value = ''
    await load()
  }
}

onMounted(load)
watch(filter, load)
</script>

<template>
  <div class="page">
    <PageHeader title="待决定" subtitle="需要你确认、修改、重新检查或授权的事都在这里；系统不会替你拿主意。" />

    <div class="segmented" style="width:max-content;margin-bottom:14px">
      <button v-for="item in filters" :key="item.value" :class="{ active: filter === item.value }" @click="setFilter(item.value)">{{ item.label }}</button>
    </div>

    <div v-if="staleBanner" class="banner warning section" data-stale-decision-notice role="status">
      <div>
        <div class="banner-title">{{ staleBanner.title }}</div>
        <div class="banner-copy" style="margin-top:5px">{{ staleBanner.message }}</div>
      </div>
      <div class="actions" style="margin-top:10px">
        <RouterLink v-if="staleBanner.link" class="btn primary" :to="staleBanner.link">回当前稿对照</RouterLink>
        <button class="btn" type="button" @click="showLatestPending">查看最新待决定</button>
      </div>
    </div>

    <div class="decision-layout">
      <section class="card decision-list">
        <button v-for="decision in items" :key="decision.id" class="decision-item" :class="{ active: selected?.id === decision.id }" @click="selectDecision(decision.id)">
          <span class="badge" :class="decision.priority === 'blocking' ? 'danger' : decision.priority === 'high' ? 'warning' : ''">{{ decisionCategoryLabel(decision.category) }}</span>
          <span v-if="decision.supersededByRevision" class="badge warning" style="margin-left:6px">旧稿</span>
          <h3>{{ sanitizeProductText(decision.title, '待处理事项') }}</h3>
          <div class="muted" style="font-size:11px">{{ sanitizeProductText(decision.summary, '请查看具体说明。') }}</div>
        </button>
        <LoadingBlock v-if="!store.decisions" caption="正在读取决定…" />
        <div v-else-if="!items.length" class="empty">当前没有符合条件的决定。</div>
      </section>

      <section v-if="selected" class="card decision-detail">
        <span class="badge">{{ decisionCategoryLabel(selected.category) }}</span>
        <h2>{{ sanitizeProductText(selected.title, '待处理事项') }}</h2>
        <p>{{ sanitizeProductText(selected.summary, '请查看具体说明。') }}</p>
        <div v-if="selected.recommendation" class="banner info">
          <div><div class="banner-title">系统建议</div><div class="banner-copy">{{ sanitizeProductText(selected.recommendation, '系统建议暂未提供。') }}</div></div>
        </div>
        <div v-if="selected.impacts?.length" class="banner warning section">
          <div class="banner-title">
            后面 {{ selected.impactSummary?.laterChapters ?? selected.impacts.length }} 章里，有 {{ selected.impacts.length }} 章引用了这一章改前的原文
          </div>
          <div v-for="impact in selected.impacts" :key="impact.chapterId" class="banner-copy" style="margin-top:7px">
            <strong>第 {{ impact.chapterNumber }} 章<template v-if="displayChapterTitle(impact.chapterTitle)"> · {{ displayChapterTitle(impact.chapterTitle) }}</template></strong>
            <div>{{ sanitizeProductText(impact.detail, '这一章引用了改前的原文，需要核对。') }}</div>
            <div class="muted" style="font-size:11px">改前的原文：{{ sanitizeProductText(impact.quotes.join('；'), '原文片段已记录。') }}</div>
          </div>
          <div v-if="unplannedLater(selected.impactSummary)" class="muted" style="font-size:11px;margin-top:7px">
            另有 {{ unplannedLater(selected.impactSummary) }} 章还没有章纲，等开始规划时再比对。
          </div>
          <div class="muted" style="font-size:11px;margin-top:7px">
            这些章节不会被自动改写；要改哪一章，到稿件的对应版本里再发起一次修订。
          </div>
        </div>
        <p v-else-if="selected.impactSummary" class="banner info section">
          {{ comparisonSummary(selected.impactSummary) }}
        </p>
        <label v-if="selected.status === 'pending' && takesNote && !isStale" class="field section"><span class="field-label">补充意见</span><textarea v-model="note" class="textarea" placeholder="用读者语言描述你的要求" /></label>
        <CommandFeedback :state="state" />
        <template v-if="selected.rememberable && !remembering">
          <div v-if="!isStale" class="actions section">
            <button class="btn" @click="startRemember">记住这条</button>
            <span class="muted">记住后，之后每一章的规划和写作都按它来。</span>
          </div>
        </template>
        <template v-if="selected.rememberable && remembering">
          <div v-if="!isStale" class="section">
            <label class="field"><span class="field-label">要记住的规矩</span><textarea v-model="correction" class="textarea" placeholder="用一句话写清以后要怎么写" /></label>
            <label class="field"><span class="field-label">只对谁生效（可不填）</span><input v-model="subject" class="input" placeholder="人物或物件的名字；不填则只按内容判断" /></label>
            <CommandFeedback :state="rememberState" />
            <div class="actions">
              <button class="btn primary" :disabled="!correction.trim() || isInFlight(rememberState.status)" @click="remember">保存</button>
              <button class="btn" @click="remembering = false">取消</button>
            </div>
          </div>
        </template>
        <div v-if="selected.status === 'pending' && allowedActions.length && !isStale" class="actions">
          <button v-for="action in allowedActions" :key="action" class="btn" :class="{ primary: action === 'RETRY_REMOTE' || action === 'ACKNOWLEDGE' }" :disabled="inFlight" :aria-busy="inFlight" @click="submit(action)">{{ actionLabels[action] }}</button>
          <RouterLink v-if="workspace && store.project" class="btn" :to="`/projects/${store.project.id}/${workspace.path}`">{{ workspace.label }}</RouterLink>
        </div>
        <div v-else-if="selected.status === 'pending' && !isStale" class="actions section">
          <RouterLink v-if="workspace && store.project" class="btn primary" :to="`/projects/${store.project.id}/${workspace.path}`">{{ workspace.label }}</RouterLink>
          <span class="muted">这项决定在对应工作区完成。</span>
        </div>
      </section>
    </div>
  </div>
</template>
