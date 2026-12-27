import { describe, expect, it, vi } from 'vitest'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import type { CommandReceipt, CommandRequest } from '../../src/application/contracts'
import { BrowserDemoPort } from '../../src/infrastructure/browser-demo/demoPort'
import { TauriFrontendPort } from '../../src/infrastructure/tauri/frontendPort'

const receiptSemantics = (receipt: CommandReceipt) => ({
  projectId: receipt.projectId,
  resultProjectId: receipt.resultProjectId,
})

describe('B01 Receipt source/result parity', () => {
  it('CHAPTER-E2E-01: queryChapterFinal uses the production Tauri command and ChapterProjection DTO', async () => {
    const projection = {
      id: 'chapter-1', volumeId: 'volume-1', number: 1, title: '第一章',
      status: 'official', version: 'v1', wordCount: 2500, updatedAt: '2026-08-28T00:00:00Z', content: ['正文'],
    }
    const invoke = { invoke: vi.fn(async (command: string) => {
      expect(command).toBe('query_chapter_final')
      return projection
    }) }
    const tauri = new TauriFrontendPort(invoke)
    await expect(tauri.queryChapterFinal({ projectId: 'p1', scope: 'CHAPTER', chapterId: 'chapter-1', pageSize: 1 })).resolves.toEqual(projection)
    expect(invoke.invoke).toHaveBeenCalledWith('query_chapter_final', { request: { projectId: 'p1', scope: 'CHAPTER', chapterId: 'chapter-1', pageSize: 1 } })
  })

  it('CHAPTER-BINDING-01/04: frontend binding matches the shared ChapterProjection manifest and Rust fixture shape', async () => {
    const manifest = JSON.parse(readFileSync('contracts/manifests/chapter_query_binding.json', 'utf8')) as {
      frontendMethod: string
      tauriCommand: string
      rustCommand: string
      dto: string
      fields: string[]
    }
    const projection = {
      id: 'chapter-binding', volumeId: 'volume-binding', number: 1, title: '绑定章',
      status: 'official', version: 'v1', wordCount: 12, updatedAt: '2026-08-28T00:00:00Z', content: ['正文'],
    }
    const invoke = { invoke: vi.fn(async (command: string) => {
      expect(manifest.frontendMethod).toBe('queryChapterFinal')
      expect(command).toBe(manifest.tauriCommand)
      expect(manifest.rustCommand).toBe('query_chapter_final')
      expect(manifest.dto).toBe('ChapterProjection')
      expect(Object.keys(projection).sort()).toEqual([...manifest.fields].sort())
      return projection
    }) }
    const tauri = new TauriFrontendPort(invoke)
    await expect(tauri.queryChapterFinal({ projectId: 'p1', scope: 'CHAPTER', chapterId: projection.id, pageSize: 1 })).resolves.toEqual(projection)
    if (process.env.B04_EVIDENCE_DIR) {
      mkdirSync(process.env.B04_EVIDENCE_DIR, { recursive: true })
      writeFileSync(join(process.env.B04_EVIDENCE_DIR, 'chapter_binding_frontend.json'), `${JSON.stringify({ frontendMethod: manifest.frontendMethod, tauriCommand: manifest.tauriCommand, dtoContract: manifest.dto, bindingTests: 'PASS', status: 'PASS' })}\n`)
    }
    console.log('B04_CHAPTER_BINDING_FRONTEND_RESULT frontendMethod=queryChapterFinal tauriCommand=query_chapter_final dto=ChapterProjection mapping=PASS status=PASS')
  })

  it('RECEIPT-PARITY-CREATE: create uses the created project for the current Rust shape', async () => {
    const demo = new BrowserDemoPort()
    const receipt = await demo.executeCommand({
      type: 'project_create_from_idea',
      commandId: 'parity-create',
      idempotencyKey: 'parity-create-key',
      requestedAt: '2026-08-26T00:00:00Z',
      payload: { title: 'Parity create' },
    })
    expect(receipt.projectId).toBe(receipt.resultProjectId)
    expect(receipt.resultProjectId).toMatch(/^proj-/)
  })

  it('RECEIPT-PARITY-DUPLICATE: duplicate keeps source projectId and returns resultProjectId', async () => {
    const demo = new BrowserDemoPort()
    const created = await demo.executeCommand({
      type: 'project_create_from_idea',
      commandId: 'parity-duplicate-create',
      idempotencyKey: 'parity-duplicate-create-key',
      requestedAt: '2026-08-26T00:00:00Z',
      payload: { title: 'Parity duplicate' },
    })
    const source = created.resultProjectId as string
    const receipt = await demo.executeCommand({
      type: 'project_duplicate',
      commandId: 'parity-duplicate',
      idempotencyKey: 'parity-duplicate-key',
      projectId: source,
      expectedRevision: 0,
      requestedAt: '2026-08-26T00:00:01Z',
    })
    expect(receipt.projectId).toBe(source)
    expect(receipt.resultProjectId).toBeTruthy()
    expect(receipt.resultProjectId).not.toBe(source)
  })

  it('RECEIPT-PARITY-PROJECT-COMMAND: Demo and Tauri adapters expose the same source/result semantics', async () => {
    const rustShape = (request: CommandRequest): CommandReceipt => ({
      commandId: request.commandId as string,
      projectId: request.projectId,
      resultProjectId: request.type === 'project_duplicate' ? 'project-C' : request.projectId,
      acceptedAt: '2026-08-26T00:00:00Z',
      finalStatus: 'committed',
      message: 'ok',
      receiptId: 'receipt-1',
    })
    const invoke = { invoke: vi.fn(async (_command: string, payload: unknown) => rustShape((payload as { request: CommandRequest }).request)) }
    const tauri = new TauriFrontendPort(invoke)
    const request: CommandRequest = {
      type: 'project_rename',
      commandId: 'parity-project-command',
      idempotencyKey: 'parity-project-command-key',
      projectId: 'project-A',
      requestedAt: '2026-08-26T00:00:00Z',
      payload: { title: 'Parity renamed' },
    }
    const tauriReceipt = await tauri.executeCommand(request)
    expect(receiptSemantics(tauriReceipt)).toEqual({ projectId: 'project-A', resultProjectId: 'project-A' })

    const demo = new BrowserDemoPort()
    const created = await demo.executeCommand({
      type: 'project_create_from_idea',
      commandId: 'parity-command-create',
      idempotencyKey: 'parity-command-create-key',
      requestedAt: '2026-08-26T00:00:00Z',
      payload: { title: 'Parity command' },
    })
    const demoReceipt = await demo.executeCommand({
      ...request,
      projectId: created.resultProjectId,
    })
    expect(demoReceipt.projectId).toBe(created.resultProjectId)
    expect(demoReceipt.resultProjectId).toBe(created.resultProjectId)
    expect(tauriReceipt.projectId).toBe(request.projectId)
    expect(tauriReceipt.resultProjectId).toBe(tauriReceipt.projectId)
  })

  it('DEMO-UNKNOWN-COMMAND: unsupported command fails instead of reporting fake success', async () => {
    const demo = new BrowserDemoPort()
    const created = await demo.executeCommand({
      type: 'project_create_from_idea',
      commandId: 'demo-unknown-setup',
      idempotencyKey: 'demo-unknown-setup',
      requestedAt: '2026-12-22T00:00:00Z',
      payload: { title: '未知命令测试' },
    })
    const receipt = await demo.executeCommand({
      type: 'not_a_supported_command' as never,
      commandId: 'demo-unknown-command',
      idempotencyKey: 'demo-unknown-command-key',
      projectId: created.resultProjectId as string,
      requestedAt: '2026-12-22T00:00:01Z',
      payload: {},
    })
    expect(receipt.finalStatus).toBe('failed')
    expect(receipt.message).toContain('不支持')
    expect(receipt.message).not.toContain('已处理')
  })

  it('RECEIPT-OWNER-ENVELOPE: a B07/B14 owner reply is flattened into one CommandReceipt', async () => {
    const invoke = { invoke: vi.fn(async () => ({
      finalStatus: 'committed',
      owner: 'B07::PlanningOwner',
      result: { planningMaturity: 'APPROVED' },
      receipt: {
        receiptId: 'receipt-owner-1',
        commitId: 'commit-owner-1',
        projectId: 'project-owner',
        commandId: 'parity-owner-command',
        idempotencyKey: 'parity-owner-key',
        beforeRevision: 3,
        afterRevision: 4,
        committedAt: '2026-12-14T00:00:00Z',
      },
    })) }
    const tauri = new TauriFrontendPort(invoke)
    const receipt = await tauri.executeCommand({
      type: 'planning_create_volume_plan',
      commandId: 'parity-owner-command',
      idempotencyKey: 'parity-owner-key',
      projectId: 'project-owner',
      expectedRevision: 3,
      requestedAt: '2026-12-14T00:00:00Z',
      payload: { volumeId: 'volume-1' },
    })
    expect(receipt.commandId).toBe('parity-owner-command')
    expect(receipt.projectId).toBe('project-owner')
    expect(receipt.finalStatus).toBe('committed')
    expect(receipt.receiptId).toBe('receipt-owner-1')
    expect(receipt.afterRevision).toBe(4)
    expect(receipt.acceptedAt).toBe('2026-12-14T00:00:00Z')
    expect((receipt as unknown as { result?: unknown }).result).toEqual({ planningMaturity: 'APPROVED' })
  })

  it('DUPLICATE-RESULT-02: the Library page navigates only to receipt.resultProjectId', () => {
    const page = readFileSync(new URL('../../src/ui/pages/ProjectLibrary.vue', import.meta.url), 'utf8')
    expect(page).toContain('const createdProjectId = receipt.resultProjectId')
    expect(page).not.toContain('const projectId = receipt.projectId')
  })

  it('LIBRARY-REV-03: degraded Library items keep archive/delete management actions available', () => {
    const page = readFileSync(new URL('../../src/ui/pages/ProjectLibrary.vue', import.meta.url), 'utf8')
    expect(page).toContain(`:disabled="!item.operational" @click="askAction(item,'duplicate')"`)
    expect(page).toContain(`@click="askAction(item,'archive')"`)
    expect(page).toContain(`@click="askAction(item,'delete')"`)
    expect(page).not.toContain(`:disabled="!item.operational" @click="askAction(item,'archive')"`)
    expect(page).not.toContain(`:disabled="!item.operational" @click="askAction(item,'delete')"`)
    expect(page).toContain(':disabled="!item.operational" @click="restoreProject(item)"')
    expect(page).not.toContain('revision ?? 0')
  })
})
