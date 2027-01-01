import { describe, expect, it } from 'vitest'
import { buildJarvisBriefing, resolveJarvisIntent, type JarvisContext } from '../../src/ui/presentation/jarvis'

const globalCtx: JarvisContext = {
  scope: 'global',
  global: {
    active: 2,
    archived: 1,
    producing: 1,
    waitingDecision: 1,
    totalCost: 3.5,
    projects: [
      { id: 'p1', title: '雾港失物簿', mode: 'AUTO', pendingDecisions: 0, lastOpenedAt: '2026-12-22T10:00:00Z' },
      { id: 'p-auto', title: '全自动作品', mode: 'AUTO', pendingDecisions: 0, lastOpenedAt: '2026-12-24T10:00:00Z' },
      { id: 'p-director', title: '导演作品', mode: 'DIRECTOR', pendingDecisions: 1, lastOpenedAt: '2026-12-23T10:00:00Z' },
    ],
  },
}

const projectCtx: JarvisContext = {
  scope: 'project',
  projectId: 'p1',
  projectTitle: '雾港失物簿',
  mode: 'AUTO',
  phase: 'VOLUME_PRODUCTION',
  runState: 'IDLE',
  blockReason: null,
  committedChapters: 12,
  totalCost: 3.5,
  pendingDecisionCount: 0,
  latestChapter: 12,
  currentVolume: { number: 2, title: '潮汐账本' },
  health: { label: '健康', note: '记录完整' },
  monthlyBudget: 50,
}

describe('Jarvis deterministic command layer', () => {
  it('builds project briefing from real state and next step', () => {
    const briefing = buildJarvisBriefing(projectCtx)
    expect(briefing.title).toContain('Jarvis')
    expect(briefing.lines.join(' ')).toContain('雾港失物簿')
    expect(briefing.lines.join(' ')).toContain('全自动')
    expect(briefing.lines.join(' ')).toContain('累计花费 ¥3.50 / 月预算 ¥50.00')
    expect(briefing.next?.title).toBe('写第 13 章')
    expect(briefing.next?.to).toBe('/projects/p1/production')
    expect(briefing.suggestions).toContain('打开作品记忆')
  })

  it('navigates to project pages and answers state questions without the model', () => {
    expect(resolveJarvisIntent('打开作品记忆', projectCtx).reply?.navigateTo).toBe('/projects/p1/memory')
    expect(resolveJarvisIntent('去写作页', projectCtx).reply?.navigateTo).toBe('/projects/p1/production')
    expect(resolveJarvisIntent('打开第2卷', projectCtx).reply?.navigateTo).toBe('/projects/p1/volumes')
    expect(resolveJarvisIntent('回到首页', projectCtx).reply?.navigateTo).toBe('/projects/p1')
    expect(resolveJarvisIntent('打开创作底稿', projectCtx).reply?.navigateTo).toBe('/projects/p1/craft')
    expect(resolveJarvisIntent('打开故事设定', projectCtx).reply?.navigateTo).toBe('/projects/p1/setup')
    const status = resolveJarvisIntent('现在什么情况', projectCtx).reply
    expect(status?.title).toContain('当前局势')
    expect(status?.answer).toContain('写第 13 章')
    expect(status?.points?.join(' ')).toContain('累计花费 ¥3.50')
  })

  it('answers budget, health, pending, export and mode help with real data', () => {
    expect(resolveJarvisIntent('预算', projectCtx).reply?.answer).toContain('¥3.50')
    expect(resolveJarvisIntent('健康', projectCtx).reply?.answer).toContain('健康')
    const pending = resolveJarvisIntent('待决定', { ...projectCtx, pendingDecisionCount: 2 }).reply
    expect(pending?.answer).toContain('2 件待决定')
    expect(pending?.actions?.[0].to).toBe('/projects/p1/decisions')
    expect(resolveJarvisIntent('怎么设置预算', projectCtx).reply?.title).toContain('预算设置')
    expect(resolveJarvisIntent('怎么设置预算', projectCtx).reply?.actions?.[0].to).toBe('/projects/p1/settings')
    expect(resolveJarvisIntent('打开创作健康', projectCtx).reply?.navigateTo).toBe('/projects/p1/health')
    expect(resolveJarvisIntent('怎么导出作品', projectCtx).reply?.actions?.[0].to).toBe('/projects/p1/read')
    expect(resolveJarvisIntent('怎么切换模式', projectCtx).reply?.answer).toContain('全自动')
    expect(resolveJarvisIntent('怎么切换模式', projectCtx).reply?.points?.join('')).toContain('自动创作面板')
    expect(resolveJarvisIntent('怎么切换模式', projectCtx).reply?.points?.join('')).not.toContain('无法直接切换')
  })

  it('answers run report questions from the read-only report summary', () => {
    const fallback = resolveJarvisIntent('看看运行报告', projectCtx).reply
    expect(fallback?.actions?.[0].to).toBe('/projects/p1/production')
    expect(fallback?.answer).toContain('生产详情')
    const reported = resolveJarvisIntent('运行报告', {
      ...projectCtx,
      runReport: {
        calls: 12,
        failedCalls: 1,
        actualCostCents: 139,
        firstPassRate: 0.5,
        firstPassChapters: 1,
        receiptChapters: 2,
        qualityAverage: 82,
        humanityAverage: 76,
        selfHealActionCount: 2,
        pendingDecisionCount: 1,
        failureClasses: { QUALITY_REJECTED: 1 },
      },
    }).reply
    expect(reported?.answer).toContain('提交 2 章')
    expect(reported?.answer).toContain('¥1.39')
    expect(reported?.points?.join(' ')).toContain('其他失败原因 1 次')
    expect(reported?.points?.join(' ')).toContain('自愈动作 2 次')
    expect(reported?.actions?.[0].to).toBe('/projects/p1/production')
  })

  it('switches works and reaches app-level pages from inside a work', () => {
    const withLibrary: JarvisContext = { ...projectCtx, global: globalCtx.global }
    expect(resolveJarvisIntent('切换到《导演作品》', withLibrary).reply?.navigateTo).toBe('/projects/p-director')
    expect(resolveJarvisIntent('打开《雾港失物簿》', { ...withLibrary, projectTitle: '雾港失物簿' }).reply?.title).toContain('已在当前作品')
    expect(resolveJarvisIntent('打开作品库', withLibrary).reply?.navigateTo).toBe('/projects')
    expect(resolveJarvisIntent('新建作品', withLibrary).reply?.navigateTo).toBe('/projects/new')
    expect(resolveJarvisIntent('打开全局设置', withLibrary).reply?.navigateTo).toBe('/settings')
    expect(resolveJarvisIntent('打开设置', withLibrary).reply?.navigateTo).toBe('/projects/p1/settings')
    expect(resolveJarvisIntent('我有哪些作品', withLibrary).reply?.points?.join(' ')).toContain('导演作品')
  })

  it('turns natural-language creation requests into real command operations', () => {
    const created = resolveJarvisIntent(
      '帮我创建一部新作品，名字叫《墨痕》，想法是一个关于名字被篡改的悬疑故事，目标平台番茄小说，导演模式，不要后宫',
      globalCtx,
    ).reply
    expect(created?.operation).toEqual({
      kind: 'create_work',
      title: '墨痕',
      idea: '一个关于名字被篡改的悬疑故事',
      mode: 'DIRECTOR',
      platform: '番茄小说',
      length: 'AI 推荐',
      forbidden: '后宫',
      tags: [],
    })
    const auto = resolveJarvisIntent('创建作品《夜行账本》，想法是账本每夜自己多出一页，平台起点中文网，全自动模式，悬疑', globalCtx).reply
    expect(auto?.operation).toMatchObject({ kind: 'create_work', title: '夜行账本', platform: '起点中文网', mode: 'AUTO', tags: ['悬疑'] })
    const long = resolveJarvisIntent('帮我创建一部新作品，名字叫《吞名记》，想法是一个靠吞掉别人名字变强的落魄账房先生，发现整座城的人都在被篡改记忆，他决定一路杀穿户籍司，故事夸张狠辣，节奏快，不要后宫，不要长期虐主，目标平台番茄小说，导演模式', globalCtx).reply
    expect(long?.operation).toMatchObject({
      kind: 'create_work',
      title: '吞名记',
      idea: '一个靠吞掉别人名字变强的落魄账房先生，发现整座城的人都在被篡改记忆，他决定一路杀穿户籍司，故事夸张狠辣，节奏快',
      forbidden: '后宫；长期虐主',
      platform: '番茄小说',
    })
    const missingPlatform = resolveJarvisIntent('帮我新建一部作品，名字叫《无岸》，想法是一个关于失忆船长的故事', globalCtx).reply
    expect(missingPlatform?.title).toContain('还缺目标平台')
    expect(missingPlatform?.operation).toBeUndefined()
  })

  it('drives direction selection and opening actions on behalf of the author', () => {
    expect(resolveJarvisIntent('生成故事方向', projectCtx).reply?.operation).toEqual({ kind: 'generate_directions' })
    expect(resolveJarvisIntent('帮我重新生成三份故事方向', projectCtx).reply?.operation).toEqual({ kind: 'generate_directions' })
    expect(resolveJarvisIntent('采用第 1 个方向', projectCtx).reply?.operation).toEqual({ kind: 'select_pitch', choice: 1 })
    expect(resolveJarvisIntent('选推荐方向', projectCtx).reply?.operation).toEqual({ kind: 'select_pitch', choice: 'recommended' })
    expect(resolveJarvisIntent('确认开篇准备', projectCtx).reply?.operation).toEqual({ kind: 'approve_opening' })
    expect(resolveJarvisIntent('进入正式创作', projectCtx).reply?.operation).toEqual({ kind: 'start_creating' })
    // Navigation still wins when the author only wants to open a page.
    expect(resolveJarvisIntent('打开故事方向', projectCtx).reply?.operation).toBeUndefined()
    expect(resolveJarvisIntent('打开故事方向', projectCtx).reply?.navigateTo).toBe('/projects/p1/directions')
  })

  it('lets deep narrative questions continue to the grounded project assistant', () => {
    expect(resolveJarvisIntent('第12章林雾知道什么', projectCtx).handled).toBe(false)
    expect(resolveJarvisIntent('重新核对这项修改', projectCtx).handled).toBe(false)
  })

  it('acts as whole-app operator in global scope', () => {
    expect(resolveJarvisIntent('你能做什么', globalCtx).reply?.title).toContain('能力清单')
    expect(resolveJarvisIntent('打开《全自动作品》', globalCtx).reply?.navigateTo).toBe('/projects/p-auto')
    expect(resolveJarvisIntent('打开最近作品', globalCtx).reply?.navigateTo).toBe('/projects/p-auto')
    expect(resolveJarvisIntent('新建作品', globalCtx).reply?.navigateTo).toBe('/projects/new')
    expect(resolveJarvisIntent('打开设置', globalCtx).reply?.navigateTo).toBe('/settings')
    expect(resolveJarvisIntent('打开作品库', globalCtx).reply?.navigateTo).toBe('/projects')
    expect(resolveJarvisIntent('我有哪些作品', globalCtx).reply?.points?.join(' ')).toContain('全自动作品')
    expect(resolveJarvisIntent('预算', globalCtx).reply?.answer).toContain('¥3.50')
    expect(resolveJarvisIntent('打开第2卷', globalCtx).reply?.title).toContain('先选一部作品')
    expect(resolveJarvisIntent('明天会下雨吗', globalCtx).handled).toBe(true)
    expect(resolveJarvisIntent('这个页面怎么用', { ...globalCtx, page: '作品库' }).reply?.title).toContain('当前页面：作品库')
    expect(resolveJarvisIntent('这个页面能做什么', { ...projectCtx, page: '作品记忆' }).reply?.answer).toContain('正式记住的细节')
    expect(resolveJarvisIntent('这个页面怎么用', { ...projectCtx, page: '首页' }).reply?.title).toContain('当前页面：作品概览')
    expect(resolveJarvisIntent('这个页面怎么用', { ...projectCtx, page: '作品设置' }).reply?.title).toContain('当前页面：作品设置')
  })
})
