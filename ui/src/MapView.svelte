<script lang="ts">
  import {
    ArrowLeft,
    ArrowRight,
    Copy,
    Layers,
    LayoutGrid,
    List,
    Map as MapIcon,
    RefreshCw,
  } from '@lucide/svelte'
  import type { Pair, Route } from './types'
  import { altitude, comparison, difference, distance, hasTrack, lineStyle, type Area } from './geo'
  import MapPanel from './MapPanel.svelte'
  import { pageWindow } from './library'
  import Modal from './Modal.svelte'
  import Track from './Track.svelte'

  let {
    routes,
    revision,
    hidden = $bindable(),
    selection = $bindable(),
    scroll = $bindable(),
    busy,
    empty,
    status,
    offline,
    onrefresh,
    onreconnect,
    imperial,
    reference,
    returnView = 'list',
    scope,
    pairs,
    onview,
    ondetails,
    onpair,
    onreview,
  }: {
    routes: Route[]
    revision: string
    hidden: Set<string>
    selection: Area | null
    scroll: number
    busy: boolean
    empty: boolean
    status: string
    offline: string
    onrefresh: () => void
    onreconnect: () => void
    imperial: boolean
    reference: string | null
    returnView?: 'list' | 'grid'
    scope: string
    pairs: Pair[]
    onview: (view: 'list' | 'grid' | 'map') => void
    ondetails: (route: Route) => void
    onpair: (pair: Pair) => void
    onreview: (route: Route) => void
  } = $props()

  let mode = $state<'review' | 'pair' | null>(null)
  let rowHeight = $state(96)
  let pane: HTMLDivElement
  let viewport = $state(300)
  const { visible, ref } = $derived(comparison(routes, hidden, reference))
  const availableCount = $derived(routes.filter(hasTrack).length)
  const visibleIds = $derived(new Set(visible.filter((r) => !r.archived).map((r) => r.id)))
  const copies = $derived(
    pairs.filter(
      (p) =>
        !p.copy.archived && !p.keeper.archived && (visibleIds.has(p.keeper.id) || visibleIds.has(p.copy.id)),
    ),
  )
  const review = $derived(
    offline ? [] : visible.filter((r) => !r.archived && ['suggestion', 'protected'].includes(r.status)),
  )
  const hasHidden = $derived(routes.some((r) => hasTrack(r) && hidden.has(r.id)))
  const pager = pageWindow()
  const query = $derived(pager.bind(routes, revision))
  const pageSize = $derived(Math.ceil(viewport / rowHeight) + 10)
  const start = $derived(Math.max(0, Math.min(routes.length - pageSize, Math.floor(scroll / rowHeight) - 5)))
  const end = $derived(Math.min(routes.length, start + pageSize))
  $effect(() => {
    if (pane && Math.abs(pane.scrollTop - scroll) > 1) pane.scrollTop = scroll
  })

  function showAll() {
    hidden = new Set()
    selection = null
  }

  function isolate(route: Route) {
    if (visible.length === 1 && visible[0].id === route.id) {
      showAll()
      return
    }
    hidden = new Set(routes.filter((r) => r.id !== route.id).map((r) => r.id))
    selection = null
  }

  function toggle(route: Route) {
    const next = new Set(hidden)
    if (!next.delete(route.id)) next.add(route.id)
    hidden = next
    selection = null
  }

  function applyArea(ids: string[] | null) {
    if (ids === null) return showAll()
    const matches = new Set(ids)
    hidden = new Set(routes.filter((r) => !matches.has(r.id)).map((r) => r.id))
  }
</script>

<MapPanel {routes} {imperial} {hidden} onarea={applyArea} bind:selection>
  {#snippet controls()}
    {#if reference}
      <button class="command" onclick={() => onview(returnView)}>
        <ArrowLeft size={16} />Back to {returnView === 'grid' ? 'Grid' : 'List'}
      </button>
    {/if}
  {/snippet}
  {#snippet modes()}
    <div class="modes" role="group" aria-label="Library view">
      <button onclick={() => onview('list')} aria-pressed="false"><List size={16} /> List</button>
      <button onclick={() => onview('grid')} aria-pressed="false"><LayoutGrid size={16} /> Grid</button>
      <button aria-pressed="true" onclick={() => onview('map')}><MapIcon size={16} /> Map</button>
    </div>
  {/snippet}
</MapPanel>

<div class="comparison">
  <header>
    <div>
      <span class="kicker">Library map</span>
      <h1 title={scope}>{scope}</h1>
    </div>
    <div class="summary">
      <span role="status"
        >{visible.length} of {availableCount} tracks shown{availableCount < routes.length
          ? ' · ' + (routes.length - availableCount) + ' unavailable'
          : ''}</span
      >
      <small role="status">{status}</small>
    </div>
    {#if !offline}
      <button class="command" aria-label="Refresh" title="Refresh" disabled={busy} onclick={onrefresh}>
        <RefreshCw size={16} />
      </button>
    {/if}
    <button class="command" disabled={!hasHidden && !selection} onclick={showAll}
      ><Layers size={16} /> Show all</button
    >
  </header>
  {#if offline}
    <div class="offline" role="status">
      <span title={offline}>Offline · Showing the last complete library. Remote changes are paused.</span>
      <button class="link" disabled={busy} onclick={onreconnect}>Reconnect</button>
      <button class="command" disabled={busy} onclick={onrefresh}>Retry refresh</button>
    </div>
  {/if}
  <div class="line columns kicker" aria-hidden="true">
    <span>Show</span><span></span><span>Route</span><span>Distance</span><span>Ascent</span>
    <span class="profileCell">Profile</span><span class="right"
      >{ref ? 'vs. ' + ref.title : 'Comparison'}</span
    >
  </div>
  <div
    class="results"
    bind:this={pane}
    role="list"
    aria-label="Matching routes"
    bind:clientHeight={viewport}
    onscroll={(e) => (scroll = e.currentTarget.scrollTop)}
  >
    {#if !routes.length}
      {#if empty}
        <h2>{offline ? 'No routes in the last complete library' : 'No planned routes yet'}</h2>
        <p>
          {offline
            ? 'Retry to check for new routes.'
            : 'Save a route in Komoot, then refresh your library to see it here.'}
        </p>
      {:else}
        <p>No matching routes. Return to List or Grid to change your search.</p>
      {/if}
    {/if}
    <div style:height={rowHeight * start + 'px'}></div>
    {#each query.page(start, end).rows as route, index (route.id)}
      {@const line = lineStyle(index + start)}
      {@const available = hasTrack(route)}
      {@const shown = available && !hidden.has(route.id)}
      {@const alone = shown && visible.length === 1}
      {@const action = alone ? 'Show all tracks' : 'Show only ' + route.title}
      <div
        class="line ride"
        role="listitem"
        aria-posinset={start + index + 1}
        aria-setsize={routes.length}
        bind:offsetHeight={rowHeight}
      >
        <input
          type="checkbox"
          checked={shown}
          disabled={!available}
          aria-label={'Show ' + route.title}
          onchange={() => toggle(route)}
        />
        <button
          class="solo"
          disabled={!available}
          title={action}
          aria-pressed={alone}
          aria-label={action}
          onclick={() => isolate(route)}
        >
          <svg width="36" height="12" viewBox="0 0 36 12" aria-hidden="true">
            {#if line.color === 'var(--accent)'}
              <path d="M4 6H32" stroke="var(--pine)" stroke-width="8" stroke-linecap="round" />
            {/if}
            <path
              d="M4 6H32"
              stroke={line.color}
              stroke-dasharray={line.dash}
              stroke-width="4.5"
              stroke-linecap="round"
            />
          </svg>
        </button>
        <button class="identity" title={route.title} onclick={() => ondetails(route)}>
          <strong>{route.title || 'Untitled route'}</strong>
          <span>{[route.sport, route.place].filter(Boolean).join(' · ')}</span>
        </button>
        <strong>{distance(route.distance, imperial)}</strong>
        <strong>{altitude(route.ascent, imperial)}</strong>
        <div class="profileCell"><Track {route} profile /></div>
        <span
          class="right"
          title={shown && ref && ref.id !== route.id ? 'Compared with ' + ref.title : undefined}
          >{!available
            ? 'Track unavailable'
            : !shown
              ? 'Hidden'
              : ref.id === route.id
                ? 'Reference route'
                : difference(route, ref, imperial)}</span
        >
      </div>
    {/each}
    <div style:height={rowHeight * (routes.length - end) + 'px'}></div>
  </div>
</div>

<footer class="footer">
  {#if copies.length}
    <div class="copy">
      <Copy size={16} />
      {#if copies.length === 1}
        <span title={copies[0].keeper.title}>{copies[0].keeper.title} has one exact copy.</span>
        <button class="link" onclick={() => onpair(copies[0])}>Compare copies</button>
      {:else}
        <button class="link" onclick={() => (mode = 'pair')}>Compare {copies.length} exact copies</button>
      {/if}
    </div>
  {:else}
    <span class="info"
      >{!routes.length
        ? 'No routes to compare.'
        : !ref
          ? 'No reference route. Select a track or show all.'
          : visible.every((r) => r.archived)
            ? 'Archived routes are available for inspection.'
            : 'Map visibility leaves your Library selection unchanged.'}</span
    >
  {/if}
  {#if review.length}
    <div class="actions">
      {#if review.length === 2}
        <button class="link" onclick={() => onreview(review[1])} title={'Review ' + review[1].title}>
          <span>Review {review[1].title}</span>
        </button>
      {/if}
      {#if review.length > 2}
        <button class="primary" onclick={() => (mode = 'review')}
          >Review a route <ArrowRight size={17} /></button
        >
      {:else}
        <button class="primary" onclick={() => onreview(review[0])} title={'Review ' + review[0].title}>
          <span>Review {review[0].title}</span>
          <ArrowRight size={17} />
        </button>
      {/if}
    </div>
  {/if}
</footer>

{#if mode}
  <Modal
    eyebrow="Library map"
    title={mode === 'pair' ? 'Compare copies' : 'Review a route'}
    close={() => (mode = null)}
  >
    {#if mode === 'pair'}
      {#each copies as pair (pair.copy.id)}
        <button
          class="choice"
          onclick={() => {
            mode = null
            onpair(pair)
          }}
        >
          {pair.keeper.title} · Copy {pair.copy.id}
          <ArrowRight size={16} />
        </button>
      {/each}
    {:else}
      {#each review as route (route.id)}
        <button
          class="choice"
          onclick={() => {
            mode = null
            onreview(route)
          }}
        >
          {route.title}
          <ArrowRight size={16} />
        </button>
      {/each}
    {/if}
    {#snippet actions()}
      <button class="link" onclick={() => (mode = null)}>Cancel</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .modes,
  .modes button,
  header,
  .actions,
  .copy,
  .solo,
  .choice {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .modes {
    background: #edf1e8;
    border-radius: 12px;
    padding: 4px;
    gap: 2px;
  }
  .modes button {
    height: 36px;
    border-radius: 9px;
    color: var(--slate);
    font-weight: 650;
    padding-inline: 16px;
  }
  .modes button[aria-pressed='true'] {
    background: var(--pine);
    color: var(--paper);
  }
  .comparison {
    margin-inline: var(--pad);
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  header {
    gap: 20px;
    flex: none;
    height: 120px;
    color: var(--slate);
    font-weight: 550;
  }
  header > div:first-child {
    margin-right: auto;
    min-width: 0;
  }
  header > button,
  .offline button {
    white-space: nowrap;
  }
  .summary {
    display: grid;
    text-align: right;
  }
  .summary small {
    font-weight: 500;
    font-size: 0.8125rem;
  }
  .offline {
    display: flex;
    align-items: center;
    gap: 12px;
    color: #953d14;
    font-weight: 600;
    padding-block: 4px;
  }
  .offline span {
    margin-right: auto;
  }
  .results h2 {
    margin-top: 20px;
  }
  .results h2 + p {
    padding-top: 4px;
  }
  h1 {
    margin: 6px 0 0;
    font-size: 2.375rem;
    font-weight: 820;
    letter-spacing: -0.045em;
    line-height: 1.1;
    color: var(--ink);
  }
  h1,
  .identity span,
  .identity strong,
  .columns .right,
  footer span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .line {
    display: grid;
    align-items: center;
    grid-template-columns: 36px 62px minmax(0, 1fr) 12.5% 12% 18.25% 23.45%;
  }
  .columns {
    flex: none;
    height: 36px;
    border-bottom: 1px solid var(--rule);
    color: var(--slate);
    font-size: 0.6875rem;
  }
  .right {
    text-align: right;
  }
  .results {
    overflow: auto;
    min-height: 0;
    scrollbar-width: thin;
  }
  .results p {
    padding-block: 24px;
    color: var(--slate);
  }
  .ride {
    height: 96px;
    border-bottom: 1px solid var(--rule);
  }
  .ride > strong {
    font-size: 1rem;
    font-weight: 650;
  }
  .ride input {
    appearance: none;
    display: grid;
    place-items: center;
    border: 1px solid #99bcb3;
    border-radius: 5px;
  }
  .ride input:checked {
    background: var(--pine);
    border-color: var(--pine);
  }
  .ride input:checked::after {
    content: '';
    width: 8px;
    height: 4px;
    border: solid white;
    border-width: 0 0 1.6px 1.6px;
    transform: translateY(-1px) rotate(-45deg);
  }
  .ride input:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .ride button:focus-visible,
  .ride input:focus-visible {
    outline-offset: -2px;
  }
  .solo {
    width: 44px;
    height: 44px;
    justify-content: center;
  }
  .solo[aria-pressed='true'] {
    background: #edf1e8;
    border-radius: 10px;
  }
  .identity {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    text-align: left;
    gap: 4px;
    padding-right: 10px;
    min-width: 0;
  }
  .identity strong {
    font-size: 1.0625rem;
    font-weight: 720;
    letter-spacing: -0.025em;
  }
  .identity span,
  .ride .right,
  footer {
    font-size: 0.875rem;
    color: var(--slate);
    font-weight: 500;
  }
  .identity:hover strong,
  .modes button[aria-pressed='false']:hover {
    color: var(--moss);
    text-decoration: underline;
  }
  .ride .profileCell {
    height: 38px;
  }
  .ride .right {
    white-space: pre-line;
  }
  footer.footer {
    flex: none;
    gap: 12px;
    height: 84px;
    justify-content: space-between;
  }
  .copy,
  .actions {
    min-width: 0;
  }
  .actions {
    flex-shrink: 0;
  }
  .copy button,
  .copy :global(svg) {
    flex-shrink: 0;
  }
  .actions button {
    max-width: 24vw;
  }
  .actions button :global(svg) {
    flex-shrink: 0;
  }
  .choice {
    width: 100%;
    text-align: left;
    padding-block: 14px;
    border-top: 1px solid var(--rule);
    justify-content: space-between;
    font-weight: 650;
  }
  @media (max-width: 1439px), (max-height: 850px) {
    header {
      height: 88px;
    }
    .ride {
      height: clamp(72px, calc((59vh - 208px) / 3), 96px);
    }
    .line {
      grid-template-columns: 36px 52px minmax(0, 1fr) 11.5% 11.5% 17% 21%;
    }
  }
  @media (max-width: 58rem) {
    .profileCell,
    footer .info,
    footer .copy span {
      display: none;
    }
    .line {
      grid-template-columns: 30px 48px minmax(0, 1fr) 17% 17% 22%;
    }
    .modes button {
      padding-inline: 10px;
    }
    .ride,
    header {
      min-height: 6rem;
    }
    footer.footer {
      min-height: 84px;
      height: auto;
      flex-wrap: wrap;
    }
  }
</style>
