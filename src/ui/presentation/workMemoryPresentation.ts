import type { WorkMemoryEntry, WorkMemoryEvent } from '../../application/contracts'

const MEMORY_KIND_LABELS: Record<string, string> = {
  HABIT: '习惯',
  APPEARANCE: '外貌',
  PLACE: '地点',
  RELATION: '关系',
  OBJECT: '物件',
  CHARACTER: '人物',
  EVENT: '事件',
}

const EVENT_TYPE_LABELS: Record<string, string> = {
  ACTION: '行动',
  CONFLICT: '冲突',
  DECISION: '决定',
  DISCOVERY: '发现',
  GAIN: '获得',
  LOSS: '失去',
  MOVE: '转移',
  PROMISE: '约定',
  REUNION: '重逢',
  REVELATION: '揭示',
  SITUATION_CHANGE: '处境变化',
}

export function memoryKindLabel(value: unknown): string {
  return MEMORY_KIND_LABELS[String(value ?? '').trim().toUpperCase()] ?? '细节'
}

export function memoryTypeLabel(value: unknown): string {
  const key = String(value ?? '').trim().toUpperCase()
  if (key === 'RELATION') return '关系'
  if (key === 'DETAIL') return '细节'
  return '记忆'
}

export function canonEventTypeLabel(value: unknown): string {
  return EVENT_TYPE_LABELS[String(value ?? '').trim().toUpperCase()] ?? '事件'
}

export function memoryChapterLabel(value: unknown): string {
  const chapter = Number(value)
  return Number.isFinite(chapter) && chapter > 0 ? `第 ${chapter} 章` : '待确认章节'
}

export function memorySubjectLabel(value: unknown): string {
  const subject = String(value ?? '').trim()
  if (!subject || !/[\u4e00-\u9fff]/.test(subject)) return '本作'
  return subject
}

export function memoryEntryTitle(entry: WorkMemoryEntry): string {
  return `${memorySubjectLabel(entry.subject)} · ${memoryKindLabel(entry.kind)}`
}

export function memoryEventTitle(event: WorkMemoryEvent): string {
  return `${memoryChapterLabel(event.chapterNo)} · ${canonEventTypeLabel(event.eventType)}`
}

export function memoryEmptyCopy(counts: { memories: number; events: number; worn: number; corrections: number }): string {
  if (counts.memories === 0 && counts.events === 0 && counts.worn === 0 && counts.corrections === 0) {
    return '这部作品还没有形成长期记忆。等章节正式完成并通过核对后，这里会自动出现记住的细节和事件。'
  }
  return ''
}
