import { beforeEach, describe, expect, it, vi } from 'vitest'
import fs from 'node:fs'
import { createPinia, setActivePinia } from 'pinia'
import type { CommandRequest } from '../../src/application/contracts'
const holder = vi.hoisted(() => ({ port: null as any }))
vi.mock('../../src/app/providers/runtimePort', () => ({ getFrontendPort: () => holder.port }))
beforeEach(() => { setActivePinia(createPinia()); vi.resetModules() })

it('does not save an assistant repair proposal after switching projects', async () => {
  let resolvePlan!: (value: unknown) => void
  holder.port = {
    queryProjectOverview: vi.fn(async ({ projectId }) => ({ project: { id: projectId, revision: 1 }, recentChapters: [] })),
    queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
    queryAssistantRepairPlan: vi.fn(() => new Promise(resolve => { resolvePlan = resolve })),
    executeCommand: vi.fn(async (request: CommandRequest) => ({
      commandId: request.commandId, projectId: request.projectId, finalStatus: 'committed',
      result: { repairPlan: { action: 'EXECUTABLE' } },
    })),
  }
  const { useProjectStore } = await import('../../src/ui/stores/projectStore')
  const store = useProjectStore()
  await store.openProject('old')
  const pending = store.prepareAssistantRepair('重建搜索')
  await store.openProject('new')
  resolvePlan({ action: 'EXECUTABLE', projectId: 'old', basedOnProjectRevision: 1,
    proposedOperations: [{ operation: 'rebuild_fts' }], findingRefs: ['old-finding'] })
  await expect(pending).rejects.toThrow('作品已切换')
  expect(holder.port.executeCommand).not.toHaveBeenCalled()
  expect(store.commandState('assistant-plan').status).toBe('idle')
})

describe('R2 正式回执后的查询失败', () => {
  it('Given 已提交回执 When 重新查询失败 Then 保留回执并标记结果待确认，不能重复发送命令', async () => {
    holder.port = {
      queryProjectOverview: vi.fn(async () => ({ project: { id: 'p', revision: 1 }, recentChapters: [] })),
      queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
      queryProductionCenter: vi.fn(async () => ({ signing: { status: 'NOT_STARTED' } })),
      executeCommand: vi.fn(async (request: CommandRequest) => ({ commandId: request.commandId, projectId: 'p', finalStatus: 'committed', receiptId: 'r', message: '', acceptedAt: '' })),
    }
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.loadProduction()
    holder.port.queryProductionCenter.mockRejectedValue(new Error('read unavailable'))
    await expect(store.runCommand('produce', { type: 'production_start', payload: { chapterId: 'c' } })).resolves.toMatchObject({ receiptId: 'r' })
    expect(store.commandState('produce')).toMatchObject({ status: 'committed', confirmation: 'pending' })
    expect(store.commandState('produce').message).toContain('结果待确认')
    await expect(store.runCommand('produce', { type: 'production_start', payload: { chapterId: 'c' } })).rejects.toThrow('COMMAND_RESULT_UNCONFIRMED')
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)
    holder.port.queryProductionCenter.mockResolvedValue({ signing: { status: 'NOT_STARTED' } })
    await store.confirmCommandResult('produce')
    expect(store.commandState('produce')).toMatchObject({ status: 'committed', confirmation: 'confirmed' })
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)
  })

  it('Given production_start transport timeout When rereading by the original key Then no new write is submitted', async () => {
    const commandReceipt = {
      commandId: 'production-command-1',
      projectId: 'p',
      idempotencyKey: 'production-key-1',
      finalStatus: 'committed' as const,
      receiptId: 'receipt:production:1',
      message: '章节已正式提交。',
      acceptedAt: '2026-10-06T00:00:00Z',
    }
    holder.port = {
      queryProjectOverview: vi.fn(async () => ({ project: { id: 'p', revision: 1 }, recentChapters: [] })),
      queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
      queryProductionCenter: vi.fn(async () => ({ signing: { status: 'NOT_STARTED' } })),
      queryCommandReceipt: vi.fn()
        .mockResolvedValueOnce(null)
        .mockResolvedValueOnce(commandReceipt),
      executeCommand: vi.fn(async () => { throw new Error('transport timeout') }),
    }
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    await store.loadProduction()
    const request: CommandRequest = {
      type: 'production_start',
      projectId: 'p',
      commandId: 'production-command-1',
      idempotencyKey: 'production-key-1',
      payload: { chapterId: 'chapter:1' },
    }

    await expect(store.runCommand('production-start', request)).rejects.toThrow('transport timeout')
    expect(store.commandState('production-start')).toMatchObject({ status: 'processing', confirmation: 'pending' })
    await expect(store.runCommand('production-start', request)).rejects.toThrow('COMMAND_RESULT_UNCONFIRMED')
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)

    await store.confirmCommandResult('production-start')
    expect(store.commandState('production-start')).toMatchObject({ status: 'processing', confirmation: 'pending' })
    await store.confirmCommandResult('production-start')
    expect(store.commandState('production-start')).toMatchObject({ status: 'committed', confirmation: 'confirmed', receiptId: 'receipt:production:1' })
    expect(holder.port.queryCommandReceipt).toHaveBeenNthCalledWith(1, { projectId: 'p', idempotencyKey: 'production-key-1' })
    expect(holder.port.queryCommandReceipt).toHaveBeenNthCalledWith(2, { projectId: 'p', idempotencyKey: 'production-key-1' })
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)
  })

  it('Given a formal worker error When the write may already have committed Then confirm only by the original receipt key', async () => {
    const commandReceipt = {
      commandId: 'plan-command-1',
      projectId: 'p',
      idempotencyKey: 'plan-key-1',
      finalStatus: 'committed' as const,
      receiptId: 'receipt:plan:1',
      message: '计划已提交。',
      acceptedAt: '2026-10-07T00:00:00Z',
    }
    holder.port = {
      queryProjectOverview: vi.fn(async () => ({ project: { id: 'p', revision: 1 }, recentChapters: [] })),
      queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
      queryCommandReceipt: vi.fn()
        .mockResolvedValueOnce(null)
        .mockResolvedValueOnce(commandReceipt),
      executeCommand: vi.fn(async () => { throw new Error('EXECUTE_COMMAND_WORKER_FAILED') }),
    }
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    const request: CommandRequest = {
      type: 'planning_compile_chapter_plan',
      projectId: 'p',
      commandId: 'plan-command-1',
      idempotencyKey: 'plan-key-1',
      payload: { chapterId: 'chapter:1' },
    }

    await expect(store.runCommand('plan-compile', request)).rejects.toThrow('EXECUTE_COMMAND_WORKER_FAILED')
    expect(store.commandState('plan-compile')).toMatchObject({ status: 'processing', confirmation: 'pending' })
    await expect(store.runCommand('plan-compile', request)).rejects.toThrow('COMMAND_RESULT_UNCONFIRMED')
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)

    await store.confirmCommandResult('plan-compile')
    expect(store.commandState('plan-compile')).toMatchObject({ status: 'processing', confirmation: 'pending' })
    await store.confirmCommandResult('plan-compile')
    expect(store.commandState('plan-compile')).toMatchObject({ status: 'committed', confirmation: 'confirmed', receiptId: 'receipt:plan:1' })
    expect(holder.port.queryCommandReceipt).toHaveBeenNthCalledWith(1, { projectId: 'p', idempotencyKey: 'plan-key-1' })
    expect(holder.port.queryCommandReceipt).toHaveBeenNthCalledWith(2, { projectId: 'p', idempotencyKey: 'plan-key-1' })
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)
  })

  it('Given retcon_apply transport loss When rereading Then it never resubmits the historical fact write', async () => {
    const request: CommandRequest = {
      type: 'retcon_apply',
      projectId: 'p',
      commandId: 'retcon-command-1',
      idempotencyKey: 'retcon-key-1',
      payload: { changeRequestId: 'change:1', retconPlanId: 'retcon:1', planDigest: 'digest:1' },
    }
    holder.port = {
      queryProjectOverview: vi.fn(async () => ({ project: { id: 'p', revision: 1 }, recentChapters: [] })),
      queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
      queryCommandReceipt: vi.fn(async () => null),
      executeCommand: vi.fn(async () => { throw new Error('transport response lost') }),
    }
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')

    await expect(store.runCommand('history-retcon-apply', request)).rejects.toThrow('transport response lost')
    expect(store.commandState('history-retcon-apply')).toMatchObject({ status: 'processing', confirmation: 'pending' })
    await expect(store.runCommand('history-retcon-apply', request)).rejects.toThrow('COMMAND_RESULT_UNCONFIRMED')
    await store.confirmCommandResult('history-retcon-apply')
    expect(holder.port.queryCommandReceipt).toHaveBeenCalledWith({ projectId: 'p', idempotencyKey: 'retcon-key-1' })
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)
  })

  it('does not render the production submit action while its outcome is pending', () => {
    const page = fs.readFileSync(new URL('../../src/ui/pages/ProductionCenter.vue', import.meta.url), 'utf8')
    // A revision that stopped has its own resume action; both submit actions
    // stay hidden while the previous outcome is still being confirmed.
    expect(page).toMatch(/<button v-if="canResumeRevision && productionStartState\.confirmation !== 'pending'"/)
    expect(page).toMatch(/<button v-else-if="canStartProduction && productionStartState\.confirmation !== 'pending'"/)
  })

  // The previous assertion accepted resubmitting a write when its idempotency key was reused; RV-23 requires read-only confirmation.
  it('Given ordinary Change commit response is lost When rereading Then never resubmit the formal write', async () => {
    const requests: CommandRequest[] = []
    let loseFirstResponse = true
    let expectedCommand: CommandRequest
    holder.port = {
      queryProjectOverview: vi.fn(async () => ({ project: { id: 'p', revision: 1 }, recentChapters: [] })),
      queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
      queryProductionCenter: vi.fn(async () => ({ signing: { status: 'NOT_STARTED' } })),
      queryCommandReceipt: vi.fn(async () => ({
        commandId: expectedCommand.commandId,
        projectId: 'p',
        idempotencyKey: 'b12-change-apply:p:change:1',
        finalStatus: 'committed' as const,
        receiptId: 'receipt:change:1',
        message: '修改已提交。',
        acceptedAt: '2026-10-06T00:00:00Z',
      })),
      executeCommand: vi.fn(async (request: CommandRequest) => {
        requests.push(request)
        if (request.type === 'change_request_apply' && loseFirstResponse) {
          loseFirstResponse = false
          throw new Error('simulated response lost after commit')
        }
        return {
          commandId: request.commandId,
          projectId: 'p',
          finalStatus: 'committed',
          receiptId: 'receipt:change:1',
          result: { status: 'REPLAYED' },
          postverify: { status: 'VERIFIED' },
          message: '',
          acceptedAt: '',
        }
      }),
    }
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    const request: CommandRequest = expectedCommand = {
      type: 'change_request_apply',
      projectId: 'p',
      commandId: 'b12-change-apply:p:change:1',
      idempotencyKey: 'b12-change-apply:p:change:1',
      payload: { changeRequestId: 'change:1', impactDigest: 'digest:1' },
    }

    await expect(store.runCommand('history-apply', request)).rejects.toThrow('simulated response lost')
    expect(store.commandState('history-apply')).toMatchObject({ status: 'processing', confirmation: 'pending' })
    expect(store.commandState('history-apply').message).toContain('结果待确认')
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)

    await expect(store.runCommand('history-apply', request)).rejects.toThrow('COMMAND_RESULT_UNCONFIRMED')
    await store.confirmCommandResult('history-apply')
    expect(store.commandState('history-apply')).toMatchObject({ status: 'committed', confirmation: 'confirmed', receiptId: 'receipt:change:1' })
    expect(holder.port.queryCommandReceipt).toHaveBeenCalledWith({ projectId: 'p', idempotencyKey: 'b12-change-apply:p:change:1' })
    expect(holder.port.executeCommand).toHaveBeenCalledTimes(1)
    expect(requests.map(item => item.idempotencyKey)).toEqual(['b12-change-apply:p:change:1'])
    const evidenceFile = process.env.B12_FRONTEND_EVIDENCE_FILE
    if (evidenceFile) {
      fs.appendFileSync(evidenceFile, `${JSON.stringify({
        marker: 'B12_ORDINARY_CHANGE_UNKNOWN_RESULT',
        unknownIsPending: true,
        noManualResubmit: requests.length === 1,
        queriedOriginalIdempotencyKey: holder.port.queryCommandReceipt.mock.calls[0][0].idempotencyKey === requests[0].idempotencyKey,
        receiptRead: store.commandState('history-apply').confirmation === 'confirmed',
        status: 'PASS',
      })}\n`)
    }
  })
})

describe('B-R2-02 H03 前端未知结果恢复', () => {
  const plan = {
    action: 'EXECUTABLE' as const,
    repairPlanId: 'repair-plan:p',
    projectId: 'p',
    basedOnProjectRevision: 2,
    operationDigest: 'digest:repair:p',
    diagnosis: { claim: '需要重新核对' },
    affectedScopes: ['PROJECT'],
    requiresBackup: false,
    riskLevel: 'LOW',
  }
  const durableProjection = (status: string) => ({
    repair: {
      repairPlanId: plan.repairPlanId,
      basedOnProjectRevision: 2,
      diagnosis: plan.diagnosis,
      findingRefs: [],
      targetAuthorityOwner: 'B12::ChangeRetconOwner',
      proposedOperations: [],
      affectedArtifacts: [],
      affectedScopes: ['PROJECT'],
      riskLevel: 'LOW',
      requiresBackup: false,
      expectedPostconditions: [],
      operationDigest: plan.operationDigest,
      status,
      authorizationId: 'assistant-authorization:repair-plan:p',
      consumedAt: '2026-09-30T12:00:00Z',
      executionReceipt: {
        receiptRef: 'repair-receipt:assistant-authorization:repair-plan:p',
        projectId: 'p',
        repairPlanId: plan.repairPlanId,
        authorizationId: 'assistant-authorization:repair-plan:p',
        beforeRevision: 2,
        afterRevision: 3,
        operationDigest: plan.operationDigest,
        owner: 'B12::ChangeRetconOwner',
        ownerReceiptRef: 'commit-receipt:p:change:1',
        executedAt: '2026-09-30T12:00:00Z',
        status,
        postconditions: [{ status: status === 'REPAIR_VERIFIED' ? 'PASS' : status }],
      },
    },
  })
  const openStore = async () => {
    const { useProjectStore } = await import('../../src/ui/stores/projectStore')
    const store = useProjectStore()
    await store.openProject('p')
    return store
  }
  const basePort = (projection: () => unknown, execute: (request: CommandRequest) => unknown) => ({
    queryProjectOverview: vi.fn(async () => ({ project: { id: 'p', revision: 2 }, recentChapters: [] })),
    queryProjectLibrary: vi.fn(async () => ({ projects: [], totals: {} })),
    queryProductionCenter: vi.fn(async () => projection()),
    executeCommand: vi.fn(async (request: CommandRequest) => execute(request)),
  })

  it('Given repair_execute 已落库但 IPC 回执丢失 When 查询到匹配 H03 回执 Then 按回执恢复且不重复执行', async () => {
    const projection = durableProjection('REPAIR_VERIFIED')
    const requests: CommandRequest[] = []
    holder.port = basePort(() => projection, request => {
      requests.push(request)
      if (request.type === 'repair_authorize') {
        return { commandId: request.commandId, projectId: 'p', finalStatus: 'committed', receiptId: 'auth-receipt', message: '', acceptedAt: '' }
      }
      throw new Error('simulated repair response lost after durable commit')
    })
    const store = await openStore()

    const result = await store.authorizeAssistantRepair(plan)

    expect(result).toMatchObject({ finalStatus: 'committed', receiptId: 'repair-receipt:assistant-authorization:repair-plan:p' })
    expect(result.receipt?.status).toBe('REPAIR_VERIFIED')
    expect(store.commandState('assistant-execute')).toMatchObject({ status: 'committed', confirmation: 'confirmed' })
    expect(requests.filter(request => request.type === 'repair_execute')).toHaveLength(1)
  })

  it('Given repair_execute 回执丢失且 durable query 暂不可用 When 手动重新读取 Then 保持待确认且不重发', async () => {
    let queryAvailable = false
    const projection = durableProjection('REPAIR_VERIFIED')
    const requests: CommandRequest[] = []
    holder.port = basePort(() => {
      if (!queryAvailable) throw new Error('simulated durable query unavailable')
      return projection
    }, request => {
      requests.push(request)
      if (request.type === 'repair_authorize') {
        return { commandId: request.commandId, projectId: 'p', finalStatus: 'committed', receiptId: 'auth-receipt', message: '', acceptedAt: '' }
      }
      throw new Error('simulated repair response lost')
    })
    const store = await openStore()

    await expect(store.authorizeAssistantRepair(plan)).rejects.toThrow('simulated repair response lost')
    expect(store.commandState('assistant-execute')).toMatchObject({ status: 'processing', confirmation: 'pending' })
    expect(store.commandState('assistant-execute').message).toContain('结果待确认')
    await expect(store.runCommand('production-repair-execute', {
      type: 'repair_execute',
      projectId: 'p',
      payload: { repairPlanId: plan.repairPlanId, authorizationId: 'assistant-authorization:repair-plan:p' },
    })).rejects.toThrow('COMMAND_RESULT_UNCONFIRMED')
    expect(requests.filter(request => request.type === 'repair_execute')).toHaveLength(1)
    await store.confirmCommandResult('assistant-execute')
    expect(store.commandState('assistant-execute')).toMatchObject({ status: 'processing', confirmation: 'pending' })
    expect(requests.filter(request => request.type === 'repair_execute')).toHaveLength(1)

    queryAvailable = true
    await store.confirmCommandResult('assistant-execute')
    expect(store.commandState('assistant-execute')).toMatchObject({ status: 'committed', confirmation: 'confirmed', receiptId: 'repair-receipt:assistant-authorization:repair-plan:p' })
    expect(requests.filter(request => request.type === 'repair_execute')).toHaveLength(1)
  })

  it('Given reverify 已把原回执更新为 VERIFIED 但 IPC 回执丢失 When 恢复 Then 只读取原回执', async () => {
    const requests: CommandRequest[] = []
    holder.port = basePort(() => durableProjection('REPAIR_VERIFIED'), request => {
      requests.push(request)
      throw new Error('simulated reverify response lost after receipt update')
    })
    const store = await openStore()

    const result = await store.reverifyAssistantRepair(plan)

    expect(result.receipt?.status).toBe('REPAIR_VERIFIED')
    expect(store.commandState('assistant-reverify')).toMatchObject({ status: 'committed', confirmation: 'confirmed' })
    expect(requests).toHaveLength(1)
    expect(requests[0]).toMatchObject({
      type: 'repair_execute',
      payload: { repairPlanId: 'repair-plan:p', authorizationId: 'assistant-authorization:repair-plan:p' },
    })
  })
})
