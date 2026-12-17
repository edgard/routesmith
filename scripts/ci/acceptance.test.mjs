import { test } from 'node:test'
import assert from 'node:assert/strict'
import { packagingEnvironment, verifyNativeRun } from './acceptance.mjs'

test('native acceptance requires distinct cases and final workflow confirmation', () => {
  const lines = ['Offline WebView smoke test reached step 9', 'Offline WebView: 12/12 layout cases passed']
  for (const [width, height] of [
    [1440, 940],
    [1280, 800],
    [1024, 720],
  ]) {
    for (const spec of ['metric, 100', 'metric, 150', 'imperial, 100', 'imperial, 150']) {
      lines.push(`Testing WebView ${width} x ${height}, ${spec}% text`)
    }
  }
  verifyNativeRun(lines, 0)
  assert.throws(() => verifyNativeRun(lines, 1))
  assert.throws(() => verifyNativeRun([], 0))
  for (const index of lines.keys()) {
    assert.throws(() => verifyNativeRun(lines.with(index, lines[(index + 1) % lines.length]), 0))
  }
})

const head = 'a'.repeat(40)
const approved = {
  GITHUB_ACTIONS: 'true',
  GITHUB_EVENT_NAME: 'workflow_dispatch',
  GITHUB_SHA: head,
  ROUTESMITH_MACOS_ACCEPTED_SHA: head,
  ROUTESMITH_WINDOWS_ACCEPTED_SHA: head,
  ROUTESMITH_LINUX_ACCEPTED_SHA: head,
}

test('default installers cannot inherit permissions or signing material', () => {
  const env = packagingEnvironment(
    {
      ...approved,
      ROUTESMITH_BUILD_SHA: head,
      Routesmith_Untrusted: 'test',
      APPLE_ID: 'test',
      WINDOWS_CERTIFICATE: 'test',
    },
    false,
  )
  assert.deepEqual(Object.keys(env), ['GITHUB_ACTIONS', 'GITHUB_EVENT_NAME', 'GITHUB_SHA'])
})

test('promotion requires all target records, manual dispatch and an identical checkout', () => {
  const build = (overrides = {}, revision = head) =>
    packagingEnvironment({ ...approved, ...overrides }, true, revision)
  for (const key of Object.keys(approved)) {
    assert.throws(() => build({ [key]: undefined }))
    assert.throws(() => build({ [key]: 'b'.repeat(40) }))
  }
  assert.throws(() => build({ GITHUB_EVENT_NAME: 'push' }))
  assert.throws(() => build({}, 'b'.repeat(40)))
  for (const invalid of ['', '0'.repeat(40), 'a'.repeat(7), head.toUpperCase()])
    assert.throws(() => build({ GITHUB_SHA: invalid }, invalid))
  assert.deepEqual(build(), { ...approved, ROUTESMITH_BUILD_SHA: head })
})
