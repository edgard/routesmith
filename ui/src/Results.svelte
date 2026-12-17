<script lang="ts">
  import { Heart } from '@lucide/svelte'
  import { onMount, tick } from 'svelte'
  import { pageWindow, metric, height } from './library'
  import Track from './Track.svelte'
  import type { Route } from './types'
  let {
    matches,
    revision,
    names,
    selected,
    grid,
    imperial,
    ondetails,
    onfavorite,
    onselect,
    offset = $bindable(0),
    pendingFocus = $bindable(null),
  }: {
    pendingFocus: string | null
    matches: Route[]
    revision: string
    names: Record<string, string>
    selected: string[]
    grid: boolean
    imperial: boolean
    ondetails: (r: Route) => void
    onfavorite: (r: Route) => void
    onselect: (ids: string[]) => void
    offset: number
  } = $props()
  let pane: HTMLDivElement
  let width = $state(0),
    viewport = $state(0),
    stride = $state(64),
    fontScale = $state(1)
  const pager = pageWindow()
  const query = $derived(pager.bind(matches, revision))
  const chosen = $derived(new Set(selected))
  const cols = $derived(grid ? Math.max(1, Math.min(3, Math.floor((width + 14) / (335 * fontScale)))) : 1)
  const start = $derived(Math.max(0, Math.floor(offset / stride) - 3) * cols)
  const end = $derived(Math.min(matches.length, start + (Math.ceil(viewport / stride) + 7) * cols))
  const total = $derived(Math.ceil(matches.length / cols) * stride)
  function resize() {
    const s = getComputedStyle(pane)
    fontScale = parseFloat(getComputedStyle(document.documentElement).fontSize) / 16
    stride = Math.ceil(
      (parseInt(s.getPropertyValue(grid ? '--card' : '--row')) + (grid ? 14 : 0)) * Math.max(1, fontScale),
    )
  }
  onMount(() => {
    resize()
    pane.scrollTop = offset
    const ro = new ResizeObserver(resize)
    ro.observe(pane)
    return () => ro.disconnect()
  })
  $effect(() => {
    if (pane && width) {
      void grid
      resize()
    }
  })
  $effect(() => {
    if (pane && Math.abs(pane.scrollTop - offset) > 1) pane.scrollTop = offset
  })
  $effect(() => {
    if (!pendingFocus || !width || !viewport) return
    const id = pendingFocus
    const index = matches.findIndex((r) => r.id === id)
    pendingFocus = null
    if (index < 0) return
    const rowTop = Math.floor(index / cols) * stride
    if (rowTop < offset || rowTop + stride > offset + viewport)
      offset = Math.max(0, Math.min(rowTop, total - viewport))
    const ticket = query.token
    void tick().then(
      () =>
        pager.current(ticket) &&
        pane
          ?.querySelector<HTMLButtonElement>('[data-route="' + CSS.escape(id) + '"]')
          ?.focus({ preventScroll: true }),
    )
  })
  function check(id: string) {
    onselect(chosen.has(id) ? selected.filter((v) => v !== id) : [...selected, id])
  }
</script>

<div class="columns" class:grid>
  <input
    type="checkbox"
    aria-label="Select all matching routes"
    checked={selected.length > 0 && selected.length === matches.length}
    indeterminate={selected.length > 0 && selected.length < matches.length}
    onchange={(e) => onselect(e.currentTarget.checked ? matches.map((r) => r.id) : [])}
  />
  {#if grid}<span>Select all · {matches.length} routes</span>{:else}
    <span>Route</span><span>Distance</span><span>Ascent</span><span class="extra">Profile</span><span
      class="extra">Tags</span
    >
  {/if}
</div>
<div
  class="viewport"
  role="list"
  aria-label="Matching routes"
  bind:this={pane}
  bind:clientWidth={width}
  bind:clientHeight={viewport}
  onscroll={() => (offset = pane.scrollTop)}
>
  <div class="space" style:height={total + 'px'}>
    <div
      class="window"
      style:top={(start / cols) * stride + 'px'}
      style:grid-template-columns={'repeat(' + cols + ', minmax(0, 1fr))'}
      class:grid
    >
      {#each query.page(start, end).rows as r, i (r.id)}
        {@const checked = chosen.has(r.id)}
        {@const title = r.title || 'Untitled route'}
        {@const summary = [r.sport, r.place].filter(Boolean).join(' · ')}
        {@const tagNames = r.tags.map((t) => names[t]).join(', ')}
        <article
          role="listitem"
          aria-posinset={start + i + 1}
          aria-setsize={matches.length}
          class:card={grid}
          class:checked
          style:height={stride - (grid ? 14 : 0) + 'px'}
        >
          <input aria-label={'Select ' + title} type="checkbox" {checked} onchange={() => check(r.id)} />
          <button
            class="identity"
            data-route={r.id}
            aria-label={['View', title, summary].filter(Boolean).join(' ')}
            {title}
            onclick={() => ondetails(r)}
          >
            <span class="trace"><Track route={r} selected={checked} /></span>
            <span class="name"><strong>{title}</strong> <span>{summary}</span></span>
          </button>
          <div class="distance">{metric(r.distance, imperial)} <small>{imperial ? 'mi' : 'km'}</small></div>
          <div class="ascent">{height(r.ascent, imperial)} <small>{imperial ? 'ft' : 'm'}</small></div>
          <div class="profile extra"><Track route={r} profile /></div>
          <div class="tags extra">
            {#if r.tags.length}<span title={tagNames} aria-label={tagNames}
                >{names[r.tags[0]]}{r.tags.length > 1 ? ' +' + (r.tags.length - 1) : ''}</span
              >{/if}
          </div>
          <button
            class="fav"
            aria-label={(r.favorite ? 'Unfavorite ' : 'Favorite ') + title}
            aria-pressed={r.favorite}
            onclick={() => onfavorite(r)}
            ><Heart size={18} fill={r.favorite ? 'currentColor' : 'none'} /></button
          >
        </article>
      {/each}
    </div>
  </div>
</div>

<style>
  .viewport,
  .columns {
    margin-inline: var(--pad);
    --columns: 40px minmax(202px, 1fr) 10.77% 10.77% minmax(120px, 24.6%) 14% 40px;
  }
  .viewport {
    min-height: 0;
    flex: 1;
    overflow: auto;
    scrollbar-width: thin;
  }
  .space {
    position: relative;
  }
  .window {
    display: grid;
    position: absolute;
    inset-inline: 0;
    column-gap: 14px;
  }
  .window.grid {
    row-gap: 14px;
  }
  .columns,
  article {
    display: grid;
    grid-template-columns: var(--columns);
    align-items: center;
  }
  .columns {
    height: 32px;
    flex-shrink: 0;
    font: 500 0.69rem var(--mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--slate);
  }
  .columns.grid {
    grid-template-columns: 40px 1fr;
  }
  article {
    border-top: 1px solid var(--rule);
    min-width: 0;
    font-weight: 650;
    font-size: 0.94rem;
  }
  article:hover,
  article.checked {
    background: #edf4e9;
  }
  article :focus-visible,
  .columns :focus-visible {
    outline-offset: -2px;
  }
  input {
    appearance: none;
    display: grid;
    place-items: center;
    border: 1px solid #99bcb3;
    border-radius: 5px;
  }
  input:checked,
  input:indeterminate {
    background: var(--pine);
    border-color: var(--pine);
  }
  input:checked:after {
    content: '';
    width: 8px;
    height: 4px;
    border: solid white;
    border-width: 0 0 1.6px 1.6px;
    transform: translateY(-1px) rotate(-45deg);
  }
  input:indeterminate:after {
    content: '';
    width: 8px;
    height: 2px;
    background: white;
  }
  button.identity {
    height: 100%;
    justify-content: start;
    min-width: 0;
    gap: 18px;
    text-align: left;
    background: transparent;
  }
  .name,
  .name > * {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name {
    padding-right: 10px;
  }
  strong {
    font-size: 1rem;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .name span,
  small {
    font-size: 0.8125rem;
    font-weight: 500;
    color: var(--slate);
  }
  .name span {
    margin-top: 3px;
  }
  .trace {
    display: block;
    width: 54px;
    height: 42px;
    padding: 2px;
    flex: none;
    border-radius: 10px;
    background: var(--tint);
  }
  .checked .trace {
    background: var(--pine);
  }
  .profile {
    width: min(146px, 93%);
    height: 24px;
  }
  .tags {
    display: flex;
    min-width: 0;
  }
  .tags span {
    font-size: 0.8125rem;
    color: var(--moss);
    font-weight: 600;
    background: #e4eedf;
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
    max-width: 95%;
    padding: 4px 10px;
    border-radius: 8px;
  }
  .fav {
    margin-left: auto;
    color: #7e9c94;
    width: 34px;
    height: 34px;
    border-radius: 50%;
  }
  .fav[aria-pressed='true'] {
    color: var(--moss);
  }
  .card {
    position: relative;
    display: grid;
    grid-template-columns: auto auto 1fr;
    grid-template-rows: minmax(74px, 1fr) 64px 44px;
    column-gap: 16px;
    border: 1px solid var(--rule);
    border-radius: 16px;
    overflow: hidden;
    padding-inline: 16px;
  }
  .card.checked {
    border-color: var(--pine);
  }
  .card .identity {
    position: absolute;
    inset: 0 0 44px;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    height: auto;
  }
  .card .identity .trace {
    width: 100%;
    height: auto;
    flex: 1;
    min-height: 0;
    border-radius: 0;
    padding: 6px 50px;
  }
  .card .identity .name {
    height: 64px;
    flex: none;
    padding: 11px 42% 0 16px;
  }
  .card .distance,
  .card .ascent,
  .card .profile {
    grid-row: 3;
  }
  .card .profile {
    margin-left: auto;
  }
  .card .tags {
    grid-row: 2;
    grid-column: 3/4;
    justify-content: end;
    z-index: 1;
    pointer-events: none;
    max-width: 100%;
  }
  .card input,
  .card .fav {
    position: absolute;
    z-index: 2;
    top: 14px;
    left: 16px;
    background-color: var(--paper);
  }
  .card input:checked {
    background-color: var(--moss);
  }
  .card input {
    width: 24px;
    height: 24px;
    top: 11px;
    left: 13px;
  }
  .card .fav {
    top: 9px;
    left: auto;
    right: 9px;
  }
  @media (max-width: 940px) {
    .columns,
    .viewport {
      --columns: 36px minmax(180px, 1fr) 15% 15% 36px;
    }
    article:not(.card) .extra,
    .columns .extra {
      display: none;
    }
  }
  @media (min-width: 1440px) {
    .columns.grid {
      height: 32px;
    }
  }
</style>
