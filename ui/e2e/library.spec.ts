import { test, expect, type Page } from '@playwright/test'
import path from 'node:path'
import fs from 'node:fs/promises'

import { start } from './fixtures'
async function capture(page: Page, name: string) {
  const dir = process.env.ROUTESMITH_CAPTURE
  if (dir) {
    await fs.mkdir(dir, { recursive: true })
    await page.screenshot({ path: path.join(dir, name + '.png') })
  }
}
const btn = (page: Page, name: string | RegExp) =>
  page.getByRole('button', { name, exact: typeof name === 'string' })

test('fresh profile discloses the read-only refresh before asking for credentials', async ({ page }) => {
  await start(page, true)
  await expect(page.getByText('Connect your Komoot account')).toBeVisible()
  await expect(page.locator('.welcome')).toContainText('first refresh makes no edits or paid requests')
  await expect(page.locator('.welcome')).toContainText(
    'Daily sync and automatic deletion each need your approval',
  )
  await capture(page, 'welcome')
  await btn(page, 'Connect Komoot').click()
  await expect(page.getByLabel('Password')).toBeVisible()
  await btn(page, 'Cancel').click()
  await expect(page.getByLabel('Password')).toHaveCount(0)
  await expect(page.locator('.window-drag')).toBeHidden()
  await expect(page.locator('.welcome')).not.toHaveAttribute('data-tauri-drag-region')
})

test('sign-in and subsequent refreshes only load the library, even with automatic edits configured', async ({
  page,
}) => {
  await start(page, true, 'signed-in')
  await btn(page, 'Connect Komoot').click()
  await page.getByLabel('Email address').fill('reader@example.invalid')
  await page.getByLabel('Password').fill('fixture-only')
  await btn(page, 'Sign in and refresh').click()
  await expect(btn(page, 'Refresh')).toBeEnabled()
  await btn(page, 'Refresh').click()
  await expect(btn(page, 'Refresh')).toBeEnabled()
  const requests = await page.evaluate(() => window.testRequests)
  expect(requests.map((r) => r.type)).toEqual(['connect', 'refresh', 'refresh'])
  expect(requests[0].previous).toBeNull()
  for (const request of requests.slice(1))
    expect(request).toEqual({
      type: 'refresh',
      scope: { account: '990001', version: 'a' },
      nonce: expect.any(Number),
    })
  await btn(page, 'Full Auto').click()
  await expect(page.getByText('Automatic deletion is off', { exact: true })).toBeVisible()
  await expect(btn(page, 'Run Full Auto')).toBeEnabled()
})

for (const scale of [100, 150]) {
  test(`the Mac overlay clears the brand, drawer, map and compact cover at ${scale}% text`, async ({
    page,
  }) => {
    await page.addInitScript(() => Object.defineProperty(window, '__ROUTESMITH_OVERLAY__', { value: true }))
    await start(page)
    await page.addStyleTag({ content: `html {font-size:${scale}%}` })
    const drag = page.locator('.window-drag')
    await expect(page.locator('html')).toHaveClass(/mac-overlay/)
    await expect(drag).toHaveAttribute('data-tauri-drag-region')
    for (const [width, height, rail] of [
      [1440, 940, 320],
      [1280, 800, 264],
      [1024, 720, 0],
    ]) {
      await page.setViewportSize({ width, height })
      const compact = !rail
      expect(await drag.boundingBox()).toEqual({ x: 0, y: 0, width, height: 24 })
      if (compact) await btn(page, 'Menu').click()
      const brand = page.getByRole('navigation').locator('.brand')
      await expect(brand).toHaveAttribute('data-tauri-drag-region', 'deep')
      const logo = brand.locator('img')
      await expect(logo).toBeVisible()
      expect((await logo.boundingBox())!.y).toBeGreaterThanOrEqual(32)
      if (compact) {
        await btn(page, 'Close menu').click()
        expect((await page.locator('main header .kicker').boundingBox())!.y).toBeGreaterThanOrEqual(32)
      }
      await btn(page, 'Map').click()
      const views = page.getByRole('group', { name: 'Library view', exact: true })
      await expect(views).toBeVisible()
      const strip = (await drag.boundingBox())!
      expect(strip).toEqual({ x: 0, y: 0, width: rail || width, height: 24 })
      const switcher = (await views.boundingBox())!
      expect(switcher.y).toBeGreaterThanOrEqual(strip.height)
      if (compact) {
        const menu = (await btn(page, 'Menu').boundingBox())!
        expect(menu.y).toBeGreaterThanOrEqual(strip.height)
        expect(menu.y).toBe(switcher.y)
        expect(menu.x + menu.width).toBeLessThan(switcher.x)
      }
      await btn(page, 'List').click()

      // The top-left action appears only when comparing a specific reference.
      await btn(page, 'View River meadows Road cycling · Tyniec').click()
      await btn(page, 'Compare on map').click()
      const back = btn(page, 'Back to List')
      await expect(back).toBeVisible()
      const action = (await back.boundingBox())!
      expect(action.y).toBeGreaterThanOrEqual(compact ? 32 : strip.height)
      expect(action.y).toBe(switcher.y)
      expect(action.x).toBeGreaterThanOrEqual(rail)
      await back.click()
      await expect(btn(page, 'View River meadows Road cycling · Tyniec')).toBeFocused()
    }
  })
}

test('reference geometry and navigation share the same shell', async ({ page }) => {
  await start(page)
  for (const [button, title] of [
    ['Library', 'All routes'],
    ['Full Auto', 'Full Auto'],
    ['History', 'History'],
    ['Settings', 'Settings'],
  ]) {
    await btn(page, button).click()
    await expect(page.locator('main h1')).toHaveText(title)
    const head = await page.locator('main header').boundingBox()
    expect(head?.height).toBe(168)
    const heading = await page.locator('main h1').boundingBox()
    expect(heading?.x).toBe(360)
    expect(Math.abs((heading?.y ?? 0) - 60)).toBeLessThan(2)
    expect((await page.locator('main .footer').first().boundingBox())?.y).toBe(856)
    await capture(page, button)
  }
  await btn(page, 'Library').click()
  await btn(page, 'Grid').click()
  await capture(page, 'grid')
  await btn(page, 'Map').click()
  await capture(page, 'map')
  await btn(page, /Duplicates/).click()
  await capture(page, 'duplicates')
})

test('selection follows IDs, collection scope and local actions', async ({ page }) => {
  await start(page)
  await page.getByLabel('Select River meadows', { exact: true }).check()
  await page.getByLabel('Select Forest lanes', { exact: true }).check()
  await btn(page, 'Grid').click()
  await expect(page.getByText('2 selected', { exact: true })).toBeVisible()
  await page.getByLabel('Search routes').fill('niepolomice')
  await expect(page.getByText('1 selected', { exact: true })).toBeVisible()
  await page.getByLabel('Search routes').fill('')
  await expect(page.getByLabel('Select River meadows', { exact: true })).not.toBeChecked()
  await btn(page, 'Move').click()
  await page.getByRole('dialog').getByRole('combobox').selectOption({ label: 'Day trips' })
  await btn(page, 'Apply to 1').click()
  await expect(page.getByText('1 selected', { exact: true })).toHaveCount(0)
  await btn(page, 'List').click()
  await page.getByLabel('Select River meadows', { exact: true }).check()
  await btn(page, 'Archive').click()
  await btn(page, 'Cancel').click()
  await expect(page.getByLabel('Select River meadows', { exact: true })).toBeChecked()
  await btn(page, 'Archive').click()
  await btn(page, 'Archive locally').click()
  await expect(btn(page, 'View River meadows Road cycling · Tyniec')).toHaveCount(0)
  await expect(btn(page, 'Duplicates')).toBeVisible()
  await btn(page, /^Archive 3/).click()
  await expect(btn(page, 'View River meadows Road cycling · Tyniec')).toBeVisible()
  await expect(btn(page, 'Analyze routes…')).toHaveCount(0)
  await page.getByLabel('Select River meadows', { exact: true }).check()
  await btn(page, 'Restore').click()
  await btn(page, 'Restore locally').click()
  await expect(btn(page, /Duplicates 1/)).toBeVisible()
})

test('switching library views by keyboard preserves focus and the selected mode', async ({ page }) => {
  await start(page)
  for (const [width, height] of [
    [1440, 940],
    [1280, 800],
    [1024, 720],
  ]) {
    await page.setViewportSize({ width, height })
    for (const name of ['Map', 'Grid', 'List', 'Grid', 'Map', 'List']) {
      await btn(page, name).press('Enter')
      const current = page.getByRole('group', { name: 'Library view' }).getByRole('button', { pressed: true })
      await expect(current).toHaveAccessibleName(name)
      await expect(current).toBeFocused()
      await expect(current).toBeInViewport({ ratio: 1 })
    }
  }
  const route = btn(page, 'View River meadows Road cycling · Tyniec')
  await route.press('Enter')
  await btn(page, 'Compare on map').press('Enter')
  await expect(btn(page, 'Map')).toBeFocused()
  await btn(page, 'Back to List').press('Enter')
  await expect(route).toBeFocused()
})

test('navigation exposes the current workspace and announces filtering and selection changes', async ({
  page,
}) => {
  await page.clock.install()
  await start(page)
  const mode = page.getByRole('group', { name: 'Workspace' }).locator('[aria-current=true]')
  await expect(mode).toHaveAccessibleName('Library')
  await btn(page, 'Full Auto').press('Enter')
  await expect(mode).toHaveAccessibleName('Full Auto')
  await btn(page, 'Library').press('Enter')
  const counts = page.getByRole('status', { name: 'Library results' })
  await expect(counts).not.toHaveAttribute('aria-live', 'off')
  await expect(counts).toHaveText('9 matching routes · 0 selected')
  await page.getByLabel('Select River meadows', { exact: true }).press('Space')
  await expect(counts).toHaveText('9 matching routes · 1 selected')
  await page.getByLabel('Search routes').fill('Meadows')
  await expect(counts).toHaveText('2 matching routes · 1 selected')
  await page.getByLabel('Search routes').fill('Valley')
  await expect(counts).toHaveText('1 matching route · 0 selected')
  await page.clock.runFor(600)
  expect(await page.evaluate(() => window.testRequests)).toEqual([])
})

test('native announcements coalesce List and Grid counts without speaking search text or moving focus', async ({
  page,
}) => {
  await page.clock.install({ time: new Date('2026-12-17T10:00:00Z') })
  await start(page, false, 'native-counts')
  const counts = page.getByRole('status', { name: 'Library results' })
  const requests = () => page.evaluate(() => window.testRequests)
  await expect(counts).toHaveAttribute('aria-live', 'off')
  await expect(counts).toHaveText('9 matching routes · 0 selected')
  await page.clock.pauseAt(new Date('2026-12-17T10:01:00Z'))
  expect(await requests()).toEqual([])

  await page.getByLabel('Select River meadows', { exact: true }).press('Space')
  const forest = page.getByLabel('Select Forest lanes', { exact: true })
  await forest.press('Space')
  await page.clock.runFor(600)
  const selected = { type: 'announceCounts', matching: 9, selected: 2 }
  expect(await requests()).toEqual([selected])
  await expect(forest).toBeFocused()

  await btn(page, 'Grid').press('Enter')
  await expect(counts).toHaveAttribute('aria-live', 'off')
  const search = page.getByLabel('Search routes')
  await search.fill('Me')
  await expect(counts).toHaveText('3 matching routes · 1 selected')
  await page.clock.runFor(250)
  await search.fill('Meadows')
  await expect(counts).toHaveText('2 matching routes · 1 selected')
  await page.clock.runFor(250)
  expect(await requests()).toEqual([selected])
  await page.clock.runFor(350)
  const filtered = { type: 'announceCounts', matching: 2, selected: 1 }
  expect(await requests()).toEqual([selected, filtered])
  await expect(search).toBeFocused()

  await search.fill('Valley')
  await expect(counts).toHaveText('1 matching route · 0 selected')
  await btn(page, 'Full Auto').press('Enter')
  await expect(counts).toHaveCount(0)
  await page.clock.runFor(600)
  expect(await requests()).toEqual([selected, filtered])
})

test('a failed native announcement restores the live Library status', async ({ page }) => {
  await page.clock.install()
  await start(page, false, 'native-counts-failed')
  const counts = page.getByRole('status', { name: 'Library results' })
  await expect(counts).toHaveAttribute('aria-live', 'off')
  const search = page.getByLabel('Search routes')
  await search.fill('Meadows')
  await page.clock.runFor(600)
  await expect(counts).not.toHaveAttribute('aria-live', 'off')
  await search.fill('Valley')
  await expect(counts).toHaveText('1 matching route · 0 selected')
  await expect(search).toBeFocused()
  await page.clock.runFor(600)
  expect(await page.evaluate(() => window.testRequests)).toEqual([
    { type: 'announceCounts', matching: 2, selected: 0 },
  ])
})

test('collections, detail, sorting, filters and compact drawer', async ({ page }) => {
  await start(page)
  await btn(page, 'New folder').click()
  await page.getByRole('dialog').getByLabel('Name').fill('Weekends')
  await btn(page, 'Create').click()
  await expect(btn(page, /Weekends/)).toBeVisible()
  await btn(page, 'Favorite Lakeside gravel').click()
  await page.getByRole('button', { name: /^View Lakeside gravel / }).click()
  await expect(page.getByRole('dialog')).toContainText('Favorite')
  await page.keyboard.press('Escape')
  await page.getByLabel('Sort routes').selectOption({ label: 'Shortest first' })
  await btn(page, 'Filters').click()
  await page.getByLabel('Sport', { exact: true }).selectOption({ label: 'Gravel' })
  await expect(page.getByRole('listitem').first()).toContainText('Lakeside gravel')
  await btn(page, 'Filters').click()
  await page.setViewportSize({ width: 1024, height: 720 })
  await btn(page, 'Grid').click()
  await capture(page, 'compact')
  await btn(page, 'Menu').click()
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(btn(page, 'Menu')).toBeFocused()
  await expect(page.getByRole('listitem')).toHaveCount(3)
})

test('verified empty and offline with a previous library have different recovery paths', async ({ page }) => {
  await start(page, false, 'empty')
  await expect(page.getByText('No planned routes yet')).toBeVisible()
  await expect(btn(page, 'Retry refresh')).toHaveCount(0)
})
for (const [mode, label] of [
  ['unverified', 'Track verification failed'],
  ['expired', 'Sign-in required'],
  ['offline', 'Offline'],
]) {
  test('first refresh distinguishes ' + mode + ' from an empty library', async ({ page }) => {
    await start(page, false, 'first-' + mode)
    await btn(page, 'Refresh').click()
    await expect(page.getByRole('heading', { name: label, exact: true })).toBeVisible()
    await expect(page.getByText('No complete library', { exact: true })).toBeVisible()
    await expect(page.getByText('No planned routes yet')).toHaveCount(0)
    await expect(btn(page, 'Reconnect')).toHaveCount(mode === 'expired' ? 1 : 0)
    if (mode === 'unverified') await expect(page.getByText(/against the GPX export/)).toBeVisible()
    await capture(page, 'first-refresh-' + mode)
    await btn(page, 'Retry refresh').click()
    await expect(btn(page, 'Analyze routes…')).toBeEnabled()
    await expect(page.getByText('No complete library')).toHaveCount(0)
  })
}
test('failed verification keeps the cache read-only across List, Grid and Map until retry succeeds', async ({
  page,
}) => {
  await start(page, false, 'unverified')
  await btn(page, 'Refresh').click()
  for (const view of ['List', 'Grid', 'Map']) {
    await btn(page, view).click()
    await expect(
      page.getByText(/Track verification failed · Showing the last complete library/),
    ).toBeVisible()
    await expect(page.getByText(/against the GPX export/)).toBeVisible()
    await expect(page.getByText(/Offline ·/)).toHaveCount(0)
    await expect(btn(page, 'Reconnect')).toHaveCount(0)
    if (view !== 'Map') await expect(btn(page, 'Analyze routes…')).toBeDisabled()
    await capture(page, 'cached-refresh-' + view)
  }
  await expect(page.getByText('9 of 9 tracks shown')).toBeVisible()
  await btn(page, 'Retry refresh').click()
  await expect(btn(page, 'Refresh')).toBeEnabled()
  await btn(page, 'List').click()
  await expect(btn(page, 'Analyze routes…')).toBeEnabled()
})
test('History waits for a verified track before offering a saved undo again', async ({ page }) => {
  await start(page, false, 'missing-undo')
  await btn(page, 'History').click()
  await expect(btn(page, 'Restore changes…')).toHaveCount(0)
  await btn(page, 'Run details').click()
  await expect(page.getByRole('dialog')).toContainText('Refresh to verify the track before restoring')
  await btn(page, 'Close').click()
  await btn(page, 'Library').click()
  await btn(page, 'Refresh').click()
  await expect(btn(page, 'Refresh')).toBeEnabled()
  await btn(page, 'History').click()
  await expect(btn(page, 'Restore changes…')).toBeEnabled()
})
test('a stale empty inventory is never presented as a verified empty library', async ({ page }) => {
  await start(page, false, 'empty-offline')
  await btn(page, 'Refresh').click()
  await expect(page.getByText('No routes in the last complete library')).toBeVisible()
  await btn(page, 'Map').click()
  await expect(page.getByText('No routes in the last complete library')).toBeVisible()
})
test('refresh failure keeps the last complete library and offers another read', async ({ page }) => {
  await start(page, false, 'offline')
  await btn(page, 'Refresh').click()
  await expect(page.getByText(/Offline · Showing the last complete library/)).toBeVisible()
  await expect(btn(page, 'View River meadows Road cycling · Tyniec')).toBeVisible()
  await expect(btn(page, 'Refresh')).toBeEnabled()
  await expect(btn(page, 'Analyze routes…')).toBeDisabled()
  await btn(page, 'Full Auto').click()
  await expect(btn(page, 'Run Full Auto')).toHaveCount(0)
  await btn(page, 'Back to Library').click()
  await expect(btn(page, 'Retry refresh')).toBeEnabled()
  await btn(page, 'Duplicates 1').click()
  await btn(page, 'Review deletion…').click()
  await expect(page.getByRole('dialog')).toContainText('Preview only')
  await expect(btn(page, 'Delete older copy')).toHaveCount(0)
  expect(await page.evaluate(() => window.testRequests)).toEqual([])
})
test('stale events cannot claim a new refresh before its first update', async ({ page }) => {
  await start(page, false, 'stale')
  await btn(page, 'Refresh').click()
  await expect(page.getByText('Checking 3 of 9 routes…')).toBeVisible()
  await page.evaluate(() => window.dispatchEvent(new Event('test-done')))
  await expect(btn(page, 'Refresh')).toBeEnabled()
})
test('an attached job prevents a competing refresh', async ({ page }) => {
  await start(page, false, 'attach')
  await expect(page.getByText('Checking 3 of 9 routes…')).toBeVisible()
  await expect(btn(page, 'Refresh')).toBeDisabled()
})
test('smart folders follow edited criteria while cancel keeps their identities', async ({ page }) => {
  await start(page)
  await page.getByLabel('Search routes').fill('Meadows')
  await btn(page, 'Filters').click()
  await btn(page, 'Save smart folder').click()
  const modal = page.getByRole('dialog')
  await modal.getByLabel('Name', { exact: true }).fill('Along the river')
  await btn(page, 'Create').click()
  await btn(page, /Along the river 2/).click()
  await btn(page, 'Organize').click()
  await btn(page, 'Edit Along the river').click()
  await modal.getByLabel('Name', { exact: true }).fill('Valleys')
  await modal.getByLabel('Search text').fill('valley')
  await btn(page, 'Save changes').click()
  await expect(page.locator('h1')).toHaveText('Valleys')
  await expect(page.getByRole('listitem')).toHaveCount(1)
  await btn(page, 'Organize').click()
  await btn(page, 'Delete Valleys').click()
  await btn(page, 'Cancel').click()
  await expect(btn(page, /Valleys 1/)).toBeVisible()
  await btn(page, 'Organize').click()
  await btn(page, 'Delete Valleys').click()
  await btn(page, 'Delete collection').click()
  await expect(page.locator('h1')).toHaveText('All routes')
})

test('long names and missing evidence keep a readable detail view in List and Grid', async ({ page }) => {
  await start(page, false, 'long')
  const title = 'Long route ' + 'ő'.repeat(170)
  await page.getByLabel('Select ' + title, { exact: true }).check()
  for (const view of ['List', 'Grid']) {
    await btn(page, view).click()
    const card = page.getByRole('button', { name: 'View ' + title })
    await expect(card).toHaveAttribute('title', title)
    await expect(page.getByLabel('Select ' + title, { exact: true })).toBeChecked()
    expect(await card.locator('strong').evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true)
    await card.click()
    const dialog = page.getByRole('dialog', { name: title })
    await expect(dialog).toContainText('Track unavailable')
    await expect(dialog).toContainText('Kraków')
    await expect(dialog).toContainText('Scenic')
    await expect(btn(page, 'Compare on map')).toHaveCount(0)
    await page.keyboard.press('Escape')
  }
})

test('compact sizes retain the selected route, drawer and reachable actions at 150% text', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await start(page)
  const library = page.getByRole('navigation')
  expect(await library.boundingBox()).toMatchObject({ width: 264 })
  expect(await page.locator('main header').boundingBox()).toMatchObject({ height: 144 })
  expect(await page.locator('main .tools').boundingBox()).toMatchObject({ height: 72 })
  expect(await page.locator('main .footer').boundingBox()).toMatchObject({ height: 72 })
  expect(await page.getByRole('listitem').first().boundingBox()).toMatchObject({ height: 60 })
  await capture(page, 'compactList')
  await page.getByLabel('Select River meadows', { exact: true }).check()
  await page.setViewportSize({ width: 1024, height: 720 })
  await btn(page, 'Grid').click()
  const columns = await page
    .getByRole('listitem')
    .evaluateAll((rows) => new Set(rows.map((r) => r.getBoundingClientRect().x)).size)
  expect(columns).toBe(2)
  await btn(page, 'Menu').click()
  expect(await library.boundingBox()).toMatchObject({ width: 304 })
  await page.keyboard.press('Escape')
  await page.addStyleTag({ content: 'html {font-size:150%}' })
  await expect(page.getByLabel('Select River meadows', { exact: true })).toBeChecked()
  await capture(page, 'largeText')
  await expect(btn(page, 'Export GPX')).toBeInViewport({ ratio: 1 })
  await btn(page, 'Archive').click()
  await expect(btn(page, 'Cancel')).toBeFocused()
  await expect(btn(page, 'Archive locally')).toBeInViewport({ ratio: 1 })
  await page.keyboard.press('Escape')
  await expect(btn(page, 'Archive')).toBeFocused()
  await page.setViewportSize({ width: 1280, height: 800 })
  await expect(btn(page, 'Grid')).toHaveAttribute('aria-pressed', 'true')
  await expect(btn(page, 'Map')).toBeInViewport({ ratio: 1 })
})

test('Full Auto requires separate consent, supports revocation, then checks every active route', async ({
  page,
}) => {
  await start(page, false, 'signed-in')
  await page.getByLabel('Search routes').fill('Valley')
  await btn(page, 'Full Auto').click()
  await btn(page, 'Review permission…').click()
  await expect(btn(page, 'Cancel')).toBeFocused()
  await btn(page, 'Cancel').click()
  await btn(page, 'Review permission…').click()
  await btn(page, 'Allow automatic deletion').click()
  await expect(btn(page, 'Turn off deletion')).toBeVisible()
  await btn(page, 'Manage automation').click()
  await btn(page, 'Turn off deletion').click()
  await expect(btn(page, 'Review permission…')).toBeEnabled()
  await expect(page.getByRole('switch', { name: 'Daily sync' })).toBeEnabled()
  for (const name of ['Route titles', 'Descriptions', 'Stops'])
    await page.getByRole('switch', { name, exact: true }).click()
  await expect(btn(page, 'Review permission…')).toBeDisabled()
  await btn(page, 'Save changes').click()
  await expect(btn(page, 'Save changes')).toBeDisabled()
  await btn(page, 'Open Full Auto').click()
  await btn(page, 'Check routes').click()
  await expect(page.getByRole('dialog')).toContainText('No editing or paid analysis')
  await expect(page.getByRole('dialog')).toContainText('Nothing will be deleted')
  await btn(page, 'Run now').click()
  await expect(page.getByRole('dialog')).toContainText('9 routes checked · 0 updated · 0 deleted')
  await btn(page, 'View history').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Close', exact: true }).click()
  await expect(page.getByText('9 routes', { exact: true })).toBeVisible()
  await expect(page.getByText('2 skipped', { exact: true })).toBeVisible()
  await btn(page, 'Compare copies').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Compare copies', exact: true }).click()
  await btn(page, 'Expand map').click()
  await page.keyboard.press('Escape')
  await btn(page, 'Review deletion…').click()
  await expect(btn(page, 'Cancel')).toBeFocused()
  await expect(page.getByRole('dialog')).toContainText('Meadows copy (994)')
  await btn(page, 'Cancel').click()
  await btn(page, 'Keep both for now').click()
  await expect(page.locator('h1')).toHaveText('History')
  await expect(btn(page, 'Duplicates 1')).toBeVisible()
})

for (const name of ['River meadows', 'Meadows copy']) {
  test(
    'archiving ' + name + ' retires the pair everywhere without losing local assignments',
    async ({ page }) => {
      await start(page)
      await btn(page, 'Filters').click()
      await page.getByLabel('Review status').selectOption({ label: 'Exact copies' })
      await btn(page, 'Filters').click()
      await expect(page.getByRole('listitem')).toHaveCount(2)
      await btn(page, 'Grid').click()
      await page.getByRole('button', { name: 'View ' + name }).click()
      await btn(page, 'Compare exact copies').click()
      await page.getByRole('dialog').getByRole('button', { name: 'Compare copies', exact: true }).click()
      await expect(page.getByRole('heading', { name: 'Exact duplicates' })).toBeVisible()
      await btn(page, 'Back').click()
      await page.getByLabel('Select ' + name, { exact: true }).check()
      await btn(page, 'Archive').click()
      await btn(page, 'Archive locally').click()
      await expect(page.getByRole('listitem')).toHaveCount(0)
      await btn(page, 'Reset filters').click()
      await btn(page, 'Map').click()
      await expect(btn(page, 'Compare copies')).toHaveCount(0)
      await btn(page, 'List').click()
      await btn(page, 'History').click()
      await expect(btn(page, 'Compare copies')).toHaveCount(0)
      await btn(page, 'Duplicates').click()
      await expect(page.getByRole('heading', { name: 'No exact duplicates' })).toBeVisible()
      await btn(page, 'Archive 3').click()
      await page.getByRole('button', { name: 'View ' + name }).click()
      await expect(page.getByRole('dialog')).toContainText('Archived')
      if (name === 'River meadows') await expect(page.getByRole('dialog')).toContainText('Scenic')
      await expect(btn(page, 'Compare exact copies')).toHaveCount(0)
      await btn(page, 'Back').click()
      await page.getByLabel('Select ' + name, { exact: true }).check()
      await btn(page, 'Restore').click()
      await btn(page, 'Restore locally').click()
      await expect(btn(page, 'Duplicates 1')).toBeVisible()
    },
  )
}

for (const archived of ['River meadows', 'Meadows copy']) {
  test(
    'saved duplicate search and Review follow the active pair when archiving ' + archived,
    async ({ page }) => {
      await start(page, false, 'review')
      const keeper = 'River meadows',
        copy = 'Meadows copy'
      const survivor = archived === keeper ? copy : keeper
      const queueSize = archived === keeper ? 6 : 7
      const originalView = archived === keeper ? 'List' : 'Grid'
      const dialog = page.getByRole('dialog')
      await btn(page, 'Analyze routes…').click()
      await btn(page, 'Preview suggestions').click()
      await dialog.getByRole('button', { name: 'Done' }).click()
      await btn(page, 'Filters').click()
      await page.getByLabel('Review status').selectOption({ label: 'Exact copies' })
      await btn(page, 'Save smart folder').click()
      await dialog.getByLabel('Name', { exact: true }).fill('Paired tracks')
      await btn(page, 'Create').click()
      await btn(page, 'Paired tracks 2').click()
      const activePair = async () => {
        await expect(btn(page, 'Duplicates 1')).toBeVisible()
        for (const view of ['List', 'Grid', 'Map']) {
          await btn(page, view).click()
          await expect(page.getByRole('listitem')).toHaveCount(2)
          for (const name of [keeper, copy]) {
            if (view === 'Map') await expect(page.getByLabel('Show ' + name, { exact: true })).toBeChecked()
            else await expect(page.getByRole('button', { name: 'View ' + name })).toBeVisible()
          }
          if (view === 'Map') await expect(btn(page, 'Compare copies')).toBeVisible()
        }
        await btn(page, originalView).click()
        await btn(page, 'Open full queue · 8').click()
        await btn(page, 'Full queue · 1 of 8').click()
        await expect(dialog.locator('.option')).toHaveCount(8)
        await expect(dialog).toContainText(copy)
        await expect(dialog).toContainText(keeper)
        await page.keyboard.press('Escape')
        await btn(page, 'Back').click()
      }
      await activePair()
      await page.getByLabel('Select ' + archived, { exact: true }).check()
      await btn(page, 'Archive').click()
      await btn(page, 'Archive locally').click()
      await expect(btn(page, 'Paired tracks 0')).toBeVisible()
      await expect(btn(page, 'Duplicates')).toBeVisible()
      for (const mode of ['Grid', 'List', 'Map']) {
        await btn(page, mode).click()
        await expect(page.getByRole('listitem')).toHaveCount(0)
        await expect(btn(page, 'Compare copies')).toHaveCount(0)
      }
      await btn(page, 'List').click()
      await btn(page, 'Open full queue · ' + queueSize).click()
      await btn(page, 'Full queue · 1 of ' + queueSize).click()
      await expect(dialog.locator('.option')).toHaveCount(queueSize)
      await expect(dialog).not.toContainText(copy)
      if (archived === keeper) await expect(dialog).not.toContainText(keeper)
      else await expect(dialog).toContainText(keeper)
      await page.keyboard.press('Escape')
      await btn(page, 'Back').click()
      await btn(page, 'All routes 8').click()
      await page.getByRole('button', { name: 'View ' + survivor }).click()
      await expect(btn(page, 'Compare exact copies')).toHaveCount(0)
      await btn(page, 'Back').click()
      await btn(page, 'Filters').click()
      await page.getByLabel('Review status').selectOption({ label: 'Exact copies' })
      await expect(page.getByRole('listitem')).toHaveCount(0)
      await btn(page, 'Archive 3').click()
      await btn(page, 'Map').click()
      await expect(page.getByLabel('Show ' + archived, { exact: true })).toBeChecked()
      await expect(btn(page, 'Compare copies')).toHaveCount(0)
      await expect(btn(page, /Review (River meadows|Meadows copy)/)).toHaveCount(0)
      await page.getByRole('button', { name: new RegExp('^' + archived) }).click()
      await expect(dialog).toContainText('Archived')
      await expect(dialog.getByRole('button', { name: 'Review route' })).toHaveCount(0)
      await expect(dialog.getByRole('button', { name: 'Compare exact copies' })).toHaveCount(0)
      await btn(page, 'Back').click()
      await btn(page, originalView).click()
      await page.getByLabel('Select ' + archived, { exact: true }).check()
      await btn(page, 'Restore').click()
      await btn(page, 'Restore locally').click()
      await btn(page, 'Paired tracks 2').click()
      await activePair()
      expect(await page.evaluate(() => window.testRequests.map((a) => a.type))).toEqual(['analyze'])
    },
  )
}
