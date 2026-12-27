/** Model runs a chapter has used against its limit (owner decision 2026-10-17: manual reset). */
export interface ChapterQuota {
  used: number
  limit: number
  /** Runs a manual reset adds on top of what is already used. */
  allowance: number
}

// One more attempt spends a render, a continuity check, a rewrite and a
// landing check; the backend refuses a fresh attempt that cannot afford them.
// Batch 75 (real run 2026-12-14): offering the reset only after the limit was
// fully used left a chapter at 12/16 with no button and no way to retry.
export const MIN_CHAPTER_ATTEMPT_RUNS = 8

export function isChapterQuotaExhausted(quota: ChapterQuota | null | undefined): boolean {
  if (!quota) return false
  return quota.used >= quota.limit || quota.limit - quota.used < MIN_CHAPTER_ATTEMPT_RUNS
}

export function chapterQuotaLabel(quota: ChapterQuota): string {
  return `本章已用模型调用 ${quota.used} / ${quota.limit} 次`
}

export function chapterQuotaResetRequest(chapterId: string) {
  return { type: 'production_reset_chapter_quota' as const, payload: { chapterId } }
}
