// Assemble only the staged test hosts and installer. Never package a whole
// build directory, its Cargo cache or a local test profile.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { chmodSync, copyFileSync, lstatSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { desktop } from './version.mjs'

const root = fileURLToPath(new URL('../..', import.meta.url))
const output = join(root, 'target', 'verification')
const platform = process.argv[2]
assert(['mac', 'windows'].includes(platform), 'Choose mac or windows')
const mac = platform === 'mac'
const unsigned = mac && process.argv[3] === '--unsigned-preview'
assert.equal(process.argv.length, unsigned ? 4 : 3, 'Unexpected options for the selected platform')
const name = 'Routesmith-' + (mac ? 'macOS-universal' : 'Windows-11-x64') + '-checks'
const folder = join(output, name)
const zip = name + '.zip'
// Refuse repeat builds before replacing any part of the existing kit.
const stat = (path) => lstatSync(path, { throwIfNoEntry: false })
assert(!stat(join(output, zip)), 'Move the previous ZIP before creating a new one')
assert(stat(folder)?.isDirectory(), 'Expected a staged kit directory')
const installer = mac ? 'installer/' + desktop.installers['macos-15'] : desktop.installers['windows-2025']
const app = 'Routesmith Preview.app/Contents/'
const runner = mac ? 'Verify.command' : 'Verify.ps1'
const files = [
  'README.md',
  installer,
  runner,
  ...(mac
    ? [
        'scripts/ci/install-smoke.sh',
        'bin/CheckLayouts',
        'bin/visible-window',
        ...(unsigned ? [] : [app + '_CodeSignature/CodeResources']),
        app + 'MacOS/routesmith-desktop',
        app + 'Resources/icon.icns',
        app + 'Info.plist',
      ]
    : [
        'scripts/ci/windows-webview.ps1',
        'scripts/ci/windows-accessibility.ps1',
        'scripts/ci/windows-scheduler.ps1',
        'scripts/ci/task.ps1',
        'scripts/ci/install-smoke.ps1',
        'preview/routesmith-desktop.exe',
        'preview/WebView2Loader.dll',
        'smoke/routesmith-desktop.exe',
        'smoke/WebView2Loader.dll',
      ]),
].sort()
const staged = (file) => join(folder, file)
if (unsigned) {
  assert(!stat(staged(app + '_CodeSignature')), 'Stage a clean preview built with --no-sign')
  const identifier = execFileSync(
    'plutil',
    ['-extract', 'CFBundleIdentifier', 'raw', staged(app + 'Info.plist')],
    { encoding: 'utf8' },
  )
  assert.equal(identifier.trim(), 'org.routesmith.desktop.preview')
}
const scripts = files.filter((path) => path.startsWith('scripts/'))
const generated = new Set(['README.md', 'SHA256SUMS', runner, ...scripts])
for (const path of [...files, 'SHA256SUMS']) {
  const entry = stat(staged(path))
  if (generated.has(path)) {
    assert(!entry || (entry.isFile() && entry.nlink === 1), 'Unsafe kit output ' + path)
  } else {
    assert(entry?.isFile() && entry.size > 0, 'Missing or invalid staged file ' + path)
  }
}
for (const path of ['scripts', 'scripts/ci']) {
  const entry = stat(staged(path))
  if (entry) assert(entry.isDirectory(), 'Invalid kit directory ' + path)
  else mkdirSync(staged(path))
}
for (const path of scripts) {
  const source = path === 'scripts/ci/task.ps1' ? 'crates/application/src/schedule/native/task.ps1' : path
  copyFileSync(join(root, source), staged(path))
}
const launcher = join(root, 'scripts/ci', mac ? 'mac-verification.command' : 'windows-verification.ps1')
if (mac) copyFileSync(launcher, staged(runner))
else {
  // Pin the exact expected installer before hashing the launcher. Never
  // infer it from untrusted files on the destination computer.
  const template = readFileSync(launcher, 'utf8')
  assert.equal(template.split('@INSTALLER@').length, 2)
  writeFileSync(staged(runner), template.replace('@INSTALLER@', installer))
}
if (mac) {
  chmodSync(staged(runner), 0o755)
  for (const bin of ['bin/visible-window', 'bin/CheckLayouts', app + 'MacOS/routesmith-desktop']) {
    for (const arch of ['arm64', 'x86_64']) execFileSync('lipo', [staged(bin), '-verify_arch', arch])
    if (!unsigned) execFileSync('codesign', ['--verify', '--strict', staged(bin)])
  }
  if (!unsigned) {
    execFileSync('codesign', ['--verify', '--deep', '--strict', staged('Routesmith Preview.app')])
  }
}

const instructions = mac
  ? `
Use a fresh signed-in test session on macOS 14 or newer. Compare the ZIP's SHA-256 with the separately provided checksum using shasum -a 256. Extract it locally. Run Verify.command in Terminal. It mounts the DMG read-only, copies the installed app into a temporary profile, observes its window and removes the test copy. It then runs the offline workflow in WebKit. It prints the report location.

After the automated checks, open Routesmith Preview.app and use VoiceOver with the offline library.`
  : `
Use a fresh disposable Windows 11 x64 desktop with WebView2 installed. Compare the ZIP's Get-FileHash -Algorithm SHA256 result with the separately provided checksum. Extract it to an empty local folder. Before opening the preview, run this command in an unelevated 64-bit Windows PowerShell from the extracted kit folder.

    .\\Verify.ps1 -DisposableWindows11

The script installs and removes Routesmith for this user, leaving test markers in the private data directory. It creates a temporary task in a uniquely named Task Scheduler folder, checks the next run time, disables and reschedules the task, then removes the task and folder. It never starts the task or the Routesmith worker for a sync. If the check fails, record the error without elevating privileges. The script also checks UI Automation in the offline preview and runs the workflow in WebView2. It prints the report location in the temporary directory.

After the automated checks, open preview\\routesmith-desktop.exe and use NVDA with the offline library. In the disposable profile, apply a contrast theme under Settings > Accessibility > Contrast themes. Return to the preview and verify that the title bar follows the system colors and that the title and window controls remain legible. Switch the contrast theme back to None and check that the green title bar returns. Record the results and discard the test profile afterward.`
const preview = mac
  ? `    ROUTESMITH_READER_SIZE=1024x720 ROUTESMITH_READER_TEXT=150 "./Routesmith Preview.app/Contents/MacOS/routesmith-desktop"`
  : String.raw`    cmd.exe /d /c "set ROUTESMITH_READER_SIZE=1024x720&&set ROUTESMITH_READER_TEXT=150&&preview\routesmith-desktop.exe"`
const walkthrough = readFileSync(join(root, 'docs/verification.md'), 'utf8')
  .split('\n')
  .filter((line) => /^[1-3]\. /.test(line))
  .join('\n')
writeFileSync(
  staged('README.md'),
  `# Routesmith desktop verification

Use a test display with at least 1440 × 940 logical pixels. These builds are unsigned for distribution. If platform protection blocks a binary or script, stop and record the result. Do not disable system protections.

The installer contains the connected app, which can change and delete real Komoot routes. Keep it signed out and leave scheduled sync off. Use only the separate offline preview for interactive checks. Leave the test windows open until the report confirms completion.
${instructions}

## Manual screen reader checks

Quit the preview between sessions. From the extracted kit folder, start the compact preview with 150% text and reduced motion using this command in ${mac ? 'Terminal' : 'Windows PowerShell'}. It affects only this launch.

${preview}

Repeat with 1280x800 and 1440x940. For standard text, replace 150 with 100. Allow extra space for desktop controls and record any size constrained by your display. In each session use Settings > Library & data > Distance and elevation to check both unit systems. Save changes and return to the library each time.

${walkthrough}

Record the system, architecture, scaling, screen reader and its version along with the observed results. Keep the report private. This kit never submits a report.
`,
)
const sha = (path) => createHash('sha256').update(readFileSync(path)).digest('hex')
const sums = files.map((file) => {
  const entry = lstatSync(staged(file))
  assert(entry.isFile() && entry.size > 0)
  return sha(staged(file)) + '  ' + file
})
writeFileSync(staged('SHA256SUMS'), sums.join('\n') + '\n')
files.push('SHA256SUMS')
execFileSync('/usr/bin/zip', ['-Xq', zip, ...files.map((file) => name + '/' + file)], { cwd: output })
execFileSync('/usr/bin/unzip', ['-tq', zip], { cwd: output })
console.log(sha(join(output, zip)) + '  ' + zip)
