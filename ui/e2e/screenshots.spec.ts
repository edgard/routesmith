// npm run build && ROUTESMITH_SCREENSHOTS=docs/screenshots npm run test:ui -- screenshots.spec.ts
import { expect, test } from '@playwright/test'
import path from 'node:path'
import { start } from './fixtures'

// Fictional loops with varied outlines and elevation profiles. Coordinates
// are offsets in km from an arbitrary origin. The fixture measures each track
// before the UI renders it. Route 6 is an exact copy of route 0.
function sampleTracks() {
  const shapes = [
    [-11, 0, 7.6, 2.3, 45],
    [-4, 12, 5.4, 5.4, 119],
    [13.8, 1, 8.6, 4.9, 38],
    [-13, 3, 4.7, 2.8, 58],
    [6, -8, 5.8, 3.6, 108],
    [0.4, -1, 3.1, 1.5, 31],
    [],
    [-7, -1, 5.6, 2.1, 95],
    [-10, -18, 10.3, 5.1, 147],
    [0, 0, 1.9, 1.1, 31],
    [0, -30, 1.5, 1.6, 98],
  ]
  return shapes.map((_, i) => {
    const k = i === 6 ? 0 : i
    const [x0, y0, width, height, relief] = shapes[k]
    const seed = k * 1.31
    return Array.from({ length: 321 }, (_, j) => {
      const t = (2 * Math.PI * j) / 320
      const s = (n: number) => Math.sin(n * t + seed * Math.sqrt(n))
      const c = (n: number) => Math.cos(n * t - seed * Math.sqrt(5 * n))
      const r = 1 + 0.21 * c(3) + 0.09 * s(6) + 0.05 * s(9) + 0.03 * c(17) + 0.017 * c(31) + 0.01 * s(72)
      const x = width * (r * s(1) + 0.09 * c(4) + 0.023 * s(23) + 0.007 * c(83))
      const y =
        height * (r * c(1) + 0.27 * s(4) + 0.095 * c(9) + 0.044 * s(27) + 0.019 * c(43) + 0.011 * c(103)) +
        x * (0.18 + 0.52 * Math.sin(seed * 1.7))
      const h =
        1.3 -
        (0.65 + 0.29 * Math.cos(seed)) * c(1) +
        0.4 * s(3 + (k % 3)) +
        0.26 * c(5 + (k % 5)) +
        0.2 * s(7) +
        0.11 * c(11) +
        0.045 * s(21) +
        0.022 * c(36) +
        0.006 * c(70)
      return { lat: 50.04 + (y0 + y) / 111, lon: 19.91 + (x0 + x) / 71.4, ele: 220 + relief * h }
    })
  })
}

const output = process.env.ROUTESMITH_SCREENSHOTS
if (output) {
  test.use({ locale: 'en-US', timezoneId: 'Europe/Warsaw', reducedMotion: 'reduce' })
  test('capture the README from one offline library', async ({ page }) => {
    const button = (name: string) => page.getByRole('button', { name, exact: true })
    const capture = async (label: string) => {
      await page.mouse.move(0, 0)
      await page.evaluate(() => document.fonts.ready)
      await page.screenshot({ path: path.join(output, label + '.png'), animations: 'disabled' })
    }
    await start(page, false, 'review', sampleTracks())
    await button('Full Auto').click()
    await expect(button('Run Full Auto')).toBeEnabled()
    await capture('full-auto')
    await button('Library').click()
    await button('Favorites 3').click()
    await button('Map').click()
    await expect(page.getByText('3 of 3 tracks shown')).toBeVisible()
    await capture('map')
    await button('List').click()
    await button('All routes 9').click()
    await button('Analyze routes…').click()
    await button('Preview suggestions').click()
    await page.getByRole('dialog').getByRole('button', { name: 'Review 8 routes' }).click()
    await expect(button('Apply 3 edits')).toBeEnabled()
    await capture('review')
    await button('Back').click()
    await expect(button('Review 8 routes')).toBeVisible()
    await capture('library')
  })
}
