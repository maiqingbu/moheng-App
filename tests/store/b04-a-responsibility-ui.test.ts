import { describe, expect, it } from 'vitest'
import fs from 'node:fs'

describe('B4-A responsibility review surface', () => {
  it('shows new constraints with source evidence and sends versioned user actions', () => {
    const page = fs.readFileSync(new URL('../../src/ui/pages/ProductionCenter.vue', import.meta.url), 'utf8')
    const contracts = fs.readFileSync(new URL('../../src/application/contracts.ts', import.meta.url), 'utf8')

    expect(page).toContain('本章新发现 {{ newResponsibilities.length }} 件需要延续的事')
    expect(page).toContain('出自正文：')
    expect(page).toContain('什么时候出现：{{ resumeConditionLabel(item.resumeCondition) }}')
    expect(page).toContain("adjustResponsibility(item, 'DOWNGRADE')")
    expect(page).toContain("adjustResponsibility(item, 'UPGRADE', 'B')")
    expect(page).toContain("adjustResponsibility(item, 'UPGRADE', 'A')")
    expect(page).toContain("adjustResponsibility(item, 'DELETE')")
    expect(page).toContain('下次要出现的人或物')
    expect(page).toContain('ResumeConditionFields')
    expect(page).toContain('高级：直接填写条件')
    expect(page).toContain('粘贴正文里的原句')
    expect(page).toContain('手动指定字符范围')
    expect(page).toContain("type: 'thread_responsibility_adjust'")
    expect(contracts).toContain("| 'thread_responsibility_adjust'")
  })
})

describe('伏笔修改入口', () => {
  it('Given 还开着的伏笔 When 负责人改写或放弃 Then 走责任调整命令并保留原始记录', () => {
    const page = fs.readFileSync(new URL('../../src/ui/pages/ProductionCenter.vue', import.meta.url), 'utf8')
    const contracts = fs.readFileSync(new URL('../../src/application/contracts.ts', import.meta.url), 'utf8')
    expect(contracts).toContain('openForeshadows?: Array<{')
    expect(page).toContain('data-open-foreshadows')
    expect(page).toContain('v-for="item in openForeshadows"')
    expect(page).toContain("adjustForeshadow(item, 'EDIT')")
    expect(page).toContain("adjustForeshadow(item, 'DELETE')")
    const adjust = page.slice(page.indexOf('async function adjustForeshadow'))
    expect(adjust).toContain("type: 'thread_responsibility_adjust'")
  })
})
