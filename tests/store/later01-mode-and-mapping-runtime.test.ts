/* @vitest-environment happy-dom */
import { expect, it, vi } from 'vitest'
import { createApp, nextTick, reactive } from 'vue'

const harness = vi.hoisted(() => ({
  projectStore: null as unknown,
  libraryStore: null as unknown,
  push: vi.fn(),
}))

vi.mock('vue-router', () => ({
  useRoute: () => ({ params: { id: 'runtime-mode-test' }, query: {} }),
  useRouter: () => ({ replace: vi.fn(), push: harness.push }),
  RouterLink: { render: () => null },
}))
vi.mock('../../src/ui/stores/projectStore', () => ({ useProjectStore: () => harness.projectStore }))
vi.mock('../../src/ui/stores/projectLibraryStore', () => ({ useProjectLibraryStore: () => harness.libraryStore }))

async function mount(component: unknown) {
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(component as never)
  app.mount(root)
  await nextTick()
  await Promise.resolve()
  await nextTick()
  return { root, app }
}

it('runtime: AUTO mode pre-selects the recommended story direction while DIRECTOR waits', async () => {
  const { default: PitchReview } = await import('../../src/ui/pages/PitchReview.vue')
  const makeStore = (mode: 'AUTO' | 'DIRECTOR') => reactive({
    currentProjectId: 'runtime-mode-test',
    project: { id: 'runtime-mode-test', mode },
    directions: {
      pitches: [
        { id: 'pitch:plain', name: '备选方向', variant: 'A' },
        { id: 'pitch:recommended', name: '推荐方向', variant: 'B', recommended: true },
      ],
      strategy: {},
    },
    commandState: () => ({ status: 'idle', message: '' }),
    loadDirections: vi.fn(async () => {}),
    openProject: vi.fn(async () => {}),
    runCommand: vi.fn(async () => ({ finalStatus: 'committed' })),
  })
  const confirmButton = (root: HTMLElement) =>
    [...root.querySelectorAll('button')].find(item => item.textContent?.trim() === '确认故事方向') as HTMLButtonElement

  harness.projectStore = makeStore('AUTO')
  const auto = await mount(PitchReview)
  try {
    expect(auto.root.textContent).toContain('全自动模式已采用系统推荐的故事方向')
    expect(auto.root.textContent).toContain('当前选择：推荐方向')
    expect(confirmButton(auto.root).getAttribute('aria-disabled')).toBe('false')
  } finally {
    auto.app.unmount()
    auto.root.remove()
  }

  harness.projectStore = makeStore('DIRECTOR')
  const director = await mount(PitchReview)
  try {
    expect(director.root.textContent).not.toContain('全自动模式已采用系统推荐的故事方向')
    expect(director.root.textContent).toContain('当前选择：尚未选择')
    expect(confirmButton(director.root).getAttribute('aria-disabled')).toBe('true')
  } finally {
    director.app.unmount()
    director.root.remove()
  }
})

it('runtime: WorkMemory renders no raw backend error or engineering token', async () => {
  const { default: WorkMemory } = await import('../../src/ui/pages/WorkMemory.vue')
  const makeStore = (fail: boolean, memoryView: unknown) => reactive({
    currentProjectId: 'runtime-mode-test',
    memoryView,
    loadMemory: vi.fn(async () => {
      if (fail) throw new Error('B08_PRIOR_COPY_SPAN payloadJson')
    }),
    isWorkspaceLoading: () => false,
  })

  harness.projectStore = makeStore(true, null)
  const failed = await mount(WorkMemory)
  try {
    const alert = failed.root.querySelector('[role="alert"]')?.textContent ?? ''
    expect(alert).not.toContain('B08_PRIOR_COPY_SPAN')
    expect(alert).not.toContain('payloadJson')
    expect(alert).not.toContain('Error')
  } finally {
    failed.app.unmount()
    failed.root.remove()
  }

  harness.projectStore = makeStore(false, reactive({
    memories: [
      { chapter: 1, subject: '林雾', detail: '内部 payloadJson projectRevision B08_PRIOR_COPY_SPAN', established: true, memoryType: 'CHARACTER', kind: 'CHARACTER' },
      { chapter: 2, subject: '旧港', detail: '正常的暂存细节', established: false, memoryType: 'LOCATION', kind: 'LOCATION' },
    ],
    worn: ['像 payloadJson 一样的旧写法'],
    corrections: [{ correctionId: 'correction:1', subject: '', content: '内部 B08_PRIOR_COPY_SPAN projectRevision' }],
    events: [{ chapterNo: 2, subject: '林雾', outcome: '经过 payloadJson projectRevision', eventType: 'ACTION' }],
    counts: { memories: 2, established: 1, staging: 1, worn: 1, events: 1 },
  }))
  const loaded = await mount(WorkMemory)
  try {
    expect(loaded.root.textContent).toContain('已经记住的细节')
    expect(loaded.root.textContent).not.toContain('payloadJson')
    expect(loaded.root.textContent).not.toContain('projectRevision')
    expect(loaded.root.textContent).not.toContain('B08_PRIOR_COPY_SPAN')
  } finally {
    loaded.app.unmount()
    loaded.root.remove()
  }
})

it('runtime: DecisionInbox maps categories and sanitizes engineering text', async () => {
  const { default: DecisionInbox } = await import('../../src/ui/pages/DecisionInbox.vue')
  harness.projectStore = reactive({
    project: { id: 'runtime-mode-test' },
    decisions: {
      items: [{
        id: 'decision:1',
        category: 'BookPlan',
        title: '请确认规划 payloadJson',
        summary: '摘要 payloadJson projectRevision',
        recommendation: '建议 B08_PRIOR_COPY_SPAN',
        status: 'pending',
        priority: 'blocking',
        decisionType: 'PLAN_REMINDER',
        allowedActions: [],
        rememberable: false,
        supersededByRevision: false,
        impacts: [{ chapterId: 'c1', chapterNumber: 3, chapterTitle: '第三章', detail: '影响 payloadJson', quotes: ['原文 payloadJson'] }],
      }],
    },
    loadDecisions: vi.fn(async () => {}),
    commandState: () => ({ status: 'idle', message: '' }),
    runCommand: vi.fn(async () => ({ finalStatus: 'committed' })),
  })
  const mounted = await mount(DecisionInbox)
  try {
    expect(mounted.root.textContent).toContain('全书规划')
    expect(mounted.root.textContent).not.toContain('BookPlan')
    expect(mounted.root.textContent).not.toContain('payloadJson')
    expect(mounted.root.textContent).not.toContain('projectRevision')
    expect(mounted.root.textContent).not.toContain('B08_PRIOR_COPY_SPAN')
  } finally {
    mounted.app.unmount()
    mounted.root.remove()
  }
})

it('runtime: ProjectLibrary shows real mode labels for AUTO and DIRECTOR projects', async () => {
  const { default: ProjectLibrary } = await import('../../src/ui/pages/ProjectLibrary.vue')
  const item = (id: string, title: string, mode: 'AUTO' | 'DIRECTOR') => ({
    id,
    title,
    subtitle: '测试作品',
    genre: '悬疑',
    platform: '番茄小说',
    mode,
    runState: 'ACTIVE',
    pendingDecisions: 0,
    phase: 'WRITING',
    progress: 0.5,
    committedChapters: 3,
    totalWords: 6000,
    totalCost: 1.2,
    operational: true,
    blockReason: null,
    readError: null,
    updatedAt: '2026-12-24T00:00:00Z',
    lastOpenedAt: '2026-12-24T00:00:00Z',
    archivedAt: null,
    signingStatus: 'NOT_STARTED',
  })
  harness.libraryStore = reactive({
    projection: { totals: { active: 2, producing: 0, waitingDecision: 0, totalCost: 2.4 } },
    activeProjects: [item('p-auto', '全自动作品', 'AUTO'), item('p-director', '导演作品', 'DIRECTOR')],
    loadError: null,
    archivedProjects: [],
    bootstrap: vi.fn(async () => {}),
    refresh: vi.fn(async () => {}),
    commandState: () => ({ status: 'idle', message: '' }),
  })
  const mounted = await mount(ProjectLibrary)
  try {
    expect(mounted.root.textContent).toContain('全自动作品')
    expect(mounted.root.textContent).toContain('导演作品')
    expect(mounted.root.textContent).toContain('全自动')
    expect(mounted.root.textContent).toContain('导演模式')
    const tags = [...mounted.root.querySelectorAll('.project-tags')].map(node => node.textContent ?? '')
    expect(tags.some(text => text.includes('全自动'))).toBe(true)
    expect(tags.some(text => text.includes('导演模式'))).toBe(true)
    expect(tags.join(' ')).not.toMatch(/\bAUTO\b|\bDIRECTOR\b/)
  } finally {
    mounted.app.unmount()
    mounted.root.remove()
  }
})

it('runtime: Jarvis dock is global, renders live briefing and executes app navigation', async () => {
  const { default: ProjectAssistantDock } = await import('../../src/ui/components/ProjectAssistantDock.vue')
  harness.push.mockClear()
  const supportSession = vi.fn(async () => null)
  harness.projectStore = reactive({
    currentProjectId: null,
    project: null,
    overview: null,
    settings: null,
    pendingDecisionCount: 0,
    commandState: () => ({ status: 'idle', message: '' }),
    supportSession,
  })
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(ProjectAssistantDock, {
    collapsed: false,
    scope: 'global',
    globalSummary: {
      active: 2,
      archived: 1,
      producing: 1,
      waitingDecision: 1,
      totalCost: 3.5,
      projects: [
        { id: 'p-auto', title: '全自动作品', mode: 'AUTO', pendingDecisions: 0, lastOpenedAt: '2026-12-24T10:00:00Z' },
        { id: 'p-director', title: '导演作品', mode: 'DIRECTOR', pendingDecisions: 1, lastOpenedAt: '2026-12-23T10:00:00Z' },
      ],
    },
  })
  app.mount(root)
  await nextTick()
  await Promise.resolve()
  await nextTick()
  try {
    expect(root.textContent).toContain('Jarvis')
    expect(root.textContent).toContain('全应用总控')
    expect(root.textContent).toContain('作品库：2 部进行中')
    expect(root.textContent).toContain('我有哪些作品')
    const input = root.querySelector('textarea') as HTMLTextAreaElement
    const sendButton = () => [...root.querySelectorAll('button')].find(button => button.textContent?.includes('发送')) as HTMLButtonElement
    const ask = async (text: string) => {
      input.value = text
      input.dispatchEvent(new Event('input', { bubbles: true }))
      await nextTick()
      sendButton().click()
      for (let i = 0; i < 8; i++) await Promise.resolve()
      await nextTick()
    }
    await ask('我有哪些作品')
    expect(root.textContent).toContain('《全自动作品》')
    expect(root.textContent).toContain('《导演作品》')
    await ask('打开《全自动作品》')
    expect(harness.push).toHaveBeenCalledWith('/projects/p-auto')
    expect(root.textContent).toContain('已为你打开《全自动作品》')
    await ask('新建作品')
    expect(harness.push).toHaveBeenCalledWith('/projects/new')
    await ask('打开设置')
    expect(harness.push).toHaveBeenCalledWith('/settings')
    expect(supportSession).not.toHaveBeenCalled()
  } finally {
    app.unmount()
    root.remove()
  }
})

it('runtime: Jarvis project dock answers from real state, navigates, and leaves deep questions to the grounded assistant', async () => {
  const { default: ProjectAssistantDock } = await import('../../src/ui/components/ProjectAssistantDock.vue')
  harness.push.mockClear()
  const supportSession = vi.fn(async () => null)
  harness.projectStore = reactive({
    currentProjectId: 'p1',
    project: { id: 'p1', title: '雾港失物簿', mode: 'AUTO', phase: 'VOLUME_PRODUCTION', runState: 'IDLE', blockReason: null, committedChapters: 12, totalCost: 3.5 },
    overview: {
      project: { id: 'p1', title: '雾港失物簿' },
      pendingDecisionCount: 0,
      recentChapters: [{ number: 12 }],
      currentVolume: { number: 2, title: '潮汐账本' },
      healthSummary: { level: 'healthy', label: '健康', note: '记录完整' },
      recentArtifacts: [],
    },
    settings: { monthlyBudget: 50 },
    pendingDecisionCount: 0,
    commandState: () => ({ status: 'idle', message: '' }),
    supportSession,
  })
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(ProjectAssistantDock, {
    collapsed: false,
    scope: 'project',
    globalSummary: { active: 2, projects: [
      { id: 'p1', title: '雾港失物簿', mode: 'AUTO', lastOpenedAt: '2026-12-24T10:00:00Z' },
      { id: 'p-other', title: '导演作品', mode: 'DIRECTOR', lastOpenedAt: '2026-12-23T10:00:00Z' },
    ] },
  })
  app.mount(root)
  await nextTick()
  await Promise.resolve()
  await nextTick()
  try {
    expect(root.textContent).toContain('当前作品：雾港失物簿')
    expect(root.textContent).toContain('Jarvis · 当前局势')
    expect(root.textContent).toContain('写第 13 章')
    const input = root.querySelector('textarea') as HTMLTextAreaElement
    const sendButton = () => [...root.querySelectorAll('button')].find(button => button.textContent?.includes('发送')) as HTMLButtonElement
    const ask = async (text: string) => {
      input.value = text
      input.dispatchEvent(new Event('input', { bubbles: true }))
      await nextTick()
      sendButton().click()
      for (let i = 0; i < 8; i++) await Promise.resolve()
      await nextTick()
    }
    await ask('现在什么情况')
    expect(root.textContent).toContain('Jarvis · 当前局势')
    expect(root.textContent).toContain('写第 13 章')
    expect(root.textContent).toContain('累计花费 ¥3.50 / 月预算 ¥50.00')
    await ask('打开作品记忆')
    expect(harness.push).toHaveBeenCalledWith('/projects/p1/memory')
    expect(root.textContent).toContain('已为你打开作品记忆')
    await ask('预算')
    expect(root.textContent).toContain('当前作品累计花费 ¥3.50')
    expect(root.textContent).toContain('月预算 ¥50.00')
    expect(supportSession).not.toHaveBeenCalled()
    await ask('切换到《导演作品》')
    expect(harness.push).toHaveBeenCalledWith('/projects/p-other')
    expect(root.textContent).toContain('已为你打开《导演作品》')
    await ask('打开作品库')
    expect(harness.push).toHaveBeenCalledWith('/projects')
    await ask('第12章林雾知道什么')
    expect(supportSession).toHaveBeenCalledWith('第12章林雾知道什么', 'DIAGNOSE', undefined)
  } finally {
    app.unmount()
    root.remove()
  }
})

it('runtime: Jarvis loads project settings so budget is shown instead of unknown', async () => {
  const { default: ProjectAssistantDock } = await import('../../src/ui/components/ProjectAssistantDock.vue')
  const loadSettings = vi.fn(async () => {
    harness.projectStore.settings = { monthlyBudget: 50 }
    return harness.projectStore.settings
  })
  harness.projectStore = reactive({
    currentProjectId: 'p1',
    project: { id: 'p1', title: '雾港失物簿', mode: 'AUTO', phase: 'VOLUME_PLAN_READY', runState: 'COMPLETED', blockReason: null, committedChapters: 53, totalCost: 20.48 },
    overview: {
      project: { id: 'p1', title: '雾港失物簿' },
      pendingDecisionCount: 0,
      recentChapters: [{ number: 55 }],
      currentVolume: { number: 2, title: '第2卷' },
      healthSummary: { level: 'risk', label: '存在需要优先处理的风险', note: '请查看相关项目' },
      recentArtifacts: [],
    },
    settings: null,
    pendingDecisionCount: 0,
    commandState: () => ({ status: 'idle', message: '' }),
    supportSession: vi.fn(async () => null),
    loadSettings,
  })
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(ProjectAssistantDock, {
    collapsed: false, scope: 'project',
    globalSummary: { active: 1, projects: [{ id: 'p1', title: '雾港失物簿' }] },
  })
  app.mount(root)
  try {
    await nextTick()
    for (let i = 0; i < 8; i++) await Promise.resolve()
    await nextTick()
    expect(loadSettings).toHaveBeenCalled()
    expect(root.textContent).toContain('卷路线已就绪')
    expect(root.textContent).not.toContain('undefined')
    expect(root.textContent).toContain('累计花费 ¥20.48 / 月预算 ¥50.00')
  } finally {
    app.unmount()
    root.remove()
  }
})
