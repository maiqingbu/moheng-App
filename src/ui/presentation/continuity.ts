export function resumeConditionLabel(condition: Record<string, unknown> | null | undefined): string {
  if (!condition) return '未提供明确条件'
  const kind = String(condition.kind ?? '')
  const value = condition.value
  const isInternalRef = (raw: unknown) => /^(?:entity|artifact|event|fact|task|thread|volume|chapter):/i.test(String(raw ?? '').trim())
  if (kind === 'ENTITY_PRESENT') {
    return isInternalRef(value) ? '当相关人物再次出现' : `当「${String(value || '相关人物')}」再次出现`
  }
  if (kind === 'NEXT_MEETING' && value && typeof value === 'object') {
    const meeting = value as Record<string, unknown>
    if (isInternalRef(meeting.entityA) || isInternalRef(meeting.entityB)) return '当相关人物再次相遇'
    return `当 ${String(meeting.entityA || '人物 A')} 与 ${String(meeting.entityB || '人物 B')} 再次相遇`
  }
  if (kind === 'KNOWLEDGE_ACQUIRED') return '当相关认知出现'
  if (kind === 'TASK_SATISFIED') return '当相关任务完成'
  if (kind === 'AFTER_CHAPTER') return `第 ${String(value || '—')} 章之后`
  if (kind === 'IN_VOLUME') return '进入这一卷之后'
  return '按你设定的条件'
}

export function continuityClassLabel(value: string): string {
  return ({
    OBLIGATION: '剧情责任',
    MYSTERY: '谜团',
    FORESHADOW: '伏笔',
    PAYOFF: '兑现事项',
    CONTINUITY: '连续性事项',
    TASK: '任务',
  } as Record<string, string>)[value] ?? '剧情线'
}

export function continuityDispositionLabel(value: string): string {
  return ({
    ADVANCE: '继续推进',
    HOLD: '暂缓处理',
    RESOLVE: '已兑现',
    OBSERVE: '继续观察',
    CHANGE_REQUEST: '等待变更流程',
  } as Record<string, string>)[value] ?? value
}
