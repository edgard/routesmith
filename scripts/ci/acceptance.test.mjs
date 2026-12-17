import { test } from 'node:test'
import assert from 'node:assert/strict'
import { posix, win32 } from 'node:path'
import { packagedFrontend, packagingEnvironment, verifyNativeRun } from './acceptance.mjs'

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

test('unsigned builds need only the local toolchain environment', () => {
  const toolchain = { PATH: '/bin', CARGO_TARGET_DIR: '/tmp/build' }
  assert.deepEqual(packagingEnvironment(toolchain), toolchain)
})

test('packaging strips account, preview and signing variables without mutating the caller', () => {
  const source = Object.freeze({
    PATH: '/bin',
    GITHUB_EVENT_NAME: 'push',
    Routesmith_QA_Account: 'test',
    ROUTESMITH_NATIVE_ACCEPTANCE: '1',
    KOMOOT_TOKEN: 'test',
    VITE_KOMOOT_TOKEN: 'test',
    APPLE_ID: 'test',
    TAURI_SIGNING_PRIVATE_KEY: 'test',
    Windows_Certificate: 'test',
    WINDOWS_SIGNING_KEY: 'test',
  })
  assert.deepEqual(packagingEnvironment(source), { PATH: '/bin', GITHUB_EVENT_NAME: 'push' })
})

test('Tauri embeds the directory Vite built even with a Windows drive or separate Cargo target', () => {
  for (const [paths, root, target, expected] of [
    [win32, 'D:/a/routesmith/routesmith', 'D:/a/routesmith/routesmith/target', '../target/desktop-packaging/dist'],
    [win32, 'C:/my project', 'D:/builds', '../dist'],
    [posix, '/work/app', '/work/shared', '../../shared/desktop-packaging/dist'],
  ]) {
    const { frontendDist, outDir } = packagedFrontend(root, paths.join(target, 'desktop-packaging'), paths)
    assert.equal(frontendDist, expected)
    assert.equal(URL.canParse(frontendDist), false)
    assert.equal(paths.resolve(root, 'src-tauri', frontendDist), outDir)
  }
})
