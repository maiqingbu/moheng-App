import type { CommandRequest } from '../../application/contracts'

export const READER_REVISION_SOURCE = 'MANUSCRIPT_READER'
/** A reading-page note that rewrote the chapter, not only a proposal. */
export const READER_REVISION_REWRITE_SOURCE = 'MANUSCRIPT_READER_REWRITE'

export function isReaderProposalOnlySource(source: unknown): boolean {
  return source === READER_REVISION_SOURCE || source === READER_REVISION_REWRITE_SOURCE
}

export function readerProposalStatusLabel(status: string, source?: string | null): string {
  if (source === READER_REVISION_REWRITE_SOURCE) {
    if (status === 'REJECTED') return '建议已拒绝'
    if (status === 'CANCELLED') return '这条意见已撤销'
    return '已按这条意见重写本章正文；正文带来的事实变化在待决定里确认'
  }
  if (status === 'REJECTED') return '建议已拒绝'
  if (status === 'CANCELLED') return '影响分析已取消'
  return '建议已留存；正文未修改'
}

export function readerHistoryStatusLabel(entry: {
  source?: string | null
  status: string
  targetClass?: string | null
}): string | null {
  if (!isReaderProposalOnlySource(entry.source)) return null
  if (entry.source === READER_REVISION_REWRITE_SOURCE) {
    return entry.status === 'rejected' ? '意见已拒绝' : '已按这条意见重写本章'
  }
  if (entry.status === 'rejected') return '建议已拒绝'
  if (entry.status !== 'applied') return '建议已留存；正文未修改'
  if (entry.targetClass === 'PROJECTION_ONLY') return '建议已处理；正文未修改'
  if (entry.targetClass === 'PLAN_CHANGE') return '已形成正式规划变更；正文状态请查看版本记录'
  return '建议已处理；正文状态待核对'
}

export interface ReaderRevisionInput {
  projectId: string
  chapterId: string
  chapterNumber: number
  chapterTitle: string
  feedback: string
}

/**
 * Owner decision 2026-12-11: the same note can mean two different things.
 * 「只影响后面」records it as a writing requirement for the chapters that are
 * still to be written; the chapter in hand keeps its committed text. It is
 * stored the same way a reminder kept from 待决定 is, so it can be revoked in
 * 设置 where the work's writing rules are listed.
 */
export function buildReaderForwardCommand(input: ReaderRevisionInput): CommandRequest {
  const projectId = input.projectId.trim()
  const feedback = input.feedback.trim()
  if (!projectId || !feedback) {
    throw new Error('请先填写修订建议。')
  }
  return {
    type: 'memory_correction_add',
    projectId,
    payload: { content: feedback },
  }
}

/**
 * Owner decision 2026-12-11: the reading page's revision now rewrites the
 * chapter. The author's note is recorded as a change request and the same
 * note drives the chapter's new prose version.
 */
export function buildReaderRevisionCommands(
  input: ReaderRevisionInput,
  now = Date.now(),
  existingChangeRequestId?: string,
): {
  changeRequestId: string
  proposal: CommandRequest
  impact: CommandRequest
  revision: CommandRequest
} {
  const projectId = input.projectId.trim()
  const chapterId = input.chapterId.trim()
  const feedback = input.feedback.trim()
  if (!projectId || !chapterId || !feedback) {
    throw new Error('请先选择章节并填写修订建议。')
  }
  const changeRequestId = existingChangeRequestId?.trim() || `change:${projectId}:reader:${now}`
  return {
    changeRequestId,
    proposal: {
      type: 'change_request_create',
      projectId,
      payload: {
        changeRequestId,
        changeType: 'CHANGE',
        scope: 'PROJECT',
        summary: `第${input.chapterNumber}章修改建议`,
        reason: '用户从正式阅读页发起章节修订。',
        targetRefs: [chapterId],
        sourceRefs: [chapterId],
        requestedChange: {
          description: feedback,
          source: READER_REVISION_REWRITE_SOURCE,
          targetChapter: {
            chapterId,
            chapterNumber: input.chapterNumber,
            title: input.chapterTitle,
          },
        },
      },
    },
    // The formal Change flow still runs first: the note is recorded and its
    // impact is preflighted before the chapter itself is rewritten.
    impact: {
      type: 'impact_preflight',
      projectId,
      payload: { changeRequestId },
    },
    revision: {
      type: 'production_start',
      projectId,
      payload: {
        chapterId,
        entityIds: [],
        references: [],
        revision: { instruction: feedback, changeRequestId },
      },
    },
  }
}
