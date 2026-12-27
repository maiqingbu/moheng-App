import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const read = relative => fs.readFileSync(path.join(root, relative), 'utf8')

// 这 5 个查询只供助手内部能力与后端验收测试使用，不对应独立产品页面入口，
// 因此不放进前端端口；其余注册查询必须全部有前端端口映射。
const BACKEND_INTERNAL_QUERIES = new Set([
  'query_narrative_state',
  'query_volume_progress',
  'query_context_manifest',
  'query_plan_stale',
  'query_endgame_status',
])

function handlerNames() {
  const commands = read('src-tauri/src/commands.rs')
  return (commands.match(/tauri::generate_handler!\[([\s\S]*?)\]/)?.[1] ?? '')
    .split(',').map(item => item.trim()).filter(Boolean)
}

test('P4 正测：后端注册的产品查询全部有前端端口映射', () => {
  const handlers = handlerNames()
  const port = read('src/infrastructure/tauri/frontendPort.ts')
  const mapped = new Set([...port.matchAll(/this\.ipc,\s*'([a-z0-9_]+)'/g)].map(match => match[1]))
  const missing = handlers.filter(name => !BACKEND_INTERNAL_QUERIES.has(name) && !mapped.has(name))
  assert.deepEqual(missing, [], `未映射的查询命令：${missing.join(', ')}`)
  assert.ok(mapped.has('query_memory_view'), '长期记忆查看必须映射到前端端口')
  assert.ok(!handlers.includes('query_chapter'), '重复的 query_chapter 别名必须移除')
  assert.ok(handlers.includes('query_chapter_final'), '正式章节查询必须保留')
  for (const internal of BACKEND_INTERNAL_QUERIES) {
    assert.ok(handlers.includes(internal), `后端内部能力 ${internal} 应保留`)
    assert.ok(!mapped.has(internal), `内部能力 ${internal} 不应放回前端端口造成死方法`)
  }
})

test('P4 反测：移除端口映射后一一对应检查会失败（不再静默放过）', () => {
  const brokenPort = read('src/infrastructure/tauri/frontendPort.ts').replace("invokeQuery<WorkMemoryView>(this.ipc, 'query_memory_view', { request })", 'Promise.resolve(null)')
  const mapped = new Set([...brokenPort.matchAll(/this\.ipc,\s*'([a-z0-9_]+)'/g)].map(match => match[1]))
  const missing = handlerNames().filter(name => !BACKEND_INTERNAL_QUERIES.has(name) && !mapped.has(name))
  assert.ok(missing.includes('query_memory_view'))
})

test('P4 正测：长期记忆页面、路由、导航和端口已接通', () => {
  const router = read('src/app/router.ts')
  const areas = read('src/ui/presentation/workspaceAreas.ts')
  const contracts = read('src/application/contracts.ts')
  const store = read('src/ui/stores/projectStore.ts')
  const page = read('src/ui/pages/WorkMemory.vue')
  assert.match(router, /import WorkMemory from/)
  assert.match(router, /path: '\/projects\/:id\/memory'.*name: 'memory'/)
  assert.match(areas, /label: '作品记忆', name: 'memory', path: '\/memory'/)
  const memoryViewBlock = contracts.match(/export interface WorkMemoryView \{[\s\S]*?\n\}/)?.[0] ?? ''
  assert.match(memoryViewBlock, /memories: WorkMemoryEntry\[\]/)
  assert.match(memoryViewBlock, /worn: string\[\]/)
  assert.match(memoryViewBlock, /corrections: OwnerCorrection\[\]/)
  assert.match(memoryViewBlock, /events: WorkMemoryEvent\[\]/)
  assert.match(memoryViewBlock, /established: number/)
  assert.match(contracts, /queryMemoryView\(request: ProjectQueryRequest\): Promise<WorkMemoryView>/)
  assert.match(store, /const memoryView = ref<WorkMemoryView \| null>\(null\)/)
  assert.match(store, /frontendPort\.queryMemoryView/)
  assert.match(page, /正式记住/)
  assert.match(page, /只出现过一次/)
  assert.match(page, /写法提醒/)
  assert.match(page, /写作规矩与更正/)
  assert.match(page, /最近发生的事件/)
})

test('P4 反测：作品记忆页不得重新把原始类别代码直接插值出来', () => {
  const page = read('src/ui/pages/WorkMemory.vue')
  assert.doesNotMatch(page, /\{\{\s*item\.(?:kind|memoryType|eventType|status|mode)\s*\}\}/)
  assert.doesNotMatch(page, /JSON\.stringify/)
})

test('P4 正测：后置未完成项在修复计划台账里持续可见', () => {
  const plan = read('docs/development/REPAIR_PLAN.md')
  assert.match(plan, /P1-05 \/ WRITE-03/)
  assert.match(plan, /P1-06 \/ WRITE-05/)
  assert.match(plan, /P2-01 \/ R9-09/)
  assert.match(plan, /LATER-01[\s\S]*导演模式\/全自动模式/)
  assert.match(plan, /LATER-02[\s\S]*向量检索/)
  assert.match(plan, /P4-01[\s\S]*P4-02[\s\S]*P4-03[\s\S]*P4-04[\s\S]*P4-05[\s\S]*P4-06/)
})

test('P4 反测：死入口对应的旧端口方法与新页面入口必须双向核对', () => {
  const port = read('src/infrastructure/tauri/frontendPort.ts')
  for (const removed of ['queryNarrativeState', 'queryVolumeProgress', 'queryContextManifest', 'queryPlanStale', 'queryEndgameStatus']) {
    assert.ok(!port.includes(removed), `端口不应继续保留无入口的死方法 ${removed}`)
  }
  const volume = read('src/ui/pages/VolumeWorkspace.vue')
  const history = read('src/ui/pages/HistoryCenter.vue')
  const dock = read('src/ui/components/ProjectAssistantDock.vue')
  const settings = read('src/ui/pages/SettingsPage.vue')
  assert.match(volume, /type: 'volume_replan_route'/)
  assert.match(volume, /重新规划本卷路线/)
  assert.match(history, /type: resuming \? 'impact_resume' : 'impact_expand'/)
  assert.match(dock, /核对记录是否有更新/)
  assert.match(dock, /按最新记录重新提问/)
  assert.match(settings, /显示技术详情/)
})

test('LATER-01 正测：导演/全自动模式已真实落库并驱动界面行为', () => {
  const labels = read('src/ui/presentation/projectLabels.ts')
  assert.match(labels, /AUTO: '全自动'/)
  assert.match(labels, /DIRECTOR: '导演模式'/)
  assert.match(labels, /export function projectModeLabel/)
  const library = read('src/ui/pages/ProjectLibrary.vue')
  assert.match(library, /projectModeLabel\(item\.mode\)/)
  assert.doesNotMatch(library, /item\.mode==='AUTO'\?'全自动':'导演模式'/)
  const pitch = read('src/ui/pages/PitchReview.vue')
  assert.match(pitch, /projectMode = computed\(\(\)=>store\.project\?\.mode/)
  assert.match(pitch, /mode !== 'AUTO'/)
  assert.match(pitch, /pitch\.recommended/)
  assert.match(pitch, /autoAdopted\.value = true/)
  assert.match(pitch, /data-auto-recommended/)
  const creation = read('src/ui/pages/CreationLaunch.vue')
  assert.match(creation, /自动采用系统推荐的故事方向/)
  assert.match(creation, /自动确认写作中的常规提醒/)
  const overview = read('src/ui/pages/ProjectOverview.vue')
  assert.match(overview, /projectModeLabel\(project\.mode\)/)
})

test('LATER-01 反测：模式常量不再硬编码在作品库投影', () => {
  const commands = read('src-tauri/src/commands.rs')
  assert.match(commands, /normalized_project_mode/)
  assert.match(commands, /entry\["mode"\] = json!\(runtime\.mode\)/)
  assert.match(commands, /project\["mode"\] = json!\(runtime\.mode\)/)
  const projectDb = read('src-tauri/src/project_db/mod.rs')
  assert.match(projectDb, /pub mode: String/)
  assert.match(projectDb, /normalized_project_mode\(mode_raw\.as_deref\(\)\)/)
})

test('S1-B 正测：自动创作面板、模式切换与动作记录已接通真实接口', () => {
  const port = read('src/infrastructure/tauri/frontendPort.ts')
  const contracts = read('src/application/contracts.ts')
  const store = read('src/ui/stores/projectStore.ts')
  const panel = read('src/ui/components/AutoPilotPanel.vue')
  const production = read('src/ui/pages/ProductionCenter.vue')
  const overview = read('src/ui/pages/ProjectOverview.vue')
  const creation = read('src/ui/pages/CreationLaunch.vue')
  const history = read('src/ui/pages/HistoryCenter.vue')
  assert.match(port, /this\.ipc,\s*'query_autopilot_status'/)
  assert.match(port, /runAutopilot\(request: AutopilotRunInput\)/)
  assert.match(port, /type: 'autopilot_run'/)
  assert.match(contracts, /queryAutopilotStatus\(request: ProjectQueryRequest\): Promise<AutopilotStatusProjection>/)
  assert.match(contracts, /runAutopilot\(request: AutopilotRunInput\): Promise<AutopilotRunReport>/)
  assert.match(contracts, /kind: 'VERSION' \| 'CHANGE_REQUEST' \| 'RETCON' \| 'AUTOPILOT'/)
  assert.match(store, /async function runAutopilot/)
  assert.match(store, /async function pauseAutopilot/)
  assert.match(store, /async function cancelAutopilot/)
  assert.match(store, /async function switchProjectMode/)
  assert.match(store, /payload: \{ settings: \{ mode \} \}/)
  assert.match(panel, /data-autopilot-panel/)
  assert.match(panel, /去处理待决定/)
  assert.match(panel, /调整预算/)
  assert.match(panel, /最近自动动作/)
  assert.match(production, /import AutoPilotPanel from/)
  assert.match(production, /<AutoPilotPanel \/>/)
  assert.match(overview, /import AutoPilotPanel from/)
  assert.match(overview, /<AutoPilotPanel \/>/)
  assert.match(creation, /autostart: '1'/)
  assert.match(creation, /自动开始写作/)
  assert.match(history, /value: 'AUTOPILOT', label: '自动驾驶'/)
  assert.match(store, /async function freshProductionForControl/)
  assert.match(production, /store\.autopilotStatus\?\.requiresAuthor/)
  assert.doesNotMatch(production, /if \(store\.pendingDecisionCount > 0\) return/)
})

test('S1-B 反测：自动创作面板不直接插值原始状态码', () => {
  const panel = read('src/ui/components/AutoPilotPanel.vue')
  assert.doesNotMatch(panel, /\{\{\s*(?:status|report|stopInfo)\.(?:mode|status|failureClass|phase)\s*\}\}/)
  assert.doesNotMatch(panel, /JSON\.stringify/)
})
