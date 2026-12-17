import { test, expect, type Page } from '@playwright/test'
import path from 'node:path'
import { start } from './fixtures'

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })
const field = (page: Page, name: string) => page.getByRole('checkbox', { name, exact: true })
const dialog = (page: Page) => page.getByRole('dialog')
const act = (page: Page, name: string) => dialog(page).getByRole('button', { name, exact: true })
const scenario = (page: Page, outcome: Window['testOutcome']) =>
  page.evaluate((value) => {
    window.testOutcome = value
  }, outcome)
const requests = (page: Page) => page.evaluate(() => window.testRequests)
async function capture(page: Page, name: string) {
  if (process.env.ROUTESMITH_CAPTURE)
    await page.screenshot({ path: path.join(process.env.ROUTESMITH_CAPTURE, name + '.png') })
}
async function analyze(page: Page) {
  await button(page, 'Analyze routes…').click()
  await act(page, 'Preview suggestions').click()
}
async function review(page: Page) {
  await start(page, false, 'review')
  await analyze(page)
  await act(page, 'Review 8 routes').click()
}
async function apply(page: Page, count: number) {
  const name = 'Apply ' + count + (count === 1 ? ' edit' : ' edits')
  await button(page, name).click()
  await act(page, name).click()
  await expect(dialog(page)).toHaveAccessibleName('Changes verified')
}

for (let mask = 1; mask < 8; mask++) {
  test('Review authorizes only selected fields, mask ' + mask, async ({ page }) => {
    await review(page)
    const expected = []
    for (const [i, name] of ['Title', 'Description', 'Stop'].entries()) {
      if (mask & (1 << i)) expected.push(['title', 'description', 'stops'][i])
      else await field(page, name).uncheck()
    }
    await apply(page, expected.length)
    const sent = await requests(page)
    expect(sent.map((a) => a.type)).toEqual(['analyze', 'apply', 'confirm'])
    expect(sent[1]).toMatchObject({ id: '1000', fields: expected, alternate: false })
    expect(sent[2]).toMatchObject({ token: 'preview-2', export: false })
    expect(sent[2]).not.toHaveProperty('fields')
    await act(page, 'Close').click()
    if (mask !== 7) {
      for (const fieldName of expected) {
        const name = (
          { stops: 'Stop', title: 'Title', description: 'Description' } as Record<string, string>
        )[fieldName]
        await expect(field(page, name)).toHaveCount(0)
      }
      await expect(button(page, 'Full queue · 1 of 8')).toBeVisible()
    } else {
      await expect(button(page, 'Full queue · 1 of 7')).toBeVisible()
      await expect(page.getByRole('heading', { name: 'Limestone valley' })).toBeVisible()
    }
  })
}

test('alternate title-only action leaves other fields unsubmitted and a stale plan cannot replay', async ({
  page,
}) => {
  await review(page)
  await button(page, 'Compare titles').click()
  await page.getByRole('radio', { name: /River meadows via Tyniec/ }).check()
  await act(page, 'Apply title only').click()
  await scenario(page, 'stale')
  await act(page, 'Apply 1 edit').click()
  await expect(dialog(page)).toContainText('proposal changed')
  await act(page, 'Close').click()
  await expect(field(page, 'Description')).toBeChecked()
  await expect(field(page, 'Stop')).toBeChecked()
  expect((await requests(page))[1]).toMatchObject({ type: 'apply', fields: ['title'], alternate: true })
  expect((await requests(page)).filter((a) => a.type === 'confirm')).toHaveLength(1)
})

test('verified subset restores require a fresh exact confirmation and leave unrelated fields available', async ({
  page,
}) => {
  await review(page)
  await apply(page, 3)
  await act(page, 'View history').click()
  await expect(dialog(page)).toContainText('run-3')
  await capture(page, 'run-details')
  await act(page, 'Close').click()
  await capture(page, 'history-verified')
  await button(page, 'Restore changes…').click()
  await page.getByRole('checkbox', { name: /^Description/ }).uncheck()
  await page.getByRole('checkbox', { name: /^Stops/ }).uncheck()
  await expect(dialog(page)).toContainText('1 edit on 1 route')
  await capture(page, 'restore-selection')
  await page.evaluate(() => {
    const operation = window.testOperation
    window.testOperation = async (...args) => {
      const preview = await operation(...args)
      if (args[1].type !== 'restore') return preview
      return {
        ...(preview as object),
        title: 'Restore 1 field on 1 route?',
        message: 'Run 4fdbabff-f232-49eb-8e51-aebe10548a5a · Account 990001\nTitle: New name → Original name',
      }
    }
  })
  await act(page, 'Preview restore').click()
  await expect(act(page, 'Cancel')).toBeFocused()
  await expect(dialog(page)).toHaveAccessibleName('Restore 1 field on 1 route?')
  await expect(dialog(page).getByRole('heading', { name: 'Restore 1 field on 1 route?' })).toBeVisible()
  await expect(dialog(page)).toHaveAccessibleDescription('')
  await expect(dialog(page)).toContainText('Run 4fdbabff-f232-49eb-8e51-aebe10548a5a')
  await expect(dialog(page)).toContainText('Title: New name → Original name')
  await act(page, 'Restore changes').click()
  await expect(dialog(page)).toHaveAccessibleName('Restore complete')
  await act(page, 'Close').click()
  await expect(dialog(page)).toContainText('Original run')
  await page.getByRole('button', { name: /Original run/ }).click()
  await expect(dialog(page)).toContainText('2 edits on 1 route')
  expect((await requests(page)).find((r) => r.type === 'restore')).toMatchObject({
    run: 'run-3',
    ids: ['1000'],
    fields: ['title'],
    resume: false,
  })
})

test('unresolved restoration reads back first and needs explicit resume or end', async ({ page }) => {
  await review(page)
  await apply(page, 3)
  await act(page, 'View history').click()
  await act(page, 'Restore changes…').click()
  await act(page, 'Preview restore').click()
  await scenario(page, 'unresolved')
  await act(page, 'Restore changes').click()
  await expect(dialog(page)).toContainText('No remaining work')
  await act(page, 'View history').click()
  await act(page, 'Check status').click()
  await expect(dialog(page)).toHaveAccessibleName('Check the last request?')
  await expect(dialog(page)).toContainText('Read back the last result without issuing another change.')
  await act(page, 'Cancel').click()
  expect((await requests(page)).filter((r) => r.type === 'resolve')).toHaveLength(0)
  await button(page, 'Review recovery').click()
  await act(page, 'Check status').click()
  await act(page, 'Check status').click()
  await act(page, 'View history').click()
  await act(page, 'Resume restore…').click()
  await page.getByRole('checkbox', { name: /^Description/ }).uncheck()
  await act(page, 'Preview restore').click()
  await act(page, 'Cancel').click()
  expect((await requests(page)).filter((r) => r.type === 'restore').at(-1)).toMatchObject({
    fields: ['title', 'stops'],
    resume: true,
  })
  await button(page, 'Review recovery').click()
  await act(page, 'End remaining work').click()
  await act(page, 'End remaining work').click()
  await expect(dialog(page)).toHaveAccessibleName('Stopped')
  await act(page, 'View history').click()
  await expect(dialog(page).getByText('No change was sent.', { exact: true })).toHaveCount(3)
  await expect(dialog(page)).not.toContainText('Unverified')
  expect((await requests(page)).filter((r) => r.type === 'resolve').map((r) => r.end)).toEqual([false, true])
})

test('manual duplicate approval binds both IDs and removes only the older queue entry', async ({ page }) => {
  await review(page)
  await button(page, 'Full queue · 1 of 8').click()
  await page.getByRole('button', { name: /Meadows copy/ }).click()
  await button(page, 'Compare copies').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Compare copies', exact: true }).click()
  await button(page, 'Review deletion…').click()
  await act(page, 'Cancel').click()
  await expect(button(page, 'Keep both for now')).toBeVisible()
  expect((await requests(page)).filter((r) => r.type === 'confirm')).toHaveLength(0)
  await button(page, 'Review deletion…').click()
  await act(page, 'Delete older copy').click()
  await expect(dialog(page)).toHaveAccessibleName('No exact duplicates')
  await expect(dialog(page)).toContainText('River meadows kept')
  await expect(dialog(page)).toContainText('8 active routes')
  await capture(page, 'duplicates-cleared')
  await act(page, 'Done').click()
  await expect(button(page, 'View River meadows')).toBeVisible()
  await expect(button(page, 'Back to Review')).toBeFocused()
  await button(page, 'Back to Review').click()
  await expect(button(page, 'Full queue · 1 of 7')).toBeVisible()
  const sent = await requests(page)
  expect(sent.map((r) => r.type)).toEqual(['analyze', 'remove', 'cancel', 'remove', 'confirm'])
  expect(sent[3]).toMatchObject({ copy: '994', keeper: '1000' })
})

test('paid analysis and automatic titles require a configured provider before any work', async ({ page }) => {
  await start(page)
  await button(page, 'Analyze routes…').click()
  await expect(dialog(page)).toHaveAccessibleName('Choose an AI provider')
  await act(page, 'Set up AI').click()
  await expect(button(page, 'Configure AI provider')).toBeVisible()
  await button(page, 'Full Auto').click()
  await button(page, 'Run Full Auto').click()
  await expect(dialog(page)).toContainText('Full Auto needs a key to suggest titles')
  await expect(act(page, 'Run now')).toHaveCount(0)
  expect(await requests(page)).toEqual([])
})

test('cancel, partial provider failure, retry and empty analysis never submit an edit', async ({ page }) => {
  await start(page, false, 'review')
  await scenario(page, 'hold')
  await analyze(page)
  await expect(page.getByRole('progressbar')).toHaveAttribute('value', '3')
  const tree = await dialog(page).ariaSnapshot()
  expect(tree).toContain('progressbar "Operation progress"')
  expect(tree).toContain('Checking tracks')
  expect(tree).toContain('button "Cancel"')
  await capture(page, 'progress')
  await act(page, 'Cancel').click()
  await expect(dialog(page)).toHaveAccessibleName('Stopped')
  await act(page, 'Retry analysis…').click()
  await scenario(page, 'failed')
  await act(page, 'Preview suggestions').click()
  await expect(dialog(page)).toContainText('Provider unavailable')
  await expect(dialog(page)).toContainText('2 AI requests · Estimate unavailable')
  await act(page, 'Retry analysis…').click()
  await scenario(page, 'empty')
  await act(page, 'Preview suggestions').click()
  await expect(dialog(page)).toHaveAccessibleName('No decisions to review')
  expect((await requests(page)).map((r) => r.type)).toEqual(['analyze', 'stop', 'analyze', 'analyze'])
})

test('native close can stay, or request a safe stop before destroying the webview', async ({ page }) => {
  await start(page, false, 'review')
  await button(page, 'Full Auto').click()
  await button(page, 'Run Full Auto').click()
  await scenario(page, 'hold')
  await act(page, 'Run now').click()
  await expect(page.getByRole('progressbar')).toHaveAttribute('value', '3')
  await page.evaluate(() => window.dispatchEvent(new Event('test-close')))
  await expect(button(page, 'Stay')).toBeFocused()
  await button(page, 'Stay').click()
  await expect(page.locator('body')).not.toHaveAttribute('data-closed', 'true')
  await page.evaluate(() => window.dispatchEvent(new Event('test-close')))
  await button(page, 'Stop and close').click()
  await expect(page.locator('body')).toHaveAttribute('data-closed', 'true')
  expect((await requests(page)).map((r) => r.type)).toEqual(['auto', 'stop'])
})

test('daily registration and automatic deletion require separate approvals and can be withdrawn independently', async ({
  page,
}) => {
  await start(page, false, 'signed-in')
  await button(page, 'Settings').click()
  await button(page, 'Automation').click()
  const daily = page.getByRole('switch', { name: 'Daily sync' })
  await expect(daily).toHaveAttribute('aria-checked', 'false')
  await page.getByLabel('Daily sync time').fill('09:30')
  await expect(daily).toBeDisabled()
  await button(page, 'Save changes').click()
  await daily.click()
  await expect(dialog(page)).toContainText('09:30 local')
  await expect(dialog(page)).toContainText('Charges may apply')
  await expect(dialog(page)).toContainText('never grants deletion')
  await act(page, 'Enable daily sync').click()
  await expect(daily).toHaveAttribute('aria-checked', 'true')
  await button(page, 'Review permission…').click()
  await act(page, 'Allow automatic deletion').click()
  await expect(button(page, 'Turn off deletion')).toBeVisible()
  await button(page, 'Open Full Auto').click()
  await button(page, 'Run and delete 1 copy…').click()
  await expect(dialog(page)).toContainText('Meadows copy (994)')
  await scenario(page, 'hold')
  await act(page, 'Run and delete 1 copy').click()
  await act(page, 'Turn off deletion').click()
  await expect(act(page, 'Turn off deletion')).toHaveCount(0)
  await act(page, 'Stop after this save').click()
  await expect(dialog(page)).toHaveAccessibleName('Stopped')
  await act(page, 'Close').click()
  await button(page, 'Manage automation').click()
  await expect(daily).toHaveAttribute('aria-checked', 'true')
  await daily.click()
  await act(page, 'Turn off daily sync').click()
  await expect(daily).toHaveAttribute('aria-checked', 'false')
})

for (const imperial of [false, true]) {
  test(
    'traverse all eight then seven entries in ' +
      (imperial ? 'miles' : 'kilometers') +
      ' with preserved drafts and evidence',
    async ({ page }) => {
      test.setTimeout(30000)
      await start(page, false, 'review')
      if (imperial) {
        await button(page, 'Settings').click()
        await page.getByLabel('Distance and elevation').selectOption({ label: 'Miles & feet' })
        await button(page, 'Save changes').click()
        await expect(button(page, 'Save changes')).toBeDisabled()
        await button(page, 'Library').click()
      }
      await analyze(page)
      await act(page, 'Review 8 routes').click()
      const names = [
        'River meadows',
        'Limestone valley',
        'Forest lanes',
        'Lakeside gravel',
        'Southern hills',
        'Quarry circuit',
        'Meadows copy',
        'Woodland ridge',
      ]
      const distance = imperial ? 'mi' : 'km',
        elevation = imperial ? 'ft' : 'm'
      const position = (index: number) => button(page, 'Full queue · ' + (index + 1) + ' of ' + names.length)
      const verify = async (index: number) => {
        await expect(position(index)).toBeVisible()
        await expect(page.getByRole('heading', { name: names[index], exact: true })).toBeVisible()
        await expect(page.locator('main header dd small')).toHaveText([distance, elevation])
        await expect(page.getByRole('slider')).toHaveAttribute('aria-valuetext', new RegExp(distance))
        if (index < 5) {
          await expect(page.getByRole('slider')).toHaveAttribute(
            'aria-valuetext',
            new RegExp('Suggested · High point · [0-9]+ ' + elevation),
          )
          await expect(field(page, 'Description')).toBeVisible()
        } else if (names[index] === 'Meadows copy') {
          await expect(button(page, 'Compare copies')).toBeVisible()
        } else {
          await expect(page.getByText(index === 5 ? 'Manual title' : 'Restored title')).toBeVisible()
          await expect(field(page, 'Title')).toHaveCount(0)
        }
      }
      await field(page, 'Description').uncheck()
      for (const count of [8, 7]) {
        for (let index = 0; index < count; index++) {
          if (index) await button(page, 'Next route').click()
          await verify(index)
        }
        for (let index = count - 2; index >= 0; index--) {
          await button(page, 'Previous route').click()
          await verify(index)
        }
        for (let index = 0; index < count; index++) {
          await position(index ? index - 1 : 0).click()
          const entries = dialog(page).locator('.option')
          await expect(entries).toHaveCount(count)
          await expect(entries.nth(index)).toContainText(names[index])
          await expect(entries.nth(index)).toContainText(' ' + distance)
          await entries.nth(index).click()
          await verify(index)
        }
        await position(count - 1).click()
        await page.keyboard.press('Home')
        await page.keyboard.press('Enter')
        await expect(field(page, 'Description')).not.toBeChecked()
        if (count === 8) {
          await position(0).click()
          await dialog(page)
            .getByRole('button', { name: /Meadows copy/ })
            .click()
          await button(page, 'Compare copies').click()
          await page.getByRole('dialog').getByRole('button', { name: 'Compare copies', exact: true }).click()
          await button(page, 'Review deletion…').click()
          await act(page, 'Delete older copy').click()
          await act(page, 'Done').click()
          await button(page, 'Back to Review').click()
          names.splice(6, 1)
        }
      }
      expect((await requests(page)).map((r) => r.type)).toEqual(['analyze', 'remove', 'confirm'])
    },
  )
}
for (const changed of [false, true]) {
  test(
    'alternate-title save verifies one field and ' +
      (changed ? 'requires renewed approval after drift' : 'preserves unchanged choices on revisit'),
    async ({ page }) => {
      await review(page)
      if (!changed) await field(page, 'Stop').uncheck()
      await button(page, 'Compare titles').click()
      await page.getByRole('radio', { name: /River meadows via Tyniec/ }).check()
      await act(page, 'Apply title only').click()
      if (changed) await scenario(page, 'changed')
      await act(page, 'Apply 1 edit').click()
      await expect(dialog(page)).toHaveAccessibleName('Changes verified')
      await act(page, 'Close').click()
      await expect(button(page, 'Next route')).toBeFocused()
      await button(page, 'Next route').click()
      await button(page, 'Previous route').click()
      await expect(field(page, 'Title')).toHaveCount(0)
      await expect(page.getByRole('heading', { name: 'River meadows via Tyniec' })).toBeVisible()
      await expect(page.getByText('title · Verified')).toBeVisible()
      await expect(field(page, 'Description')).toBeChecked({ checked: !changed })
      await expect(field(page, 'Stop')).toBeChecked({ checked: changed })
      if (changed) await expect(page.getByText(/Revised summary/)).toBeVisible()
      await button(page, 'Back').click()
      await button(page, 'Review 8 routes').click()
      await expect(field(page, 'Description')).toBeChecked({ checked: !changed })
      await button(page, 'Apply 1 edit').click()
      await act(page, 'Apply 1 edit').click()
      await act(page, 'View history').click()
      const submitted = (await requests(page)).filter((r) => r.type === 'apply')
      expect(submitted[0]).toMatchObject({ alternate: true, fields: ['title'] })
      expect(submitted[1]).toMatchObject({ alternate: false, fields: [changed ? 'stops' : 'description'] })
    },
  )
}
test('an unverified save blocks repeat Review and Full Auto until History checks the original operation', async ({
  page,
}) => {
  await review(page)
  await button(page, 'Apply 3 edits').click()
  await scenario(page, 'unresolved')
  await act(page, 'Apply 3 edits').click()
  await act(page, 'Close').click()
  await expect(button(page, 'Apply 3 edits')).toBeDisabled()
  await button(page, 'Full Auto').click()
  await expect(button(page, 'Run Full Auto')).toHaveCount(0)
  await button(page, 'View history').click()
  await expect(act(page, 'Check status')).toBeEnabled()
  expect((await requests(page)).map((r) => r.type)).toEqual(['analyze', 'apply', 'confirm'])
})
test('details return to Done, with a verified field, remaining suggestions and original-run link', async ({
  page,
}) => {
  await review(page)
  await button(page, 'Back').click()
  await button(page, 'View River meadows Road cycling · Tyniec').click()
  await act(page, 'Apply title only').click()
  await act(page, 'Apply 1 edit').click()
  await act(page, 'Back to details').click()
  await expect(act(page, 'Done')).toBeFocused()
  await expect(act(page, 'Apply title only')).toHaveCount(0)
  await expect(act(page, 'Apply description only')).toBeEnabled()
  await expect(dialog(page)).toContainText('title · Verified')
  await act(page, 'View history').click()
  await expect(dialog(page)).toContainText('run-3')
})

for (const daily of [false, true])
  for (const deletion of [false, true]) {
    test(
      'Full Auto discloses all 8 category subsets with daily ' + daily + ' and deletion ' + deletion,
      async ({ page }) => {
        test.setTimeout(30000)
        await start(page, false, 'review')
        await page.getByLabel('Search routes').fill('Valley')
        await button(page, 'Settings').click()
        await button(page, 'Automation').click()
        const toggle = (name: string) => page.getByRole('switch', { name, exact: true })
        if (daily) {
          await toggle('Daily sync').click()
          await act(page, 'Enable daily sync').click()
        }
        if (deletion) {
          await button(page, 'Review permission…').click()
          await act(page, 'Allow automatic deletion').click()
        }
        let previous = 7
        for (const mask of [7, 6, 4, 5, 1, 3, 2, 0]) {
          const selected = []
          for (const [index, name] of ['Route titles', 'Descriptions', 'Stops'].entries()) {
            const bit = 1 << index
            if ((mask ^ previous) & bit) await toggle(name).click()
            if (mask & bit) selected.push(['titles', 'descriptions', 'stops'][index])
          }
          if (previous !== mask) await button(page, 'Save changes').click()
          previous = mask
          await expect(button(page, 'Save changes')).toBeDisabled()
          await expect(toggle('Daily sync')).toHaveAttribute('aria-checked', String(daily))
          await button(page, 'Open Full Auto').click()
          await expect(page.getByText('Automatic', { exact: true })).toHaveCount(selected.length)
          await button(
            page,
            deletion ? 'Run and delete 1 copy…' : mask ? 'Run Full Auto' : 'Check routes',
          ).click()
          await expect(dialog(page)).toContainText('9 active routes')
          await expect(dialog(page)).toContainText(
            mask ? 'Apply saved edits immediately for ' + selected.join(', ') : 'No editing or paid analysis',
          )
          await expect(dialog(page)).toContainText(
            deletion ? 'Meadows copy (994)' : 'Nothing will be deleted',
          )
          await act(page, 'Cancel').click()
          await button(page, 'Manage automation').click()
        }
        expect((await requests(page)).filter((r) => r.type === 'auto')).toHaveLength(0)
      },
    )
  }
test('restoring an archived route requires renewed explicit approval when the selection changes', async ({
  page,
}) => {
  await review(page)
  await apply(page, 3)
  await act(page, 'Close').click()
  await button(page, 'Back').click()
  await page.getByLabel('Select Tyniec · River meadows', { exact: true }).check()
  await button(page, 'Archive').click()
  await act(page, 'Archive locally').click()
  await button(page, 'History').click()
  await button(page, 'Restore changes…').click()
  const acknowledge = page.getByRole('checkbox', { name: /Allow this restore in Archive/ })
  const preview = act(page, 'Preview restore')
  await expect(preview).toBeDisabled()
  await acknowledge.check()
  await expect(preview).toBeEnabled()
  await page.getByRole('checkbox', { name: /^Stops/ }).uncheck()
  await expect(acknowledge).not.toBeChecked()
  await expect(preview).toBeDisabled()
  await acknowledge.check()
  await preview.click()
  await act(page, 'Cancel').click()
  expect((await requests(page)).filter((r) => r.type === 'confirm')).toHaveLength(1)
})

test('deferred fields count the same route once in analysis and History', async ({ page }) => {
  await start(page, false, 'review')
  await scenario(page, 'limited')
  await analyze(page)
  const region = page.getByRole('region', { name: 'Deferred routes' })
  const check = async () => {
    await expect(region).toContainText('1 route with incomplete evidence')
    await expect(region).toContainText('River meadows · ID 1000')
    await expect(region.getByRole('listitem')).toHaveText([
      'Title · missing landmarks',
      'Stops · insufficient map coverage',
    ])
    await expect(dialog(page)).toContainText('3 AI requests · $0.005 USD')
  }
  await check()
  await expect(act(page, 'Retry analysis…')).toBeEnabled()
  await act(page, 'View history').click()
  await check()
  await expect(dialog(page)).toContainText('525 input · 176 output')
})

test('signed-in Review and History apply only confirmed edits and restores', async ({ page }) => {
  await start(page, false, 'signed-in')
  await button(page, 'Analyze routes…').click()
  await expect(dialog(page)).toContainText('Requests may incur charges.')
  await expect(dialog(page)).toContainText('https://example.org/v1')
  await act(page, 'Analyze 9 routes').click()
  await act(page, 'Review 8 routes').click()
  await expect(page.locator('main .footer')).toContainText('save to Komoot')
  await button(page, 'Apply 3 edits').click()
  await act(page, 'Cancel').click()
  expect((await requests(page)).map((r) => r.type)).toEqual(['analyze', 'apply', 'cancel'])
  await apply(page, 3)
  await act(page, 'View history').click()
  await act(page, 'Restore changes…').click()
  await act(page, 'Preview restore').click()
  await expect(dialog(page)).toHaveAccessibleName('Restore earlier values?')
  expect((await requests(page)).filter((r) => r.type === 'confirm')).toHaveLength(1)
  await act(page, 'Restore changes').click()
  await expect(dialog(page)).toHaveAccessibleName('Restore complete')
  const sent = await requests(page)
  expect(sent.map((r) => r.type)).toEqual([
    'analyze',
    'apply',
    'cancel',
    'apply',
    'confirm',
    'restore',
    'confirm',
  ])
  expect(sent[3]).toMatchObject({ fields: ['title', 'description', 'stops'], id: '1000' })
  expect(sent[5]).toMatchObject({ ids: ['1000'], resume: false })
  expect(sent[4].token).not.toEqual(sent[6].token)
})

test('signed-in Full Auto requires confirmation and leaves automatic deletion off by default', async ({
  page,
}) => {
  await start(page, false, 'signed-in')
  await button(page, 'Full Auto').click()
  await button(page, 'Run Full Auto').click()
  await expect(dialog(page)).toContainText('AI requests to https://example.org/v1 may incur charges')
  await expect(dialog(page)).toContainText('Nothing will be deleted')
  await act(page, 'Cancel').click()
  expect(await requests(page)).toEqual([])
  await button(page, 'Run Full Auto').click()
  await act(page, 'Run now').click()
  await expect(dialog(page)).toContainText('0 deleted')
  expect((await requests(page)).map((r) => r.type)).toEqual(['auto'])
})
test('a background reload cannot turn an open Full Auto approval into deletion consent', async ({ page }) => {
  await start(page, false, 'another-window')
  await page.evaluate(() => {
    const host = (window as any).__TAURI_INTERNALS__
    const invoke = host.invoke
    host.invoke = async (cmd: string, args: any) => {
      if (args?.action?.type === 'provider') return true
      const result = await invoke(cmd, args)
      if (args?.action?.type === 'open' && document.body.dataset.switchAccount === 'local-B') {
        result.snapshot.stamp = 'local-B'
        result.snapshot.version = 'b'
        result.snapshot.policy = { enabled: true, revision: 1 }
      }
      return result
    }
  })
  await button(page, 'Full Auto').click()
  await button(page, 'Run Full Auto').click()
  await expect(act(page, 'Run now')).toBeEnabled()
  await page.evaluate(() => (document.body.dataset.switchAccount = 'local-B'))
  await expect(dialog(page)).toHaveAccessibleName('Library or settings changed', { timeout: 6000 })
  await expect(act(page, 'Run and delete 1 copy')).toHaveCount(0)
  await act(page, 'Close').click()
  await button(page, 'Run and delete 1 copy…').click()
  await expect(dialog(page)).toContainText('Meadows copy (994)')
  expect(await requests(page)).toEqual([])
})

test('worker progress attaches without replacing an open dialog or draft and reloads after completion', async ({
  page,
}) => {
  await start(page, false, 'review')
  await button(page, 'Settings').click()
  await button(page, 'Automation').click()
  await page.getByLabel('Daily sync time').fill('09:25')
  await button(page, 'How it works').click()
  await page.evaluate(() => {
    const host = (window as any).__TAURI_INTERNALS__
    const invoke = host.invoke
    let done = false
    host.invoke = async (cmd: string, args: any) => {
      const action = args?.action
      if (action?.type === 'progress')
        return done
          ? null
          : {
              job: 'worker',
              account: '990001',
              phase: 'Verification',
              sequence: 1,
              completed: 3,
              total: 7,
              verified: 2,
              finished: false,
            }
      if (action?.type === 'stop' && action.job === 'worker') {
        done = true
        return
      }
      const result = await invoke(cmd, args)
      if (done && action?.type === 'open')
        result.snapshot.history.unshift({
          id: 'worker-run',
          source: 'Daily',
          at: 1700000000000,
          checked: 4,
          archived: 2,
          status: 'stopped',
          changes: [],
          pairs: 1,
        })
      return result
    }
  })
  const background = page.getByRole('region', { name: 'Background activity' })
  await expect(page.locator('section.worker')).toContainText('Verification · 3 of 7 · 2 verified')
  await expect(dialog(page)).toHaveAccessibleName('How Full Auto works')
  await page.keyboard.press('Escape')
  await expect(page.getByLabel('Daily sync time')).toHaveValue('09:25')
  await button(page, 'Stop safely').click()
  await expect(background).toContainText('Background operation finished')
  await expect(page.getByLabel('Daily sync time')).toHaveValue('09:25')
  await button(page, 'Revert').click()
  await background.getByRole('button', { name: 'View history' }).click()
  await expect(dialog(page)).toContainText('worker-run')
  await expect(page.locator('section.worker')).toHaveCount(0)
})

test('Keep both preserves the pending pair and exposes later deletion, never bypasses manual approval', async ({
  page,
}) => {
  await start(page, false, 'review')
  await button(page, 'Full Auto').click()
  await button(page, 'Review permission…').click()
  await act(page, 'Allow automatic deletion').click()
  await button(page, 'Review 1 pair').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Compare copies', exact: true }).click()
  await button(page, 'Review deletion…').click()
  await expect(act(page, 'Cancel')).toBeFocused()
  await act(page, 'Cancel').click()
  await button(page, 'Keep both for now').click()
  await expect(dialog(page)).toContainText('scheduled Full Auto')
  await act(page, 'Turn off deletion').click()
  await expect(act(page, 'Turn off deletion')).toHaveCount(0)
  await act(page, 'Keep both for now').click()
  await expect(button(page, 'Review 1 pair')).toBeVisible()
  expect((await requests(page)).map((r) => r.type)).toEqual(['remove', 'cancel'])
})

test('an editable keeper also opens a quick comparison without abandoning its draft', async ({ page }) => {
  await review(page)
  await field(page, 'Stop').uncheck()
  const origin = button(page, 'Compare copies')
  await origin.click()
  await expect(dialog(page)).toContainText('ID 1000')
  await expect(dialog(page)).toContainText('ID 994')
  await capture(page, 'quick-comparison')
  await act(page, 'Keep both for now').click()
  await expect(origin).toBeFocused()
  await expect(button(page, 'Apply 2 edits')).toBeVisible()
  expect((await requests(page)).map((r) => r.type)).toEqual(['analyze'])
})

test('the keeper detail offers each older copy by ID even with identical titles', async ({ page }) => {
  await start(page, false, 'three-copies')
  await button(page, 'View River meadows Road cycling · Tyniec').click()
  const matches = page.getByRole('button', { name: /^Compare exact copies/ })
  await expect(matches).toHaveCount(2)
  await matches.filter({ hasText: 'ID 993' }).click()
  const quick = page.getByRole('dialog', { name: 'Same track, different notes' })
  await expect(quick).toContainText('ID 1000')
  await expect(quick).toContainText('ID 993')
  await expect(quick).not.toContainText('ID 994')
  await quick.getByRole('button', { name: 'Compare copies' }).click()
  await expect(page.getByRole('heading', { name: 'Exact duplicates' })).toBeVisible()
  await expect(page.locator('main')).toContainText('ID 993')
  await expect(page.locator('main')).not.toContainText('ID 994')
})
