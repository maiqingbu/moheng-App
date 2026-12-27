import type { ProductionCenterProjection, ProjectOverviewProjection, ProjectSnapshot } from '../../application/contracts'
import { blockReasonLabels } from './projectLabels'

export interface HomeNextStep {
  title: string
  note: string
  action: string
  /** The path under /projects/:id. */
  path: string
}

/** 2026-11-27: the one next step the home page offers, said plainly, from the
 *  work's own state; its button goes exactly where that step is done. */
export function homeNextStep(project: Pick<ProjectSnapshot, 'runState' | 'phase' | 'blockReason'>, pending: number, latestChapter: number | null): HomeNextStep {
  if (pending) return { title: `先处理 ${pending} 件待决定`, note: '它们会影响接下来怎么写，处理完就能继续。', action: '去处理', path: '/decisions' }
  switch (project.runState) {
    case 'ACTIVE': return { title: '正在写作中', note: '写完、检查完会自动入库，可以随时去看进度。', action: '查看写作进度', path: '/production' }
    case 'BLOCKED':
    case 'FAILED': {
      const reason = project.blockReason ? blockReasonLabels[project.blockReason] : ''
      return { title: '写作停下来了', note: reason ? `原因：${reason}。` : '上一次没有写完，需要看一下原因。', action: '去看原因', path: '/production' }
    }
    case 'PAUSED': return { title: '写作已暂停', note: '准备好了就从写作页继续。', action: '去写作页', path: '/production' }
  }
  if (project.phase === 'PITCHING' || project.phase === 'STORY_BLUEPRINT') return { title: '先定好故事方向', note: '方向和设定确认后，就能开始写第一章。', action: '去定方向', path: '/directions' }
  return latestChapter
    ? { title: `写第 ${latestChapter + 1} 章`, note: `第 ${latestChapter} 章已经入库。`, action: '去写作', path: '/production' }
    : { title: '写第 1 章', note: '设定已经就绪，可以开始写第一章。', action: '去写作', path: '/production' }
}

export function assistantProductionNextStep(
  overview: ProjectOverviewProjection,
  production: ProductionCenterProjection,
): HomeNextStep {
  const { project, pendingDecisionCount, recentChapters } = overview
  const home = homeNextStep(project, pendingDecisionCount, recentChapters[0]?.number ?? null)
  if (pendingDecisionCount || home.path === '/directions') return home

  const chapter = production.activeChapterNumber
  const revising = chapter && production.activeRevision && production.jobStatus !== 'COMPLETED'
  if (production.isActive || production.runtimeOperation?.active) {
    const title = revising ? `第 ${chapter} 章正在修订`
      : chapter && production.isActive ? `第 ${chapter} 章正在创作` : '创作任务正在进行'
    return { title, note: '可在写作页查看原任务的进度。', action: '查看写作进度', path: '/production' }
  }
  if (['ACTIVE', 'BLOCKED', 'FAILED', 'PAUSED'].includes(project.runState)) {
    if (revising) return { ...home, title: `继续第 ${chapter} 章的修订`, action: '查看原修订' }
    return { ...home, title: chapter && production.jobStatus !== 'COMPLETED' ? `第 ${chapter} 章 · ${home.title}` : home.title }
  }

  const next = production.nextChapter
  if (next?.executionMode === 'LONG_FORM' && !production.bookPlan?.reapprovalRequired
      && (next.planReady === false || production.stale?.status === 'PLAN_STALE')) {
    return { title: `先准备第 ${next.number} 章的章纲`, note: '本章需要当前卷的有效章纲。', action: '去卷工作区', path: `/volumes/${encodeURIComponent(next.volumeId)}` }
  }
  if (next && production.validation?.canExecute !== false && production.stale?.status !== 'PLAN_STALE'
      && !production.bookPlan?.reapprovalRequired) {
    return { title: `写第 ${next.number} 章`, note: '在写作页核对本章要求后开始。', action: '去写作', path: '/production' }
  }
  return { title: '核对当前创作进度', note: '写作页会列出当前需要处理的前置条件。', action: '去写作页', path: '/production' }
}
