/* @vitest-environment happy-dom */
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, reactive } from 'vue'
import VolumeWorkspace from '../../src/ui/pages/VolumeWorkspace.vue'
import { productErrorMessage } from '../../src/ui/presentation/productLanguage'

const harness = vi.hoisted(() => ({
  route: { params: { volumeId: 'volume-p105' } },
  store: null as any,
  routerPush: vi.fn(),
}))

vi.mock('vue-router', () => ({ useRoute: () => harness.route, useRouter: () => ({ push: harness.routerPush }) }))
vi.mock('../../src/ui/stores/projectStore', () => ({ useProjectStore: () => harness.store }))

function mountAtCapacity(runCommand = vi.fn(async () => ({ finalStatus: 'committed', message: 'ok' })), withPlannedChapter = false) {
  const store = reactive({
    currentProjectId: 'project-p105',
    volumeDetail: {
      volume: {
        id: 'volume-p105', number: 1, title: '雾港失物簿', status: 'READY',
        chapterStart: 1, chapterEnd: 36, committedChapters: 36, plannedChapters: 36,
        wordCount: 0, targetWords: 120000, progress: 100, goal: '完成本卷', health: 'healthy', updatedAt: '',
      },
      planVersion: 'v1', contractVersion: 'VolumeContract', stateLedgerVersion: 'v1', arcs: [],
      chapters: { items: withPlannedChapter ? [{ id: 'volume-p105-chapter-37', number: 37, title: '第37章', volumeId: 'volume-p105', status: 'planned', version: '', wordCount: 0, updatedAt: '' }] : [], nextCursor: null, total: withPlannedChapter ? 1 : 0 },
      openObligations: 0, overdueForeshadows: 0, exitEligibility: { ready: false, blockers: [] },
      nextVolumeEligibility: '', runtimeOperation: null,
    },
    planningRoute: {
      projectId: 'project-p105', projectRevision: 9, volumeId: 'volume-p105',
      volumeIntentRef: { artifactId: 'intent', version: 1, payloadHash: 'a'.repeat(64) },
      volumePlanRef: { artifactId: 'plan', version: 1, payloadHash: 'b'.repeat(64) }, routeVersion: 1,
      tasks: [], taskReality: [], planningPressure: {}, routeInvariants: [], requiredExitConditions: [],
      capacityBudget: { minChapters: 1, preferredChapters: 36, maxChapters: 36 }, goalContractRefs: [],
      sourceEvidenceRefs: [], continuityThreads: [], futureReservations: [], currentChapterPlan: null,
      horizonPreview: [], truncated: false,
    },
    volumeLifecycle: {
      volumeId: 'volume-p105', volumeDirectionRetryAvailable: false,
      planningState: { closeReadiness: 'BLOCKED', remainingChapterCapacity: 0, requiredTasksRemaining: 1, exitConditionGap: 2, stateDigest: 'digest', requiredTaskIds: [], remainingTaskIds: ['task:required:goal:book:1'], unresolvedResponsibilities: [] },
      latestClose: null, latestHandoff: null, routeReplans: [],
    },
    continuityProjection: null, continuityVolumeId: 'volume-p105', advancedMode: false,
    commandState: vi.fn(() => ({ status: 'idle', message: '' })),
    runCommand,
    loadVolumeDetail: vi.fn(async () => store.volumeDetail),
    loadPlanningRoute: vi.fn(async () => store.planningRoute),
    loadVolumeLifecycle: vi.fn(async () => store.volumeLifecycle),
    loadVolumes: vi.fn(async () => null),
    loadContinuity: vi.fn(async () => null),
    loadDecisions: vi.fn(async () => null),
  })
  harness.store = store
  const container = document.createElement('div')
  document.body.appendChild(container)
  const app = createApp(VolumeWorkspace)
  app.mount(container)
  return { app, container, store }
}

describe('P1-05 author chapter extension', () => {
  afterEach(() => { document.body.innerHTML = '' })

  it('shows the capacity-exhausted exit and sends the requested extra chapters', async () => {
    const runCommand = vi.fn(async () => ({ finalStatus: 'committed', message: 'ok' }))
    const mounted = mountAtCapacity(runCommand)
    await nextTick()
    const banner = mounted.container.querySelector('[data-volume-capacity-exhausted]')
    expect(banner?.textContent).toContain('本卷原定 36 章已经全部写完')
    expect(banner?.textContent).toContain('重新规划本卷路线')
    const replanButton = [...mounted.container.querySelectorAll('button')].find(button => button.textContent?.includes('重新规划本卷路线'))!
    replanButton.click()
    await nextTick()
    const reason = mounted.container.querySelector('textarea') as HTMLTextAreaElement
    reason.value = '原定章数写完还有任务未完成，需要再写两章收束主线和谜团'
    reason.dispatchEvent(new Event('input'))
    const extra = mounted.container.querySelector('[data-replan-additional-chapters] input') as HTMLInputElement
    extra.value = '2'
    extra.dispatchEvent(new Event('input'))
    await nextTick()
    const confirm = [...mounted.container.querySelectorAll('button')].find(button => button.textContent?.includes('确认重新规划'))!
    confirm.click()
    await Promise.resolve()
    expect(runCommand).toHaveBeenCalledWith('volume-replan', expect.objectContaining({
      type: 'volume_replan_route',
      payload: expect.objectContaining({ volumeId: 'volume-p105', additionalChapters: 2 }),
    }))
    mounted.app.unmount()
  })

  it('does not send additionalChapters when the author leaves the extra field empty', async () => {
    const runCommand = vi.fn(async () => ({ finalStatus: 'committed', message: 'ok' }))
    const mounted = mountAtCapacity(runCommand)
    await nextTick()
    const replanButton = [...mounted.container.querySelectorAll('button')].find(button => button.textContent?.includes('重新规划本卷路线'))!
    replanButton.click()
    await nextTick()
    const reason = mounted.container.querySelector('textarea') as HTMLTextAreaElement
    reason.value = '仅重新整理后面的任务安排'
    reason.dispatchEvent(new Event('input'))
    await nextTick()
    const confirm = [...mounted.container.querySelectorAll('button')].find(button => button.textContent?.includes('确认重新规划'))!
    confirm.click()
    await Promise.resolve()
    const payload = runCommand.mock.calls[0][1].payload
    expect(payload).not.toHaveProperty('additionalChapters')
    mounted.app.unmount()
  })

  it('passes the author chapter goal hint into plan compilation and clears it afterwards', async () => {
    const runCommand = vi.fn(async () => ({ finalStatus: 'committed', message: 'ok' }))
    const mounted = mountAtCapacity(runCommand, true)
    await nextTick()
    const hint = mounted.container.querySelector('[data-chapter-goal-hint]') as HTMLInputElement
    expect(hint).not.toBeNull()
    hint.value = '这一章在全体大会上公开证据，让王主管被停职、许棠恢复名誉'
    hint.dispatchEvent(new Event('input'))
    await nextTick()
    const compile = mounted.container.querySelector('[data-action="compile"]') as HTMLButtonElement
    expect(compile).not.toBeNull()
    compile.click()
    await new Promise(resolve => setTimeout(resolve, 0))
    expect(runCommand).toHaveBeenCalledWith('chapter-plan-compile', expect.objectContaining({
      type: 'planning_compile_chapter_plan',
      payload: expect.objectContaining({ chapterId: 'volume-p105-chapter-37', chapterGoalHint: '这一章在全体大会上公开证据，让王主管被停职、许棠恢复名誉' }),
    }))
    expect(hint.value).toBe('')
    mounted.app.unmount()
  })

  it('falls back to the default goal hint when the author leaves it empty', async () => {
    const runCommand = vi.fn(async () => ({ finalStatus: 'committed', message: 'ok' }))
    const mounted = mountAtCapacity(runCommand, true)
    await nextTick()
    const compile = mounted.container.querySelector('[data-action="compile"]') as HTMLButtonElement
    compile.click()
    await new Promise(resolve => setTimeout(resolve, 0))
    const payload = runCommand.mock.calls[0][1].payload
    expect(payload.chapterGoalHint).toBe('推进当前卷任务，并让真实选择产生可核对后果。')
    mounted.app.unmount()
  })

  it('turns range exhaustion into author guidance instead of a generic failure', async () => {
    expect(productErrorMessage('VOLUME_CHAPTER_RANGE_EXHAUSTED')).toContain('增加本卷章数')
    expect(productErrorMessage('VOLUME_EXTEND_RANGE_CONFLICT')).toContain('重叠')
    const runCommand = vi.fn(async () => { throw new Error('VOLUME_CHAPTER_RANGE_EXHAUSTED') })
    const mounted = mountAtCapacity(runCommand)
    await nextTick()
    const prepare = mounted.container.querySelector('[data-action="prepare"]') as HTMLButtonElement
    prepare.click()
    await new Promise(resolve => setTimeout(resolve, 0))
    await nextTick()
    expect(mounted.container.textContent).toContain('本卷原定章节已经全部写完')
    expect(mounted.container.textContent).not.toContain('操作结果尚待核对')
    mounted.app.unmount()
  })
})
