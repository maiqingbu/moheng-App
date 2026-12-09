/* @vitest-environment happy-dom */
import { createApp, nextTick, reactive } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'
import { expect, it, vi } from 'vitest'
import AppShell from '../../src/ui/components/AppShell.vue'
import SettingsPage from '../../src/ui/pages/SettingsPage.vue'
import { presentAssistantSession } from '../../src/ui/presentation/assistantPresentation'

const mock = vi.hoisted(() => ({ project: {} as any, library: {} as any }))
vi.mock('../../src/ui/stores/projectStore', () => ({
  useProjectStore: () => mock.project,
}))
vi.mock('../../src/ui/stores/projectLibraryStore', () => ({
  useProjectLibraryStore: () => mock.library,
}))

async function mount(component: any, path: string) {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/projects/:id', component: {}, name: 'project-overview', meta: { scope: 'project' } },
      { path: '/projects/:id/:tab', component: {}, meta: { scope: 'project' } },
      { path: '/settings', component: {}, name: 'settings', meta: { scope: 'library' } },
    ],
  })
  await router.push(path)
  const root = document.createElement('div')
  document.body.append(root)
  const app = createApp(component).use(router)
  app.mount(root)
  await nextTick()
  return { router, root, dispose: () => { app.unmount(); root.remove() } }
}

it('switching works clears the previous work’s assistant answer', async () => {
  mock.library = {}
  mock.project = reactive({
    currentProjectId: 'a',
    writeLocked: false,
    project: { title: '作品甲', phase: 'WRITING' },
    commandState: () => ({ status: 'idle' }),
    supportSession: async () => ({
      finding: { supportStatus: 'SUPPORTED', claim: '作品甲专属事实' },
      answer: { planner: 'MODEL', sentences: [] },
    }),
  })
  const view = await mount(AppShell, '/projects/a')
  try {
    const input = view.root.querySelector('textarea')!
    input.value = '主人公是谁？'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await nextTick()
    const send = [...view.root.querySelectorAll('button')].find(button => button.textContent?.trim() === '发送')!
    send.click()
    await new Promise(resolve => setTimeout(resolve, 0))
    expect(view.root.textContent).toContain('作品甲专属事实')
    mock.project.currentProjectId = 'b'
    mock.project.project = { title: '作品乙', phase: 'WRITING' }
    await view.router.push('/projects/b')
    await nextTick()
    expect(view.root.textContent).toContain('当前作品：作品乙')
    expect(view.root.textContent).not.toContain('作品甲专属事实')
  } finally { view.dispose() }
})

it('changing preset does not reuse an unsaved key from the previous endpoint', async () => {
  const listProviderModels = vi.fn(async () => ({ models: [] }))
  mock.library = reactive({
    commandState: () => ({ status: 'idle' }),
    loadGlobalSettings: async () => {},
    globalSettings: {
      endpoint: 'https://dashscope.aliyuncs.com/compatible-mode/v1',
      providerId: 'openai-compatible',
      model: 'fixture-model',
    },
    listProviderModels,
  })
  const view = await mount(SettingsPage, '/settings')
  try {
    const select = view.root.querySelector<HTMLSelectElement>('[data-provider-preset] select')!
    expect(select.value).toEqual('bailian')
    const key = view.root.querySelector<HTMLInputElement>('input[type=password]')!
    key.value = 'fixture-only'
    key.dispatchEvent(new Event('input', { bubbles: true }))
    await nextTick()
    select.value = 'deepseek'
    select.dispatchEvent(new Event('change', { bubbles: true }))
    await nextTick()
    expect(listProviderModels).toHaveBeenCalledTimes(1)
    const request = listProviderModels.mock.calls[0][0] as any
    expect(request.endpoint).toBe('https://api.deepseek.com/v1')
    expect(request.providerId).toBe('openai-compatible')
    expect(request).not.toHaveProperty('apiKey')
  } finally { view.dispose() }
})

it('the rendered sources include the fourth referenced record only', () => {
  const value = presentAssistantSession({
    finding: { supportStatus: 'SUPPORTED', claim: '第四项是答案。' },
    answer: { planner: 'MODEL', sentences: [{ text: '第四项是答案。', sources: ['fact:4'], inferred: false }] },
    evidenceLedger: [{ callId: 'call:1' }],
    calls: [{
      callId: 'call:1', capabilityId: 'query_canon',
      result: ['甲', '乙', '丙', '引用的第四项'].map((detail, index) => ({ id: 'fact:' + (index + 1), detail })),
    }],
  } as any)
  expect(value.evidence.map(record => record.detail)).toEqual(['引用的第四项'])
})
