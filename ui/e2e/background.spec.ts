import { test, expect } from '@playwright/test'
import { start } from './fixtures'
for (const mode of ['track-only', 'offline-map', 'offline-map-empty', 'offline-map-corrupt']) {
  test('Map rendering stays local with ' + mode, async ({ page }) => {
    const external: string[] = []
    page.on('request', (req) => {
      if (!req.url().startsWith('http://desktop.local/') && !req.url().startsWith('data:'))
        external.push(req.url())
    })
    await start(page, false, mode)
    await page.getByRole('button', { name: 'Map', exact: true }).click()
    await expect(page.locator('.surface path').first()).toBeVisible()
    if (mode !== 'track-only') await expect(page.locator('body')).toHaveAttribute('data-tiles', /^[1-9]/)
    if (mode === 'offline-map') {
      await expect(page.locator('.legend')).toContainText('Partial map · © Local atlas')
      await expect(page.locator('.surface image')).toHaveCount(1)
    } else {
      await expect(page.locator('.legend')).toContainText('Track only · Komoot')
      await expect(page.locator('.surface image')).toHaveCount(0)
    }
    await page.getByRole('button', { name: 'List', exact: true }).click()
    if (mode === 'track-only') expect(await page.locator('body').getAttribute('data-tiles')).toBeNull()
    expect(external).toEqual([])
  })
}
