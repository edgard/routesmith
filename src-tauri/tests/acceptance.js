// Runs between analysis and the selective edit in the synthetic smoke flow.
// Geometry always comes from the real platform WebView. No browser mocks or
// network fixtures are involved. OS screen readers still need a manual pass.
window.runAcceptance = async ({ waitFor, button, label, modal }) => {
  const find = (selector) => document.querySelector(selector)
  const rect = (element) => element.getBoundingClientRect()
  const check = (condition, message) => {
    if (!condition) throw new Error(message)
  }
  const near = (value, expected, name) =>
    check(Math.abs(value - expected) < 1, name + ': expected ' + expected + ', got ' + value)
  // Check the host's document-start injection independently of the rendered
  // class. Other platforms keep their title bars outside the WebView.
  const mac = navigator.platform.startsWith('Mac')
  check(
    mac ? window.__ROUTESMITH_OVERLAY__ === true : !('__ROUTESMITH_OVERLAY__' in window),
    'Unexpected native title bar marker on ' + navigator.platform,
  )
  check(document.documentElement.classList.contains('mac-overlay') === mac, 'Overlay class mismatch')
  const drag = find('.window-drag[data-tauri-drag-region]')
  function checkDrag(width) {
    if (!mac) {
      check(!drag || !drag.getClientRects().length, 'Hidden drag area intercepts native window')
      return
    }
    visible(drag, 'Window drag strip')
    const area = rect(drag)
    near(area.x, 0, 'Window drag strip left')
    near(area.y, 0, 'Window drag strip top')
    near(area.height, 24, 'Window drag strip height')
    near(area.width, width, 'Window drag strip width')
  }
  function clearTitleBar(element, name, minimum = 24) {
    visible(element, name)
    if (mac) check(rect(element).top >= minimum, name + ' overlaps the native title bar')
  }
  function visible(element, name) {
    const { left, top, right, bottom, width, height } = rect(element)
    check(
      width > 0 &&
        height > 0 &&
        left >= -1 &&
        top >= -1 &&
        right <= innerWidth + 1 &&
        bottom <= innerHeight + 1,
      name + ' outside viewport: ' + [left, top, right, bottom].join(', '),
    )
    for (let parent = element.parentElement; parent; parent = parent.parentElement) {
      if (['auto', 'scroll', 'hidden'].includes(getComputedStyle(parent).overflowY)) {
        const clip = rect(parent)
        check(
          top >= clip.top - 1 && bottom <= clip.bottom + 1,
          name + ' ' + [top, bottom] + ' clipped by ' + parent.tagName + ' ' + [clip.top, clip.bottom],
        )
      }
      if (parent.matches('dialog[open]')) break // Native top layer escapes ancestor clipping.
    }
  }
  const focus = (element, name) => {
    element.focus()
    check(document.activeElement === element, name + ' failed to receive focus')
    visible(element, name)
  }
  const activate = async (name, lookup = button) => {
    const target = await waitFor(() => lookup(name), name)
    focus(target, name)
    target.click()
    return target
  }
  // Exercise application key handlers. Untrusted DOM key events don't invoke
  // browser default actions, so buttons use focus/click and dialogs requestClose.
  const key = (name) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true })
    document.activeElement.dispatchEvent(event)
    check(event.defaultPrevented, 'Unhandled keyboard command ' + name)
  }
  async function dismiss(origin) {
    const dialog = find('dialog[open]')
    if (dialog.requestClose) dialog.requestClose()
    else if (dialog.dispatchEvent(new Event('cancel', { cancelable: true }))) dialog.close()
    await waitFor(() => !dialog.open && document.activeElement === origin, 'focus return on dismissal')
    visible(origin, 'Original control')
  }
  async function navigate(name) {
    if (innerWidth < 1200) {
      await activate('Menu')
      const drawer = await waitFor(() => find('dialog[open].drawer'))
      near(rect(drawer).width, 304, 'Navigation drawer')
    }
    const brand = find('nav .brand')
    check(brand.getAttribute('data-tauri-drag-region') === (mac ? 'deep' : null), 'Brand drag region')
    clearTitleBar(brand.querySelector('img'), 'Navigation logo', 32)
    await activate(name)
    await waitFor(() => !find('dialog[open]'))
  }
  const select = (field, index) => {
    focus(field, field.getAttribute('aria-label'))
    field.selectedIndex = index
    field.dispatchEvent(new Event('change', { bubbles: true }))
  }

  const restoreMotion = window.reducePreviewMotion()

  async function services() {
    await activate('Connections')
    const origin = await activate('Advanced…')
    await activate('Configure map services', label)
    await waitFor(() => find('dialog[open] h2')?.textContent === 'Maps and location sharing')
    select(label('Reverse geocoding'), 2)
    const endpoint = await waitFor(() => label('Geocoding endpoint'))
    focus(endpoint, 'Geocoding endpoint')
    check(endpoint.closest('.fields').scrollTop > 0, 'Long dialog did not scroll the focused field into view')
    visible(modal('Cancel'), 'Cancel in scrolling dialog')
    await dismiss(origin)
  }

  const textSize = () => parseFloat(getComputedStyle(document.documentElement).fontSize)
  const standardSize = textSize()
  async function checkLayout({ width, height, rail, cover, map }, imperial, large) {
    document.documentElement.style.fontSize = large ? '150%' : '100%'
    near(textSize(), standardSize * (large ? 1.5 : 1), 'Text size')
    const distance = imperial ? 'mi' : 'km'
    const elevation = imperial ? 'ft' : 'm'
    const surface = (element, name) => {
      const area = rect(element)
      near(area.x, rail, name + ' left')
      near(area.width, width - rail, name + ' width')
      visible(element, name)
      return area
    }
    const checkMap = (name) => {
      const area = surface(find('main .map-panel'), name)
      near(area.height, map, name + ' height')
      checkDrag(rail || width)
      const top = rect(find('main .map-panel > .modes')).top
      near(top, mac && !rail ? 36 : 24, name + ' toolbar')
      const controls = find('main .map-panel > .controls')
      if (controls?.childElementCount) near(rect(controls).top, top, name + ' left controls')
      if (!rail) near(rect(button('Menu')).top, top, name + ' menu')
      if (!rail) clearTitleBar(button('Menu'), 'Map menu')
      visible(find('main .footer'), name + ' actions')
    }

    let headerHeight = large ? null : cover
    for (const section of ['Library', 'Full Auto', 'History', 'Settings']) {
      await navigate(section)
      const title = section === 'Library' ? 'All routes' : section
      const heading = await waitFor(() => {
        const element = find('main header h1')
        return element?.textContent === title ? element : null
      }, title)
      await waitFor(() => document.fonts.status === 'loaded', 'locally bundled fonts')
      const area = surface(heading.parentElement, title)
      checkDrag(width)
      if (!rail) clearTitleBar(find('main header .kicker'), title + ' compact cover', 32)
      near(area.top, 0, title + ' top')
      headerHeight ??= area.height
      near(area.height, headerHeight, title + ' height')
      visible(heading, title)
      near(rect(heading).left, rail + (width === 1440 ? 40 : 24), title + ' inset')
      visible(find('main .footer'), title + ' footer')
    }
    const units = label('Distance and elevation')
    if (units.selectedIndex !== Number(imperial)) {
      select(units, Number(imperial))
      await activate('Save changes')
      await waitFor(() => find('main .footer').textContent.includes('Preferences saved'))
    }
    if (large) await services()
    await navigate('Library')
    if (!rail) {
      const menu = await activate('Menu')
      await waitFor(() => find('dialog[open].drawer'))
      await dismiss(menu)
    }
    const search = label('Search routes')
    document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: '/', bubbles: true }))
    check(document.activeElement === search, 'Library keyboard search shortcut')
    visible(search, 'Search')
    for (const grid of [false, true]) {
      if (grid) await activate('Grid')
      const row = await waitFor(() => find(grid ? 'article.card' : 'article:not(.card)'))
      check(
        row.querySelector('.distance small').textContent === distance &&
          row.querySelector('.ascent small').textContent === elevation,
        'Incorrect units in route results',
      )
      if (!large && grid && !rail) {
        await waitFor(() => {
          const columns = getComputedStyle(row.parentElement).gridTemplateColumns
          return columns.split(' ').length === 2
        }, 'two compact grid columns')
      }
    }
    await activate('Map')
    await waitFor(() => document.activeElement === button('Map'), 'Map view focus')
    checkMap('Map')
    const views = label('Library view')
    clearTitleBar(views, 'Map view switch')
    if (!rail) check(rect(button('Menu')).right < rect(views).left, 'Menu covers view switch')
    await activate('List')
    await waitFor(() => document.activeElement === button('List'), 'List view focus')
    if (mac) {
      const origin = 'View River meadows Road cycling · Tyniec'
      await activate(origin, label)
      await activate('Compare on map', modal)
      const back = await waitFor(() => button('Back to List'))
      checkMap('Reference comparison')
      clearTitleBar(back, 'Return to List', rail ? 24 : 32)
      await activate('Back to List')
      await waitFor(() => document.activeElement === label(origin), 'List focus')
    }
    await activate('Review 8 routes')
    checkMap('Review')
    clearTitleBar(button('Back'), 'Review back', rail ? 24 : 32)
    const slider = label('Inspect distance along route')
    focus(slider, 'Elevation profile')
    key('Home')
    await waitFor(() => slider.value === '0')
    key('ArrowRight')
    await waitFor(() => slider.value === '1')
    check(slider.getAttribute('aria-valuetext').includes(' ' + distance), 'Profile unit mismatch')
    const stop = label('Stop')
    check(
      stop.checked && document.getElementById(stop.getAttribute('aria-describedby'))?.textContent,
      'Review selection lacks proposed text',
    )
    focus(stop, 'Stop checkbox')
    const queue = await activate('Full queue · 1 of 8')
    await waitFor(() => find('dialog[open] .option[aria-current=true]') === document.activeElement)
    key('End')
    const options = find('dialog[open] .options')
    check(document.activeElement === options.lastElementChild, 'End did not reach the last suggestion')
    visible(document.activeElement, 'Last suggestion')
    key('ArrowUp')
    check(document.activeElement === options.lastElementChild.previousElementSibling, 'Previous suggestion')
    key('Home')
    check(document.activeElement === options.firstElementChild, 'First suggestion')
    await dismiss(queue)

    const quick = await activate('Compare copies')
    await waitFor(() => modal('Keep both for now'))
    visible(modal('Compare copies'), 'Quick comparison action')
    await dismiss(quick)

    await navigate('Duplicates 1')
    checkMap('Duplicates')
    clearTitleBar(find('main .map-panel .badge'), 'Duplicate pair indicator', rail ? 24 : 32)
    const remove = await activate('Review deletion…')
    await waitFor(() => modal('Delete older copy'))
    check(document.activeElement === modal('Cancel'), 'Irreversible confirmation did not focus Cancel')
    visible(modal('Cancel'), 'Cancel')
    visible(modal('Delete older copy'), 'Destructive action')
    const dialog = find('dialog[open]')
    const details = dialog.querySelector('section')
    const description = document.getElementById(dialog.getAttribute('aria-describedby'))
    check(description?.textContent.includes('Both tracks'), 'Missing deletion context')
    // The sample's short warning can fit even at 150% in some fonts. After
    // checking the real layout, also exercise a constrained scroll region.
    if (width === 1024 && large && details.scrollHeight <= details.clientHeight) {
      details.style.maxHeight = '180px'
      check(details.scrollHeight > details.clientHeight, 'Expected a scrollable deletion warning')
    }
    if (details.scrollHeight > details.clientHeight) {
      await waitFor(() => details.tabIndex === 0, 'Keyboard access to long deletion warning')
      focus(details, 'Deletion warning')
      key('End')
      check(
        details.scrollTop > 0 && details.scrollHeight - details.clientHeight - details.scrollTop < 1,
        'Cannot reach the last deletion warning',
      )
      visible(modal('Cancel'), 'Cancel after scrolling')
      key('Home')
      check(details.scrollTop === 0, 'Cannot return to the start of the deletion warning')
    }
    await dismiss(remove)
    await activate('Back')
    await waitFor(() => button('Full queue · 1 of 8'))
    check(
      label('Title').checked && label('Description').checked && label('Stop').checked,
      'Review draft did not survive destructive cancellation',
    )
    check(innerWidth === width && innerHeight === height, 'Viewport changed during the case')
  }

  let cases = 0
  for (const viewport of [
    { width: 1440, height: 940, rail: 320, cover: 168, map: 412 },
    { width: 1280, height: 800, rail: 264, cover: 144, map: 328 },
    { width: 1024, height: 720, rail: 0, cover: 144, map: 295.2 },
  ]) {
    const { width, height, rail } = viewport
    const queue = button('Full queue · 1 of 8')
    focus(queue, 'Queue across resize')
    await window.__TAURI_INTERNALS__.invoke('smoke_viewport', { width, height })
    await waitFor(
      () => innerWidth === width && innerHeight === height && !!button('Menu') === !rail,
      width + ' × ' + height + ' logical viewport',
    )
    check(document.activeElement === queue, 'Resize lost Review focus')
    visible(queue, 'Queue after resize')
    for (const imperial of [false, true]) {
      for (const large of [false, true]) {
        try {
          await window.__TAURI_INTERNALS__.invoke('smoke_case', {
            width: innerWidth,
            height: innerHeight,
            imperial,
            large,
          })
          await checkLayout(viewport, imperial, large)
          cases++
        } catch (error) {
          throw new Error(
            'Case ' +
              (cases + 1) +
              ', ' +
              (imperial ? 'imperial' : 'metric') +
              ', text ' +
              (large ? '150%' : '100%') +
              ': ' +
              error +
              ' ' +
              (error.stack || ''),
          )
        }
      }
    }
  }
  restoreMotion()
  document.documentElement.style.removeProperty('font-size')
  return cases
}
