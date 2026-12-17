// Unsigned package verification only. Build outputs live below CARGO_TARGET_DIR
// and the generated config leaves dev, smoke and synthetic builds unchanged.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readdirSync, statSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import { packagingEnvironment } from './acceptance.mjs'

const root = fileURLToPath(new URL('../..', import.meta.url))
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
const accepted = process.argv[2] === '--accepted'
assert.deepEqual(process.argv.slice(2), accepted ? ['--accepted'] : [])
const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim()
const env = {
  ...packagingEnvironment(process.env, accepted, accepted ? git('rev-parse', 'HEAD') : ''),
  CI: 'true',
  CARGO_TARGET_DIR: target,
}
if (accepted) assert.equal(git('status', '--porcelain'), '', 'Release checkout must be clean')
const run = (program, ...args) => execFileSync(program, args, { cwd: root, env, stdio: 'inherit' })
const read = (program, ...args) => execFileSync(program, args, { cwd: root, env, encoding: 'utf8' }).trim()
const binary = (arch) => sidecar + '-' + arch + exe

const config = {
  build: { beforeBuildCommand: null, frontendDist: join(stage, 'dist') },
  bundle: {
    targets: system.bundles,
    publisher: 'Routesmith',
    shortDescription: 'Organize and review planned Komoot routes.',
    externalBin: [sidecar],
    ...(process.platform === 'win32' && {
      windows: {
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
  const override = join(stage, 'package.json')
  writeFileSync(override, JSON.stringify(config))
  for (const arch of system.targets ?? [system.target]) {
    run('cargo', 'build', '--frozen', '--release', '-p', 'routesmith-worker', '--target', arch)
    copyFileSync(join(target, arch, 'release', 'routesmith-worker' + exe), binary(arch))
  }
  if (system.targets) {
    run('lipo', '-create', ...system.targets.map(binary), '-output', binary(system.target))
  }
  run(
    process.execPath,
    join(root, 'node_modules/vite/bin/vite.js'),
    'build',
    '--outDir',
    config.build.frontendDist,
  )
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

function artifact(name, suffix) {
  const folder = join(bundleDir, name)
  const items = readdirSync(folder).filter((file) => file.endsWith(suffix))
  assert.equal(items.length, 1, 'Expected one fresh ' + suffix + ' package')
  const item = join(folder, items[0])
  assert(statSync(item).size > 0)
  return item
}

function verifyPackage() {
  switch (process.platform) {
    case 'darwin': {
      const contents = join(artifact('macos', '.app'), 'Contents')
      const main = read(
        '/usr/bin/plutil',
        '-extract',
        'CFBundleExecutable',
        'raw',
        join(contents, 'Info.plist'),
      )
      for (const name of [main, 'routesmith-worker']) {
        const path = join(contents, 'MacOS', name)
        assert(statSync(path).mode & 0o111)
        assert.deepEqual(read('lipo', '-archs', path).split(/\s+/).sort(), ['arm64', 'x86_64'])
      }
      run('/usr/bin/hdiutil', 'verify', artifact('dmg', '.dmg'))
      break
    }
    case 'win32': {
      const contents = read('7z', 'l', artifact('nsis', '.exe'))
      assert.match(contents, /routesmith-worker\.exe/i)
      assert.match(contents, /routesmith(?:-desktop)?\.exe/i)
      break
    }
    case 'linux': {
      const deb = artifact('deb', '.deb')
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
