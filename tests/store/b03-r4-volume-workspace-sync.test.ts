/* @vitest-environment happy-dom */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, reactive } from 'vue'
import VolumeWorkspace from '../../src/ui/pages/VolumeWorkspace.vue'

const harness = vi.hoisted(() => ({
  route: { params: { volumeId: 'volume-r4' } },
  store: null as any,
}))

vi.mock('vue-router', () => ({
  useRoute: () => harness.route,
  useRouter: () => ({ push: vi.fn() }),
}))

vi.mock('../../src/ui/stores/projectStore', () => ({
  useProjectStore: () => harness.store,
}))

const settle = async () => {
  await Promise.resolve()
  await Promise.resolve()
  await Promise.resolve()
}

const projection = (operation: Record<string, unknown>) => ({
  volume: {
    id: 'volume-r4', number: 1, title: 'R4 测试卷', status: 'PLANNING',
    chapterStart: 1, chapterEnd: 12, committedChapters: 0, plannedChapters: 12,
    wordCount: 0, targetWords: 12000, progress: 0, goal: '验证导航态同步',
    health: 'healthy', updatedAt: '',
  },
  planVersion: '未生成', contractVersion: 'VolumeContract', stateLedgerVersion: '未生成',
  arcs: [], chapters: { items: [], nextCursor: null, total: 0 }, openObligations: 0,
  overdueForeshadows: 0, exitEligibility: { ready: false, blockers: [] },
  nextVolumeEligibility: '', runtimeOperation: operation,
})

const operation = (overrides: Record<string, unknown> = {}) => ({
  jobId: 'job:b03:r4', kind: 'B03::VOLUME_PLAN', phase: 'BUILD_TASK_ROUTE',
  status: 'RUNNING', active: true,
  steps: [{ id: 'phase', label: 'BUILD_TASK_ROUTE', status: 'active' }],
  ...overrides,
})

const mountWorkspace = (frames: Array<Record<string, unknown>>, options: { deferInitial?: boolean, routeError?: string } = {}) => {
  const queried: Array<Record<string, unknown>> = []
  let pollIndex = 1
  let releaseInitial: ((value: Record<string, unknown>) => void) | undefined
  const store = reactive({
    currentProjectId: 'project-r4',
    volumeDetail: null as any,
    planningRoute: null,
    continuityProjection: null,
    continuityVolumeId: 'volume-r4',
    volumeLifecycle: null,
    advancedMode: false,
    commandState: vi.fn(() => ({ status: 'idle', message: '' })),
    runCommand: vi.fn(),
    loadPlanningRoute: vi.fn(async () => null),
    loadContinuity: vi.fn(async () => null),
    loadVolumeLifecycle: vi.fn(async () => {
      if (options.routeError) throw new Error(options.routeError)
      return null
    }),
    loadVolumeDetail: vi.fn(async (_volumeId: string, force = false) => {
      if (!force && options.deferInitial) {
        return await new Promise<Record<string, unknown>>(resolve => { releaseInitial = resolve })
      }
      const next = frames[force ? Math.min(pollIndex++, frames.length - 1) : 0]
      queried.push(next)
      store.volumeDetail = next
      return next
    }),
  })
  harness.store = store
  const container = document.createElement('div')
  document.body.appendChild(container)
  const app = createApp(VolumeWorkspace)
  app.mount(container)
  return { app, container, store, queried, releaseInitial: (value: Record<string, unknown>) => releaseInitial?.(value) }
}

const advancePoll = async () => {
  await vi.advanceTimersByTimeAsync(750)
  await settle()
}

describe('B03-R4 VolumeWorkspace runtime synchronization', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('directs the author to volume planning when the formal route is missing', async () => {
    const mounted = mountWorkspace([projection(operation({ active: false }))], {
      routeError: 'project command: VOLUME_INTENT_NOT_FOUND',
    })
    await settle()
    expect(mounted.container.textContent).toContain('去分卷页建立卷目标')
    expect(mounted.container.querySelector('[data-next-chapter-actions]')).toBeNull()
    mounted.app.unmount()
  })

  it.each([
    ['Intent', 'B03::VOLUME_INTENT'],
    ['Plan', 'B03::VOLUME_PLAN'],
  ])('starts a read-only poller when entering during active %s', async (_label, kind) => {
    const mounted = mountWorkspace([
      projection(operation({ kind, phase: kind === 'B03::VOLUME_INTENT' ? 'BUILD_VOLUME_GOAL' : 'BUILD_TASK_ROUTE' })),
      projection(operation({ kind, phase: kind === 'B03::VOLUME_INTENT' ? 'VALIDATE_VOLUME_GOAL' : 'VALIDATE_DEPENDENCIES' })),
      projection(operation({ kind, status: 'COMPLETED', phase: 'COMPLETED', active: false, steps: [] })),
    ])
    await settle()

    expect(mounted.store.loadVolumeDetail).toHaveBeenCalledWith('volume-r4')
    expect(mounted.store.loadVolumeDetail).toHaveBeenCalledWith('volume-r4', true)
    expect(vi.getTimerCount()).toBeGreaterThan(0)
    expect(mounted.store.runCommand).not.toHaveBeenCalled()
    mounted.app.unmount()
  })

  it('observes every backend phase after navigation without restarting the mutation', async () => {
    const phases = ['BUILD_TASK_ROUTE', 'VALIDATE_DEPENDENCIES', 'CALCULATE_CAPACITY', 'VALIDATE_ROUTE', 'COMMIT_VOLUME_PLAN', 'COMPLETED']
    const mounted = mountWorkspace(phases.map((phase, index) => projection(operation({
      phase,
      status: phase === 'COMPLETED' ? 'COMPLETED' : 'RUNNING',
      active: phase !== 'COMPLETED',
      steps: [{ id: phase, label: phase, status: phase === 'COMPLETED' ? 'done' : 'active' }],
    }))))
    await settle()

    expect(mounted.queried.map(item => (item.runtimeOperation as Record<string, unknown>).phase)).toContain('BUILD_TASK_ROUTE')
    for (const phase of phases.slice(2)) {
      await advancePoll()
      expect(mounted.store.volumeDetail.runtimeOperation.phase).toBe(phase)
      expect(mounted.container.textContent).toContain(phase)
    }
    expect(mounted.queried.map(item => (item.runtimeOperation as Record<string, unknown>).phase)).toEqual(phases)
    expect(mounted.store.runCommand).not.toHaveBeenCalled()
    expect(vi.getTimerCount()).toBe(0)
    const queryCount = mounted.store.loadVolumeDetail.mock.calls.length
    await advancePoll()
    expect(mounted.store.loadVolumeDetail).toHaveBeenCalledTimes(queryCount)
    mounted.app.unmount()
  })

  it('stops polling and removes the active animation after COMPLETED', async () => {
    const mounted = mountWorkspace([
      projection(operation()),
      projection(operation({ phase: 'COMPLETED', status: 'COMPLETED', active: false, steps: [{ id: 'done', label: '完成', status: 'done' }] })),
    ])
    await settle()
    await advancePoll()

    expect(mounted.container.querySelectorAll('.timeline-item.active')).toHaveLength(0)
    expect(mounted.container.querySelectorAll('.timeline-item.done')).toHaveLength(1)
    expect(vi.getTimerCount()).toBe(0)
    mounted.app.unmount()
  })

  it('renders FAILED with no active item and stops polling', async () => {
    const mounted = mountWorkspace([
      projection(operation()),
      projection(operation({ phase: 'VALIDATE_ROUTE', status: 'FAILED', active: false, steps: [
        { id: 'failed', label: '路线校验失败', status: 'failed' },
      ] })),
    ])
    await settle()
    await advancePoll()

    expect(mounted.container.querySelectorAll('.timeline-item.failed')).toHaveLength(1)
    expect(mounted.container.querySelectorAll('.timeline-item.active')).toHaveLength(0)
    expect(vi.getTimerCount()).toBe(0)
    mounted.app.unmount()
  })

  it('cleans up the workspace poller on unmount without an interval leak', async () => {
    const mounted = mountWorkspace([
      projection(operation()),
      projection(operation({ phase: 'VALIDATE_DEPENDENCIES' })),
    ])
    await settle()
    expect(vi.getTimerCount()).toBe(1)
    const queryCount = mounted.store.loadVolumeDetail.mock.calls.length

    mounted.app.unmount()
    expect(vi.getTimerCount()).toBe(0)
    await advancePoll()
    expect(mounted.store.loadVolumeDetail).toHaveBeenCalledTimes(queryCount)
  })

  it('does not start a poller when the initial query resolves after unmount', async () => {
    const mounted = mountWorkspace([projection(operation())], { deferInitial: true })
    await settle()
    expect(mounted.store.loadVolumeDetail).toHaveBeenCalledWith('volume-r4')

    mounted.app.unmount()
    mounted.releaseInitial(projection(operation()))
    await settle()

    expect(mounted.store.loadVolumeDetail).toHaveBeenCalledTimes(1)
    expect(vi.getTimerCount()).toBe(0)
  })
})
