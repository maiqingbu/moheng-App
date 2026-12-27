import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8')

test('R10-03 half-wired tables are explicitly frozen with regression guards', () => {
  const tableMap = read('docs/development/TABLE_MAP.md')
  for (const table of ['canon_timepoints', 'planning_state_ledger_index', 'quality_trend_projection']) {
    const row = tableMap.split('\n').find(line => line.startsWith(`| \`${table}\` |`))
    assert.ok(row, `${table} row exists`)
    assert.match(row, /FROZEN/, `${table} must be explicitly frozen in TABLE_MAP`)
  }
  const narrative = read('src-tauri/src/repositories/narrative.rs')
  assert.match(narrative, /COALESCE\(\(SELECT tp\.story_time FROM canon_timepoints[\s\S]*canon_events e[\s\S]*e\.story_time/)
  assert.doesNotMatch(narrative, /INSERT\s+INTO\s+canon_timepoints/i)

  const health = read('src-tauri/src/repositories/health.rs')
  assert.match(health, /WITH current_receipts AS/)
  assert.match(health, /legacy_samples AS[\s\S]*NOT EXISTS \(\s*SELECT 1 FROM current_receipts/)
  assert.match(health, /json_extract\(p\.payload_json,'\$\.qualityScore'\)/)

  const ops = read('src-tauri/src/repositories/ops.rs')
  const lifecycle = read('src-tauri/src/repositories/volume_lifecycle.rs')
  assert.match(ops, /planning_state_ledger_index/)
  assert.match(lifecycle, /planning_state_ledger_index[\s\S]*'\[\]','\[\]','\[\]'/)
  assert.match(lifecycle, /frozen at `\[\]` by design/i)
  assert.match(tableMap, /已冻结（2026-12-22 P1-07）/)
})
