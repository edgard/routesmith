import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

// Keep SemVer in the application, the NSIS display version and all filenames.
// Apple uses a numeric marketing version and "fc" for final candidates.
// Debian sorts "~rc" before the stable version, unlike "-rc".
export function desktopVersion(value) {
  const parsed = /^(0|[1-9]\d{0,3})\.(0|[1-9]\d?)\.(0|[1-9]\d?)(?:-rc\.([1-9]\d{0,2}))?$/.exec(value)
  assert(parsed && parsed[0] === value, 'Expected a desktop version X.Y.Z or X.Y.Z-rc.N')
  const candidate = Number(parsed[4] ?? 0)
  assert(candidate <= 255, 'Mac candidate numbers must be between 1 and 255')
  const stable = parsed.slice(1, 4).join('.')
  return {
    version: value,
    tag: 'v' + value,
    prerelease: candidate > 0,
    stable,
    macBuild: candidate ? stable + 'fc' + candidate : stable,
    debVersion: value.replace('-rc.', '~rc.'),
    installers: {
      'macos-15': `Routesmith_${value}_universal.dmg`,
      'ubuntu-24.04': `Routesmith_${value}_amd64.deb`,
      'windows-2025': `Routesmith_${value}_x64-setup.exe`,
    },
  }
}

export const desktop = desktopVersion(
  JSON.parse(readFileSync(new URL('../../package.json', import.meta.url), 'utf8')).version,
)
