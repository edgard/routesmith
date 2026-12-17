import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { createInterface } from 'node:readline'
import { verifyNativeRun } from './acceptance.mjs'

const child = spawn('cargo', ['run', '--frozen', '-p', 'routesmith-desktop', '--features', 'smoke'], {
  env: { ...process.env, ROUTESMITH_NATIVE_ACCEPTANCE: '1' },
  stdio: ['ignore', 'inherit', 'pipe'],
})
const lines = []
createInterface({ input: child.stderr, crlfDelay: Infinity }).on('line', (line) => {
  console.error(line)
  if (/^(Testing WebView|Offline WebView)/.test(line)) lines.push(line)
})
const [exitCode] = await once(child, 'close')
verifyNativeRun(lines, exitCode)
