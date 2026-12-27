/* @vitest-environment happy-dom */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import type { CommandRequest, DecisionItem } from '../../src/application/contracts'
import DecisionInbox from '../../src/ui/pages/DecisionInbox.vue'
import { productErrorMessage } from '../../src/ui/presentation/productLanguage'

const holder = vi.hoisted(() => ({ port: null as any }))
vi.mock('../../src/app/providers/runtimePort', () => ({ getFrontendPort: () => holder.port }))

function page(items: DecisionItem[]) {
  return { items, total: items.length, nextCursor: null }
}

function revisionDecision(overrides: Partial<DecisionItem> = {}): DecisionItem {
  return {
    id: 'decision-v2',
    decisionType: 'CHAPTER_REVISION_FACT_REVIEW',
    title: '修订第 5 章后的事实变化',
    summary: '修订稿把“林舟知道钥匙在钟楼”写成了事实。',
    category: '剧情事实',
    priority: 'normal',
    status: 'pending',
    createdAt: '2026-12-21T08:00:00.000Z',
    allowedActions: ['CONFIRM', 'DISCARD'] as unknown as DecisionItem['allowedActions'],
    ...overrides,
  }
}

function portWithQueries(queryDecisions: any, executeCommand?: any) {
  return {
    queryProjectOverview: vi.fn(async () => ({ project: { id: 'p', revision: 3 }, recentChapters: [] })),
    queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
    queryDecisions,
    executeCommand: executeCommand ?? vi.fn(),
  }
}

async function mountInbox() {
  const { useProjectStore } = await import('../../src/ui/stores/projectStore')
  const store = useProjectStore()
  await store.openProject('p')
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:pathMatch(.*)*', component: { template: '<div />' } }],
  })
  await router.push('/projects/p/decisions')
  await router.isReady()
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(DecisionInbox)
  app.use(pinia)
  app.use(router)
  app.mount(host)
  await nextTick()
  return { host, app, router }
}

const flush = async () => {
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}

let pinia = createPinia()
beforeEach(() => {
  pinia = createPinia()
  setActivePinia(pinia)
  vi.resetModules()
  document.body.innerHTML = ''
})

describe('WRITE-01 旧修订决定的作者处理', () => {
  it('Given 后端错误码 B08_REVISION_DECISION_STALE When 转成作者提示 Then 只显示中文说明且不泄露错误码', () => {
    const message = productErrorMessage('project command: B08_REVISION_DECISION_STALE')
    expect(message).toContain('旧稿')
    expect(message).toContain('当前稿')
    expect(message).not.toContain('B08_REVISION_DECISION_STALE')
    expect(message).not.toContain('project command')
  })

  it('Given 已处理列表中的旧稿决定 When 打开 Then 历史内容可读、没有确认或放弃动作，并可回当前稿或查看最新待决定', async () => {
    const stale = revisionDecision({
      status: 'resolved',
      chapterId: 'chapter-5',
      supersededByRevision: true,
    })
    const queryDecisions = vi.fn(async (request: { status?: string }) =>
      request.status === 'resolved' || request.status === 'all' ? page([stale]) : page([]))
    holder.port = portWithQueries(queryDecisions)
    const { host, app } = await mountInbox()

    const resolvedTab = [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === '已处理')
    resolvedTab!.click()
    await vi.waitFor(() => expect(host.textContent).toContain('修订第 5 章后的事实变化'))

    expect(host.textContent).toContain('修订稿把“林舟知道钥匙在钟楼”写成了事实。')
    expect(host.textContent).toContain('旧稿')
    expect(host.textContent).toContain('回当前稿对照')
    expect(host.textContent).toContain('查看最新待决定')
    const confirmButton = [...host.querySelectorAll('button')].find(button => button.textContent?.includes('确认写入事实'))
    const discardButton = [...host.querySelectorAll('button')].find(button => button.textContent?.includes('保持原样'))
    expect(confirmButton).toBeUndefined()
    expect(discardButton).toBeUndefined()
    const readerLink = [...host.querySelectorAll('a')].find(link => link.textContent?.includes('回当前稿对照'))
    expect(readerLink?.getAttribute('href')).toBe('/projects/p/read?chapterId=chapter-5')

    const latestButton = [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === '查看最新待决定')
    latestButton!.click()
    await vi.waitFor(() => expect(queryDecisions).toHaveBeenCalledWith(expect.objectContaining({ status: 'pending' })))
    app.unmount()
  })

  it('Given 旧窗口仍显示可确认的修订决定 When 点击确认后被后端拒绝为过期 Then 提示旧稿、刷新决定并给出回当前稿入口', async () => {
    const oldWindowDecision = revisionDecision({ chapterId: 'chapter-5' })
    const refreshedDecision = revisionDecision({
      chapterId: 'chapter-5',
      supersededByRevision: true,
      status: 'resolved',
    })
    let calls = 0
    const queryDecisions = vi.fn(async () => {
      calls += 1
      return calls === 1 ? page([oldWindowDecision]) : page([refreshedDecision])
    })
    const executeCommand = vi.fn(async (_request: CommandRequest) => {
      throw new Error('project command: B08_REVISION_DECISION_STALE')
    })
    holder.port = portWithQueries(queryDecisions, executeCommand)
    const { host, app } = await mountInbox()

    await vi.waitFor(() => expect(host.textContent).toContain('确认写入事实'))
    const confirmButton = [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === '确认写入事实')
    confirmButton!.click()
    await vi.waitFor(() => expect(queryDecisions.mock.calls.length).toBeGreaterThanOrEqual(2))
    await flush()

    expect(executeCommand.mock.calls[0][0]).toMatchObject({
      type: 'chapter_revision_confirm',
      payload: { decisionId: 'decision-v2', choice: 'CONFIRM' },
    })
    expect(host.textContent).toContain('旧稿')
    expect(host.textContent).toContain('已刷新')
    expect(host.textContent).not.toContain('B08_REVISION_DECISION_STALE')
    const confirmButtons = [...host.querySelectorAll('button')].filter(button => button.textContent?.includes('确认写入事实'))
    expect(confirmButtons).toHaveLength(0)
    const readerLink = [...host.querySelectorAll('a')].find(link => link.textContent?.includes('回当前稿对照'))
    expect(readerLink?.getAttribute('href')).toBe('/projects/p/read?chapterId=chapter-5')
    app.unmount()
  })
})
