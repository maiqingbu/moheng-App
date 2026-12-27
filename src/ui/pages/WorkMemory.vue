<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import PageHeader from '../components/PageHeader.vue'
import { useProjectStore } from '../stores/projectStore'
import { productErrorMessage, sanitizeProductText } from '../presentation/productLanguage'
import {
  canonEventTypeLabel,
  memoryChapterLabel,
  memoryEmptyCopy,
  memoryEntryTitle,
  memoryEventTitle,
  memoryKindLabel,
  memorySubjectLabel,
  memoryTypeLabel,
} from '../presentation/workMemoryPresentation'

const store = useProjectStore()
const router = useRouter()
const error = ref('')
const memory = computed(() => store.memoryView)
const loading = computed(() => store.isWorkspaceLoading('memory'))
const established = computed(() => (memory.value?.memories ?? []).filter(item => item.established))
const staging = computed(() => (memory.value?.memories ?? []).filter(item => !item.established))
const corrections = computed(() => memory.value?.corrections ?? [])
const events = computed(() => memory.value?.events ?? [])
const emptyCopy = computed(() => memoryEmptyCopy({
  memories: memory.value?.counts.memories ?? 0,
  events: memory.value?.counts.events ?? 0,
  worn: memory.value?.counts.worn ?? 0,
  corrections: corrections.value.length,
}))

async function refresh(force = false) {
  error.value = ''
  try {
    await store.loadMemory(force)
  } catch (cause) {
    error.value = productErrorMessage(cause, '暂时无法读取这部作品的记忆。')
  }
}

function openSettings() {
  const projectId = store.currentProjectId
  if (!projectId) return
  void router.push({ name: 'project-settings', params: { id: projectId } })
}

onMounted(() => void refresh())
</script>

<template>
  <section class="page">
    <PageHeader title="作品记忆" subtitle="这部作品已经记住的人、物、地点和发生过的事。每部作品的记忆只保存在自己的作品里，不会和别的作品混在一起。">
      <button class="btn" :disabled="loading" @click="refresh(true)">{{ loading ? '正在读取…' : '刷新记忆' }}</button>
    </PageHeader>

    <p v-if="error" class="banner error" role="alert">{{ error }}</p>

    <div v-if="emptyCopy && !loading" class="card empty">
      <h2 class="card-title">这部作品还没有记忆</h2>
      <p class="card-subtitle">{{ emptyCopy }}</p>
    </div>

    <template v-else-if="memory">
      <div class="metric-grid">
        <div class="metric-card"><span>正式记住</span><strong>{{ memory.counts.established }} 条</strong><small>至少在两章出现过，会被后续写作参考</small></div>
        <div class="metric-card"><span>只出现过一次</span><strong>{{ memory.counts.staging }} 条</strong><small>暂不作为正式记忆，后面再次出现才会转正</small></div>
        <div class="metric-card"><span>写法已用腻</span><strong>{{ memory.counts.worn }} 条</strong><small>这些描写以后不再当作正式记忆参考</small></div>
        <div class="metric-card"><span>写作规矩与更正</span><strong>{{ corrections.length }} 条</strong><small>作者定下的长期要求和修正</small></div>
        <div class="metric-card"><span>最近事件</span><strong>{{ memory.counts.events }} 条</strong><small>作品里已经发生的经过</small></div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">已经记住的细节</h2>
            <p class="card-subtitle">下列细节已经稳定出现在作品里，后续规划和正文会照它们保持一致。</p>
          </div>
          <span class="badge success">{{ established.length }} 条</span>
        </div>
        <p v-if="established.length === 0" class="muted">还没有正式记住的细节。</p>
        <div v-else class="" style="display:grid;gap:8px">
          <div v-for="item in established" :key="`${item.chapter}-${item.subject}-${item.detail}`" class="task-row">
            <div>
              <strong>{{ memoryEntryTitle(item) }}</strong>
              <div>{{ sanitizeProductText(item.detail, '这条记忆的原文暂未记录。') }}</div>
            </div>
            <span class="badge">{{ memoryTypeLabel(item.memoryType) }} · {{ memoryChapterLabel(item.chapter) }}</span>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">只出现过一次的细节</h2>
            <p class="card-subtitle">这些细节目前只在一章里出现，先放在这里，后续再出现才会正式记住。</p>
          </div>
          <span class="badge">{{ staging.length }} 条</span>
        </div>
        <p v-if="staging.length === 0" class="muted">没有暂存中的细节。</p>
        <div v-else class="" style="display:grid;gap:8px">
          <div v-for="item in staging" :key="`${item.chapter}-${item.subject}-${item.detail}`" class="task-row">
            <div>
              <strong>{{ memoryEntryTitle(item) }}</strong>
              <div>{{ sanitizeProductText(item.detail, '这条记忆的原文暂未记录。') }}</div>
            </div>
            <span class="badge">{{ memoryKindLabel(item.kind) }} · {{ memoryChapterLabel(item.chapter) }}</span>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">写法提醒</h2>
            <p class="card-subtitle">同一类描写用得太频繁后，系统会提醒后续少用，并且不再把它当作正式记忆参考。</p>
          </div>
          <span class="badge">{{ memory.worn.length }} 条</span>
        </div>
        <p v-if="memory.worn.length === 0" class="muted">目前没有用腻的写法。</p>
        <ul v-else style="margin:0;padding-left:18px;display:grid;gap:6px">
          <li v-for="item in memory.worn" :key="item">{{ sanitizeProductText(item, '这条写法提醒暂无法显示。') }}</li>
        </ul>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">写作规矩与更正</h2>
            <p class="card-subtitle">你定下的长期写作要求，或对人物、地点、物件的更正；后续规划和写作会遵守。</p>
          </div>
          <div class="actions">
            <span class="badge">{{ corrections.length }} 条</span>
            <button class="btn secondary" @click="openSettings">管理写作规矩</button>
          </div>
        </div>
        <p v-if="corrections.length === 0" class="muted">还没有长期写作规矩或更正。</p>
        <div v-else class="" style="display:grid;gap:8px">
          <div v-for="item in corrections" :key="item.correctionId" class="task-row">
            <div>
              <strong>{{ item.subject ? memorySubjectLabel(item.subject) : '整部作品' }}</strong>
              <div>{{ sanitizeProductText(item.content, '这条写作要求的内容暂未记录。') }}</div>
            </div>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">最近发生的事件</h2>
            <p class="card-subtitle">最近章节里已经正式确认的经过，时间从新到旧。</p>
          </div>
          <span class="badge">{{ events.length }} 条</span>
        </div>
        <p v-if="events.length === 0" class="muted">还没有已确认的事件。</p>
        <div v-else class="" style="display:grid;gap:8px">
          <div v-for="(item, index) in events" :key="`${item.chapterNo}-${index}`" class="task-row">
            <div>
              <strong>{{ memoryEventTitle(item) }} · {{ memorySubjectLabel(item.subject) }}</strong>
              <div>{{ sanitizeProductText(item.outcome, '这一事件的原文经过暂未记录。') }}</div>
            </div>
            <span class="badge">{{ canonEventTypeLabel(item.eventType) }}</span>
          </div>
        </div>
      </div>
    </template>
  </section>
</template>
