<script setup lang="ts">
import { computed } from 'vue'
import type { CommandUiState } from '../stores/projectStore'
import { commandMessage, isInFlight, statusLabel } from '../presentation/productLanguage'
const props = defineProps<{ state: CommandUiState; onConfirm?: () => unknown }>()
const label = computed(() => props.state.confirmation === 'pending' ? '结果待确认' : statusLabel(props.state.status, ''))
const message = computed(() => commandMessage(props.state))
const inFlight = computed(() => isInFlight(props.state.status))
// Loaded on demand so rendering feedback never initializes the project store.
const retry = async () => {
  if (!props.state.retryKey) return
  const { useProjectStore } = await import('../stores/projectStore')
  await useProjectStore().retryCommand(props.state.retryKey).catch(() => undefined)
}
</script>
<template>
  <div v-if="state.status !== 'idle'" class="command-feedback" :class="state.confirmation === 'pending' ? 'blocked' : state.status" role="status" aria-live="polite">
    <span v-if="inFlight" class="spinner" aria-hidden="true" />
    <strong>{{ label }}</strong>
    <span v-if="message"> · {{ message }}</span>
    <span v-if="state.contextBudget" class="muted" data-context-budget-hint> 可在卷工作区勾选要减少的本章资料后重新生成章纲。</span>
    <button v-if="state.confirmation === 'pending' && onConfirm" class="btn small" @click="onConfirm?.()">重新读取结果</button>
    <button v-if="state.retryable && state.retryKey" class="btn small" @click="retry">重试</button>
  </div>
</template>
