import { test, expect, type Page, type Locator } from '@playwright/test'
import axe from 'axe-core'
import path from 'node:path'
import { start } from './fixtures'

declare global {
  interface Window {
    axe: typeof axe
  }
}
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })
const action = (page: Page, name: string) =>
  page.getByRole('dialog').getByRole('button', { name, exact: true })
async function enter(control: Locator) {
  await control.focus()
  await expect(control).toBeFocused()
  // Chromium rounds fractional text line boxes to device pixels.
  await expect(control).toBeInViewport({ ratio: 0.995 })
  await control.press('Enter')
}
async function navigate(page: Page, name: string) {
  const menu = button(page, 'Menu')
  if (await menu.isVisible()) await enter(menu)
  await enter(button(page, name))
}
test('a keyboard user can read long deletion losses without leaving the dialog or granting removal', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1024, height: 720 })
  await start(page, false, 'review')
  await page.addStyleTag({ content: 'html {font-size:150%}' })
  await page.evaluate(() => {
    const operation = window.testOperation
    window.testOperation = async (...args) => {
      const result = await operation(...args)
      if (args[1].type === 'remove') {
        return {
          ...(result as object),
          message: 'Keep 1000. Remove 994.\nStops lost: ' + 'Riverside lookout, '.repeat(70) + 'Mill bridge.',
        }
      }
      return result
    }
  })
  await navigate(page, 'Duplicates 1')
  const remove = button(page, 'Review deletion…')
  await enter(remove)
  const dialog = page.getByRole('dialog', { name: 'Delete the older copy?' })
  const cancel = action(page, 'Cancel')
  await expect(cancel).toBeFocused()
  await expect(dialog).toHaveAccessibleDescription(/Both tracks will be checked again/)
  const body = dialog.getByRole('region', { name: 'Dialog details' })
  await page.keyboard.press('Shift+Tab')
  await expect(body).toBeFocused()
  await page.keyboard.press('End')
  await expect
    .poll(() => body.evaluate((el) => el.scrollHeight - el.clientHeight - el.scrollTop))
    .toBeLessThan(1)
  await expect(cancel).toBeInViewport({ ratio: 1 })
  await page.keyboard.press('Home')
  await expect.poll(() => body.evaluate((el) => el.scrollTop)).toBe(0)
  await page.keyboard.press('Tab')
  await expect(cancel).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(remove).toBeFocused()
  expect(await page.evaluate(() => window.testRequests.map((a) => a.type))).toEqual(['remove', 'cancel'])
})

test('workspaces and decisions meet automated WCAG A and AA checks', async ({ page }) => {
  test.setTimeout(60_000)
  await start(page, false, 'review')
  await page.addScriptTag({ content: axe.source })
  async function audit(view: string) {
    const violations = await page.evaluate(async () => {
      await document.fonts.ready
      const { violations } = await window.axe.run(document, {
        runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'],
        resultTypes: ['violations'],
      })
      return violations.map(({ id, nodes }) => ({
        id,
        elements: nodes.map(({ target }) => target.join(' ')),
        problem: nodes[0].failureSummary,
      }))
    })
    expect.soft(violations, view).toEqual([])
  }
  await audit('List')
  await expect(button(page, 'View River meadows Road cycling · Tyniec')).toBeVisible()
  for (const view of ['Grid', 'Map', 'Full Auto', 'History', 'Settings', 'Automation', 'Connections']) {
    await enter(button(page, view))
    await audit(view)
  }
  await navigate(page, 'Library')
  await enter(button(page, 'List'))
  await enter(button(page, 'Analyze routes…'))
  await audit('Analysis')
  await enter(action(page, 'Preview suggestions'))
  await enter(action(page, 'Review 8 routes'))
  await audit('Review')
  await enter(button(page, 'Full queue · 1 of 8'))
  await page.keyboard.press('End')
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('Enter')
  await enter(button(page, 'Compare copies'))
  await audit('Quick comparison')
  await enter(action(page, 'Compare copies'))
  await audit('Duplicate pair')
  await enter(button(page, 'Review deletion…'))
  await audit('Deletion confirmation')
})
const capture = async (page: Page, name: string) => {
  if (process.env.ROUTESMITH_CAPTURE)
    await page.screenshot({ path: path.join(process.env.ROUTESMITH_CAPTURE, name + '.png') })
}

async function checkHint(page: Page, view: string, large: boolean) {
  if (view !== 'Library' && view !== 'Settings') return
  const search = view === 'Library'
  const field = page.getByLabel(search ? 'Search routes' : 'Near home', { exact: true })
  const hint = search ? 'Search routes, places or tags' : 'City or latitude, longitude'
  await expect(field).toHaveAttribute('title', hint)
  if (search) await expect(field).toHaveAccessibleDescription(hint)
  else await expect(field).toHaveAccessibleDescription(/enter latitude, longitude/)
  const expected = search ? (large ? 'Search' : hint) : 'City or coordinates'
  await expect(field).toHaveAttribute('placeholder', expected)
  const spare = await field.evaluate(async (input: HTMLInputElement) => {
    await document.fonts.ready
    const style = getComputedStyle(input)
    const placeholder = getComputedStyle(input, '::placeholder')
    const text = document.createElement('span')
    text.style.fontFamily = placeholder.fontFamily
    text.style.fontWeight = placeholder.fontWeight
    text.style.fontSize = placeholder.fontSize
    text.style.letterSpacing = placeholder.letterSpacing
    text.style.whiteSpace = 'pre'
    text.textContent = input.placeholder
    document.body.append(text)
    const width = text.getBoundingClientRect().width
    text.remove()
    // Reserve room for Chromium's search and datalist controls.
    const icons = input.list ? 2 * parseFloat(style.fontSize) : 0
    const insets = [style.paddingLeft, style.paddingRight, style.borderLeftWidth, style.borderRightWidth]
    return (
      input.getBoundingClientRect().width -
      insets.reduce((sum, value) => sum + parseFloat(value), 0) -
      icons -
      width
    )
  })
  expect(spare, expected + ' fits its input').toBeGreaterThanOrEqual(0)
}

for (const [width, height, rail, cover, expectedMap] of [
  [1440, 940, 320, 168, 412],
  [1280, 800, 264, 144, 328],
  [1024, 720, 0, 144, 295.1875],
]) {
  test(
    width + 'px layouts align covers and maps, return keyboard focus and scroll at 150% text',
    async ({ page }) => {
      await page.setViewportSize({ width, height })
      await page.emulateMedia({ reducedMotion: 'reduce' })
      await start(page, false, 'review')
      const bounds = { x: rail, y: 0, width: width - rail }
      const header = page.locator('main header').first()
      const map = page.locator('.map-panel')
      for (const name of ['Library', 'Full Auto', 'History', 'Settings']) {
        if (name !== 'Library') await navigate(page, name)
        expect(await header.boundingBox()).toMatchObject({ ...bounds, height: cover })
        await checkHint(page, name, false)
      }
      const large = await page.addStyleTag({ content: 'html {font-size:150%}' })
      let enlargedCover: number | undefined
      for (const name of ['Library', 'Full Auto', 'History', 'Settings']) {
        await navigate(page, name)
        enlargedCover ??= (await header.boundingBox())?.height
        expect(await header.boundingBox()).toMatchObject({ ...bounds, height: enlargedCover })
        await expect(header.getByRole('heading')).toBeInViewport({ ratio: 1 })
        const at = await header.getByRole('heading').boundingBox()
        expect(at?.x).toBe(rail + (width === 1440 ? 40 : 24))
        await checkHint(page, name, true)
        await capture(page, width + '-large-' + name)
      }
      await enter(button(page, 'Automation'))
      await enter(button(page, 'Registration…'))
      await expect(action(page, 'Close')).toBeFocused()
      await expect(action(page, 'Enable daily sync')).toBeInViewport({ ratio: 1 })
      await page.keyboard.press('Escape')
      await expect(button(page, 'Registration…')).toBeFocused()
      await enter(button(page, 'Connections'))
      await enter(button(page, 'Advanced…'))
      await enter(action(page, 'Configure map services'))
      const dialog = page.getByRole('dialog')
      await expect(dialog).toHaveAccessibleName('Maps and location sharing')
      const service = page.getByLabel('Reverse geocoding')
      await service.focus()
      await service.selectOption('custom')
      const endpoint = page.getByLabel('Geocoding endpoint')
      await page.keyboard.press('Tab')
      await expect(endpoint).toBeFocused()
      await expect(endpoint).toBeInViewport({ ratio: 1 })
      await expect(action(page, 'Cancel')).toBeInViewport({ ratio: 1 })
      const scroll = await endpoint.evaluate((node) => {
        for (let element = node.parentElement; element; element = element.parentElement)
          if (element.scrollTop > 0) return true
        return false
      })
      expect(scroll).toBe(true)
      await capture(page, width + '-services')
      await page.keyboard.press('Escape')
      await expect(button(page, 'Advanced…')).toBeFocused()
      await navigate(page, 'Library')
      await enter(button(page, 'Map'))
      expect(await map.boundingBox()).toMatchObject({ ...bounds, height: expectedMap })
      if (!rail) {
        const menu = await button(page, 'Menu').boundingBox()
        const list = await button(page, 'List').boundingBox()
        expect(menu!.x + menu!.width).toBeLessThan(list!.x)
      }
      await capture(page, width + '-map')
      await enter(button(page, 'List'))
      await enter(button(page, 'Analyze routes…'))
      await enter(action(page, 'Preview suggestions'))
      await capture(page, width + '-analysis')
      await enter(action(page, 'Review 8 routes'))
      expect(await map.boundingBox()).toMatchObject({ ...bounds, height: expectedMap })
      await capture(page, width + '-review')
      await large.evaluate((node) => {
        if (!(node instanceof HTMLStyleElement)) throw new Error('Missing 150% text override')
        node.remove()
      })
      await capture(page, width + '-standard-review')
      await expect(page.locator('.edit small').last()).toBeInViewport({ ratio: 1 })
      expect(await page.locator('main .footer').boundingBox()).toMatchObject({ height: 84 })
      expect(await map.boundingBox()).toMatchObject({ ...bounds, height: expectedMap })
      await page.addStyleTag({ content: 'html {font-size:150%}' })
      const stop = page.getByRole('checkbox', { name: 'Stop', exact: true })
      await stop.focus()
      await expect(stop).toBeInViewport({ ratio: 1 })
      await stop.press('Space')
      await expect(button(page, 'Apply 2 edits')).toBeInViewport({ ratio: 1 })
      const queue = button(page, 'Full queue · 1 of 8')
      await enter(queue)
      await page.keyboard.press('End')
      await expect(dialog.getByRole('button', { name: /Woodland ridge/ })).toBeFocused()
      await page.keyboard.press('Escape')
      await expect(queue).toBeFocused()
      await enter(queue)
      await page.keyboard.press('End')
      await page.keyboard.press('ArrowUp')
      await page.keyboard.press('Enter')
      await expect(button(page, 'Full queue · 7 of 8')).toBeFocused()
      await enter(button(page, 'Compare copies'))
      await enter(action(page, 'Compare copies'))
      expect(await map.boundingBox()).toMatchObject({ ...bounds, height: expectedMap })
      const remove = button(page, 'Review deletion…')
      await capture(page, width + '-duplicates')
      await enter(remove)
      await expect(action(page, 'Cancel')).toBeFocused()
      await capture(page, width + '-confirm')
      await expect(action(page, 'Delete older copy')).toBeInViewport({ ratio: 1 })
      await page.keyboard.press('Escape')
      await expect(remove).toBeFocused()
      await expect(remove).toBeInViewport({ ratio: 1 })
      expect(await page.evaluate(() => window.testRequests.map((a) => a.type))).toEqual([
        'analyze',
        'remove',
        'cancel',
      ])
    },
  )
}

test('screen reader tree identifies queue evidence, draft states, progress and verified results', async ({
  page,
}) => {
  await start(page, false, 'review')
  expect(await page.getByRole('navigation', { name: 'Routesmith' }).ariaSnapshot()).toContain(
    'button "Full Auto"',
  )
  await enter(button(page, 'Analyze routes…'))
  const modal = page.getByRole('dialog')
  expect(await modal.ariaSnapshot()).toContain('dialog "Analyze active routes?"')
  await enter(action(page, 'Preview suggestions'))
  await expect(modal).toHaveAccessibleName('8 routes to review')
  expect(await modal.ariaSnapshot()).toContain('heading "9 active routes checked"')
  await enter(action(page, 'Review 8 routes'))
  const main = page.getByRole('main')
  const review = await main.ariaSnapshot()
  for (const name of [
    'button "Full queue · 1 of 8"',
    'slider "Inspect distance along route"',
    'heading "River meadows"',
    'checkbox "Description" [checked]',
    'button "Apply 3 edits"',
  ])
    expect(review).toContain(name)
  const description = page.getByRole('checkbox', { name: 'Description' })
  await expect(description).toHaveAccessibleDescription(/climbing/)
  await description.press('Space')
  expect(await main.ariaSnapshot()).not.toContain('checkbox "Description" [checked]')
  await enter(button(page, 'Apply 2 edits'))
  await enter(action(page, 'Apply 2 edits'))
  await expect(modal).toHaveAccessibleName('Changes verified')
  const verified = await modal.ariaSnapshot()
  expect(verified).toContain('button "View history"')
  expect(verified).toContain('button "Next route"')
  await enter(action(page, 'View history'))
  expect(await modal.ariaSnapshot()).toContain('button "Restore changes…"')
})
