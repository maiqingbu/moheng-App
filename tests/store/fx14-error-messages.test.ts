import { describe, expect, it } from 'vitest'
import { productErrorMessage } from '../../src/ui/presentation/productLanguage'

describe('FX-14 删除冲突提示', () => {
  it('Given 回收站已有同名作品 When 删除失败 Then 显示中文原因而不是“项目忙碌”', () => {
    const message = productErrorMessage('project command: PROJECT_TRASH_TARGET_EXISTS')
    expect(message).toContain('回收站')
    expect(message).not.toContain('PROJECT_TRASH_TARGET_EXISTS')
    expect(message).not.toContain('后台任务')
  })

  it('Given RV-11 确定性阻断错误 When 展示 Then 提示修订而不是暴露错误码', () => {
    expect(productErrorMessage('B08_THREAD_DISPOSITION_REQUIRED:thread:promise:old'))
      .toBe('本章计划安排的线索没有在核对结果里交代进展或收束，请继续修订这一章。')
    expect(productErrorMessage('B08_REQUIRED_OUTCOME_UNMET:task:actual'))
      .toBe('本章计划必须达成的任务还没有完成，请继续修订这一章。')
  })
})
