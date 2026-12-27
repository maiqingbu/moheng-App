/* @vitest-environment happy-dom */
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import CanonGraph from '../../src/ui/pages/CanonGraph.vue'

const harness = vi.hoisted(() => ({ store: null as any, push: vi.fn() }))

vi.mock('vue-router', () => ({
  useRouter: () => ({ push: harness.push }),
}))
vi.mock('../../src/ui/stores/projectStore', () => ({ useProjectStore: () => harness.store }))

const characters = [
  { id: 'person-kappa', name: '甲', role: '主角', status: '正式', location: '城中', note: '' },
  { id: 'person-beta', name: '乙', role: '同伴', status: '正式', location: '山中', note: '' },
  { id: 'person-omega', name: '丙', role: '师长', status: '正式', location: '山中', note: '' },
  { id: 'person-alpha', name: '丁', role: '对手', status: '正式', location: '城中', note: '' },
  { id: 'person-delta', name: '戊', role: '证人', status: '正式', location: '城中', note: '' },
]

function mountGraph(people = characters) {
  harness.store = {
    canon: {
      characters: { items: people, nextCursor: null, total: people.length },
      relations: { items: [
        { from: 'person-kappa', to: 'person-beta', label: '信任', tone: 'positive' },
        { from: 'person-omega', to: 'person-alpha', label: '对立', tone: 'negative' },
        { from: 'person-kappa', to: 'missing-person', label: '悬空关系', tone: 'neutral' },
      ], nextCursor: null, total: 3 },
      timeline: { items: [], nextCursor: null, total: 0 },
      foreshadows: { items: [], nextCursor: null, total: 0 },
      knowledge: { items: [], nextCursor: null, total: 0 },
    },
    loadCanon: vi.fn(async () => undefined),
    commandState: vi.fn(() => ({ status: 'idle', message: '' })),
    runCommand: vi.fn(async () => undefined),
    currentProjectId: 'project:fx3',
    project: { id: 'project:fx3' },
  }
  const container = document.createElement('div')
  document.body.appendChild(container)
  const app = createApp(CanonGraph)
  app.mount(container)
  return { app, container }
}

afterEach(() => { document.body.innerHTML = ''; harness.push.mockClear() })

describe('FX-3 CanonGraph data-driven rendering', () => {
  it('fx3-canon-graph-data-driven renders arbitrary characters and only valid relation lines', async () => {
    const rendered = mountGraph()
    await nextTick()

    expect(rendered.container.querySelector('aside h2')?.textContent).toBe('甲')
    expect(rendered.container.querySelectorAll('.graph-node')).toHaveLength(5)
    expect(rendered.container.querySelectorAll('.graph-stage svg line')).toHaveLength(2)
    expect([...rendered.container.querySelectorAll('.graph-node')].map(node => node.textContent).join(' ')).not.toContain('shen')

    const positions = [...rendered.container.querySelectorAll<HTMLElement>('.graph-node')]
      .map(node => `${node.style.left},${node.style.top}`)
    expect(new Set(positions).size).toBe(5)
    const [fromNode, toNode] = [...rendered.container.querySelectorAll<HTMLElement>('.graph-node')]
    const firstRelation = rendered.container.querySelector('.graph-stage svg line')!
    expect(Number(firstRelation.getAttribute('x1'))).toBeCloseTo(Number.parseFloat(fromNode.style.left) * 10)
    expect(Number(firstRelation.getAttribute('y1'))).toBeCloseTo(Number.parseFloat(fromNode.style.top) * 5.6)
    expect(Number(firstRelation.getAttribute('x2'))).toBeCloseTo(Number.parseFloat(toNode.style.left) * 10)
    expect(Number(firstRelation.getAttribute('y2'))).toBeCloseTo(Number.parseFloat(toNode.style.top) * 5.6)
    expect(rendered.container.querySelectorAll('.graph-node.primary')).toHaveLength(1)
    rendered.app.unmount()
  })

  it('fx3-canon-graph-empty shows an empty state when there are no formal characters', async () => {
    const rendered = mountGraph([])
    await nextTick()

    expect(rendered.container.textContent).toContain('暂无正式人物')
    expect(rendered.container.querySelectorAll('.graph-node')).toHaveLength(0)
    expect(rendered.container.querySelectorAll('.graph-stage svg line')).toHaveLength(0)
    rendered.app.unmount()
  })

  it('fx3-canon-graph-revision creates a real ChangeRequest before opening impact analysis', async () => {
    const rendered = mountGraph()
    await nextTick()
    const calls: Array<{ key: string; request: Record<string, any> }> = []
    harness.store.runCommand.mockImplementation(async (key: string, request: Record<string, any>) => {
      calls.push({ key, request })
      if (request.type === 'change_request_create') return { finalStatus: 'committed' }
      if (request.type === 'impact_preflight') return { finalStatus: 'committed', result: { status: 'PREFLIGHTED' } }
      return { finalStatus: 'committed' }
    })
    const openButton = [...rendered.container.querySelectorAll('button')].find(button => button.textContent?.trim() === '发起设定修订')
    openButton!.click()
    await nextTick()
    const textarea = document.querySelector<HTMLTextAreaElement>('.drawer textarea')!
    textarea.value = '玄机子并不知道沈无悔的真实姓名'
    textarea.dispatchEvent(new Event('input'))
    await nextTick()
    const submitButton = [...document.querySelectorAll<HTMLButtonElement>('.drawer button')].find(button => button.textContent?.trim() === '分析影响范围')!
    expect(submitButton.disabled).toBe(false)
    submitButton.click()
    await vi.waitFor(() => expect(harness.push).toHaveBeenCalledTimes(1))

    expect(calls.map(call => call.request.type)).toEqual(['change_request_create', 'impact_preflight'])
    const created = calls[0].request.payload
    expect(created).toMatchObject({
      changeType: 'CHANGE',
      scope: 'PROJECT',
      summary: '玄机子并不知道沈无悔的真实姓名',
      reason: '玄机子并不知道沈无悔的真实姓名',
      requestedChange: {
        description: '玄机子并不知道沈无悔的真实姓名',
        source: 'CANON_GRAPH_REVISION',
      },
    })
    expect(created.changeRequestId).toMatch(/^change:project:fx3:\d+$/)
    expect(calls[1].key).toBe('canon-revision')
    expect(calls[1].request.payload).toEqual({ changeRequestId: created.changeRequestId })
    expect(harness.push).toHaveBeenCalledWith({
      path: '/projects/project:fx3/history',
      query: { changeRequestId: created.changeRequestId },
    })
    rendered.app.unmount()
  })

  it('fx3-canon-graph-revision keeps the drawer open when the backend rejects the request', async () => {
    const rendered = mountGraph()
    await nextTick()
    harness.store.runCommand.mockResolvedValue({ finalStatus: 'failed', message: '请填写明确的修订内容' })
    const openButton = [...rendered.container.querySelectorAll('button')].find(button => button.textContent?.trim() === '发起设定修订')
    openButton!.click()
    await nextTick()
    const textarea = document.querySelector<HTMLTextAreaElement>('.drawer textarea')!
    textarea.value = '无效修订'
    textarea.dispatchEvent(new Event('input'))
    await nextTick()
    const submitButton = [...document.querySelectorAll<HTMLButtonElement>('.drawer button')].find(button => button.textContent?.trim() === '分析影响范围')!
    submitButton.click()
    await vi.waitFor(() => expect(harness.store.runCommand).toHaveBeenCalledTimes(1))
    expect(harness.push).not.toHaveBeenCalled()
    expect(document.querySelector('.drawer')).not.toBeNull()
    rendered.app.unmount()
  })

  it('fx3-canon-graph-layout is deterministic and assigns distinct coordinates', async () => {
    const { layoutCanonGraphNodes } = await vi.importActual<typeof import('../../src/ui/presentation/canonGraphLayout')>('../../src/ui/presentation/canonGraphLayout')
    const ids = ['person-epsilon', 'person-beta', 'person-alpha', 'person-gamma', 'person-delta']
    const first = layoutCanonGraphNodes(ids)
    const second = layoutCanonGraphNodes(ids)

    expect(first).toEqual(second)
    expect(new Set([...first.values()].map(point => `${point.x},${point.y}`)).size).toBe(ids.length)
  })
})
