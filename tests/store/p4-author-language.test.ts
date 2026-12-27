import { describe, expect, it } from 'vitest'
import { draftValueText, presentAssistantSession, repairRiskLabel } from '../../src/ui/presentation/assistantPresentation'
import {
  canonEventTypeLabel,
  memoryChapterLabel,
  memoryEmptyCopy,
  memoryEntryTitle,
  memoryEventTitle,
  memoryKindLabel,
  memorySubjectLabel,
  memoryTypeLabel,
} from '../../src/ui/presentation/workMemoryPresentation'

describe('P4 作者可见语言映射', () => {
  it('正测：风险等级与记忆类别都翻译成中文', () => {
    expect(repairRiskLabel('LOW')).toBe('低风险')
    expect(repairRiskLabel('MEDIUM')).toBe('中风险')
    expect(repairRiskLabel('HIGH')).toBe('高风险')
    expect(repairRiskLabel('NONE')).toBe('无需改动')
    expect(memoryKindLabel('HABIT')).toBe('习惯')
    expect(memoryKindLabel('appearance')).toBe('外貌')
    expect(canonEventTypeLabel('DISCOVERY')).toBe('发现')
    expect(canonEventTypeLabel('situation_change')).toBe('处境变化')
    expect(memoryTypeLabel('DETAIL')).toBe('细节')
    expect(memoryTypeLabel('RELATION')).toBe('关系')
    expect(memoryChapterLabel(7)).toBe('第 7 章')
    expect(memorySubjectLabel('沈砚')).toBe('沈砚')
  })

  it('反测：未知枚举、内部标识和空值不得原样露出', () => {
    expect(repairRiskLabel('SOMETHING_NEW')).toBe('按当前记录评估')
    expect(repairRiskLabel(undefined)).toBe('按当前记录评估')
    expect(memoryKindLabel('UNKNOWN_KIND')).toBe('细节')
    expect(canonEventTypeLabel('SOMETHING_ELSE')).toBe('事件')
    expect(memoryTypeLabel('OTHER')).toBe('记忆')
    expect(memoryChapterLabel('not-a-number')).toBe('待确认章节')
    expect(memorySubjectLabel('entity:lin')).toBe('本作')
    expect(memorySubjectLabel('')).toBe('本作')
  })

  it('正测：修改前后的对照文字可读且不含 JSON 符号', () => {
    const before = draftValueText(['第一卷旧目标', { title: '第一卷', goal: '查清旧码头' }])
    expect(before).toContain('第一卷旧目标')
    expect(before).toContain('查清旧码头')
    expect(before).not.toMatch(/[{}[\]"]/)
  })

  it('反测：空对象、空数组、空字符串都显示未提供而不是 undefined/null', () => {
    expect(draftValueText(null)).toBe('未提供')
    expect(draftValueText('')).toBe('未提供')
    expect(draftValueText([])).toBe('未提供')
    expect(draftValueText({})).toBe('未提供')
    expect(draftValueText(undefined)).toBe('未提供')
  })

  it('正测/反测：记忆为空与已有内容时的空态文案', () => {
    expect(memoryEmptyCopy({ memories: 0, events: 0, worn: 0, corrections: 0 })).toContain('还没有形成长期记忆')
    expect(memoryEmptyCopy({ memories: 1, events: 0, worn: 0, corrections: 0 })).toBe('')
  })

  it('正测：作品记忆条目与事件标题使用中文类别和章节', () => {
    const entry = memoryEntryTitle({ chapter: 3, subject: '沈砚', kind: 'HABIT', memoryType: 'DETAIL', detail: '摸工牌带子', established: true })
    expect(entry).toBe('沈砚 · 习惯')
    const event = memoryEventTitle({ chapterNo: 4, eventType: 'DISCOVERY', subject: '沈砚', outcome: '找到失物簿' })
    expect(event).toBe('第 4 章 · 发现')
  })
})

describe('P4 助手记忆依据展示', () => {
  it('正测：作品记忆查询结果会显示为中文依据', () => {
    const view = presentAssistantSession({
      finding: { claim: '作品里已经记住沈砚摸工牌带子的习惯。', supportStatus: 'SUPPORTED', sourceRefs: ['memory:1'] },
      calls: [{
        callId: 'call:memory',
        capabilityId: 'query_work_memory',
        result: {
          memories: [{ chapter: 3, subject: '沈砚', kind: 'HABIT', memoryType: 'DETAIL', detail: '把工牌带子绕在手指上', established: true }],
          worn: [],
          total: 1,
          truncated: false,
        },
      }],
      evidenceLedger: [{ callId: 'call:memory', sourceRefs: ['memory:1'], startedAt: '2026-12-23T02:00:00Z', finishedAt: '2026-12-23T02:00:00Z' }],
      receipt: { projectRevision: 7 },
    } as never)
    expect(view.status).toBe('supported')
    expect(view.evidence[0]?.label).toContain('作品记忆')
    expect(view.evidence[0]?.source).toBe('第 3 章')
    expect(view.evidence[0]?.record).toContain('把工牌带子绕在手指上')
    expect(JSON.stringify(view.evidence)).not.toMatch(/query_work_memory|memory:|entity:|chapter:/)
    expect(view.answer).not.toMatch(/JSON|\{.*\}/)
  })

  it('正测：真实会话里 calls 不含 capabilityId 时，从核对台账取得能力并显示作品记忆', () => {
    const view = presentAssistantSession({
      finding: { claim: '作品记住沈砚会把工牌带子绕在手指上。', supportStatus: 'SUPPORTED', sourceRefs: ['memory:1'] },
      calls: [{
        callId: 'call:step:1',
        result: {
          memories: [{ chapter: 12, subject: '沈砚', kind: 'HABIT', memoryType: 'DETAIL', detail: '把工牌带子绕在手指上', established: true }],
          worn: [],
          total: 56,
          truncated: true,
        },
      }],
      evidenceLedger: [{
        callId: 'call:step:1',
        capabilityId: 'query_work_memory',
        sourceRefs: ['memory:1'],
        startedAt: '2026-12-23T02:00:00Z',
        finishedAt: '2026-12-23T02:00:00Z',
      }],
      receipt: { projectRevision: 7 },
    } as never)
    expect(view.evidence[0]?.label).toContain('作品记忆')
    expect(view.evidence[0]?.record).toContain('把工牌带子绕在手指上')
    expect(view.evidence[0]?.currentStatus).toBe('正式记住')
    expect(view.evidence[0]?.related).toBe('作品长期记忆')
  })

  it('反测：没有记忆记录时不编造细节，结论保持证据不足', () => {
    const view = presentAssistantSession({
      finding: { claim: '已核对作品记录，暂时无法确认这个问题。', supportStatus: 'INSUFFICIENT', sourceRefs: [] },
      calls: [{ callId: 'call:memory', capabilityId: 'query_work_memory', result: { memories: [], worn: [], total: 0, truncated: false } }],
      evidenceLedger: [],
      receipt: { projectRevision: 7 },
    } as never)
    expect(view.status).toBe('insufficient')
    expect(view.evidence).toEqual([])
    expect(view.answer).not.toContain('把工牌带子')
  })
})


describe('LATER-03 无模型时的记忆确定性回答', () => {
  it('正测：无模型记忆回答逐句展示，并引用本次记忆查询', () => {
    const view = presentAssistantSession({
      finding: {
        claim: '作品记忆里已经正式记住的内容有：林屿（第2章）：进门先看表。',
        supportStatus: 'SUPPORTED',
        sourceRefs: ['call:step:1'],
      },
      answer: {
        planner: 'DETERMINISTIC',
        sentences: [{
          text: '作品记忆里已经正式记住的内容有：林屿（第2章）：进门先看表。',
          sources: ['call:step:1'],
          inferred: false,
        }],
      },
      calls: [{
        callId: 'call:step:1',
        result: {
          memories: [{ chapter: 2, subject: '林屿', kind: 'HABIT', memoryType: 'DETAIL', detail: '进门先看表', established: true }],
          worn: [], total: 1, truncated: false,
        },
      }],
      evidenceLedger: [{ callId: 'call:step:1', capabilityId: 'query_work_memory', sourceRefs: ['memory:1'], startedAt: '2026-12-23T02:00:00Z', finishedAt: '2026-12-23T02:00:00Z' }],
      receipt: { projectRevision: 8 },
    } as never)
    expect(view.answer).toContain('林屿（第2章）：进门先看表')
    expect(view.status).toBe('supported')
    expect(view.evidence.length).toBeGreaterThan(0)
    expect(view.evidence[0]?.label).toContain('作品记忆')
    expect(view.sections.find(section => section.title === '依据')?.body).toContain('1 条可展开记录')
  })

  it('反测：模型回答仍走同一逐句来源路径，确定性回答没有句子时不会伪造依据', () => {
    const modelView = presentAssistantSession({
      finding: { claim: '记录里写了这件事。', supportStatus: 'SUPPORTED', sourceRefs: ['call:model'] },
      answer: { planner: 'MODEL', sentences: [{ text: '记录里写了这件事。', sources: ['call:model'], inferred: false }] },
      calls: [{ callId: 'call:model', capabilityId: 'query_knowledge', result: { items: [] } }],
      evidenceLedger: [{ callId: 'call:model', sourceRefs: [], startedAt: '2026-12-23T02:00:00Z', finishedAt: '2026-12-23T02:00:00Z' }],
      receipt: { projectRevision: 8 },
    } as never)
    expect(modelView.answer).toBe('记录里写了这件事。')
    const broken = presentAssistantSession({
      finding: { claim: '不应出现的兜底句', supportStatus: 'INSUFFICIENT', sourceRefs: [] },
      answer: null,
      calls: [],
      evidenceLedger: [],
      receipt: { projectRevision: 8 },
    } as never)
    expect(broken.status).toBe('insufficient')
    expect(broken.evidence).toEqual([])
    expect(broken.answer).not.toBe('不应出现的兜底句')
  })
})
