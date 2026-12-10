<script setup lang="ts">
import { resumeConditionKinds, type ResumeConditionDraft } from '../flows/resumeCondition'

const props = defineProps<{ modelValue: ResumeConditionDraft }>()
const emit = defineEmits<{ 'update:modelValue': [value: ResumeConditionDraft] }>()

function update(fields: Partial<ResumeConditionDraft>) {
  emit('update:modelValue', { ...props.modelValue, ...fields })
}
</script>

<template>
  <div class="resume-condition-fields" style="display:grid;gap:8px">
    <label style="display:grid;gap:4px">
      <span>出现方式</span>
      <select :value="modelValue.kind" @change="update({ kind: ($event.target as HTMLSelectElement).value as ResumeConditionDraft['kind'] })">
        <option v-for="item in resumeConditionKinds" :key="item.value" :value="item.value">{{ item.label }}</option>
      </select>
    </label>
    <template v-if="modelValue.kind === 'NEXT_MEETING'">
      <label style="display:grid;gap:4px">人物 A<input :value="modelValue.entityA" placeholder="人物 A 的名字" @input="update({ entityA: ($event.target as HTMLInputElement).value })" /></label>
      <label style="display:grid;gap:4px">人物 B<input :value="modelValue.entityB" placeholder="人物 B 的名字" @input="update({ entityB: ($event.target as HTMLInputElement).value })" /></label>
    </template>
    <label v-else style="display:grid;gap:4px">
      <span>{{ modelValue.kind === 'ENTITY_PRESENT' ? '人物或物件名称' : modelValue.kind === 'KNOWLEDGE_ACQUIRED' ? '相关认知' : modelValue.kind === 'TASK_SATISFIED' ? '任务名称' : modelValue.kind === 'AFTER_CHAPTER' ? '第几章之后' : '哪一卷' }}</span>
      <input
        :value="modelValue.value"
        :type="modelValue.kind === 'AFTER_CHAPTER' ? 'number' : 'text'"
        :min="modelValue.kind === 'AFTER_CHAPTER' ? 0 : undefined"
        :placeholder="modelValue.kind === 'AFTER_CHAPTER' ? '填写章节序号' : '填写名称'"
        @input="update({ value: ($event.target as HTMLInputElement).value })"
      />
    </label>
  </div>
</template>
