<script lang="ts">
  import { tick, type Snippet } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { mapSettings } from './mapsettings.svelte'
  import { Expand, Layers, MapPinOff, Maximize2, Minimize2, Move } from '@lucide/svelte'
  import type { Route } from './types'
  import {
    altitude,
    crosses,
    distance,
    elevation,
    hasTrack,
    lineStyle,
    measure,
    moveArea,
    projection,
    rasterTiles,
    rectangle,
    sampleIndex,
    stopSamples,
    trace,
    type Area,
    type XY,
  } from './geo'

  let {
    routes,
    imperial,
    profile = false,
    controls,
    modes,
    hidden = new Set<string>(),
    onarea,
    selection = $bindable(null),
  }: {
    routes: Route[]
    imperial: boolean
    profile?: boolean
    controls?: Snippet
    modes?: Snippet
    hidden?: ReadonlySet<string>
    onarea?: (ids: string[] | null) => void
    selection?: Area | null
  } = $props()

  let width = $state(1120)
  let height = $state(412)
  let dialog: HTMLDialogElement
  let expandButton = $state<HTMLButtonElement>()
  let expanded = $state(false)
  let overlay = $state(true)
  let keyboard = $state(false)
  let drag = $state<XY | null>(null)
  let draft = $state<Area | null>(null)
  let hover = $state<number | null>(null)
  let inspected = $state<number | null>(null)

  const tracks = $derived(routes.filter(hasTrack))
  const route = $derived(tracks[0])
  const shown = $derived(tracks.filter((track) => !hidden.has(track.id)).length)
  const layout = $derived(projection(tracks, width, height, Math.min(82, height * 0.28)))
  const lines = $derived.by(() => {
    // Combine library overlays by line style to bound SVG element count.
    // Small comparisons retain independent paths and their exact z-order.
    const groups = new Map<string, { id: string; style: ReturnType<typeof lineStyle>; d: string }>()
    routes.forEach((r, i) => {
      if (hidden.has(r.id)) return
      const style = lineStyle(i)
      const id = routes.length > 80 ? style.color + style.dash : r.id
      const line = groups.get(id) ?? { id, style, d: '' }
      line.d += trace(r, layout.project)
      groups.set(id, line)
    })
    return [...groups.values()].reverse()
  })
  type Background = { credit: string; images: (string | null)[] }
  let background = $state.raw<Background | null>(null)
  const tiles = $derived(mapSettings.source && tracks.length ? rasterTiles(layout, width, height) : [])
  $effect(() => {
    const source = mapSettings.source
    const keys = tiles.map((t) => t.key)
    background = null
    if (!source || !keys.length) return
    let current = true
    const timer = setTimeout(() => {
      void invoke<Background>('request', {
        action: { type: 'tiles', scope: $state.snapshot(source.scope), keys },
      })
        .then((reply) => {
          if (current && reply.credit && reply.images.length === keys.length && reply.images.some(Boolean))
            background = reply
        })
        .catch(() => {
          if (current) background = null
        })
    }, 70)
    return () => {
      current = false
      clearTimeout(timer)
    }
  })
  const series = $derived(profile && route ? measure(route) : { samples: [], km: 0 })
  const chart = $derived(elevation(series))
  const stops = $derived(
    profile && route ? stopSamples(series.samples, route.stops) : new Map<number, string>(),
  )
  const initial = $derived(stops.keys().next().value ?? sampleIndex(series.samples, series.km / 2))
  const index = $derived(hover ?? inspected ?? initial)
  const current = $derived(series.samples[index])
  const cursor = $derived(current && layout.project(current.point))
  const cursorLabel = $derived(
    current &&
      (stops.get(index) ||
        (current.point.ele == null ? 'Elevation unavailable' : altitude(current.point.ele, imperial))),
  )
  const readout = $derived(current && distance(current.km, imperial) + ' · ' + cursorLabel)
  const elevationY = $derived(current && chart.y(current))
  const legend = $derived.by(() => {
    const n = Math.min(112, width * 0.14) / layout.pxPerKm / (imperial ? 1.609344 : 1)
    const power = 10 ** Math.floor(Math.log10(n))
    const units = [5, 2, 1].find((x) => x * power <= n) ?? 1
    const length = power * units
    return {
      pixels: length * layout.pxPerKm * (imperial ? 1.609344 : 1),
      label: imperial
        ? Number(length.toPrecision(2)) + ' mi'
        : length < 1
          ? Number((length * 1000).toPrecision(2)) + ' m'
          : length + ' km',
    }
  })

  // Keep the accepted selection in map units, so a resize never moves its edges off the track.
  const box = $derived(
    draft ??
      (selection && {
        left: selection.left * layout.pxPerKm + width / 2,
        top: selection.top * layout.pxPerKm + height / 2,
        right: selection.right * layout.pxPerKm + width / 2,
        bottom: selection.bottom * layout.pxPerKm + height / 2,
      }),
  )
  const preview = $derived.by(() => {
    const area = draft
    if (!area || area.right - area.left <= 3 || area.bottom - area.top <= 3) return null
    return tracks.filter((track) => crosses(track, layout.project, area)).map((track) => track.id)
  })

  $effect(() => {
    // Drop a cursor when Review advances to another revision or route.
    void route?.revision
    void route?.id
    hover = inspected = null
    overlay = true
  })

  function point(event: PointerEvent) {
    const bounds = (event.currentTarget as SVGSVGElement).getBoundingClientRect()
    return {
      x: Math.min(width, Math.max(0, event.clientX - bounds.left)),
      y: Math.min(height, Math.max(0, event.clientY - bounds.top)),
    }
  }

  function startDrag(event: PointerEvent) {
    if (!onarea || !tracks.length || !event.isPrimary || event.button !== 0) return
    const target = event.currentTarget as SVGSVGElement
    target.setPointerCapture(event.pointerId)
    keyboard = false
    drag = point(event)
    draft = null
  }

  function dragTo(event: PointerEvent) {
    if (drag && event.isPrimary) draft = rectangle(drag, point(event))
  }

  function finishArea() {
    if (draft && preview) {
      const area = draft
      const { pxPerKm } = layout
      selection = {
        left: (area.left - width / 2) / pxPerKm,
        top: (area.top - height / 2) / pxPerKm,
        right: (area.right - width / 2) / pxPerKm,
        bottom: (area.bottom - height / 2) / pxPerKm,
      }
      onarea?.(preview)
    }
    cancelDrag()
  }

  function cancelDrag() {
    drag = draft = null
    keyboard = false
  }

  function clearArea() {
    cancelDrag()
    selection = null
    onarea?.(null)
  }

  function chooseArea() {
    if (keyboard) finishArea()
    else if (selection) clearArea()
    else {
      keyboard = true
      draft = { left: width * 0.4, right: width * 0.6, top: height * 0.35, bottom: height * 0.65 }
    }
  }

  function moveBox(event: KeyboardEvent) {
    if (!keyboard || !draft || !event.key.startsWith('Arrow')) return
    event.preventDefault()
    draft = moveArea(draft, width, height, event.key, event.shiftKey)
  }

  function escapeArea(event: KeyboardEvent) {
    if (
      event.key === 'Escape' &&
      (selection || keyboard || drag) &&
      !document.querySelector('dialog[open]')
    ) {
      event.preventDefault()
      event.stopPropagation()
      if (keyboard || drag) cancelDrag()
      else clearArea()
    }
  }

  function inspect(event: PointerEvent) {
    if (!event.isPrimary) return
    const bar = (event.currentTarget as HTMLInputElement).getBoundingClientRect()
    hover = sampleIndex(series.samples, ((event.clientX - bar.left) / bar.width) * series.km)
  }

  function startInspect(event: PointerEvent) {
    if (event.button !== 0 || !event.isPrimary) return
    // The native range thumb steps by point index, but recorded points are unevenly spaced.
    event.preventDefault()
    const input = event.currentTarget as HTMLInputElement
    input.focus({ preventScroll: true })
    input.setPointerCapture(event.pointerId)
    inspect(event)
  }

  function moveCursor(event: KeyboardEvent) {
    const last = series.samples.length - 1
    switch (event.key) {
      case 'ArrowLeft':
      case 'ArrowDown':
        inspected = Math.max(0, index - 1)
        break
      case 'ArrowRight':
      case 'ArrowUp':
        inspected = Math.min(last, index + 1)
        break
      case 'Home':
        inspected = 0
        break
      case 'End':
        inspected = last
        break
      case 'Escape':
        if (expanded) return
        inspected = null
        break
      default:
        return
    }
    hover = null
    event.preventDefault()
    event.stopPropagation()
  }

  async function expand() {
    expanded = true
    await tick()
    dialog.showModal()
  }

  async function collapse() {
    expanded = false
    await tick()
    expandButton?.focus()
  }
</script>

<svelte:window onkeydowncapture={escapeArea} />

{#snippet map(large: boolean)}
  <div class="map-panel" class:large bind:clientWidth={width} bind:clientHeight={height}>
    <svg
      class="surface"
      class:dragging={!!onarea}
      role="img"
      aria-label={modes ? 'Route comparison map' : (route?.title || 'Route') + ' track'}
      onpointerdown={startDrag}
      onpointermove={dragTo}
      onpointerup={(e) => {
        if (drag && e.isPrimary) {
          dragTo(e)
          finishArea()
        }
      }}
      onpointercancel={cancelDrag}
      onlostpointercapture={() => {
        if (drag) cancelDrag()
      }}
    >
      {#if background}
        {#each tiles as tile, i}
          {@const href = background.images[i]}
          {#if href}
            <image
              {href}
              x={tile.x}
              y={tile.y}
              width={tile.size}
              height={tile.size}
              pointer-events="none"
              preserveAspectRatio="none"
              onerror={() => (background = null)}
            />
          {/if}
        {/each}
      {/if}
      {#if overlay}
        {#each lines as line (line.id)}
          {#if line.d}
            {@const featured = line.style.color === 'var(--accent)'}
            <g stroke-linecap="round" stroke-linejoin="round" fill="none">
              <path d={line.d} stroke="var(--paper)" stroke-width={featured ? 11 : 9} />
              <path
                d={line.d}
                stroke={featured ? 'var(--pine)' : line.style.color}
                stroke-dasharray={line.style.dash}
                stroke-width={featured ? 8 : 5}
              />
              {#if featured}
                <path d={line.d} stroke="var(--accent)" stroke-width="4" />
              {/if}
            </g>
          {/if}
        {/each}
        {#if route && !modes}
          {@const p = layout.project(route.segments.find((s) => s.length > 1)![0])}
          <circle cx={p.x} cy={p.y} r="10" stroke="var(--paper)" stroke-width="3" fill="var(--accent)" />
          <path transform={'translate(' + p.x + ',' + p.y + ')'} d="M-3 -5L6 0L-3 5Z" fill="var(--pine)" />
          {#each profile ? [] : route.stops as stop}
            {@const marker = layout.project(stop)}
            <circle
              cx={marker.x}
              cy={marker.y}
              r="7"
              stroke="var(--pine)"
              fill="var(--paper)"
              stroke-width="3"
            >
              <title>{stop.name}</title>
            </circle>
          {/each}
        {/if}
        {#if cursor}
          <circle
            cx={cursor.x}
            cy={cursor.y}
            r="9"
            stroke="var(--paper)"
            stroke-width="3"
            fill="var(--pine)"
          />
        {/if}
      {/if}
      {#if box}
        <rect
          x={box.left}
          y={box.top}
          width={box.right - box.left}
          height={box.bottom - box.top}
          fill="var(--accent)"
          fill-opacity=".26"
          stroke="var(--pine)"
          stroke-width="2"
          stroke-dasharray="6 4"
        />
      {/if}
    </svg>

    {#if overlay && profile}
      {#each stops as [sample, name]}
        {@const position = layout.project(series.samples[sample].point)}
        <button
          class="stop"
          style:left={position.x + 'px'}
          style:top={position.y + 'px'}
          title={name}
          aria-label={'Inspect ' + name + ' at ' + distance(series.samples[sample].km, imperial)}
          aria-pressed={sample === index}
          onclick={() => {
            hover = null
            inspected = sample
          }}
        ></button>
      {/each}
    {/if}

    {#if controls || large}
      <div class="controls">
        {#if large}<strong title={route?.title}>{route?.title || 'Route'}</strong
          >{:else}{@render controls?.()}{/if}
      </div>
    {/if}
    <div class="modes">
      {#if modes}
        {@render modes()}
      {:else}
        {#if profile && route}
          <button
            class="command"
            title={overlay ? 'Hide route overlay' : 'Show route overlay'}
            aria-label="Show route overlay"
            aria-pressed={overlay}
            onclick={() => (overlay = !overlay)}
          >
            <Layers size={19} />
          </button>
        {/if}
        {#if large}
          <button
            class="command"
            aria-label="Close expanded map"
            title="Close expanded map"
            onclick={() => dialog.close()}><Minimize2 size={18} /></button
          >
        {:else}
          <button
            class="command"
            aria-label="Expand map"
            title="Expand map"
            bind:this={expandButton}
            disabled={!route}
            onclick={expand}><Maximize2 size={18} /></button
          >
        {/if}
      {/if}
    </div>

    {#if !route}
      <div class="missing">
        <MapPinOff size={28} />{routes.length ? 'No recorded track available' : 'No matching routes'}
      </div>
    {:else}
      {#if onarea && !shown && !draft}
        <div class="missing" role="status">
          {selection
            ? 'No tracks here. Drag over another area.'
            : 'All tracks hidden. Select a track or show all.'}
        </div>
      {/if}
      {#if cursor && overlay}
        <div
          class="cursor"
          class:flip={cursor.x > width / 2}
          style:left={cursor.x + 'px'}
          style:top={Math.max(96, Math.min(height - 80, cursor.y)) + 'px'}
        >
          <span title={cursorLabel}>{cursorLabel}</span> <b>{distance(current.km, imperial)}</b>
        </div>
      {/if}
      {#if onarea}
        {@const instruction = keyboard
          ? (preview?.length ?? 0) + ' through area · Arrows to move · Shift to resize · Enter to apply'
          : preview
            ? preview.length + (preview.length === 1 ? ' track' : ' tracks') + ' through area'
            : selection
              ? shown + ' through area · Clear'
              : 'Drag to find routes through an area'}
        <button
          class="area"
          onclick={chooseArea}
          onkeydown={moveBox}
          onblur={() => {
            if (keyboard) cancelDrag()
          }}
        >
          {#if keyboard}<Move size={17} />{:else}<Expand size={17} />{/if}
          {instruction}
          <span class="sr">
            {keyboard
              ? 'Apply selected area'
              : selection
                ? 'Clear area selection'
                : 'Select an area by keyboard'}
          </span>
        </button>
        {#if keyboard && draft}
          <span class="sr" role="status"
            >{preview?.length ?? 0} matching tracks. Area starts at {Math.round((100 * draft.left) / width)}%
            across and
            {Math.round((100 * draft.top) / height)}% down, {Math.round(
              (100 * (draft.right - draft.left)) / width,
            )}% wide and
            {Math.round((100 * (draft.bottom - draft.top)) / height)}% high</span
          >
        {/if}
      {/if}
      <div class="legend">
        <span style:width={legend.pixels + 'px'}>{legend.label}</span>
        <span
          >{background
            ? (background.images.includes(null) ? 'Partial map · ' : '') + background.credit
            : 'Track only'} · Komoot</span
        >
      </div>
    {/if}
  </div>
  {#if profile}
    <div class="profile">
      {#if current}
        <div class="chart">
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
            <path
              d="M0 50H100 M0 100H100"
              stroke="var(--rule)"
              stroke-dasharray="3 4"
              vector-effect="non-scaling-stroke"
            />
            <path d={chart.fill} fill="#dbe7d4" />
            <path
              d={chart.stroke}
              fill="none"
              stroke="var(--moss)"
              stroke-width="2"
              vector-effect="non-scaling-stroke"
            />
          </svg>
          {#if !chart.stroke}<small>Elevation profile unavailable</small>{/if}
          <div class="marker" style:left={chart.x(current) + '%'}>
            {#if elevationY != null}<i style:top={elevationY + '%'}></i>{/if}
          </div>
          <input
            type="range"
            min="0"
            max={series.samples.length - 1}
            value={index}
            aria-label="Inspect distance along route"
            aria-valuetext={readout}
            onpointermove={inspect}
            onpointerdown={startInspect}
            onpointercancel={() => (hover = null)}
            onpointerleave={() => (hover = null)}
            onblur={() => (hover = null)}
            onkeydown={moveCursor}
            oninput={(e) => {
              if (hover === null) inspected = Number(e.currentTarget.value)
            }}
          />
          <div class="axis">
            {#if chart.x(current) > 12}<span>{distance(0, imperial)}</span>{/if}
            <b style:left={Math.max(5, Math.min(95, chart.x(current))) + '%'}
              >{distance(current.km, imperial)}</b
            >
            {#if chart.x(current) < 88}<span>{distance(series.km, imperial)}</span>{/if}
          </div>
        </div>
      {:else}
        <span>Elevation profile unavailable</span>
      {/if}
    </div>
  {/if}
{/snippet}

{#if !expanded}{@render map(false)}{/if}
<dialog bind:this={dialog} onclose={collapse} aria-label="Expanded route map">
  {#if expanded}{@render map(true)}{/if}
</dialog>

<style>
  .map-panel {
    flex: none;
    position: relative;
    height: var(--map-height);
    width: 100%;
    isolation: isolate;
    overflow: hidden;
    background-color: #e8eee1;
    background-image:
      linear-gradient(90deg, #6b8d7120 1px, transparent 1px), linear-gradient(#6b8d7120 1px, transparent 1px),
      radial-gradient(ellipse at 30% 30%, #fcfcf7aa, transparent 60%),
      linear-gradient(145deg, #dde8cd, #e8eee1 38%, #d2e7db);
    background-size:
      64px 64px,
      64px 64px,
      auto,
      auto;
    background-position: center;
  }
  .surface {
    display: block;
    width: 100%;
    height: 100%;
  }
  .dragging {
    cursor: crosshair;
    touch-action: none;
  }
  .controls,
  .modes,
  .area,
  .legend {
    position: absolute;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .controls {
    top: 24px;
    left: 24px;
    flex-wrap: wrap;
    max-width: calc(100% - 176px);
  }
  .controls strong {
    color: var(--paper);
    background: var(--pine);
    border-radius: 10px;
    padding: 10px 16px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.mac-overlay) .large .controls {
    top: 36px;
  }
  @media (max-width: 1199px) {
    :global(.mac-overlay) .controls {
      top: 36px;
    }
  }
  .modes {
    top: 24px;
    right: 24px;
  }
  .modes .command {
    width: 42px;
    padding: 0;
    justify-content: center;
    background: var(--paper);
  }
  .modes .command[aria-pressed='false'] {
    background: var(--pine);
    color: var(--paper);
  }
  .controls,
  .modes,
  .area {
    filter: drop-shadow(0 3px 7px #04352e15);
  }
  .area,
  .cursor {
    border-radius: 10px;
    color: var(--paper);
    background: var(--pine);
    font-weight: 650;
    font-size: 0.875rem;
    padding: 0 16px;
    min-height: 42px;
    left: 24px;
    bottom: 24px;
    max-width: 62%;
  }
  .area :global(svg) {
    color: var(--accent);
    flex-shrink: 0;
  }
  .area:hover {
    background: var(--moss);
  }
  .legend {
    right: 24px;
    bottom: 24px;
    color: var(--slate);
    font-size: 0.7rem;
    font-weight: 600;
    background: var(--paper);
    border-radius: 5px;
    padding: 5px 9px;
    max-width: 46%;
    max-height: 28%;
    overflow: auto;
    overflow-wrap: anywhere;
  }
  .legend span:first-child {
    border: solid var(--slate);
    border-width: 0 1px 2px;
    min-width: max-content;
    text-align: center;
    font: 500 0.675rem var(--mono);
  }
  .missing {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    inset: 0;
    position: absolute;
    pointer-events: none;
    color: var(--slate);
  }
  .cursor {
    display: flex;
    align-items: center;
    gap: 12px;
    pointer-events: none;
    position: absolute;
    bottom: auto;
    transform: translate(20px, -50%);
    min-height: 38px;
    max-width: 42%;
    padding: 7px 14px;
  }
  .cursor.flip {
    transform: translate(calc(-100% - 20px), -50%);
  }
  .cursor span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .cursor b {
    font: 500 0.75rem var(--mono);
    white-space: nowrap;
    color: var(--accent);
  }
  .stop {
    position: absolute;
    transform: translate(-50%, -50%);
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 50%;
  }
  .stop[aria-pressed='false']::before {
    content: '';
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--paper);
    border: 3px solid var(--pine);
  }
  .stop:hover::before {
    background: var(--accent);
  }
  dialog {
    position: fixed;
    inset: 0;
    border: 0;
    width: 100vw;
    max-width: none;
    height: 100vh;
    max-height: none;
    padding: 0;
    margin: 0;
    background: var(--paper);
    color: inherit;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  .map-panel.large {
    flex: 1;
    height: auto;
    min-height: 220px;
  }
  .profile {
    flex: none;
    height: 94px;
    margin-inline: var(--pad);
    display: grid;
    align-items: center;
    justify-items: stretch;
    padding-block: 10px 30px;
    text-align: center;
    color: var(--slate);
  }
  @media (max-width: 1439px), (max-height: 850px) {
    .profile {
      height: 84px;
    }
  }
  .chart {
    position: relative;
    height: 100%;
    width: 100%;
  }
  .chart svg,
  .chart input {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
  }
  .chart input {
    opacity: 0;
    margin: 0;
    cursor: crosshair;
    touch-action: none;
  }
  .chart:has(input:focus-visible) {
    outline: 2px solid var(--moss);
    outline-offset: 3px;
  }
  .marker {
    position: absolute;
    top: 0;
    bottom: 0;
    border-left: 1px dashed var(--pine);
    pointer-events: none;
  }
  .marker i {
    display: block;
    position: absolute;
    background: var(--accent);
    border: 2px solid var(--pine);
    border-radius: 50%;
    width: 13px;
    height: 13px;
    transform: translate(-55%, -50%);
  }
  .axis {
    position: absolute;
    top: calc(100% + 6px);
    width: 100%;
    font: 500 0.715rem var(--mono);
    white-space: nowrap;
  }
  .axis span,
  .axis b {
    position: absolute;
  }
  .axis span:first-child {
    left: 0;
  }
  .axis span:last-child {
    right: 0;
  }
  .axis b {
    transform: translateX(-50%);
    color: var(--pine);
    font-weight: 700;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    clip-path: inset(50%);
    overflow: hidden;
  }
  @media (max-width: 720px) {
    .legend span:first-child {
      display: none;
    }
    .controls {
      max-width: calc(100% - 144px);
    }
  }
</style>
