import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { desktop } from './version.mjs'

// The kit assembler uses the Mac build host's zip tools. Work in a throwaway
// repository layout with inert stand-ins for every executable and library.
const kitTest = existsSync('/usr/bin/zip') && existsSync('/usr/bin/unzip') ? test : test.skip
const repo = fileURLToPath(new URL('../..', import.meta.url))
const name = 'Routesmith-Windows-11-x64-checks'
const installer = desktop.installers['windows-2025']
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex')

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'routesmith kit-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const cli = 'scripts/ci/verification-kit.mjs'
  for (const file of [
    cli,
    'package.json',
    'scripts/ci/version.mjs',
    'docs/verification.md',
    'crates/application/src/schedule/native/task.ps1',
    'scripts/ci/install-smoke.ps1',
    'scripts/ci/windows-verification.ps1',
    'scripts/ci/windows-accessibility.ps1',
    'scripts/ci/windows-webview.ps1',
    'scripts/ci/windows-scheduler.ps1',
  ]) {
    mkdirSync(dirname(join(root, file)), { recursive: true })
    copyFileSync(join(repo, file), join(root, file))
  }
  const folder = join(root, 'target/verification', name)
  for (const host of ['preview', 'smoke']) {
    mkdirSync(join(folder, host), { recursive: true })
    writeFileSync(join(folder, host, 'routesmith-desktop.exe'), host)
    writeFileSync(join(folder, host, 'WebView2Loader.dll'), 'loader')
  }
  writeFileSync(join(folder, installer), 'installer')
  const build = () => spawnSync(process.execPath, [cli, 'windows'], { cwd: root, encoding: 'utf8' })
  return { build, folder, zip: folder + '.zip' }
}

kitTest('clean staging creates the script folders and archives only checksummed files', (t) => {
  const { build, folder, zip } = fixture(t)
  writeFileSync(join(folder, 'unrelated.txt'), 'leave out')
  const result = build()
  assert.equal(result.status, 0, result.stderr)
  assert.equal(result.stdout.trim(), sha(readFileSync(zip)) + '  ' + name + '.zip')
  const extract = (file) => execFileSync('/usr/bin/unzip', ['-p', zip, name + '/' + file])
  const instructions = extract('README.md').toString()
  assert(extract('Verify.ps1').toString().includes(`$installer = '${installer}'`))
  assert.match(instructions, /can change and delete real Komoot routes\. Keep it signed out/)
  assert.match(instructions, /Use only the separate offline preview for interactive checks/)
  assert.match(
    instructions,
    /ROUTESMITH_READER_SIZE=1024x720&&set ROUTESMITH_READER_TEXT=150&&preview\\routesmith-desktop\.exe/,
  )
  assert.match(instructions, /1280x800 and 1440x940/)
  assert.match(instructions, /both unit systems/)
  const manifest = extract('SHA256SUMS').toString().trim().split('\n')
  const entries = execFileSync('/usr/bin/unzip', ['-Z1', zip], { encoding: 'utf8' }).trim().split('\n')
  assert.equal(manifest.length, 12)
  const expected = [name + '/SHA256SUMS']
  for (const line of manifest) {
    const [digest, file] = line.split('  ')
    assert.equal(sha(extract(file)), digest, file)
    expected.push(name + '/' + file)
  }
  assert.deepEqual(entries.sort(), expected.sort())
  assert(!entries.includes(name + '/unrelated.txt'))
  assert.deepEqual(
    extract('scripts/ci/task.ps1'),
    readFileSync(join(repo, 'crates/application/src/schedule/native/task.ps1')),
  )
})

kitTest('missing staged files fail before generating scripts or a ZIP', (t) => {
  const { build, folder, zip } = fixture(t)
  rmSync(join(folder, 'smoke/WebView2Loader.dll'))
  const result = build()
  assert.notEqual(result.status, 0)
  assert.match(result.stderr, /Missing or invalid staged file smoke\/WebView2Loader.dll/)
  assert(!existsSync(join(folder, 'scripts')))
  assert(!existsSync(zip))
})

kitTest('an existing ZIP prevents any changes to the staged kit', (t) => {
  const { build, folder, zip } = fixture(t)
  const existing = [zip, join(folder, 'Verify.ps1'), join(folder, 'SHA256SUMS')]
  for (const path of existing) writeFileSync(path, 'keep')
  const result = build()
  assert.notEqual(result.status, 0)
  assert.match(result.stderr, /Move the previous ZIP/)
  for (const path of existing) assert.equal(readFileSync(path, 'utf8'), 'keep')
  assert(!existsSync(join(folder, 'scripts')))
})

kitTest('the portable verifier rejects changed or unlisted files before launch', (t) => {
  if (spawnSync('pwsh', ['-Version']).error?.code === 'ENOENT') return t.skip('Requires PowerShell')
  const { build, folder } = fixture(t)
  const result = build()
  assert.equal(result.status, 0, result.stderr)
  // Only load the file list and Verify.ps1's pure checksum function. Never
  // run the launcher, any signed-in Windows checks, or an installer.
  const script = readFileSync(join(folder, 'Verify.ps1'), 'utf8')
  // PowerShell Core must reject the kit before any installation steps.
  const shellGuard = spawnSync(
    'pwsh',
    [
      '-NoProfile',
      '-NonInteractive',
      '-Command',
      `$env:OS='Windows_NT'; & ./Verify.ps1 -DisposableWindows11`,
    ],
    { cwd: folder, encoding: 'utf8' },
  )
  assert.notEqual(shellGuard.status, 0)
  assert.match(shellGuard.stderr, /unelevated 64-bit Windows PowerShell/)
  const start = script.indexOf('$installer =')
  const end = script.indexOf('function Write-RoutesmithVerification')
  assert(start > 0 && end > start)
  const inspect = () =>
    spawnSync(
      'pwsh',
      [
        '-NoProfile',
        '-NonInteractive',
        '-Command',
        `
      $ErrorActionPreference = 'Stop'
      Set-StrictMode -Version Latest
      $root = $PWD.Path
      $entryScript = Join-Path $root 'Verify.ps1'
      ${script.slice(start, end)}
      (Confirm-RoutesmithKit).Count
    `,
      ],
      { cwd: folder, encoding: 'utf8' },
    )
  const checked = inspect()
  assert.equal(checked.status, 0, checked.stderr)
  assert.equal(checked.stdout.trim(), '12')
  const helper = join(folder, 'scripts/ci/task.ps1')
  const original = readFileSync(helper)
  writeFileSync(helper, 'modified')
  const changed = inspect()
  assert.notEqual(changed.status, 0)
  assert.match(changed.stderr, /Kit verification failed for scripts\/ci\/task.ps1/)
  writeFileSync(helper, original)
  writeFileSync(join(folder, 'preview/extra.dll'), 'unexpected')
  const extra = inspect()
  assert.notEqual(extra.status, 0)
  assert.match(extra.stderr, /unexpected file or link/)
})
