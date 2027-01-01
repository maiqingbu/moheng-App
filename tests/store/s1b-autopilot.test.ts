/* @vitest-environment happy-dom */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { CommandRequest } from '../../src/application/contracts'

const holder = vi.hoisted(() => ({ port: null as any }))
vi.mock('../../src/app/providers/runtimePort', () => ({ getFrontendPort: () => holder.port }))

let pinia = createPinia()
beforeEach(() => { pinia = createPinia(); setActivePinia(pinia); vi.resetModules() })

function basePort(overrides: Record<string, unknown> = {}) {
  const port = {
    queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
    queryProjectOverview: vi.fn(async () => ({
      project: { id: 'p', revision: 1, mode: 'AUTO', totalCost: 0, committedChapters: 0 },
      recentChapters: [],
      pendingDecisions: [],
    })),
    queryProjectSettings: vi.fn(async () => ({
      provider: 'OpenAI Compatible',
      model: 'test-model',
      endpoint: '',
      apiKeyConfigured: false,
      chapterLengthRange: null,
      monthlyBudget: null,
      chapterBudget: null,
      mode: 'AUTO',
    })),
    queryProductionCenter: vi.fn(async () => ({
      isActive: false,
      jobStatus: 'COMPLETED',
      tasks: [],
      nextChapter: { id: 'chapter:4', number: 4, volumeId: 'volume:1', executionMode: 'LONG_FORM' },
      productionStage: 'IDLE',
      committedChapters: 0,
      costSummary: { monthUsed: 0, monthlyBudget: null, chapterUsed: 0, chapterBudget: null, projectTotal: 0 },
    })),
    queryDecisions: vi.fn(async () => ({ items: [], nextCursor: null, total: 0 })),
    queryAutopilotStatus: vi.fn(async () => ({
      projectId: 'p',
      mode: 'AUTO',
      runState: 'IDLE',
      committedChapters: 0,
      nextChapter: { id: 'chapter:4', number: 4 },
      productionStage: 'IDLE',
      waiting: false,
      canResume: true,
      pendingDecisions: [],
      requiresAuthor: false,
      actions: [],
    })),
    executeCommand: vi.fn(async (request: CommandRequest) => ({
      commandId: request.commandId,
      projectId: 'p',
      finalStatus: 'committed',
      actionStatus: 'OK',
      message: '已完成',
      receiptId: 'r:1',
      acceptedAt: '',
    })),
    runAutopilot: vi.fn(),
    ...overrides,
  }
  return port
}

describe('S1-B 自动创作界面驱动', () => {
  it('Given 全自动作品 When 连续推进 Then 每次只走一步直到目标达成，并刷新进度', async () => {
    const reports = [
      { projectId: 'p', status: 'STEP_LIMIT', stepsExecuted: 1, actions: [] },
      { projectId: 'p', status: 'STEP_LIMIT', stepsExecuted: 1, actions: [] },
      { projectId: 'p', status: 'TARGET_REACHED', reason: '已达到目标章数。', stepsExecuted: 1, actions: [] },
    ]
    const port = basePort()
    port.runAutopilot = vi.fn(async () => reports.shift())
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.runAutopilot({ targetChapters: 5, autoHandoff: true, maxChapterAttempts: 2 })
    expect(port.runAutopilot).toHaveBeenCalledTimes(3)
    expect(port.runAutopilot.mock.calls[0][0]).toMatchObject({
      projectId: 'p',
      maxSteps: 1,
      targetChapters: 5,
      autoHandoff: true,
      maxChapterAttempts: 2,
    })
    expect(store.autopilotLastReport?.status).toBe('TARGET_REACHED')
    expect(store.autopilotRunning).toBe(false)
    expect(store.autopilotControl).toBe('IDLE')
    expect(port.queryAutopilotStatus.mock.calls.length).toBeGreaterThanOrEqual(3)
  })

  it('Given 章节正在生成 When 点击暂停 Then 发送已有暂停控制，当前步骤返回后不再继续发步骤；再点继续能接着写', async () => {
    let release!: (value: unknown) => void
    const port = basePort()
    port.runAutopilot = vi.fn(() => new Promise(resolve => { release = resolve }))
    port.queryProductionCenter = vi.fn(async () => ({
      isActive: true,
      jobStatus: 'RUNNING',
      tasks: [{ id: 'job:9' }],
      nextChapter: { id: 'chapter:4', number: 4, volumeId: 'volume:1', executionMode: 'LONG_FORM' },
      productionStage: 'RENDER',
      committedChapters: 0,
    }))
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.loadProduction(true)
    const running = store.runAutopilot({ targetChapters: null })
    await vi.waitFor(() => expect(port.runAutopilot).toHaveBeenCalledTimes(1))
    await store.pauseAutopilot()
    expect(port.executeCommand).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'production_pause', payload: { jobId: 'job:9' } }),
      expect.anything(),
    )
    expect(store.autopilotControl).toBe('PAUSE_REQUESTED')
    release({ projectId: 'p', status: 'STEP_LIMIT', stepsExecuted: 1, actions: [] })
    await running
    expect(store.autopilotControl).toBe('PAUSED')
    expect(port.runAutopilot).toHaveBeenCalledTimes(1)

    port.runAutopilot = vi.fn(async () => ({ projectId: 'p', status: 'TARGET_REACHED', reason: '已完成。', stepsExecuted: 1, actions: [] }))
    await store.runAutopilot()
    expect(port.runAutopilot).toHaveBeenCalledTimes(1)
    expect(store.autopilotControl).toBe('IDLE')
  })

  it('Given 自动创作进行中 When 点击取消 Then 发送已有取消控制并停在本步之后', async () => {
    let release!: (value: unknown) => void
    const port = basePort()
    port.runAutopilot = vi.fn(() => new Promise(resolve => { release = resolve }))
    port.queryProductionCenter = vi.fn(async () => ({
      isActive: true,
      jobStatus: 'RUNNING',
      tasks: [{ id: 'job:10' }],
      nextChapter: { id: 'chapter:4', number: 4, volumeId: 'volume:1', executionMode: 'LONG_FORM' },
      productionStage: 'RENDER',
      committedChapters: 0,
    }))
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.loadProduction(true)
    const running = store.runAutopilot({ targetChapters: 3 })
    await vi.waitFor(() => expect(port.runAutopilot).toHaveBeenCalledTimes(1))
    await store.cancelAutopilot()
    expect(port.executeCommand).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'production_cancel', payload: { jobId: 'job:10' } }),
      expect.anything(),
    )
    release({ projectId: 'p', status: 'STEP_LIMIT', stepsExecuted: 1, actions: [] })
    await running
    expect(store.autopilotControl).toBe('CANCELLED')
    expect(port.runAutopilot).toHaveBeenCalledTimes(1)
  })

  it('Given 缓存生产投影已过期 When 点击暂停 Then 先刷新活动任务再发送暂停控制', async () => {
    let release!: (value: unknown) => void
    const inactive = {
      isActive: false,
      jobStatus: 'COMPLETED',
      tasks: [],
      nextChapter: { id: 'chapter:4', number: 4, volumeId: 'volume:1', executionMode: 'LONG_FORM' },
      productionStage: 'IDLE',
      committedChapters: 0,
    }
    const active = {
      ...inactive,
      isActive: true,
      jobStatus: 'RUNNING',
      tasks: [{ id: 'job:12' }],
      productionStage: 'RENDER',
    }
    let current = inactive
    const port = basePort()
    port.queryProductionCenter = vi.fn(async () => current)
    port.runAutopilot = vi.fn(() => new Promise(resolve => { release = resolve }))
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.loadProduction(true)
    const running = store.runAutopilot({ targetChapters: null })
    await vi.waitFor(() => expect(port.runAutopilot).toHaveBeenCalledTimes(1))
    expect(store.production?.isActive).toBe(false)
    current = active
    await store.pauseAutopilot()
    expect(port.executeCommand).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'production_pause', payload: { jobId: 'job:12' } }),
      expect.anything(),
    )
    expect(store.production?.isActive).toBe(true)
    release({ projectId: 'p', status: 'STEP_LIMIT', stepsExecuted: 1, actions: [] })
    await running
    expect(store.autopilotControl).toBe('PAUSED')
    expect(port.runAutopilot).toHaveBeenCalledTimes(1)
  })

  it('Given 缓存生产投影已过期 When 点击取消 Then 先刷新活动任务再发送取消控制', async () => {
    let release!: (value: unknown) => void
    const inactive = {
      isActive: false,
      jobStatus: 'COMPLETED',
      tasks: [],
      nextChapter: { id: 'chapter:4', number: 4, volumeId: 'volume:1', executionMode: 'LONG_FORM' },
      productionStage: 'IDLE',
      committedChapters: 0,
    }
    const active = {
      ...inactive,
      isActive: true,
      jobStatus: 'RUNNING',
      tasks: [{ id: 'job:13' }],
      productionStage: 'RENDER',
    }
    let current = inactive
    const port = basePort()
    port.queryProductionCenter = vi.fn(async () => current)
    port.runAutopilot = vi.fn(() => new Promise(resolve => { release = resolve }))
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.loadProduction(true)
    const running = store.runAutopilot({ targetChapters: 3 })
    await vi.waitFor(() => expect(port.runAutopilot).toHaveBeenCalledTimes(1))
    current = active
    await store.cancelAutopilot()
    expect(port.executeCommand).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'production_cancel', payload: { jobId: 'job:13' } }),
      expect.anything(),
    )
    release({ projectId: 'p', status: 'STEP_LIMIT', stepsExecuted: 1, actions: [] })
    await running
    expect(store.autopilotControl).toBe('CANCELLED')
  })

  it('Given 作者切换创作模式 When 保存 Then 走已有设置写入并持久化该作品的模式', async () => {
    const port = basePort()
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await expect(store.switchProjectMode('DIRECTOR')).resolves.toBe(true)
    expect(port.executeCommand).toHaveBeenCalledTimes(1)
    const request = port.executeCommand.mock.calls[0][0]
    expect(request.type).toBe('settings_save')
    expect(request.payload).toEqual({ settings: { mode: 'DIRECTOR' } })
  })

  it('Given 切换模式时正在自动创作 When 请求切换 Then 拒绝并且不发送写入', async () => {
    let release!: (value: unknown) => void
    const port = basePort()
    port.runAutopilot = vi.fn(() => new Promise(resolve => { release = resolve }))
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    const running = store.runAutopilot({ targetChapters: 2 })
    await vi.waitFor(() => expect(port.runAutopilot).toHaveBeenCalledTimes(1))
    await expect(store.switchProjectMode('DIRECTOR')).resolves.toBe(false)
    expect(port.executeCommand).not.toHaveBeenCalled()
    expect(store.autopilotMessage).toContain('暂停或取消')
    release({ projectId: 'p', status: 'TARGET_REACHED', reason: '已完成。', stepsExecuted: 1, actions: [] })
    await running
  })

  it('Given 暂停后还留着被暂停的章节 When 继续自动创作 Then 先用已有继续生成补完该章，再继续自动推进', async () => {
    const port = basePort()
    port.queryProductionCenter = vi.fn(async () => ({
      isActive: false,
      jobStatus: 'PAUSED',
      tasks: [{ id: 'job:7' }],
      nextChapter: { id: 'chapter:4', number: 4, volumeId: 'volume:1', executionMode: 'LONG_FORM' },
      productionStage: 'RENDER',
      committedChapters: 0,
    }))
    port.runAutopilot = vi.fn(async () => ({ projectId: 'p', status: 'TARGET_REACHED', reason: '已完成。', stepsExecuted: 1, actions: [] }))
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.runAutopilot({ targetChapters: 5 })
    const resumeCall = port.executeCommand.mock.calls.find(call => call[0].type === 'production_start')
    expect(resumeCall).toBeTruthy()
    expect(resumeCall?.[0].payload).toMatchObject({ chapterId: 'chapter:4', volumeId: 'volume:1', retryOfJobId: 'job:7' })
    expect(port.runAutopilot).toHaveBeenCalledTimes(1)
  })

  it('Given 章节任务已取消 When 继续自动创作 Then 新建任务且不带 retryOfJobId', async () => {
    const port = basePort()
    port.queryProductionCenter = vi.fn(async () => ({
      isActive: false,
      jobStatus: 'CANCELLED',
      tasks: [{ id: 'job:cancelled' }],
      nextChapter: { id: 'chapter:4', number: 4, volumeId: 'volume:1', executionMode: 'LONG_FORM' },
      productionStage: 'IDLE',
      committedChapters: 3,
    }))
    port.runAutopilot = vi.fn(async () => ({ projectId: 'p', status: 'STEP_LIMIT', reason: '继续', stepsExecuted: 1, actions: [] }))
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.runAutopilot({ targetChapters: 5 })
    const resumeCall = port.executeCommand.mock.calls.find(call => call[0].type === 'production_start')
    expect(resumeCall).toBeTruthy()
    expect(resumeCall?.[0].payload).toMatchObject({ chapterId: 'chapter:4', volumeId: 'volume:1' })
    expect(resumeCall?.[0].payload).not.toHaveProperty('retryOfJobId')
  })

  it('Given 设置预算 When 保存 Then 只写预算字段并刷新进度', async () => {
    const port = basePort()
    holder.port = port
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await expect(store.saveAutopilotBudget(5000, 500)).resolves.toBe(true)
    const request = port.executeCommand.mock.calls[0][0]
    expect(request.type).toBe('settings_save')
    expect(request.payload).toEqual({ settings: { monthlyBudget: 5000, chapterBudget: 500 } })
  })
})
