// Only compiled into the opt-in disposable account test binary.
;(async () => {
  let step = 0
  let cases = 0
  let failure = ''
  async function waitFor(find, message = '') {
    const deadline = Date.now() + 20000
    do {
      const match = find()
      if (match) {
        return match
      }
      await new Promise((resolve) => setTimeout(resolve, 50))
    } while (Date.now() < deadline)
    throw new Error('Expected offline UI state did not appear: ' + (message || find.toString()))
  }
  const button = (text) =>
    [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === text && !b.disabled)
  const label = (text) => document.querySelector('[aria-label="' + text + '"]')
  const modal = (text) =>
    [...document.querySelectorAll('dialog[open] button')].find(
      (b) => b.textContent.trim() === text && !b.disabled,
    )
  const click = async (find) => (await waitFor(find)).click()
  try {
    await click(() => button('Open offline library'))
    await waitFor(() => label('View River meadows Road cycling · Tyniec') && !label('Refresh').disabled)
    step = 1
    await click(() => label('Favorite Lakeside gravel'))
    await waitFor(() => label('Unfavorite Lakeside gravel') && !label('Refresh').disabled)
    step = 2
    await click(() => label('Refresh'))
    await waitFor(
      () =>
        label('Unfavorite Lakeside gravel') &&
        !label('Refresh').disabled &&
        document.querySelector('main h1')?.textContent.trim() === 'All routes',
    )
    step = 3
    await click(() => button('Analyze routes…'))
    await click(() => modal('Preview suggestions'))
    await click(() => modal('Review 8 routes'))
    step = 4
    await waitFor(
      () =>
        document.querySelector('main .map-panel') &&
        document.querySelector('main').textContent.includes('Tyniec') &&
        label('Title')?.checked,
    )
    if (window.runAcceptance) {
      cases = await window.runAcceptance({ waitFor, button, label, modal })
    }
    await click(() => label('Description'))
    await click(() => label('Stop'))
    await click(() => button('Apply 1 edit'))
    step = 5
    await click(() => modal('Apply 1 edit'))
    await waitFor(() => document.querySelector('dialog[open][aria-label="Changes verified"]'))
    step = 6
    await click(() => modal('View history'))
    await click(() => modal('Restore changes…'))
    await click(() => modal('Preview restore'))
    step = 7
    const restore = await waitFor(() => modal('Restore changes')?.closest('dialog'))
    const summary = document.getElementById(restore.getAttribute('aria-describedby'))
    if (
      summary?.textContent !== 'Restore 1 field on 1 route?' ||
      !restore.textContent.includes('Run ') ||
      !restore.textContent.includes('Account ') ||
      document.activeElement !== modal('Cancel')
    )
      throw new Error('Expected a brief restore summary, complete details and initial focus on Cancel')
    await click(() => modal('Restore changes'))
    await waitFor(() => document.querySelector('dialog[open][aria-label="Restore complete"]'))
    step = 8
    await click(() => modal('View history'))
    await waitFor(
      () =>
        document.querySelector('dialog[open]')?.textContent.includes('Original run') &&
        document.querySelector('dialog[open]')?.textContent.includes('River meadows'),
    )
    step = 9
  } catch (error) {
    failure = `${innerWidth}x${innerHeight}: ${error} ${error.stack || ''}`
  } finally {
    await window.__TAURI_INTERNALS__.invoke('smoke_result', { step, cases, failure })
  }
})()
