/* @vitest-environment happy-dom */
import { expect, it, vi } from 'vitest'
import { createApp, nextTick, reactive } from 'vue'

const harness = vi.hoisted(() => ({ store: null as unknown, push: vi.fn() }))
vi.mock('vue-router', () => ({
  useRoute: () => ({ params: { id: 'pitch-test' }, query: {} }),
  useRouter: () => ({ replace: vi.fn(), push: harness.push }),
}))
vi.mock('../../src/ui/stores/projectStore', () => ({ useProjectStore: () => harness.store }))

it('should require a current candidate after story directions are regenerated', async () => {
  const loaded = reactive({
    currentProjectId: 'pitch-test',
    project: { id: 'pitch-test' },
    directions: { pitches: [{ id: 'pitch:one', name: '第一代候选' }], strategy: {} },
    commandState: () => ({ status: 'idle', message: '' }),
    loadDirections: vi.fn(),
    runCommand: vi.fn(async (_key: string, request: { type: string }) => {
      if (request.type === 'pitch_regenerate') {
        loaded.directions.pitches = [{ id: 'pitch:two', name: '第二代候选' }]
      }
      return { finalStatus: 'committed' }
    }),
  })
  harness.store = loaded
  const { default: PitchReview } = await import('../../src/ui/pages/PitchReview.vue')
  const root = document.createElement('div')
  const app = createApp(PitchReview)
  document.body.appendChild(root)
  const button = (name: string) => {
    const match = [...root.querySelectorAll('button')].find(item => item.textContent?.trim() === name)
    if (!match) throw new Error(`缺少按钮 ${name}`)
    return match
  }
  try {
    app.mount(root)
    await nextTick()
    button('选择这个方向').click()
    await nextTick()
    expect(button('确认故事方向').getAttribute('aria-disabled')).toBe('false')
    button('重新推荐').click()
    await nextTick()
    await nextTick()
    expect(root.textContent).toContain('当前选择：尚未选择')
    expect(button('确认故事方向').getAttribute('aria-disabled')).toBe('true')
    button('确认故事方向').click()
    expect(loaded.runCommand.mock.calls.flatMap(([, request]) => request.type)).toEqual(['pitch_regenerate'])
  } finally {
    app.unmount()
    root.remove()
  }
})

it('navigates to story setup only after pitch_select commits', async () => {
  harness.push.mockClear()
  const loaded = reactive({
    currentProjectId: 'pitch-test',
    project: { id: 'pitch-test' },
    directions: { pitches: [{ id: 'pitch:one', name: '第一代候选' }], strategy: {} },
    commandState: () => ({ status: 'idle', message: '' }),
    loadDirections: vi.fn(),
    runCommand: vi.fn(async (_key: string, request: { type: string }) => {
      if (request.type === 'pitch_select') return { finalStatus: 'blocked', message: '候选已过期' }
      return { finalStatus: 'committed' }
    }),
  })
  harness.store = loaded
  const { default: PitchReview } = await import('../../src/ui/pages/PitchReview.vue')
  const root = document.createElement('div')
  const app = createApp(PitchReview)
  document.body.appendChild(root)
  const button = (name: string) => {
    const match = [...root.querySelectorAll('button')].find(item => item.textContent?.trim() === name)
    if (!match) throw new Error(`缺少按钮 ${name}`)
    return match
  }
  try {
    app.mount(root)
    await nextTick()
    button('选择这个方向').click()
    await nextTick()
    button('确认故事方向').click()
    await vi.waitFor(() => expect(loaded.runCommand).toHaveBeenCalledTimes(1))
    expect(harness.push).not.toHaveBeenCalled()

    loaded.runCommand.mockImplementation(async () => ({ finalStatus: 'committed' }))
    button('确认故事方向').click()
    await vi.waitFor(() => expect(harness.push).toHaveBeenCalledTimes(1))
    expect(harness.push).toHaveBeenCalledWith('/projects/pitch-test/setup')
  } finally {
    app.unmount()
    root.remove()
  }
})
