import { describe, expect, it } from 'vitest'
import type { ProductionCenterProjection, ProjectOverviewProjection } from '../../src/application/contracts'
import { assistantProductionNextStep, homeNextStep } from '../../src/ui/presentation/homeNextStep'

const project = (runState: string, phase = 'LONG_FORM', blockReason: string | null = null) => ({ runState, phase, blockReason }) as never

describe('首页的下一步', () => {
  it('Given 有待决定 When 打开首页 Then 先去处理，不管写作状态', () => {
    expect(homeNextStep(project('ACTIVE'), 2, 3)).toMatchObject({ title: '先处理 2 件待决定', path: '/decisions' })
  })
  it('Given 写作停了 When 打开首页 Then 说出原因并带去写作页', () => {
    expect(homeNextStep(project('BLOCKED', 'LONG_FORM', 'BUDGET_LIMIT'), 0, 3)).toMatchObject({ title: '写作停下来了', note: '原因：预算达到上限。', path: '/production' })
  })
  it('Given 方向还没定 When 打开首页 Then 去定方向', () => {
    expect(homeNextStep(project('IDLE', 'PITCHING'), 0, null)).toMatchObject({ path: '/directions' })
  })
  it('Given 第 3 章已入库 When 打开首页 Then 写第 4 章', () => {
    expect(homeNextStep(project('IDLE'), 0, 3)).toMatchObject({ title: '写第 4 章', path: '/production' })
    expect(homeNextStep(project('IDLE'), 0, null)).toMatchObject({ title: '写第 1 章' })
  })
})

describe('项目助手的创作下一步', () => {
  const overview = (pendingDecisionCount: number, runState = 'IDLE', blockReason: string | null = null) =>
    ({ project: project(runState, 'LONG_FORM', blockReason), pendingDecisionCount, recentChapters: [] }) as unknown as ProjectOverviewProjection
  const production = (changes: Partial<ProductionCenterProjection>) => changes as ProductionCenterProjection

  it('应先引导处理待决定再续写', () => {
    expect(assistantProductionNextStep(overview(2), production({}))).toMatchObject({
      title: '先处理 2 件待决定', path: '/decisions',
    })
  })

  it('应定位被额度拦下的原修订章', () => {
    const result = assistantProductionNextStep(overview(0, 'BLOCKED', 'BUDGET_LIMIT'), production({
      activeChapterNumber: 4,
      activeRevision: { changeRequestId: 'cr', instruction: '修正章末' },
      jobStatus: 'WAITING_BUDGET',
      nextChapter: { id: 'c5', number: 5, title: '', volumeId: 'v', executionMode: 'LONG_FORM', planReady: true },
    }))
    expect(result).toMatchObject({ title: '继续第 4 章的修订', path: '/production' })
    expect(result.note).toContain('预算达到上限')
  })

  it('下一章缺正式章纲时应打开该章所在卷', () => {
    expect(assistantProductionNextStep(overview(0), production({
      nextChapter: { id: 'c7', number: 7, title: '', volumeId: 'vol:7', executionMode: 'LONG_FORM', planReady: false },
    }))).toMatchObject({ title: '先准备第 7 章的章纲', path: '/volumes/vol%3A7' })
  })

  it('应采用正式下一章编号', () => {
    expect(assistantProductionNextStep(overview(0), production({
      jobStatus: 'COMPLETED',
      activeChapterNumber: 2,
      nextChapter: { id: 'c3', number: 3, title: '', volumeId: 'v', executionMode: 'OPENING_BOOTSTRAP' },
    }))).toMatchObject({ title: '写第 3 章', path: '/production' })
  })

  it('没有尚待生产的章节时应引导核对创作进度', () => {
    expect(assistantProductionNextStep(overview(0), production({ nextChapter: null })).title).toBe('核对当前创作进度')
  })
})
