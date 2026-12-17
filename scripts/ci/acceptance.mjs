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

// The connected desktop and worker need no account, preview or signing
// configuration at build time. Environment names are case-insensitive on Windows.
export function packagingEnvironment(source) {
  const env = { ...source }
  for (const name of Object.keys(env)) {
    if (/^(APPLE_|TAURI_SIGNING_|WINDOWS_CERTIFICATE|WINDOWS_SIGNING|ROUTESMITH_|KOMOOT_|VITE_)/i.test(name))
      delete env[name]
  }
  return env
}
