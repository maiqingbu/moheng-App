/* @vitest-environment happy-dom */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { AutopilotQueueReport, AutopilotQueueRequest } from '../../src/application/contracts'

const holder = vi.hoisted(() => ({ port: null as any }))
vi.mock('../../src/app/providers/runtimePort', () => ({ getFrontendPort: () => holder.port }))

let pinia = createPinia()
beforeEach(() => { pinia = createPinia(); setActivePinia(pinia); vi.resetModules() })

const libraryProjects = [
  { id: 'p1', title: '作品甲', subtitle: '本地作品', platform: '未设置', genre: '未设置', mode: 'AUTO', lifecycle: 'ACTIVE', phase: 'WRITING', runState: 'IDLE', blockReason: null, signingStatus: 'NOT_STARTED', progress: 10, totalCost: 1, totalWords: 1000, committedChapters: 1, candidateChapters: 0, pendingDecisions: 0, revision: 1, generatedRevision: 1, operational: true, createdAt: '', updatedAt: '', lastOpenedAt: '' },
  { id: 'p2', title: '作品乙', subtitle: '本地作品', platform: '未设置', genre: '未设置', mode: 'AUTO', lifecycle: 'ACTIVE', phase: 'WRITING', runState: 'IDLE', blockReason: null, signingStatus: 'NOT_STARTED', progress: 10, totalCost: 2, totalWords: 2000, committedChapters: 2, candidateChapters: 0, pendingDecisions: 0, revision: 1, generatedRevision: 1, operational: true, createdAt: '', updatedAt: '', lastOpenedAt: '' },
]

function basePort(overrides: Record<string, unknown> = {}) {
  return {
    queryProjectLibrary: vi.fn(async () => ({ projects: libraryProjects, totals: { active: 2, producing: 0, waitingDecision: 0, totalCost: 3 } })),
    runAutopilotQueue: vi.fn(),
    ...overrides,
  }
}

function report(items: AutopilotQueueReport['items'], hasMore = false): AutopilotQueueReport {
  return {
    schema: 'autopilot-queue.r1',
    source: 'EXISTING_PROJECTIONS',
    requestedAt: '2026-12-28T00:00:00Z',
    items,
    hasMore,
    executed: items.filter(item => item.executed).length,
  }
}

function item(projectId: string, status: AutopilotQueueReport['items'][number]['status'], extra: Partial<AutopilotQueueReport['items'][number]> = {}): AutopilotQueueReport['items'][number] {
  return {
    projectId,
    title: projectId === 'p1' ? '作品甲' : '作品乙',
    priority: 0,
    status,
    executed: status !== 'PAUSED' && status !== 'CANCELLED' && status !== 'SKIPPED',
    continue: status === 'STEP_LIMIT',
    reason: '测试结果',
    failureClass: null,
    committedChapters: 1,
    pendingDecisions: 0,
    runState: 'IDLE',
    ...extra,
  }
}

describe('S3-1 本地多书自动队列', () => {
  it('Given 两部全自动作品 When 按优先级排队 Then 每轮各推进一步直到全部达成目标', async () => {
    const port = basePort()
    port.runAutopilotQueue = vi.fn()
      .mockResolvedValueOnce(report([item('p1', 'STEP_LIMIT')], true))
      .mockResolvedValueOnce(report([item('p2', 'STEP_LIMIT')], true))
      .mockResolvedValueOnce(report([item('p1', 'TARGET_REACHED')]))
      .mockResolvedValueOnce(report([item('p2', 'TARGET_REACHED')]))
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()
    store.prepareAutopilotQueue(['p1', 'p2'])
    expect(store.queueRows.map(row => [row.projectId, row.priority])).toEqual([['p1', 2], ['p2', 1]])
    await store.startAutopilotQueue()

    const requests = port.runAutopilotQueue.mock.calls.map(([request]) => request as AutopilotQueueRequest)
    expect(requests.map(request => request.items.map(entry => [entry.projectId, entry.priority])))
      .toEqual([[['p1', 2]], [['p2', 1]], [['p1', 2]], [['p2', 1]]])
    expect(store.queueRows.map(row => row.status)).toEqual(['TARGET_REACHED', 'TARGET_REACHED'])
    expect(store.queueControl).toBe('IDLE')
    expect(port.queryProjectLibrary.mock.calls.length).toBeGreaterThanOrEqual(3)
  })

  it('Given 调整优先级 When 开始排队 Then 请求按新顺序发送', async () => {
    const port = basePort()
    port.runAutopilotQueue = vi.fn(async () => report([
      item('p2', 'TARGET_REACHED', { continue: false }),
      item('p1', 'TARGET_REACHED', { continue: false }),
    ]))
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()
    store.prepareAutopilotQueue(['p1', 'p2'])
    store.moveAutopilotQueueRow('p2', 'up')
    expect(store.queueRows.map(row => [row.projectId, row.priority])).toEqual([['p2', 2], ['p1', 1]])
    await store.startAutopilotQueue()
    const requests = port.runAutopilotQueue.mock.calls.map(([request]: [AutopilotQueueRequest]) => request.items[0].projectId)
    expect(requests).toEqual(['p2', 'p1'])
  })

  it('Given 暂停或取消一部作品 When 队列继续 Then 其他作品照常推进且被暂停/取消的项不会执行', async () => {
    const port = basePort()
    port.runAutopilotQueue = vi.fn().mockResolvedValue(report([item('p1', 'TARGET_REACHED')]))
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()
    store.prepareAutopilotQueue(['p1', 'p2'])
    store.pauseAutopilotQueueRow('p2')
    await store.startAutopilotQueue()

    const request = port.runAutopilotQueue.mock.calls[0][0] as AutopilotQueueRequest
    expect(request.items.map(entry => entry.projectId)).toEqual(['p1'])
    expect(port.runAutopilotQueue).toHaveBeenCalledTimes(1)
    expect(store.queueRows.find(row => row.projectId === 'p1')?.status).toBe('TARGET_REACHED')
    const paused = store.queueRows.find(row => row.projectId === 'p2')
    expect(paused?.paused).toBe(true)
    expect(paused?.status).toBe('PAUSED')
  })

  it('Given 队列进行中 When 暂停、继续或取消 Then 当前一步结束后停下且取消只影响队列项', async () => {
    const port = basePort()
    let releaseFirst: (value: AutopilotQueueReport) => void = () => {}
    const firstPending = new Promise<AutopilotQueueReport>(resolve => { releaseFirst = resolve })
    port.runAutopilotQueue = vi.fn()
      .mockReturnValueOnce(firstPending)
      .mockResolvedValueOnce(report([
        item('p1', 'TARGET_REACHED', { continue: false }),
        item('p2', 'STEP_LIMIT'),
      ], true))
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()
    const running = store.startAutopilotQueue(['p1', 'p2'])
    await Promise.resolve()
    expect(store.queueRunning).toBe(true)
    store.pauseAutopilotQueue()
    releaseFirst(report([item('p1', 'STEP_LIMIT'), item('p2', 'STEP_LIMIT')], true))
    await running
    expect(store.queueControl).toBe('PAUSED')
    expect(port.runAutopilotQueue).toHaveBeenCalledTimes(1)

    store.cancelAutopilotQueueRow('p2')
    port.runAutopilotQueue.mockResolvedValueOnce(report([
      item('p1', 'TARGET_REACHED', { continue: false }),
    ]))
    await store.resumeAutopilotQueue()
    expect(port.runAutopilotQueue).toHaveBeenCalledTimes(2)
    const cancelRequest = port.runAutopilotQueue.mock.calls[1][0] as AutopilotQueueRequest
    expect(cancelRequest.items.map(entry => entry.projectId)).toEqual(['p1'])
    expect(store.queueRows.find(row => row.projectId === 'p2')?.status).toBe('CANCELLED')
    expect(store.queueRows.find(row => row.projectId === 'p1')?.status).toBe('TARGET_REACHED')
    expect(store.queueControl).toBe('IDLE')
  })

  it('Given 一部作品预算停下或失败 When 同轮其他作品可推进 Then 失败只停留在该作品并继续下一部', async () => {
    const port = basePort()
    port.runAutopilotQueue = vi.fn()
      .mockResolvedValueOnce(report([
        item('p1', 'STOPPED', { continue: false, failureClass: 'BUDGET_OR_QUOTA_EXHAUSTED', reason: '本月预算已用完' }),
        item('p2', 'STEP_LIMIT'),
      ], true))
      .mockResolvedValueOnce(report([
        item('p1', 'SKIPPED', { executed: false, continue: false }),
        item('p2', 'TARGET_REACHED', { continue: false }),
      ]))
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()
    await store.startAutopilotQueue(['p1', 'p2'])
    expect(port.runAutopilotQueue).toHaveBeenCalledTimes(2)
    const second = port.runAutopilotQueue.mock.calls[1][0] as AutopilotQueueRequest
    expect(second.items.map(entry => entry.projectId)).toEqual(['p2'])
    expect(store.queueRows.find(row => row.projectId === 'p1')?.status).toBe('STOPPED')
    expect(store.queueRows.find(row => row.projectId === 'p1')?.failureClass).toBe('BUDGET_OR_QUOTA_EXHAUSTED')
    expect(store.queueRows.find(row => row.projectId === 'p2')?.status).toBe('TARGET_REACHED')
  })

  it('Given 第一部正在运行 When 移出下一部 Then 当前轮次不启动已移出的作品', async () => {
    let finish: (value: AutopilotQueueReport) => void = () => {}
    const port = basePort({
      runAutopilotQueue: vi.fn(() => new Promise<AutopilotQueueReport>(resolve => { finish = resolve })),
    })
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()

    const running = store.startAutopilotQueue(['p1', 'p2'])
    const request = port.runAutopilotQueue.mock.calls[0][0] as AutopilotQueueRequest
    expect(request.items.map(row => row.projectId)).toEqual(['p1'])
    store.cancelAutopilotQueueRow('p2')
    finish(report([item('p1', 'TARGET_REACHED')]))
    await running

    expect(port.runAutopilotQueue).toHaveBeenCalledTimes(1)
    expect(store.queueRows[1].status).toBe('CANCELLED')
  })

  it('Given 每轮一个名额 When 到达轮次上限 Then 所有作品轮转且可继续', async () => {
    const run = vi.fn(async (request: AutopilotQueueRequest) => report(
      [item(request.items[0].projectId, 'STEP_LIMIT')], true,
    ))
    holder.port = basePort({ runAutopilotQueue: run })
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()
    await store.startAutopilotQueue(['p1', 'p2'], { maxProjects: 1 })

    expect(run.mock.calls.slice(0, 4).map(([request]) => request.items[0].projectId))
      .toEqual(['p1', 'p2', 'p1', 'p2'])
    expect(run).toHaveBeenCalledTimes(200)
    expect(store.queueControl).toBe('PAUSED')
    expect(store.queueRunning).toBe(false)
  })

  it('Given 没有选择作品 When 开始排队 Then 提示先选择而不调用后端', async () => {
    const port = basePort()
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.startAutopilotQueue([])
    expect(store.queueError).toContain('请先选择')
    expect(port.runAutopilotQueue).not.toHaveBeenCalled()
  })
})
