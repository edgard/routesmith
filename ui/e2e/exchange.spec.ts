import { expect, test, type Page } from '@playwright/test'
import { start } from './fixtures'
import type { Snapshot } from '../src/types'

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })
const dialog = (page: Page) => page.getByRole('dialog')
const requests = (page: Page) => page.evaluate(() => window.testRequests)
const scope = { account: '990001', version: 'a' }

type Reply = {
  type: 'backup' | 'replace' | 'cancel' | 'confirm' | 'export'
  result?: string | { token: string; message: string }
  error?: string
}

// Model only the Rust file chooser replies. No test passes a path through IPC
// or opens a native picker. The next open must reload the verified assignment.
async function exchange(page: Page, replies: Reply[]) {
  await start(page)
  await expect(button(page, 'Settings')).toBeVisible()
  await page.evaluate((answers) => {
    const host = (window as any).__TAURI_INTERNALS__
    const invoke = host.invoke
    let restored = false
    host.invoke = async (command: string, args: any) => {
      const action = args?.action
      if (
        command === 'request' &&
        ['backup', 'replace', 'cancel', 'confirm', 'export'].includes(action.type)
      ) {
        window.testRequests.push(JSON.parse(JSON.stringify(action)))
        const reply = answers.shift()
        if (!reply || reply.type !== action.type) throw 'Unexpected file operation'
        if (reply.error) throw reply.error
        if (action.type === 'confirm' && !action.export && reply.result) restored = true
        return reply.result ?? null
      }
      const result = await invoke(command, args)
      if (action?.type === 'open' && restored) {
        const snapshot: Snapshot = result.snapshot
        snapshot.version = 'b'
        snapshot.organization.collections.find((item) => item.id === 'day')!.name = 'Weekends'
        snapshot.organization.assignments['998'].archived = true
      }
      return result
    }
  }, replies)
}

test('organization backup waits for a destination and reports only a completed save', async ({ page }) => {
  await exchange(page, [{ type: 'backup' }, { type: 'backup', result: 'Organization backed up.' }])
  await button(page, 'Settings').click()
  await button(page, 'Back up or restore…').click()
  await expect(dialog(page)).toContainText('Archive membership')
  await expect(dialog(page)).toContainText('credentials, permissions and History stay separate')
  await button(page, 'Cancel').click()
  expect(await requests(page)).toEqual([])
  await button(page, 'Back up or restore…').click()
  await button(page, 'Back up…').click()
  await expect(button(page, 'Back up…')).toBeEnabled()
  await expect(page.getByText('Organization backed up.')).toHaveCount(0)
  await button(page, 'Back up…').click()
  await expect(dialog(page)).toHaveCount(0)
  await expect(page.getByText('Organization backed up.')).toBeVisible()
  expect(await requests(page)).toEqual([
    { type: 'backup', scope },
    { type: 'backup', scope },
  ])
})

test('replacement skips invalid files and applies only a fresh approved preview', async ({ page }) => {
  const message = [
    'Replace local organization for account 990001 with 2 folders, 3 tags and 0 smart folders.',
    '10 matching routes · 1 outside this backup · 1 missing',
    'Skipping missing IDs 313',
    'Move to Archive — Forest lanes (998)',
    '8 active · 3 excluded. Future Full Auto runs can edit active routes and permanently remove exact copies with permission. No run starts now.',
  ].join('\n')
  await exchange(page, [
    { type: 'replace' },
    {
      type: 'replace',
      error: 'This backup belongs to a different Komoot account. Choose a matching backup.',
    },
    { type: 'replace', result: { token: 'first', message } },
    { type: 'cancel' },
    { type: 'replace', result: { token: 'second', message } },
    { type: 'confirm', result: 'Restored 5 collections · 8 active routes · 3 archived.' },
  ])
  await button(page, 'Settings').click()
  await button(page, 'Back up or restore…').click()
  await button(page, 'Restore…').click()
  await expect(button(page, 'Restore…')).toBeEnabled()
  await button(page, 'Restore…').click()
  await expect(dialog(page).getByRole('alert')).toContainText('different Komoot account')
  await button(page, 'Restore…').click()
  await expect(button(page, 'Cancel')).toBeFocused()
  for (const fragment of [
    'account 990001',
    '10 matching routes',
    'Skipping missing IDs 313',
    'Forest lanes (998)',
    '8 active · 3 excluded',
    'No run starts now.',
  ])
    await expect(dialog(page)).toContainText(fragment)
  await page.keyboard.press('Escape')
  await expect(button(page, 'Day trips 3')).toBeVisible()
  await expect(button(page, 'Archive 2')).toBeVisible()
  await button(page, 'Back up or restore…').click()
  await button(page, 'Restore…').click()
  await button(page, 'Replace organization').click()
  await expect(page.getByText('Restored 5 collections · 8 active routes · 3 archived.')).toBeVisible()
  await expect(button(page, 'Weekends 2')).toBeVisible()
  await expect(button(page, 'All routes 8')).toBeVisible()
  await button(page, 'Archive 3').click()
  await expect(button(page, 'View Forest lanes Gravel · Niepołomice')).toBeVisible()
  expect(await requests(page)).toEqual([
    { type: 'replace', scope },
    { type: 'replace', scope },
    { type: 'replace', scope },
    { type: 'cancel', token: 'first' },
    { type: 'replace', scope },
    { type: 'confirm', scope, token: 'second', export: false },
  ])
})

test('GPX previews selected names and total, preserves canceled selection and reports per-file results', async ({
  page,
}) => {
  const preview = (token: string): Reply => ({
    type: 'export',
    result: {
      token,
      message:
        '2 routes · 106.3 km\n\nRiver meadows.gpx\nForest lanes.gpx\n\nFiles are verified before export. Existing files are kept.',
    },
  })
  await exchange(page, [
    preview('first'),
    { type: 'cancel' },
    preview('second'),
    { type: 'confirm' },
    preview('third'),
    { type: 'confirm', result: 'Exported River meadows (2).gpx\nSkipped Forest lanes.gpx · Track changed.' },
  ])
  const select = (name: string) => page.getByLabel('Select ' + name, { exact: true })
  await select('River meadows').check()
  await select('Forest lanes').check()
  await button(page, 'Grid').click()
  await button(page, 'Export GPX').click()
  for (const name of [
    '2 routes · 106.3 km',
    'River meadows.gpx',
    'Forest lanes.gpx',
    'Existing files are kept.',
  ])
    await expect(dialog(page)).toContainText(name)
  await expect(dialog(page)).not.toContainText('Limestone valley')
  await button(page, 'Cancel').click()
  await expect(select('Forest lanes')).toBeChecked()
  await button(page, 'Export GPX').click()
  await button(page, 'Choose folder').click()
  await expect(dialog(page)).toHaveCount(0)
  await expect(page.getByText('2 selected', { exact: true })).toBeVisible()
  await button(page, 'Export GPX').click()
  await button(page, 'Choose folder').click()
  await expect(dialog(page)).toHaveAccessibleName('GPX export results')
  await expect(dialog(page)).toContainText('Exported River meadows (2).gpx')
  await expect(dialog(page)).toContainText('Skipped Forest lanes.gpx · Track changed.')
  await button(page, 'Done').click()
  await expect(select('River meadows')).not.toBeChecked()
  await expect(select('Forest lanes')).not.toBeChecked()
  const plan = { type: 'export', ids: ['1000', '998'], scope }
  expect(await requests(page)).toEqual([
    plan,
    { type: 'cancel', token: 'first' },
    plan,
    { type: 'confirm', token: 'second', export: true, scope },
    plan,
    { type: 'confirm', token: 'third', export: true, scope },
  ])
})
