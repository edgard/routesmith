// Unsigned package verification only. The installer lives below CARGO_TARGET_DIR
// and the generated config leaves dev, smoke and synthetic builds unchanged.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import { packagedFrontend, packagingEnvironment } from './acceptance.mjs'
import { desktop } from './version.mjs'

const root = fileURLToPath(new URL('../..', import.meta.url))
const app = JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8'))
assert.equal(app.version, desktop.version)
assert.equal(app.bundle.macOS.minimumSystemVersion, '14.0')
const target = resolve(process.env.CARGO_TARGET_DIR || join(root, 'target'))
const stage = join(target, 'desktop-packaging')
const sidecar = join(stage, 'routesmith-worker')
const exe = process.platform === 'win32' ? '.exe' : ''
const system = {
  darwin: {
    target: 'universal-apple-darwin',
    targets: ['aarch64-apple-darwin', 'x86_64-apple-darwin'],
    bundles: ['app', 'dmg'],
  },
  win32: { target: 'x86_64-pc-windows-msvc', bundles: ['nsis'] },
  linux: { target: 'x86_64-unknown-linux-gnu', bundles: ['deb'] },
}[process.platform]
assert(system, 'Use a native desktop runner')
const bundleDir = join(target, system.target, 'release', 'bundle')
assert.equal(process.argv.length, 2, 'The unsigned package build takes no arguments')
const env = {
  ...packagingEnvironment(process.env),
  CI: 'true',
  CARGO_TARGET_DIR: target,
  ...(system.targets && { MACOSX_DEPLOYMENT_TARGET: app.bundle.macOS.minimumSystemVersion }),
}
const run = (program, ...args) => execFileSync(program, args, { cwd: root, env, stdio: 'inherit' })
const read = (program, ...args) => execFileSync(program, args, { cwd: root, env, encoding: 'utf8' }).trim()
const binary = (arch) => sidecar + '-' + arch + exe

const { frontendDist, outDir } = packagedFrontend(root, stage)
const config = {
  build: { beforeBuildCommand: null, frontendDist },
  bundle: {
    targets: system.bundles,
    publisher: 'Routesmith',
    shortDescription: 'Organize and review planned Komoot routes.',
    externalBin: [sidecar],
    ...(process.platform === 'win32' && {
      windows: {
        allowDowngrades: false,
        webviewInstallMode: { type: 'downloadBootstrapper', silent: true },
        nsis: { installMode: 'currentUser', installerHooks: join(root, 'scripts', 'ci', 'worker.nsh') },
      },
    }),
    ...(process.platform === 'linux' && {
      linux: {
        deb: {
          // Tauri adds the GTK and WebKitGTK dependencies on Linux.
          depends: ['libdbus-1-3', 'libnotify-bin', 'libayatana-appindicator3-1'],
        },
      },
    }),
  },
}

function packageDesktop() {
  mkdirSync(stage, { recursive: true })
  if (system.targets) {
    const infoPlist = join(stage, 'version.plist')
    run('/usr/bin/plutil', '-create', 'xml1', infoPlist)
    run('/usr/bin/plutil', '-insert', 'CFBundleShortVersionString', '-string', desktop.stable, infoPlist)
    config.bundle.macOS = { infoPlist, bundleVersion: desktop.macBuild }
  }
  const override = join(stage, 'package.json')
  writeFileSync(override, JSON.stringify(config))
  for (const arch of system.targets ?? [system.target]) {
    run('cargo', 'build', '--frozen', '--release', '-p', 'routesmith-worker', '--target', arch)
    copyFileSync(join(target, arch, 'release', 'routesmith-worker' + exe), binary(arch))
  }
  if (system.targets) {
    run('lipo', '-create', ...system.targets.map(binary), '-output', binary(system.target))
  }
  run(process.execPath, join(root, 'node_modules/vite/bin/vite.js'), 'build', '--outDir', outDir)
  assert(statSync(join(outDir, 'index.html')).size > 0)
  run(
    process.execPath,
    join(root, 'node_modules/@tauri-apps/cli/tauri.js'),
    'build',
    '--ci',
    '--no-sign',
    '--target',
    system.target,
    '--config',
    override,
    '--bundles',
    system.bundles.join(','),
    '--',
    '--frozen',
  )
}

function artifact(name, filename) {
  const item = join(bundleDir, name, filename)
  assert(statSync(item).size > 0)
  return item
}

function debianVersion(deb) {
  const current = read('dpkg-deb', '--field', deb, 'Version')
  if (current === desktop.debVersion) return
  assert.equal(current, desktop.version)
  const unpacked = mkdtempSync(join(stage, 'deb-'))
  try {
    run('dpkg-deb', '--raw-extract', deb, unpacked)
    const control = join(unpacked, 'DEBIAN', 'control')
    const fields = readFileSync(control, 'utf8')
    writeFileSync(control, fields.replace(/^Version: .+$/m, 'Version: ' + desktop.debVersion))
    run('dpkg-deb', '--root-owner-group', '--build', unpacked, deb)
  } finally {
    rmSync(unpacked, { recursive: true, force: true })
  }
}

function verifyPackage() {
  switch (process.platform) {
    case 'darwin': {
      const contents = join(artifact('macos', 'Routesmith.app'), 'Contents')
      const field = (name) => read('/usr/bin/plutil', '-extract', name, 'raw', join(contents, 'Info.plist'))
      assert.equal(field('LSMinimumSystemVersion'), app.bundle.macOS.minimumSystemVersion)
      assert.equal(field('CFBundleShortVersionString'), desktop.stable)
      assert.equal(field('CFBundleVersion'), desktop.macBuild)
      const main = field('CFBundleExecutable')
      for (const name of [main, 'routesmith-worker']) {
        const path = join(contents, 'MacOS', name)
        assert(statSync(path).mode & 0o111)
        assert.deepEqual(read('lipo', '-archs', path).split(/\s+/).sort(), ['arm64', 'x86_64'])
      }
      run('/usr/bin/hdiutil', 'verify', artifact('dmg', desktop.installers['macos-15']))
      break
    }
    case 'win32': {
      const contents = read('7z', 'l', artifact('nsis', desktop.installers['windows-2025']))
      assert.match(contents, /routesmith-worker\.exe/i)
      assert.match(contents, /routesmith(?:-desktop)?\.exe/i)
      break
    }
    case 'linux': {
      const deb = artifact('deb', desktop.installers['ubuntu-24.04'])
      debianVersion(deb)
      assert.equal(read('dpkg-deb', '--field', deb, 'Version'), desktop.debVersion)
      if (desktop.prerelease) run('dpkg', '--compare-versions', desktop.debVersion, 'lt', desktop.stable)
      assert.equal(read('dpkg-deb', '--field', deb, 'Architecture'), 'amd64')
      const deps = read('dpkg-deb', '--field', deb, 'Depends')
      for (const name of ['libwebkit2gtk-4.1-0', 'libgtk-3-0', ...config.bundle.linux.deb.depends]) {
        assert(deps.includes(name), 'Missing package dependency ' + name)
      }
      const files = read('dpkg-deb', '--contents', deb)
      assert.match(files, /usr\/bin\/routesmith-worker\s*$/m)
      assert.match(files, /usr\/bin\/routesmith(?:-desktop)?\s*$/m)
      assert.match(files, /usr\/share\/applications\/.*\.desktop/)
    }
  }
  console.log('Verified unsigned desktop packages in', bundleDir)
}

packageDesktop()
verifyPackage()
