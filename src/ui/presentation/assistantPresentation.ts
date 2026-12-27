import type { SupportSessionProjection } from '../../application/contracts'
import { containsInternalProductToken, statusLabel as productStatusLabel } from './productLanguage'

export type AssistantViewStatus = 'supported' | 'insufficient' | 'conflicting' | 'inferred'

export interface AssistantSection {
  title: '当前情况' | '原因' | '依据' | '建议'
  body: string
}

export interface AssistantEvidenceItem {
  label: string
  detail: string
  source?: string
  record?: string
  currentStatus?: string
  related?: string
  recordedAt?: string
}

export interface AssistantPresentation {
  answer: string
  status: AssistantViewStatus
  sections: AssistantSection[]
  evidence: AssistantEvidenceItem[]
  /** 2026-11-27: the queries run for the answer, in plain words. */
  steps?: string[]
  showVolumeClose?: boolean
}

/** 2026-11-27: the answer card's heading says how well the records back it. */
export function assistantHeading(status: AssistantViewStatus): string {
  return { supported: '有依据的回答', inferred: '有依据的推断', conflicting: '记录之间不一致', insufficient: '记录里查不到' }[status]
}

const STEP_LABELS: Record<string, string> = {
  query_canon: '查已确定的事实', query_relations: '查人物关系', query_knowledge: '查人物知道什么',
  query_events: '查章节里发生的事', query_evidence: '查正文原句', query_obligations: '查还没兑现的剧情承诺',
  query_foreshadows: '查没回收的伏笔', query_mysteries: '查没解开的谜团', query_continuity: '查剧情线',
  query_task_states: '查任务进度', query_volume_progress: '查分卷进度', query_plan_route: '查本卷路线',
  query_context_manifest: '查当前章节上下文', query_story_premise: '查故事设定',
  search_project_text: '搜正文里的原句',
  diagnose_planning_constraints: '查规划限制', diagnose_knowledge_event: '核对人物知情是否有正文依据',
  diagnose_canon_evidence: '核对事实是否有正文依据', query_project_meta: '查作品目标', query_work_memory: '查作品记忆',
}

function planSteps(session: SupportSessionProjection): string[] {
  const steps = (session.plan as { steps?: { capabilityId?: string }[] })?.steps ?? []
  return steps.map(step => STEP_LABELS[step.capabilityId ?? ''] ?? '查作品记录')
}

const boilerplate = [
  '作为 AI……',
  '作为AI……',
  '根据你提供的上下文，',
  '以下是详细分析：',
  '希望以上内容对你有所帮助。',
  '如有需要我可以继续。',
]

const internalStatus = /PLAN_STALE|EVIDENCE_GAP|AUTHORIZATION_STALE|IPC_UNSUPPORTED/g
const jsonBlock = /[{}\[\]]/
const internalReference = containsInternalProductToken
const assistantFallback = '当前信息暂不可展示，请刷新当前作品后重试。'

function safeAssistantFallback(raw: string): string {
  if (raw.includes('PLAN_STALE')) return productStatusLabel('PLAN_STALE')
  if (raw.includes('AUTHORIZATION_STALE')) return productStatusLabel('AUTHORIZATION_STALE')
  if (raw.includes('EVIDENCE_GAP')) return productStatusLabel('EVIDENCE_GAP')
  if (raw.includes('IPC_UNSUPPORTED')) return productStatusLabel('IPC_UNSUPPORTED')
  return assistantFallback
}

export function sanitizeAssistantText(value: unknown): string {
  const original = typeof value === 'string' ? value : ''
  let text = original
  for (const phrase of boilerplate) text = text.replaceAll(phrase, '')
  text = text.replace(internalStatus, code => productStatusLabel(code))
  if (jsonBlock.test(text) || internalReference(text)) return safeAssistantFallback(original)
  return text
    .replace(/作为\s*AI[：:，,。]?/g, '')
    .replace(/根据你提供的上下文[：:，,]?/g, '')
    .replace(/\s{2,}/g, ' ')
    .trim()
}

function statusOf(finding: Record<string, unknown>): AssistantViewStatus {
  const status = finding.supportStatus
  if (status === 'CONFLICTING') return 'conflicting'
  if (status === 'INFERRED') return 'inferred'
  if (status === 'INSUFFICIENT') return 'insufficient'
  return 'supported'
}

function recordValue(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {}
}

function evidenceRecords(value: unknown): Record<string, unknown>[] {
  const object = recordValue(value)
  const items = Array.isArray(value) ? value : object.items ?? object.memories
  if (Array.isArray(items)) return items.map(recordValue).filter(item => Object.keys(item).length > 0)
  return Object.keys(object).length > 0 ? [object] : []
}

function stringField(record: Record<string, unknown>, ...keys: string[]): string | undefined {
  for (const key of keys) {
    const value = record[key]
    if (typeof value === 'string' && value.trim()) return value.trim()
  }
  return undefined
}

function chapterSource(record: Record<string, unknown>): string | undefined {
  if (typeof record.chapter === 'number' && Number.isFinite(record.chapter) && record.chapter > 0) return `第 ${record.chapter} 章`
  const chapter = stringField(record, 'chapterId', 'finalChapterId', 'fromChapterId', 'lastTouchedChapterId')
  const number = chapter?.match(/(?:chapter[:-]|第\s*)(\d+)/i)?.[1]
  return number ? `第 ${number} 章` : undefined
}

function statusLabel(value: string | undefined): string | undefined {
  if (!value) return undefined
  return productStatusLabel(value)
}

function evidenceRecord(capability: string, record: Record<string, unknown>): string {
  const subject = stringField(record, 'character', 'knowerId', 'entityId')
  const status = statusLabel(stringField(record, 'epistemicState', 'state', 'status'))
  if (capability === 'query_knowledge') return `${subject ? '角色知识' : '知识记录'}${status ? `：${status}` : '已查询'}`
  if (capability === 'query_continuity') return `剧情线${status ? `：${status}` : '已查询'}`
  if (capability === 'query_plan_route' || capability === 'diagnose_planning_constraints') return `当前卷规划${status ? `：${status}` : '已查询'}`
  if (capability === 'query_evidence') return '关联证据记录已查询'
  if (capability === 'query_events') return `章节事件${status ? `：${status}` : '已查询'}`
  if (capability === 'query_context_manifest') return '当前上下文清单已查询'
  if (capability === 'query_work_memory') {
    const state = record.established === true ? '正式记住' : '只出现过一次'
    const subject = sanitizeAssistantText(stringField(record, 'subject'))
    const detail = sanitizeAssistantText(stringField(record, 'detail', 'content'))
    return `${state}${subject ? ` · ${subject}` : ''}${detail ? `：${detail}` : ''}`
  }
  return '当前作品记录已查询'
}

function evidenceDetail(capability: string, record: Record<string, unknown>): string {
  const claim = sanitizeAssistantText(stringField(record, 'claim', 'quote', 'description', 'detail', 'title'))
  if (claim) return claim
  if (capability === 'query_canon') {
    const subject = sanitizeAssistantText(record.subjectId)
    const values = Object.values(recordValue(record.objectJson))
      .filter(value => typeof value === 'string')
      .map(sanitizeAssistantText)
      .filter(Boolean)
    if (subject && values.length) {
      return record.predicate === 'owns_item' ? `${subject}持有${values.join('、')}` : `${subject} · ${values.join('、')}`
    }
  }
  if (capability === 'query_continuity') return '剧情线当前状态已查询'
  if (capability === 'query_knowledge') return '角色知识状态已查询'
  if (capability === 'query_plan_route' || capability === 'diagnose_planning_constraints') return '当前卷规划已查询'
  if (capability === 'query_evidence') return '章节证据已查询'
  if (capability === 'query_events') return '章节事件已查询'
  if (capability === 'query_work_memory') return '作品记忆已查询'
  return '已从当前作品记录中核对到这条依据。'
}

function buildEvidence(session: SupportSessionProjection, cited?: Set<string>): AssistantEvidenceItem[] {
  const calls = session.calls ?? []
  const ledger = session.evidenceLedger ?? []
  const rows: AssistantEvidenceItem[] = []
  for (const entry of ledger) {
    const call = calls.find(item => item.callId === entry.callId)
    const records = evidenceRecords(call?.result)
    const sources = cited && typeof entry.callId === 'string' && cited.has(entry.callId)
      ? records
      : cited
        ? records.filter(record => {
            const id = stringField(record, 'factId', 'eventId', 'evidenceId', 'artifactId', 'sourceArtifactId',
              'threadId', 'relationId', 'obligationId', 'stateId', 'edgeId', 'modelRunId', 'receiptId', 'integrityRunId', 'findingId', 'id')
            return (id !== undefined && cited.has(id))
              || ['volumeIntentRef', 'volumePlanRef'].some(key => cited.has(String(recordValue(record[key]).artifactId ?? '')))
          })
        : records.slice(0, 3)
    sources.forEach(record => {
      const capability = typeof call?.capabilityId === 'string'
        ? call.capabilityId
        : typeof entry.capabilityId === 'string' ? entry.capabilityId : 'project-record'
      const source = chapterSource(record) ?? (capability.includes('plan') ? '当前卷规划' : '当前作品记录')
      const recordedAt = stringField(record, 'recordedAt', 'storyTime', 'fromStoryTime', 'createdAt')
        ?? stringField(entry, 'finishedAt', 'startedAt')
      const rawStatus = stringField(record, 'epistemicState', 'state', 'status')
      rows.push({
        label: `${capability === 'query_knowledge' ? '角色知识' : capability === 'query_continuity' ? '剧情线' : capability === 'query_evidence' ? '章节证据' : capability === 'query_events' ? '章节事件' : capability === 'query_work_memory' ? '作品记忆' : capability.includes('plan') ? '卷级规划' : '作品记录'}${rows.length + 1}`,
        detail: evidenceDetail(capability, record),
        source,
        record: evidenceRecord(capability, record),
        currentStatus: capability === 'query_work_memory'
          ? (record.established === true ? '正式记住' : '只出现过一次')
          : statusLabel(rawStatus),
        related: topicLabel(capability),
        recordedAt,
      })
    })
  }
  return rows
}

function topicLabel(capability: string): string {
  if (capability === 'query_knowledge') return '相关角色与事实'
  if (capability === 'query_continuity') return '相关剧情线'
  if (capability === 'query_plan_route' || capability === 'diagnose_planning_constraints') return '当前卷安排'
  if (capability === 'query_evidence' || capability === 'query_events') return '相关章节'
  if (capability === 'query_work_memory') return '作品长期记忆'
  return '当前作品'
}

export function presentAssistantSession(session: SupportSessionProjection): AssistantPresentation {
  const finding = session.finding ?? {}
  const status = statusOf(finding)
  const showVolumeClose = finding.diagnosisType === 'VOLUME_CLOSE'
  // 2026-11-27: an answer written from the records, sentence by sentence.
  // 2026-12-23: without a model, a memory question is also answered sentence by
  // sentence directly from the returned work-memory records (LATER-03).
  if (session.answer?.planner === 'MODEL' || session.answer?.planner === 'DETERMINISTIC') {
    const cited = new Set(session.answer.sentences.flatMap(sentence => sentence.sources))
    const evidence = buildEvidence(session, cited)
    const answer = sanitizeAssistantText(finding.claim) || '现有作品记录里查不到能回答这个问题的内容。'
    return {
      answer,
      status,
      sections: [
        { title: '当前情况', body: answer },
        { title: '原因', body: status === 'inferred' ? '有一部分是根据记录推断的，记录里没有直接写明。' : status === 'insufficient' ? '查过的记录里没有能回答这个问题的内容。' : '每句话都对应到查到的作品记录。' },
        { title: '依据', body: evidence.length ? `${evidence.length} 条可展开记录` : '没有可展开的记录。' },
        { title: '建议', body: status === 'insufficient' ? '可以换个问法，或说出具体的人物、章节再问。' : '如果要改变已经确定的故事事实，请先创建修改方案。' },
      ],
      evidence,
      steps: planSteps(session),
      showVolumeClose,
    }
  }
  if (status === 'insufficient') {
    const nextStep = showVolumeClose ? sanitizeAssistantText(finding.claim) : ''
    return {
      answer: nextStep || '现有记录不足以确认这件事，目前只能确认到已查询的范围。',
      status,
      sections: [
        { title: '当前情况', body: '现有记录不足以确认这件事。' },
        { title: '依据', body: '已查询范围内没有足够的完整证据。' },
        { title: '建议', body: nextStep || '可以补充相关章节或扩大查询范围，再重新确认。' },
      ],
      evidence: [],
      showVolumeClose,
    }
  }

  const claim = sanitizeAssistantText(finding.claim) || '项目记录已完成查询。'
  const evidence = buildEvidence(session)
  const evidenceSummary = evidence.length ? `${evidence.length} 条可展开记录` : '当前没有可展开的完整依据。'
  const answer = status === 'conflicting'
    ? '现有记录之间存在不一致，暂时不能把这件事当作确定事实。'
    : `项目记录显示：${claim}`
  const reason = status === 'conflicting'
    ? '不同记录给出了不一致的结果，系统保留疑点。'
    : '回答只采用了当前项目中已查询到的记录。'
  return {
    answer,
    status,
    sections: [
      { title: '当前情况', body: answer },
      { title: '原因', body: reason },
      { title: '依据', body: evidence.length ? evidenceSummary : '当前没有可展开的完整依据。' },
      { title: '建议', body: status === 'conflicting' ? '先处理记录冲突，再决定是否需要修改。' : '如果要改变正式故事事实，请先创建变更方案。' },
    ],
    evidence,
    showVolumeClose,
  }
}

export function repairRiskLabel(value: unknown): string {
  const key = String(value ?? '').trim().toUpperCase()
  const labels: Record<string, string> = { LOW: '低风险', MEDIUM: '中风险', HIGH: '高风险', NONE: '无需改动' }
  return labels[key] ?? '按当前记录评估'
}

export function draftValueText(value: unknown): string {
  if (value == null) return '未提供'
  if (typeof value === 'string') return value.trim() || '未提供'
  if (typeof value === 'number' || typeof value === 'boolean') return String(value)
  if (Array.isArray(value)) {
    const parts = value.map(draftValueText).filter(item => item && item !== '未提供')
    return parts.join('；') || '未提供'
  }
  if (typeof value === 'object') {
    const parts = Object.values(value as Record<string, unknown>).map(draftValueText).filter(item => item && item !== '未提供')
    return parts.join('；') || '未提供'
  }
  return '未提供'
}
