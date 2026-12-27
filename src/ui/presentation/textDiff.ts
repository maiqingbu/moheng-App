export interface DiffSegment {
  type: 'same' | 'removed' | 'added'
  text: string
}

const SENTENCE = /[^。！？!?；;\n]+[。！？!?；;]?|\n/g

export function splitSentences(text: string): string[] {
  return text.match(SENTENCE) ?? []
}

function normalized(sentence: string) {
  return sentence.replace(/\s+/g, '')
}

/**
 * 逐句对照两版正文：改前有、改后没有的句子标为删除，新出现的标为新增，
 * 两边一致的句子原样保留。只用于展示，不改动任何正文。
 */
export function sentenceDiff(before: string, after: string): DiffSegment[] {
  const left = splitSentences(before)
  const right = splitSentences(after)
  const rows = left.length
  const columns = right.length
  const lcs: number[][] = Array.from({ length: rows + 1 }, () => new Array<number>(columns + 1).fill(0))
  for (let row = rows - 1; row >= 0; row -= 1) {
    for (let column = columns - 1; column >= 0; column -= 1) {
      lcs[row][column] = normalized(left[row]) === normalized(right[column])
        ? lcs[row + 1][column + 1] + 1
        : Math.max(lcs[row + 1][column], lcs[row][column + 1])
    }
  }
  const segments: DiffSegment[] = []
  const push = (type: DiffSegment['type'], text: string) => {
    if (!text) return
    const last = segments[segments.length - 1]
    if (last?.type === type) last.text += text
    else segments.push({ type, text })
  }
  let row = 0
  let column = 0
  while (row < rows && column < columns) {
    if (normalized(left[row]) === normalized(right[column])) {
      push('same', right[column])
      row += 1
      column += 1
    } else if (lcs[row + 1][column] >= lcs[row][column + 1]) {
      push('removed', left[row])
      row += 1
    } else {
      push('added', right[column])
      column += 1
    }
  }
  while (row < rows) push('removed', left[row++])
  while (column < columns) push('added', right[column++])
  return segments
}
