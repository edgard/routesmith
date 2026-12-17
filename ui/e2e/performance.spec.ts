import { test, expect } from '@playwright/test'
import { start } from './fixtures'

// Opt in on a quiet machine. Include the commit and a browser frame, not
// Playwright polling delays. Refresh includes the host's structured clone.
test('10,000 routes fit the interactive filter budget in all views', async ({ page, browserName }) => {
  test.skip(
    process.env.ROUTESMITH_BENCH !== '1' || browserName !== 'chromium',
    'Dedicated Chromium benchmark',
  )
  test.setTimeout(120000)
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('Performance.enable')
  const heap = async () => {
    await cdp.send('HeapProfiler.collectGarbage')
    const { metrics } = await cdp.send('Performance.getMetrics')
    return Math.round(metrics.find((v) => v.name === 'JSHeapUsedSize')!.value / 104857.6) / 10
  }
  await start(page, false, 'large')
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const list = page.getByRole('list', { name: 'Matching routes' })
  const rows = list.getByRole('listitem')
  await expect(rows.first()).toHaveAttribute('aria-setsize', '10000')
  const initial = await heap()
  const t = await page.evaluate(() => performance.now())
  await button('Refresh').click()
  await expect(button('Refresh')).toBeEnabled()
  await expect(rows.first()).toHaveAttribute('aria-setsize', '10000')
  const refreshMs = Math.round((await page.evaluate(() => performance.now())) - t)
  console.log({ initialMiB: initial, refreshMs, afterRefreshMiB: await heap() })
  for (const view of ['List', 'Grid', 'Map']) {
    await button(view).click()
    await expect(rows.first()).toHaveAttribute('aria-setsize', '10000')
    expect(await rows.count()).toBeLessThan(80)
    await list.evaluate((node) => {
      node.scrollTop = node.scrollHeight
    })
    await expect(rows.last()).toHaveAttribute('aria-posinset', '10000')
    await list.evaluate((node) => {
      node.scrollTop = 0
    })
    await expect(rows.first()).toHaveAttribute('aria-posinset', '1')
    const measurements = await page.evaluate(async (view) => {
      const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()))
      const input = document.querySelector<HTMLInputElement>('[aria-label="Search routes"]')
      const area = () => document.querySelector<HTMLButtonElement>('button.area')!
      const samples: number[] = []
      for (let i = 0; i < 32; i++) {
        const enable = i % 2 === 0
        if (view === 'Map' && enable) {
          area().click()
          await frame()
        }
        await frame()
        const t = performance.now()
        if (view === 'Map') area().click()
        else {
          input!.value = enable ? 'Route ' + String((i / 2) % 10) : ''
          input!.dispatchEvent(new Event('input', { bubbles: true }))
        }
        await frame()
        const elapsed = performance.now() - t
        if (view === 'Map') {
          const status = document.querySelector('.comparison [role=status]')!.textContent!
          if (enable === status.startsWith('10000 of')) throw Error(status)
        } else if (
          document.querySelector('[aria-setsize]')?.getAttribute('aria-setsize') !==
          (enable ? '1000' : '10000')
        )
          throw Error('Stale search result')
        if (i > 1) samples.push(elapsed)
      }
      return samples.sort((a, b) => a - b)
    }, view)
    const p95 = measurements[Math.ceil(measurements.length * 0.95) - 1]
    console.log({ view, p95ms: Number(p95.toFixed(1)), heapMiB: await heap(), n: measurements.length })
    expect.soft(p95).toBeLessThan(200)
  }
})
