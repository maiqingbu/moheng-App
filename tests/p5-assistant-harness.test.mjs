import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const read = relative => fs.readFileSync(path.join(root, relative), 'utf8')

const harness = read('src-tauri/src/harness/mod.rs')
const assistant = read('src-tauri/src/assistant_answer.rs')
const presentation = read('src/ui/presentation/assistantPresentation.ts')

const registryBlock = harness.match(/pub fn read_only_r1\(\)[\s\S]*?let ids = \[([\s\S]*?)\];/)?.[1] ?? ''
const registryIds = [...registryBlock.matchAll(/"([a-z_]+)"/g)].map(match => match[1])

const menuBlock = assistant.match(/pub const PLANNER_MENU:[\s\S]*?\n\];/)?.[0] ?? ''
const menu = [...menuBlock.matchAll(/item\(\s*"([a-z_]+)",\s*"([^"]*)",\s*&\[([^\]]*)\],\s*&\[([^\]]*)\],?\s*\)/g)]
  .map(match => ({
    capabilityId: match[1],
    answers: match[2],
    inputs: [...match[3].matchAll(/"([a-z_]+)"/g)].map(item => item[1]),
    required: [...match[4].matchAll(/"([a-z_]+)"/g)].map(item => item[1]),
  }))

const labelBlock = presentation.match(/const STEP_LABELS:[\s\S]*?\n\}/)?.[0] ?? ''
const labels = [...labelBlock.matchAll(/([a-z_]+):\s*'/g)].map(match => match[1])

const planBlock = harness.match(/pub fn plan_support_for_context\([\s\S]*?\n\}/)?.[0] ?? ''
const deterministicIds = [...new Set(
  [...planBlock.matchAll(/"([a-z_]+)"/g)]
    .map(match => match[1])
    .filter(id => registryIds.includes(id)),
)]

test('P5 只读能力注册表与助手规划菜单可逐项对照', () => {
  assert.equal(new Set(registryIds).size, 28, '底层注册表应提供 28 项只读能力')
  assert.equal(menu.length, 18, '作品问答菜单应为 18 项')
  assert.equal(new Set(menu.map(item => item.capabilityId)).size, 18, '规划菜单能力不应重复')
  for (const item of menu) {
    assert.ok(registryIds.includes(item.capabilityId), `${item.capabilityId} 必须已登记`)
    for (const required of item.required) {
      assert.ok(item.inputs.includes(required), `${item.capabilityId} 的必填参数 ${required} 必须声明在 inputs 中`)
    }
  }
})

test('P5 每个可规划能力都有前端中文步骤名', () => {
  const planned = new Set([...menu.map(item => item.capabilityId), ...deterministicIds])
  const missing = [...planned].filter(id => !labels.includes(id))
  assert.deepEqual(missing, [], `缺少步骤文案：${missing.join(', ')}`)
  for (const id of labels) {
    assert.ok(registryIds.includes(id), `${id} 不是已登记的只读能力`)
  }
})

test('P5 任务进度能力与实现范围一致，不再宣称按卷过滤', () => {
  const item = menu.find(entry => entry.capabilityId === 'query_task_states')
  assert.ok(item, '规划菜单应包含 query_task_states')
  assert.deepEqual(item.inputs, [])
  assert.deepEqual(item.required, [])
  assert.doesNotMatch(item.answers, /volume/i)
  assert.match(labelBlock, /query_task_states:\s*'查任务进度'/)
  assert.match(labelBlock, /query_context_manifest:\s*'查当前章节上下文'/)
  assert.match(labelBlock, /query_work_memory:\s*'查作品记忆'/)
})

test('P5 记忆能力登记在注册表与菜单，且有反例约束（无参数、只读）', () => {
  const item = menu.find(entry => entry.capabilityId === 'query_work_memory')
  assert.ok(item, '规划菜单应包含 query_work_memory')
  assert.deepEqual(item.inputs, [], '记忆查询不应要求内部标识参数')
  assert.deepEqual(item.required, [], '记忆查询不应有必填参数')
  assert.ok(registryIds.includes('query_work_memory'), '底层注册表必须登记 query_work_memory')
  assert.ok(!menu.some(entry => entry.capabilityId.includes('memory_write')), '记忆能力必须只读，不得出现写入菜单项')
  assert.ok(!registryIds.some(id => id.includes('memory_write')), '记忆能力必须只读，不得登记写入能力')
})

test('P5 记忆问题走确定性记忆计划，不混入其他查询', () => {
  assert.match(harness, /"记得"[\s\S]*?"记住"[\s\S]*?"记忆"/)
  assert.match(planBlock, /"MEMORY"\s*=>\s*vec!\["query_work_memory"\]/)
})
