import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'

const root = path.resolve(import.meta.dirname, '..')
const workspace = fs.readFileSync(path.join(root, 'src/ui/pages/VolumeWorkspace.vue'), 'utf8')
const productLanguage = fs.readFileSync(path.join(root, 'src/ui/presentation/productLanguage.ts'), 'utf8')

test('B09 cross-volume workspace renders backend lifecycle truth', () => {
  for (const marker of [
    'routeReplans', 'validationStatus', 'newVersion', 'latestHandoff',
    'fromVolumeId', 'toVolumeId', 'handoffStatus', 'unresolvedResponsibilities',
    'closeReadiness',
  ]) assert.match(workspace, new RegExp(marker), marker)
  assert.match(workspace, /statusLabel\(item\.status \?\? 'OPEN'\)/)
  assert.match(productLanguage, /SUSPENDED:\s*'[^']+'/)
})

test('B09 only an outgoing handoff suppresses creation of the next volume', () => {
  assert.match(workspace, /handoff\?\.fromVolumeId === volumeId\.value/)
  assert.match(workspace, /!handoffDestinationId && nextVolumePlan/)
  assert.match(workspace, /volumeId: handoffDestinationId/)
})

test('B09 unmet close conditions give the author a clear exit to write or adjust routes', () => {
  assert.match(workspace, /data-close-author-exit/)
  assert.match(workspace, /继续写作下一章/)
  assert.match(workspace, /查看分卷规划/)
  assert.match(workspace, /name: 'production'/)
  assert.match(workspace, /name: 'volumes'/)
})
