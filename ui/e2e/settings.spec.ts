import { test, expect, type Page } from '@playwright/test'
import { start } from './fixtures'

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })
const field = (page: Page, name: string) => page.getByLabel(name, { exact: true })

async function connections(page: Page) {
  await start(page, false, 'settings')
  await button(page, 'Settings').click()
  await button(page, 'Connections').click()
  await expect(page.getByText('No key', { exact: true })).toHaveCount(2)
}

test('opening view, units and home preview revert together, then persist into All routes', async ({
  page,
}) => {
  await start(page, false, 'settings')
  await expect(button(page, 'List')).toHaveAttribute('aria-pressed', 'true')
  await page.getByRole('button', { name: /^Favorites / }).click()
  await button(page, 'Settings').click()
  const view = field(page, 'Opening view'),
    units = field(page, 'Distance and elevation')
  const home = field(page, 'Near home'),
    radius = field(page, 'Home radius')
  const save = button(page, 'Save changes')
  await expect(save).toBeDisabled()
  await view.selectOption('grid')
  await units.selectOption({ label: 'Miles & feet' })
  await expect(page.getByText(/cards in a grid/)).toBeVisible()
  await expect(page.getByText(/mi .* ft ascent/)).toBeVisible()
  await home.fill('London')
  await expect(page.getByText(/England.*Ontario/)).toBeVisible()
  await expect(save).toBeDisabled()
  await home.fill('Not in the index')
  await expect(page.getByText(/Choose a known place/)).toBeVisible()
  await home.fill('Krakow')
  await expect(page.getByText(/within .* mi of Kraków/)).toBeVisible()
  await expect(radius.getByRole('option')).toHaveCount(5)
  await button(page, 'Revert').click()
  await expect(home).toHaveValue('')
  await expect(view).toHaveValue('list')
  await expect(page.getByText(/km .* m ascent/)).toBeVisible()
  await view.selectOption('grid')
  await home.fill('50.05, 19.92')
  await radius.selectOption({ label: '10 km' })
  await save.click()
  await expect(page.getByText('Preferences saved on this device.')).toBeVisible()
  await page.reload()
  await expect(button(page, 'Grid')).toHaveAttribute('aria-pressed', 'true')
  await expect(page.getByRole('heading', { name: 'All routes' })).toBeVisible()
  await button(page, 'Settings').click()
  await expect(home).toHaveValue('50.05, 19.92')
  await expect(page.getByText(/within 10 km/)).toBeVisible()
  await home.clear()
  await save.click()
  await expect(save).toBeDisabled()
  await expect(radius).toBeDisabled()
})

test('settings navigation reflects a pending save and accepts the next activation once it finishes', async ({
  page,
}) => {
  await start(page, false, 'saving')
  await button(page, 'Settings').click()
  await field(page, 'Distance and elevation').selectOption({ label: 'Miles & feet' })
  await button(page, 'Save changes').click()
  await expect(button(page, 'Saving…')).toBeDisabled()
  for (const tab of ['Library & data', 'Automation', 'Connections']) {
    await expect(button(page, tab)).toBeDisabled()
  }
  await page.evaluate(() => window.dispatchEvent(new Event('preferences-ready')))
  await expect(button(page, 'Save changes')).toBeDisabled()
  await button(page, 'Connections').click()
  await button(page, 'Back to library').click()
  const route = page.getByRole('listitem').filter({ hasText: 'River meadows' })
  await expect(route).toContainText('27.2 mi')
  await expect(route).toContainText('1,047 ft')
})

test('unsaved library settings can be kept or discarded within Settings and across the sidebar', async ({
  page,
}) => {
  await start(page, false, 'settings')
  await button(page, 'Settings').click()
  await field(page, 'Opening view').selectOption('map')
  await button(page, 'Connections').click()
  await button(page, 'Keep editing').click()
  await expect(field(page, 'Opening view')).toHaveValue('map')
  await button(page, 'Automation').click()
  await button(page, 'Discard changes').click()
  await button(page, 'Library & data').click()
  await expect(field(page, 'Opening view')).toHaveValue('list')
  await field(page, 'Near home').fill('Berlin')
  await button(page, 'Settings').click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await button(page, 'History').click()
  await button(page, 'Cancel').click()
  await expect(field(page, 'Near home')).toHaveValue('Berlin')
  await button(page, 'History').click()
  await button(page, 'Discard changes').click()
  await button(page, 'Settings').click()
  await expect(field(page, 'Near home')).toHaveValue('')
})

test('download cleanup explains its scope, handles cancellation and disables a second clear', async ({
  page,
}) => {
  await start(page, false, 'settings')
  await button(page, 'Settings').click()
  const clear = button(page, 'Clear downloads…')
  await clear.click()
  await expect(page.getByRole('dialog')).toContainText(/every account|all accounts/i)
  await button(page, 'Cancel').click()
  await expect(clear).toBeEnabled()
  await clear.click()
  await button(page, 'Clear downloads').click()
  await expect(page.getByText('0 B', { exact: true })).toBeVisible()
  await expect(clear).toBeDisabled()
  await expect(page.getByRole('button', { name: /^Day trips / })).toBeVisible()
})

test('the offline sample never offers Komoot sign-in or account switching', async ({ page }) => {
  await start(page, false, 'review')
  await button(page, 'Settings').click()
  await button(page, 'Connections').click()
  await expect(page.getByText('Generated routes only.', { exact: false })).toBeVisible()
  await button(page, 'Manage').click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toContainText('This session cannot access Komoot')
  await expect(button(page, 'Reconnect or switch…')).toHaveCount(0)
  await expect(field(page, 'Password')).toHaveCount(0)
})

test('Komoot reconnection and disconnection are separate, cancellable account decisions', async ({
  page,
}) => {
  await connections(page)
  const manage = button(page, 'Manage')
  const reconnect = button(page, 'Reconnect or switch…')
  const dialog = page.getByRole('dialog')
  await manage.click()
  await expect(dialog).toContainText('private and friends-only routes')
  await expect(dialog).toContainText('Automatic deletion needs separate approval')
  await reconnect.click()
  await expect(dialog).toContainText('Switching accounts turns off deletion permission')
  await field(page, 'Email address').fill('fixture@example.invalid')
  await field(page, 'Password').fill('fixture-only')
  await button(page, 'Cancel').click()
  await manage.click()
  await reconnect.click()
  await expect(field(page, 'Password')).toHaveValue('')
  await button(page, 'Cancel').click()
  await manage.click()
  await button(page, 'Disconnect…').click()
  await expect(dialog).toContainText('Other service keys stay in the vault')
  await button(page, 'Cancel').click()
  await expect(manage).toBeVisible()
})

test('a provider vault failure can be retried without blocking the other provider', async ({ page }) => {
  await start(page, false, 'settings')
  // Simulate the exclusive native vault access and fail only its first probe.
  await page.evaluate(() => {
    type Action = { type: string; provider?: string }
    type Host = { invoke: (cmd: string, args: { action?: Action }) => Promise<unknown> }
    const host = (window as unknown as { __TAURI_INTERNALS__: Host }).__TAURI_INTERNALS__
    const invoke = host.invoke
    let active = false
    let locked = true
    host.invoke = async (cmd, args) => {
      if (args?.action?.type !== 'provider') return invoke(cmd, args)
      if (active) throw 'Writer busy'
      active = true
      try {
        await Promise.resolve()
        if (locked && args.action.provider === 'ai') {
          locked = false
          throw 'Vault locked'
        }
        return await invoke(cmd, args)
      } finally {
        active = false
      }
    }
  })
  await button(page, 'Settings').click()
  await button(page, 'Connections').click()
  await expect(page.getByText('Vault unavailable', { exact: true })).toHaveCount(1)
  await expect(page.getByText('No key', { exact: true })).toHaveCount(1)
  await button(page, 'Configure AI provider').click()
  await button(page, 'Retry vault').click()
  await expect(button(page, 'Retry vault')).toHaveCount(0)
  await page.keyboard.press('Escape')
  await expect(page.getByText('No key', { exact: true })).toHaveCount(2)
})

test('keys remain masked, isolated per destination, preserved when blank and removable independently', async ({
  page,
}) => {
  await connections(page)
  const ai = button(page, 'Configure AI provider')
  const nextgis = button(page, 'Configure NextGIS')
  const secret = field(page, 'API key')
  const save = button(page, 'Save settings')
  const stored = page.getByText('Key saved', { exact: true })
  const endpoint = field(page, 'Service endpoint')
  await nextgis.click()
  const personal = field(page, 'Overpass API link')
  await expect(personal).toHaveAttribute('type', 'password')
  await personal.fill('https://nextgis.com.example.org/overpass/test')
  await expect(button(page, 'Save key')).toBeDisabled()
  await page.getByRole('checkbox').check()
  await expect(button(page, 'Save key')).toBeDisabled()
  await personal.fill('https://overpass.nextgis.com/fixture-map')
  await button(page, 'Save key').click()
  await expect(stored).toHaveCount(1)
  await ai.click()
  await expect(secret).toHaveAttribute('type', 'password')
  await secret.fill('fixture-ai')
  await save.click()
  await expect(stored).toHaveCount(2)
  await ai.click()
  await expect(secret).toHaveValue('')
  await field(page, 'Model').fill('other-model')
  await save.click()
  await expect(stored).toHaveCount(2)
  await ai.click()
  await secret.fill('must-be-discarded')
  await endpoint.fill('https://user@example.org/v1')
  await expect(page.getByRole('alert')).toContainText('HTTPS')
  await expect(save).toBeDisabled()
  await endpoint.fill('https://alternate.example/v1')
  await expect(secret).toHaveCount(0)
  await expect(save).toBeDisabled()
  await page.getByRole('checkbox').check()
  await endpoint.fill('https://other.example/v1')
  await expect(page.getByRole('checkbox')).not.toBeChecked()
  await page.getByRole('checkbox').check()
  await save.click()
  await expect(stored).toHaveCount(1)
  await ai.click()
  await expect(field(page, 'Model')).toHaveValue('other-model')
  await expect(secret).toHaveValue('')
  await expect(button(page, 'Remove…')).toHaveCount(0)
  await endpoint.fill('https://example.org/v1')
  await page.getByRole('checkbox').check()
  await save.click()
  await expect(stored).toHaveCount(2)
  await ai.click()
  await button(page, 'Remove…').click()
  await button(page, 'Cancel').click()
  await button(page, 'Remove…').click()
  await button(page, 'Remove key').click()
  await expect(stored).toHaveCount(1)
  await nextgis.click()
  await expect(button(page, 'Remove…')).toBeVisible()
})

test('personal NextGIS links cannot become public service addresses or consent labels', async ({ page }) => {
  await connections(page)
  const dialog = page.getByRole('dialog')
  const check = async (label: string, address: string) => {
    const input = field(page, label)
    const original = await input.inputValue()
    await input.fill(address)
    await expect(dialog.getByRole('alert')).toContainText('secure NextGIS field')
    await expect(button(page, 'Save settings')).toBeDisabled()
    await expect(dialog).not.toContainText('fixture-path')
    await expect(dialog.getByRole('checkbox', { name: /fixture-path/ })).toHaveCount(0)
    await input.fill(original)
  }
  await button(page, 'Configure AI provider').click()
  await check('Service endpoint', 'https://NextGIS.com/fixture-path')
  await button(page, 'Cancel').click()
  await button(page, 'Advanced…').click()
  await button(page, 'Configure map services').click()
  await check('Overpass endpoint', 'https://overpass.nextgis.com/fixture-path')
  await check('Wikidata endpoint', 'https://api.NextGIS.com./fixture-path')
  await field(page, 'Reverse geocoding').selectOption('custom')
  await check('Geocoding endpoint', 'https://alt.nextgis.com../fixture-path')
  expect(await page.evaluate(() => sessionStorage.prefs)).toBeUndefined()
})

for (const change of ['destination', 'account']) {
  test('a combined settings and key save never follows a changed ' + change, async ({ page }) => {
    await connections(page)
    await page.evaluate((change) => {
      const host = (window as any).__TAURI_INTERNALS__
      const invoke = host.invoke
      let updated = false
      host.invoke = async (cmd: string, args: any) => {
        const action = args?.action
        if (action?.type === 'provider' && action.change) {
          document.body.dataset.keySubmitted = 'yes'
          return false
        }
        const result = await invoke(cmd, args)
        if (action?.type === 'preferences') updated = true
        if (action?.type === 'open' && updated) {
          if (change === 'destination') result.snapshot.preferences.ai = 'https://changed.example/v1'
          else result.snapshot.account = '990002'
          document.body.dataset.profileChanged = 'yes'
        }
        return result
      }
    }, change)
    await button(page, 'Configure AI provider').click()
    await field(page, 'Model').fill('other-model')
    await field(page, 'API key').fill('fixture-only')
    await button(page, 'Save settings').click()
    await expect(page.locator('body')).toHaveAttribute('data-profile-changed', 'yes')
    if (change === 'destination') {
      await expect(page.getByRole('dialog')).toContainText('The key was not saved')
      await expect(button(page, 'Save settings')).toBeDisabled()
    } else await expect(page.getByRole('dialog')).toHaveCount(0)
    await expect(page.locator('body')).not.toHaveAttribute('data-key-submitted', 'yes')
  })
}

test('an old automation draft cannot overwrite newer location sharing settings', async ({ page }) => {
  await start(page, false, 'settings')
  await button(page, 'Settings').click()
  await button(page, 'Automation').click()
  await field(page, 'Daily sync time').fill('11:15')
  await expect(button(page, 'Save changes')).toBeEnabled()
  await page.evaluate(() => {
    const host = (window as any).__TAURI_INTERNALS__
    const invoke = host.invoke
    host.invoke = async (cmd: string, args: any) => {
      const result = await invoke(cmd, args)
      if (args?.action?.type === 'open')
        result.snapshot.preferences.geocoder = 'https://changed.example/reverse'
      return result
    }
  })
  await button(page, 'Registration…').click()
  await button(page, 'Check again').click()
  await button(page, 'Close').click()
  await expect(page.getByText(/Settings changed in another window/)).toBeVisible()
  await expect(button(page, 'Save changes')).toBeDisabled()
  await button(page, 'Revert').click()
  await expect(field(page, 'Daily sync time')).toHaveValue('08:00')
  await expect(page.getByText(/Settings changed in another window/)).toHaveCount(0)
})

test('advanced pricing and map endpoints validate, require independent consent and allow clearing overrides', async ({
  page,
}) => {
  await connections(page)
  const advanced = button(page, 'Advanced…')
  const prices = button(page, 'Configure models and pricing')
  const save = button(page, 'Save settings')
  const analyst = field(page, 'Title analyst'),
    input = field(page, 'Input rate'),
    output = field(page, 'Output rate')
  await advanced.click()
  await expect(page.getByRole('dialog')).toContainText('private')
  await expect(page.getByRole('dialog')).toContainText('downloads')
  await prices.click()
  await expect(page.getByText(/Cost estimate unavailable/)).toBeVisible()
  await analyst.fill('analyst')
  await input.fill('-3')
  await expect(save).toBeDisabled()
  await input.fill('0.2')
  await output.fill('0')
  await field(page, 'Analyst input rate').fill('1.5')
  await field(page, 'Analyst output rate').fill('3.5')
  await save.click()
  await advanced.click()
  await prices.click()
  await expect(input).toHaveValue('0.2')
  await expect(output).toHaveValue('0')
  await expect(field(page, 'Analyst input rate')).toHaveValue('1.5')
  await expect(field(page, 'Analyst output rate')).toHaveValue('3.5')
  await expect(analyst).toHaveValue('analyst')
  await button(page, 'Clear overrides').click()
  await save.click()
  await advanced.click()
  await prices.click()
  for (const f of [analyst, input, output]) await expect(f).toHaveValue('')
  await button(page, 'Cancel').click()
  await button(page, 'Configure map services').click()
  await field(page, 'Wikidata endpoint').fill('http://insecure.example')
  await expect(save).toBeDisabled()
  await field(page, 'Wikidata endpoint').fill('https://wiki.example/v1')
  await field(page, 'Overpass endpoint').fill('https://map.example/v1')
  await page.getByRole('checkbox', { name: /approximate/ }).check()
  await expect(save).toBeDisabled()
  await page.getByRole('checkbox', { name: /public IDs/ }).check()
  await field(page, 'User agent').fill('  ')
  await expect(save).toBeDisabled()
  await field(page, 'User agent').fill('Test / 1')
  await save.click()
  await advanced.click()
  await button(page, 'Configure map services').click()
  await expect(field(page, 'User agent')).toHaveValue('Test / 1')
  await expect(field(page, 'Wikidata endpoint')).toHaveValue('https://wiki.example/v1')
  await expect(field(page, 'Overpass endpoint')).toHaveValue('https://map.example/v1')
  await expect(page.getByRole('checkbox')).toHaveCount(0)
})

test('location consent is specific to the saved endpoint, separate from map files and never extends to public Nominatim', async ({
  page,
}) => {
  await connections(page)
  const open = async () => {
    await button(page, 'Advanced…').click()
    await button(page, 'Configure map services').click()
  }
  const save = button(page, 'Save settings')
  const service = field(page, 'Reverse geocoding')
  const endpoint = field(page, 'Geocoding endpoint')
  const publicPoints = page.getByRole('checkbox', { name: /exact points for public rides/ })
  const privatePoints = page.getByRole('checkbox', { name: /private and friends-only rides/ })
  await open()
  await expect(service).toHaveValue('off')
  await button(page, 'Choose file…').click()
  await expect(page.getByRole('dialog')).toContainText('/private/maps/local.mbtiles')
  await service.selectOption('custom')
  await endpoint.fill('https://nominatim.openstreetmap.org./reverse')
  await expect(save).toBeDisabled()
  await endpoint.fill('https://maps.example/reverse')
  await expect(save).toBeDisabled()
  await expect(privatePoints).toHaveCount(0)
  await publicPoints.check()
  await save.click()
  await open()
  await expect(privatePoints).not.toBeChecked()
  await privatePoints.check()
  await save.click()
  await open()
  await expect(privatePoints).toBeChecked()
  await button(page, 'Track only').click()
  await endpoint.fill('https://other.example/reverse')
  await expect(privatePoints).toHaveCount(0)
  await expect(publicPoints).not.toBeChecked()
  await publicPoints.check()
  await service.selectOption('public')
  await expect(publicPoints).not.toBeChecked()
  await expect(privatePoints).toHaveCount(0)
  await expect(page.getByRole('dialog')).toContainText('five or fewer active routes')
  await publicPoints.check()
  await save.click()
  await open()
  await expect(privatePoints).toHaveCount(0)
  const saved = await page.evaluate(() => JSON.parse(sessionStorage.prefs))
  expect(saved).toMatchObject({
    geocoder: 'https://nominatim.openstreetmap.org/reverse',
    private_points: false,
    map_path: '',
  })
  await page.keyboard.press('Escape')
  await button(page, 'Library').click()
  await button(page, 'Analyze routes…').click()
  await expect(page.getByRole('dialog')).toContainText('skipped for more than five active routes')
})

test('a failed account switch reloads suspension and disconnect still surfaces vault cleanup errors', async ({
  page,
}) => {
  await connections(page)
  await page.evaluate(() => {
    const host = (window as any).__TAURI_INTERNALS__
    const invoke = host.invoke
    let suspended = false,
      signedOut = false
    host.invoke = async (cmd: string, args: any) => {
      const action = args?.action
      if (action?.type === 'connect') {
        suspended = true
        throw 'Session refused'
      }
      if (action?.type === 'disconnect') {
        signedOut = true
        throw 'Signed out locally. The vault could not verify removal.'
      }
      const result = await invoke(cmd, args)
      if (action?.type === 'open' && signedOut) result.snapshot = null
      else if (action?.type === 'open' && suspended)
        result.snapshot.schedule = {
          enabled: false,
          available: true,
          state: 'suspended',
          message: 'Schedule suspended pending review.',
        }
      return result
    }
  })
  await button(page, 'Manage').click()
  await button(page, 'Reconnect or switch…').click()
  await field(page, 'Email address').fill('offline@example.invalid')
  await field(page, 'Password').fill('test-only')
  await button(page, 'Sign in and refresh').click()
  await expect(page.getByRole('alert')).toContainText('Session refused')
  await expect(field(page, 'Password')).toHaveValue('')
  await button(page, 'Cancel').click()
  await button(page, 'Automation').click()
  await expect(page.getByText('Schedule suspended pending review.')).toBeVisible()
  await button(page, 'Connections').click()
  await button(page, 'Manage').click()
  await button(page, 'Disconnect…').click()
  await button(page, 'Disconnect').click()
  await expect(page.getByRole('alert')).toContainText('vault could not verify removal')
  await expect(button(page, 'Connect Komoot')).toBeVisible()
})

test('another window signing out hides a private library and closes its detail', async ({ page }) => {
  await start(page, false, 'another-window')
  await page.getByLabel('View River meadows Road cycling · Tyniec', { exact: true }).click()
  await page.evaluate(() => (document.body.dataset.switchAccount = 'signed-out'))
  await expect(page.getByText('Connect your Komoot account')).toBeVisible({ timeout: 6000 })
  await expect(page.getByText('River meadows')).toHaveCount(0)
})
