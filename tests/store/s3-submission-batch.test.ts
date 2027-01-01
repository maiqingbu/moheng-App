/* @vitest-environment happy-dom */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const holder = vi.hoisted(() => ({ port: null as any }))
vi.mock('../../src/app/providers/runtimePort', () => ({ getFrontendPort: () => holder.port }))

beforeEach(() => { setActivePinia(createPinia()); vi.resetModules() })

const libraryProjects = [
  { id: 'p1', title: '作品甲', subtitle: '本地作品', platform: '未设置', genre: '未设置', mode: 'AUTO', lifecycle: 'ACTIVE', phase: 'WRITING', runState: 'IDLE', blockReason: null, signingStatus: 'NOT_STARTED', progress: 10, totalCost: 1, totalWords: 24000, committedChapters: 3, candidateChapters: 0, pendingDecisions: 0, revision: 1, generatedRevision: 1, operational: true, createdAt: '', updatedAt: '', lastOpenedAt: '' },
  { id: 'p2', title: '作品乙', subtitle: '本地作品', platform: '未设置', genre: '未设置', mode: 'AUTO', lifecycle: 'ACTIVE', phase: 'SETUP', runState: 'IDLE', blockReason: null, signingStatus: 'NOT_STARTED', progress: 0, totalCost: 0, totalWords: 0, committedChapters: 0, candidateChapters: 0, pendingDecisions: 0, revision: 1, generatedRevision: 1, operational: true, createdAt: '', updatedAt: '', lastOpenedAt: '' },
]

function batchReport(overrides: Record<string, unknown> = {}) {
  return {
    schema: 'submission-batch.r1',
    source: 'EXISTING_EXPORT_AND_SUBMISSION_PROJECTIONS',
    requestId: 'req-1',
    requestedAt: '2026-12-28T00:00:00Z',
    outputDir: '/tmp/moheng-exports',
    status: 'COMPLETED',
    exportedCount: 1,
    failedCount: 0,
    manifestPath: '/tmp/moheng-exports/submission-batch.json',
    manifestSha256: 'abc',
    items: [{
      projectId: 'p1',
      title: '作品甲',
      status: 'EXPORTED',
      export: {
        schema: 'export-receipt.r1', status: 'COMPLETED', receiptId: 'r1', requestId: 'req-1', projectId: 'p1', format: 'TXT',
        fileName: 'book.txt', finalPath: '/tmp/moheng-exports/export-key/book.txt', createdAtEpochMs: 1, elapsedMs: 1,
        sourceProjectRevision: 1, chapters: [], sourceCharacterCount: 24000, outputCharacterCount: 24000, outputByteCount: 24000,
        sha256: 'abcdef1234567890', maxChunkCharacters: 120000, maxWorkingBufferBytes: 1024,
      },
      submission: {
        available: true, committedChapters: 3, committedWords: 24000, exportedChapters: 3, exportedWords: 24000,
        chaptersMatch: true, wordsMatch: true, consistent: true, note: '导出章节数与字数和投稿清单一致。',
        platforms: [{ platformId: 'qidian', displayName: '起点', mainstream: true, minimumWords: 20000, checklistWords: 24000, exportedWords: 24000, exportedChapters: 3, missingWords: 0, meetsWordGate: true, meetsChapterGate: true, checklistReady: true, wordsMatch: true, chaptersMatch: true, consistent: true, readyForSubmission: true }],
      },
    }],
    ...overrides,
  }
}

function basePort(overrides: Record<string, unknown> = {}) {
  return {
    queryProjectLibrary: vi.fn(async () => ({ projects: libraryProjects, totals: { active: 2, producing: 0, waitingDecision: 0, totalCost: 1 } })),
    queryExportDirectory: vi.fn(async () => ({ defaultDirectory: '/tmp/moheng-exports', source: 'SAVED' })),
    exportSubmissionBatch: vi.fn(async () => batchReport()),
    ...overrides,
  }
}

describe('S3-4 自动批量导出与投稿清单联动', () => {
  it('Given 选择有正式章节的作品 When 批量导出 Then 使用默认导出位置并保存清单一致的结果', async () => {
    const port = basePort()
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()
    const report = await store.runSubmissionBatchExport(['p1'], 'req-1')
    expect(port.queryExportDirectory).toHaveBeenCalledTimes(1)
    expect(port.exportSubmissionBatch).toHaveBeenCalledWith({
      requestId: 'req-1',
      projectIds: ['p1'],
      outputDir: '/tmp/moheng-exports',
    })
    expect(report?.status).toBe('COMPLETED')
    expect(store.batchExportResult?.items[0].submission?.consistent).toBe(true)
    expect(store.batchExportDirectory).toBe('/tmp/moheng-exports')
    expect(store.batchExportRunning).toBe(false)
    expect(store.batchExportError).toBe('')
  })

  it('Given 未选择作品 When 批量导出 Then 直接提示而不调用后端', async () => {
    const port = basePort()
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.runSubmissionBatchExport([])
    expect(store.batchExportError).toContain('请先选择至少一部')
    expect(port.exportSubmissionBatch).not.toHaveBeenCalled()
  })

  it('Given 后端导出失败 When 批量导出 Then 记录中文错误并恢复可操作状态', async () => {
    const port = basePort({
      exportSubmissionBatch: vi.fn(async () => { throw new Error('EXPORT_PATH_INVALID') }),
    })
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    await store.refresh()
    const report = await store.runSubmissionBatchExport(['p1'], 'req-2')
    expect(report).toBeNull()
    expect(store.batchExportError).toBeTruthy()
    expect(store.batchExportRunning).toBe(false)
  })

  it('Given 导出位置读取失败 When 批量导出 Then 不发送导出请求并提示错误', async () => {
    const port = basePort({
      queryExportDirectory: vi.fn(async () => { throw new Error('EXPORT_DIRECTORY_UNAVAILABLE') }),
    })
    holder.port = port
    const { useProjectLibraryStore } = await import('../../src/ui/stores/projectLibraryStore')
    const store = useProjectLibraryStore()
    const report = await store.runSubmissionBatchExport(['p1'], 'req-3')
    expect(report).toBeNull()
    expect(port.exportSubmissionBatch).not.toHaveBeenCalled()
    expect(store.batchExportError).toBeTruthy()
  })
})
