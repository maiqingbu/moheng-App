import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const read = relative => fs.readFileSync(path.join(root, relative), 'utf8')

test('B02 capability coverage has no exposed backend-only aliases', () => {
  const contracts = read('src/application/contracts.ts')
  const commands = read('src-tauri/src/commands.rs')
  const production = read('src/ui/pages/ProductionCenter.vue')
  const productCommands = contracts.match(/export type CommandType =([\s\S]*?)\n\nexport interface CommandRequest/)?.[1] ?? ''
  assert.match(productCommands, /'opening_evaluate'/)
  assert.match(productCommands, /'book_plan_revise'/)
  assert.doesNotMatch(productCommands, /planning_finalize_book_plan/)
  assert.doesNotMatch(productCommands, /signing_retry/)
  assert.match(commands, /planning_finalize_book_plan.*INTERNAL_COMPAT|INTERNAL_COMPAT.*planning_finalize_book_plan/s)
  assert.match(commands, /signing_retry.*INTERNAL_COMPAT|INTERNAL_COMPAT.*signing_retry/s)
  assert.equal((production.match(/type:\s*'opening_evaluate'/g) ?? []).length, 1)
  assert.equal((production.match(/type:\s*'book_plan_revise'/g) ?? []).length, 1)
})

test('B02 every product command has a payload contract', () => {
  const contracts = read('src/application/contracts.ts')
  const schema = JSON.parse(read('contracts/schemas/command/command-payloads-r1.schema.json'))
  const productCommands = contracts.match(/export type CommandType =([\s\S]*?)\n\nexport interface CommandRequest/)?.[1] ?? ''
  const listed = [...productCommands.matchAll(/'([a-z0-9_]+)'/g)].map(match => match[1])
  const declared = new Set(schema.properties.commandType.enum)
  assert.deepEqual(listed.filter(command => !declared.has(command)), [])
  assert.equal(listed.length, 68)
  assert.equal(declared.size, 74)
  assert.ok(declared.has('planning_finalize_book_plan'))
  assert.ok(declared.has('signing_retry'))
  assert.ok(declared.has('autopilot_run'))
})

test('B02 every product command has a backend handler', () => {
  const contracts = read('src/application/contracts.ts')
  const commands = read('src-tauri/src/commands.rs')
  const productCommands = contracts.match(/export type CommandType =([\s\S]*?)\n\nexport interface CommandRequest/)?.[1] ?? ''
  const listed = [...productCommands.matchAll(/'([a-z0-9_]+)'/g)].map(match => match[1])
  const missing = listed.filter(command => !commands.includes(`"${command}"`))
  assert.deepEqual(missing, [])
  assert.doesNotMatch(
    productCommands,
    /'market_pulse_refresh'|'book_plan_create'|'volume_plan_build'|'volume_production_start'|'volume_production_pause'|'revision_request'/,
  )
})
