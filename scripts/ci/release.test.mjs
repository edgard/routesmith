import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { linkSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { installerChecksums, releasePlan } from './release.mjs'
import { desktop, desktopVersion } from './version.mjs'

const source = (path) => readFileSync(new URL('../../' + path, import.meta.url), 'utf8')
const cli = fileURLToPath(new URL('release.mjs', import.meta.url))
function temporary(t) {
  const dir = mkdtempSync(join(tmpdir(), 'routesmith release-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  return dir
}

test('the desktop, worker, workspace and lockfiles agree on the version', () => {
  const npm = JSON.parse(source('package-lock.json'))
  const tauri = JSON.parse(source('src-tauri/tauri.conf.json'))
  assert.equal(tauri.version, desktop.version)
  assert.equal(tauri.bundle.macOS.minimumSystemVersion, '14.0')
  assert.equal(npm.version, desktop.version)
  assert.equal(npm.packages[''].version, desktop.version)
  assert.equal(source('Cargo.toml').match(/^version = "([^"]+)"$/m)[1], desktop.version)
  const crates = [...source('Cargo.lock').matchAll(/name = "(routesmith-[a-z]+)"\r?\nversion = "([^"]+)"/g)]
  for (const name of ['routesmith-desktop', 'routesmith-worker']) {
    assert(crates.some(([, id]) => id === name))
  }
  for (const [, name, version] of crates) assert.equal(version, desktop.version, name)
})

test('stable download links and reviewed notes name the packaged installers', () => {
  if (desktop.prerelease) return
  const readme = source('README.md')
  const notesPath = 'docs/releases/' + desktop.tag + '.md'
  const notes = source(notesPath)
  const guide = source('docs/release.md')
  assert(readme.includes('href="' + notesPath + '"'))
  assert(guide.includes('commits/' + desktop.tag))
  for (const [, ref] of notes.matchAll(/github\.com\/edgard\/routesmith\/blob\/([^/]+)\//g)) {
    assert.equal(ref, desktop.tag)
  }
  for (const name of Object.values(desktop.installers)) {
    assert(readme.includes('https://github.com/edgard/routesmith/releases/download/' + desktop.tag + '/' + name))
    assert(notes.includes(name))
    assert(guide.includes(name))
  }
})

test('candidate filenames use SemVer while native versions sort before stable', () => {
  const rc = desktopVersion('1.2.1-rc.12')
  assert.equal(rc.tag, 'v1.2.1-rc.12')
  assert.equal(rc.prerelease, true)
  assert.equal(rc.stable, '1.2.1')
  assert.equal(rc.macBuild, '1.2.1fc12')
  assert.equal(rc.debVersion, '1.2.1~rc.12')
  assert.deepEqual(Object.values(rc.installers).sort(), [
    'Routesmith_1.2.1-rc.12_amd64.deb',
    'Routesmith_1.2.1-rc.12_universal.dmg',
    'Routesmith_1.2.1-rc.12_x64-setup.exe',
  ])
  const stable = desktopVersion(rc.stable)
  assert.equal(stable.prerelease, false)
  assert.equal(stable.macBuild, stable.version)
  assert.equal(stable.debVersion, stable.version)
  for (const version of ['v1', '1.0', '1.0.0-rc.0', '1.0.0-rc.256', '1.0.0\n', '../bin', '1.0.0+build']) {
    assert.throws(() => desktopVersion(version))
  }
})

test('only an explicit dispatch on master can request publication of this version', (t) => {
  const approved = {
    GITHUB_EVENT_NAME: 'workflow_dispatch',
    GITHUB_REPOSITORY: 'edgard/routesmith',
    GITHUB_REF: 'refs/heads/master',
    RELEASE_TAG: desktop.tag,
    PUBLISH: 'true',
  }
  const expected = `tag=${desktop.tag}\nprerelease=${desktop.prerelease}\n`
  assert.equal(releasePlan(approved), expected)
  const dryRun = { ...approved, GITHUB_REF: 'refs/heads/codex-desktop-verification', PUBLISH: 'false' }
  const output = join(temporary(t), 'output')
  execFileSync(process.execPath, [cli, 'plan'], { env: { ...process.env, ...dryRun, GITHUB_OUTPUT: output } })
  assert.equal(readFileSync(output, 'utf8'), expected)
  for (const bad of [
    { GITHUB_EVENT_NAME: 'push' },
    { GITHUB_EVENT_NAME: 'pull_request' },
    { GITHUB_REPOSITORY: 'fork/routesmith' },
    { GITHUB_REF: dryRun.GITHUB_REF },
    { RELEASE_TAG: 'v0.9.0' },
    { RELEASE_TAG: desktop.tag + '\nprerelease=false' },
    { PUBLISH: undefined },
  ]) {
    assert.throws(() => releasePlan({ ...approved, ...bad }))
  }
})

test('the manifest binds exactly three fresh installer files and cannot overwrite a prior result', (t) => {
  const dir = temporary(t)
  const names = Object.values(desktop.installers).sort()
  const expected = names
    .map((name) => createHash('sha256').update(name).digest('hex') + '  ' + name + '\n')
    .join('')
  for (const name of names) {
    assert.throws(() => installerChecksums(dir))
    writeFileSync(join(dir, name), name)
  }
  const first = join(dir, names[0])
  writeFileSync(first, '')
  assert.throws(() => installerChecksums(dir))
  writeFileSync(first, 'changed')
  assert.notEqual(installerChecksums(dir), expected)
  writeFileSync(first, names[0])
  const other = join(temporary(t), 'link')
  linkSync(first, other)
  assert.throws(() => installerChecksums(dir))
  rmSync(other)
  const manifest = join(dir, 'SHA256SUMS')
  execFileSync(process.execPath, [cli, 'checksums', dir])
  assert.equal(readFileSync(manifest, 'utf8'), expected)
  assert.throws(() => installerChecksums(dir))
})
