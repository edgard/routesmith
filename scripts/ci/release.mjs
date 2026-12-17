import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { appendFileSync, lstatSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { desktop } from './version.mjs'

// Only known version data can enter Actions outputs or a release filename.
export function releasePlan(env) {
  assert.equal(env.GITHUB_EVENT_NAME, 'workflow_dispatch')
  assert.equal(env.RELEASE_TAG, desktop.tag, 'The requested tag must match the checkout version')
  assert(['true', 'false'].includes(env.PUBLISH))
  if (env.PUBLISH === 'true') {
    assert.equal(env.GITHUB_REPOSITORY, 'edgard/routesmith')
    assert.equal(env.GITHUB_REF, 'refs/heads/master')
  }
  return `tag=${desktop.tag}\nprerelease=${desktop.prerelease}\n`
}

// This directory must contain exactly what passed all four clean installs.
export function installerChecksums(directory) {
  const expected = Object.values(desktop.installers).sort()
  assert.deepEqual(readdirSync(directory).sort(), expected, 'Unexpected or missing installer')
  return expected
    .map((name) => {
      const path = join(directory, name)
      const stat = lstatSync(path)
      assert(stat.isFile() && stat.size > 0 && stat.nlink === 1, 'Invalid installer ' + name)
      return createHash('sha256').update(readFileSync(path)).digest('hex') + '  ' + name + '\n'
    })
    .join('')
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [, , command, directory] = process.argv
  if (command === 'plan') {
    appendFileSync(process.env.GITHUB_OUTPUT, releasePlan(process.env))
  } else {
    assert.equal(command, 'checksums')
    writeFileSync(join(directory, 'SHA256SUMS'), installerChecksums(directory), { flag: 'wx' })
  }
}
