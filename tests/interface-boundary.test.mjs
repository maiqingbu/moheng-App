import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const root = new URL('../', import.meta.url)
const read = (path) => readFileSync(new URL(path, root), 'utf8')

test('S3-5 interface boundary is documented and backed by contract symbols', () => {
  const doc = read('docs/architecture/LOCAL_TASK_MODEL_GATEWAY_BOUNDARY.md')
  for (const field of ['ProductionModelGateway', 'ProviderAdapter', 'ModelTransport', 'work-run-report.r1', 'query_work_run_report', 'export_work_run_report', 'LOCAL_READ_ONLY_PROJECTION', 'run_autopilot_queue', 'autopilot-queue.r1', 'export_submission_batch', 'submission-batch.r1']) {
    assert.ok(doc.includes(field), `boundary doc must document ${field}`)
  }
  assert.ok(doc.includes('不做服务端重构'))
  assert.ok(doc.includes('不新增表'))

  const production = read('src-tauri/src/production.rs')
  assert.ok(production.includes('pub trait ProductionModelGateway'))
  const provider = read('src-tauri/src/provider.rs')
  assert.ok(provider.includes('pub trait ProviderAdapter'))
  const runtime = read('src-tauri/src/repositories/runtime.rs')
  assert.ok(runtime.includes('pub trait ModelTransport'))

  const commands = read('src-tauri/src/commands.rs')
  assert.ok(commands.includes('pub fn query_work_run_report_impl'))
  assert.ok(commands.includes('pub fn export_work_run_report_impl'))
  assert.ok(commands.includes('query_work_run_report,'))
  assert.ok(commands.includes('export_work_run_report,'))
  assert.ok(commands.includes('pub fn run_autopilot_queue_impl'))
  assert.ok(commands.includes('run_autopilot_queue,'))
  const queue = read('src-tauri/src/autopilot/queue.rs')
  assert.ok(queue.includes('pub const AUTOPILOT_QUEUE_SCHEMA: &str = "autopilot-queue.r1"'))
  assert.ok(queue.includes('EXISTING_PROJECTIONS'))
  assert.ok(commands.includes('pub fn export_submission_batch_impl'))
  assert.ok(commands.includes('export_submission_batch,'))
  const submissionBatch = read('src-tauri/src/submission_batch.rs')
  assert.ok(submissionBatch.includes('pub const SUBMISSION_BATCH_SCHEMA: &str = "submission-batch.r1"'))
  assert.ok(submissionBatch.includes('EXISTING_EXPORT_AND_SUBMISSION_PROJECTIONS'))
  assert.ok(submissionBatch.includes('create_export'))
  const libraryPage = read('src/ui/pages/ProjectLibrary.vue')
  assert.ok(libraryPage.includes('AutoPilotQueuePanel'))
  assert.ok(libraryPage.includes('SubmissionBatchPanel'))
  const batchPanel = read('src/ui/components/SubmissionBatchPanel.vue')
  assert.ok(batchPanel.includes('data-submission-batch'))
  assert.ok(batchPanel.includes('data-submission-batch-start'))
  const exportPort = read('src/infrastructure/tauri/frontendPort.ts')
  assert.ok(exportPort.includes("'export_submission_batch'"))

  const report = read('src-tauri/src/repositories/work_report.rs')
  assert.ok(report.includes('pub const WORK_RUN_REPORT_SCHEMA: &str = "work-run-report.r1"'))
  assert.ok(report.includes('LOCAL_READ_ONLY_PROJECTION'))
  const exportModule = read('src-tauri/src/export.rs')
  assert.ok(exportModule.includes('pub fn write_work_run_report_json'))

  const page = read('src/ui/pages/ProductionCenter.vue')
  assert.ok(page.includes('data-work-run-report'))
  assert.ok(page.includes('data-export-work-run-report'))
  const port = read('src/infrastructure/tauri/frontendPort.ts')
  assert.ok(port.includes("'query_work_run_report'"))
  assert.ok(port.includes("'export_work_run_report'"))
})
