import { describe, expect, it } from 'vitest'
import { sentenceDiff, splitSentences } from '../../src/ui/presentation/textDiff'

describe('sentenceDiff', () => {
  it('标出被删掉的句子和新写的句子', () => {
    const diff = sentenceDiff('第一句。第二句。', '第一句。第三句。')
    expect(diff.map(segment => segment.type)).toEqual(['same', 'removed', 'added'])
    expect(diff[1].text).toBe('第二句。')
    expect(diff[2].text).toBe('第三句。')
  })

  it('两版一样时整段保持原样', () => {
    expect(sentenceDiff('甲。乙。', '甲。乙。')).toEqual([{ type: 'same', text: '甲。乙。' }])
  })

  it('段落换行也按句切开', () => {
    expect(splitSentences('甲。\n乙。')).toEqual(['甲。', '\n', '乙。'])
  })
})
