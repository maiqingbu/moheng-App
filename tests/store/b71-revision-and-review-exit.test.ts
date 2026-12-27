/* @vitest-environment happy-dom */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { CommandRequest } from '../../src/application/contracts'
import { homeNextStep } from '../../src/ui/presentation/homeNextStep'
import { blockReasonLabels } from '../../src/ui/presentation/projectLabels'

const holder = vi.hoisted(() => ({ port: null as any }))
vi.mock('../../src/app/providers/runtimePort', () => ({ getFrontendPort: () => holder.port }))

beforeEach(() => { setActivePinia(createPinia()); vi.resetModules() })

/** A port whose overview revisions advance per read, refusing `failures` writes. */
function port(revisions: number[], failures: number) {
  let overviewReads = 0
  let writes = 0
  return {
    queryProjectOverview: vi.fn(async () => ({
      project: { id: 'p', revision: revisions[Math.min(overviewReads++, revisions.length - 1)] },
      recentChapters: [],
    })),
    queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
    executeCommand: vi.fn(async (request: CommandRequest) => {
      writes += 1
      if (writes <= failures) throw new Error('project command: REVISION_CONFLICT')
      return { commandId: request.commandId, projectId: 'p', finalStatus: 'committed', receiptId: 'r', message: '', acceptedAt: '' }
    }),
  }
}

const adjust = { type: 'thread_responsibility_adjust', expectedRevision: 1, payload: { action: 'DELETE' } }

describe('批次 71 版本冲突自愈', () => {
  it('Given 作品在本页读取后发生变化 When 写入被拒为版本冲突 Then 重新读取修订号并自动重发一次', async () => {
    holder.port = port([1, 2], 1)
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')

    const receipt = await store.runCommand('adjust', adjust)

    expect(receipt.finalStatus).toBe('committed')
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(2)
    expect(holder.port.executeCommand.mock.calls.map(([request]: [CommandRequest]) => request.expectedRevision))
      .toEqual([1, 2])
    expect(store.commandState('adjust').status).toBe('committed')
    expect(store.project?.revision).toBe(2)
  })

  it('Given 重新读取后仍然冲突 When 再次被拒 Then 只重发一次并把原因交给作者', async () => {
    holder.port = port([1, 2, 3], 2)
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')

    await expect(store.runCommand('adjust', adjust)).rejects.toThrow('REVISION_CONFLICT')
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(2)
    expect(store.commandState('adjust').status).toBe('failed')
  })
})

describe('批次 71 叙事审查阻断有作者出口', () => {
  it('Given 这一章被扣下 When 首页给出下一步 Then 写明原因而不是“undefined”', () => {
    const step = homeNextStep({ runState: 'BLOCKED', phase: 'OPENING_PRODUCTION', blockReason: 'NARRATIVE_REVIEW_REQUIRED' }, 0, 2)
    expect(step.note).toContain(blockReasonLabels.NARRATIVE_REVIEW_REQUIRED)
    expect(step.note).not.toContain('undefined')
  })
})
