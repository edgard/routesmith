import assert from 'node:assert/strict'

// Closing the last window can exit normally even if the driver never ran.
export function verifyNativeRun(lines, exitCode) {
  assert.equal(exitCode, 0, 'Native WebView process failed')
  const expected = new Set([
    'Offline WebView smoke test reached step 9',
    'Offline WebView: 12/12 layout cases passed',
  ])
  for (const viewport of ['1440 x 940', '1280 x 800', '1024 x 720'])
    for (const units of ['metric', 'imperial'])
      for (const size of [100, 150]) expected.add(`Testing WebView ${viewport}, ${units}, ${size}% text`)
  for (const line of lines) expected.delete(line)
  assert.equal(expected.size, 0, 'Missing native proof for ' + [...expected].join(', '))
}

// Only a requested promotion may supply Cargo with acceptance records.
// The unsigned test build must stay read-only even on an already approved ref.
export function packagingEnvironment(source, accepted, head) {
  const env = { ...source }
  for (const name of Object.keys(env)) {
    if (/^(APPLE_|TAURI_SIGNING_|WINDOWS_CERTIFICATE|WINDOWS_SIGNING|ROUTESMITH_)/i.test(name))
      delete env[name]
  }
  if (!accepted) return env
  assert.equal(env.GITHUB_ACTIONS, 'true')
  assert.equal(env.GITHUB_EVENT_NAME, 'workflow_dispatch')
  assert.match(head, /^(?!0{40}$)[a-f0-9]{40}$/)
  assert.equal(env.GITHUB_SHA, head, 'The checkout differs from the requested revision')
  env.ROUTESMITH_BUILD_SHA = head
  for (const platform of ['MACOS', 'WINDOWS', 'LINUX']) {
    const key = 'ROUTESMITH_' + platform + '_ACCEPTED_SHA'
    assert.equal(source[key], head, 'Missing or stale ' + platform + ' acceptance')
    env[key] = source[key]
  }
  return env
}
