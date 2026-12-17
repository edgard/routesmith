<script lang="ts">
  import { untrack } from 'svelte'
  import {
    ArrowRight,
    ChevronLeft,
    ChevronRight,
    CircleCheck,
    Copy,
    Route as RouteIcon,
    TriangleAlert,
  } from '@lucide/svelte'
  import type { Pair, Route } from './types'
  import { altitude, distance } from './geo'
  import Modal from './Modal.svelte'
  import MapPanel from './MapPanel.svelte'

  let {
    pairs,
    selected,
    removed,
    keeper,
    oninspect,
    imperial,
    allowed,
    names = {},
    account,
    onback,
    backLabel,
    onrevoke,
    writable,
    onremove,
    onreview,
  }: {
    pairs: Pair[]
    selected: { keeper: string; copy: string } | null
    removed: { keeper: string; copy: string } | null
    keeper: Route | null
    oninspect: (r: Route) => void
    imperial: boolean
    allowed: boolean
    names?: Record<string, string>
    account?: string
    onback: () => void
    backLabel: string
    onrevoke: () => void
    writable: boolean
    onremove: (pair: Pair) => void
    onreview: (route: Route) => void
  } = $props()

  const identity = (item: Pair) => ({ keeper: item.keeper.id, copy: item.copy.id })
  let active = $state(untrack(() => selected ?? (pairs.length ? identity(pairs[0]) : null)))
  let dialog = $state(false)
  let preview = $state(false)
  const index = $derived(pairs.findIndex((p) => p.copy.id === active?.copy && p.keeper.id === active?.keeper))
  const pair = $derived(pairs[index])
  const verified = $derived(!!removed && active?.copy === removed.copy && active.keeper === removed.keeper)
  const position = (i: number) => String(i).padStart(2, '0')

  $effect(() => {
    if (selected) active = selected
  })

  function local(route: Route) {
    return [
      route.favorite && 'Favorite',
      route.folder && (names[route.folder] || route.folder),
      ...route.tags.map((id) => names[id] || id),
    ]
      .filter(Boolean)
      .join(' · ')
  }

  function stops(route: Route) {
    return route.stops.map((stop) => stop.name || 'Unnamed stop').join(', ')
  }

  function defer() {
    if (index + 1 < pairs.length) active = identity(pairs[index + 1])
    else onback()
  }

  function inspect(removal: boolean) {
    if (removal && writable && pair) return onremove(pair)
    if (!removal && !allowed) return defer()
    preview = removal
    dialog = true
  }
</script>

{#if pair}
  <MapPanel routes={[pair.keeper]} {imperial}>
    {#snippet controls()}
      <div class="badge kicker">
        <Copy size={17} /> Exact match / {position(index + 1)} of {position(pairs.length)}
      </div>
      {#if pairs.length > 1}
        <button
          class="command"
          aria-label="Previous pair"
          disabled={!index}
          onclick={() => (active = identity(pairs[index - 1]))}><ChevronLeft size={17} /></button
        >
        <button
          class="command"
          aria-label="Next pair"
          disabled={index + 1 >= pairs.length}
          onclick={() => (active = identity(pairs[index + 1]))}><ChevronRight size={17} /></button
        >
      {/if}
    {/snippet}
  </MapPanel>

  <div class="scroll details">
    <header>
      <div>
        <h1>Exact duplicates</h1>
        <p>Both routes have the same sport, coordinates, direction and GPX segments.</p>
      </div>
      <div class="facts">
        <RouteIcon size={18} />{distance(pair.keeper.distance, imperial)} <span>·</span>
        {altitude(pair.keeper.ascent, imperial)} ascent
      </div>
    </header>
    <div class="side-by-side">
      {#each [pair.keeper, pair.copy] as route, i (route.id)}
        <section>
          <div class="kicker">
            {#if i === 0}<CircleCheck size={16} />Keep / higher ID{:else}<Copy size={16} />Older copy{/if}
            <span>ID {route.id}</span>
          </div>
          <h2>{route.title || 'Untitled route'}</h2>
          <dl>
            <dt>Visibility</dt>
            <dd>{route.visibility}</dd>
            <dt>Stops</dt>
            <dd>{route.stops.length}{stops(route) ? ' · ' + stops(route) : ''}</dd>
            <dt>Description</dt>
            <dd>{route.description || 'None'}</dd>
            {#if local(route)}<dt>In Library</dt>
              <dd>{local(route)}</dd>{/if}
          </dl>
        </section>
      {/each}
    </div>

    <div class="warning">
      <TriangleAlert size={18} />
      <div>
        <strong>{allowed ? 'Automatic deletion is on' : 'Removing the older copy is permanent'}</strong>
        <p>
          The older link, its stops, notes and local assignments would be lost.
          {allowed
            ? 'Full Auto can remove it even if you defer this decision.'
            : 'Leave automatic deletion off to keep both.'}
        </p>
      </div>
      {#if allowed}<button class="link" onclick={onrevoke}>Turn off deletion</button>{/if}
    </div>
  </div>

  <footer class="footer">
    <button class="link" onclick={onback}>Back</button>
    {#if pair.keeper.status === 'suggestion' || pair.keeper.status === 'protected'}
      <button class="link" title={'Review ' + pair.keeper.title} onclick={() => onreview(pair.keeper)}>
        <span>Review {pair.keeper.title}</span>
      </button>
    {/if}
    <button class="link defer" onclick={() => inspect(false)}>Keep both for now</button>
    <button class="primary" onclick={() => inspect(true)}>Review deletion… <ArrowRight size={17} /></button>
  </footer>

  {#if dialog}
    <Modal
      eyebrow={'Duplicates' + (account ? ' / Account ' + account : '')}
      title={preview ? 'Delete the older copy?' : 'Keep both for now?'}
      destructive
      close={() => (dialog = false)}
    >
      <div class="body">
        {#if preview}
          <p>
            Keep {pair.keeper.title} ({pair.keeper.id}). Removing {pair.copy.title} ({pair.copy.id}) would
            break the {pair.copy.visibility.toLowerCase()} link to this copy and cannot be undone.
          </p>
          <h3>What would be lost</h3>
          <ul>
            {#if pair.copy.description}<li>Description · {pair.copy.description}</li>{/if}
            {#if stops(pair.copy)}<li>Stops · {stops(pair.copy)}</li>{/if}
            {#if local(pair.copy)}<li>Local organization · {local(pair.copy)}</li>{/if}
            <li>Any opportunity to restore edits to this copy. Nothing transfers to the keeper.</li>
          </ul>
          <p class="notice">Preview only. Finish any pending work and refresh before deleting.</p>
        {:else}
          <p>Deferring this decision leaves the pair in Duplicates. No changes will be made now.</p>
        {/if}
        {#if allowed}
          <p>
            Automatic deletion is still on. A future manual or scheduled Full Auto run could permanently
            remove this copy.
          </p>
          <button class="link" onclick={onrevoke}>Turn off deletion</button>
        {/if}
      </div>
      {#snippet actions()}
        <button class="link" onclick={() => (dialog = false)}>Cancel</button>
        {#if !preview}
          <button
            class="primary"
            onclick={() => {
              dialog = false
              defer()
            }}>Keep both for now</button
          >
        {/if}
      {/snippet}
    </Modal>
  {/if}
{:else}
  <div class="empty">
    <Copy size={30} />
    <h1>
      {verified
        ? pairs.length
          ? 'Older copy removed'
          : 'No exact duplicates'
        : active
          ? 'This pair is no longer available'
          : pairs.length
            ? 'Exact duplicates'
            : 'No exact duplicates'}
    </h1>
    {#if verified}
      <p>The older copy was permanently removed. Its deletion is recorded in History.</p>
      {#if keeper}
        <button class="link" onclick={() => keeper && oninspect(keeper)}>
          View {keeper.title || 'Untitled route'}
          <ArrowRight size={16} />
        </button>
      {/if}
    {:else}
      <p>
        {active
          ? 'The active matches changed. No other pair was selected.'
          : pairs.length
            ? 'New matches are available to review.'
            : 'No pending exact matches were found in the available tracks.'}
      </p>
    {/if}
    {#if pairs.length}
      <button class="secondary" onclick={() => (active = identity(pairs[0]))}>See remaining matches</button>
    {/if}
    <button class="primary" data-duplicates-back onclick={onback}>{backLabel}</button>
  </div>
{/if}

<style>
  .badge,
  header,
  .facts,
  .kicker,
  .warning {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .badge {
    background: var(--pine);
    color: var(--paper);
    min-height: 42px;
    padding: 8px 18px;
    border-radius: 12px;
  }
  .badge :global(svg) {
    color: var(--accent);
  }
  header {
    min-height: 120px;
    justify-content: space-between;
    border-bottom: 1px solid var(--rule);
    padding: 12px 0;
  }
  header p {
    margin-top: 8px;
    font-size: 0.9375rem;
  }
  .facts {
    font-size: 0.9375rem;
    font-weight: 630;
    gap: 12px;
    white-space: nowrap;
  }
  .side-by-side {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 36px;
    padding-block: 20px 30px;
  }
  .side-by-side .kicker {
    color: var(--slate);
  }
  .kicker span {
    margin-left: auto;
    letter-spacing: 0;
  }
  h2 {
    font-size: 1.5rem;
    margin-block: 10px 12px;
  }
  dl {
    display: grid;
    grid-template-columns: 124px 1fr;
    gap: 9px 0;
    font-size: 0.9375rem;
  }
  dt {
    color: var(--slate);
  }
  dd {
    overflow-wrap: anywhere;
    font-weight: 550;
    white-space: pre-line;
  }
  .warning {
    align-items: start;
    gap: 13px;
    padding: 16px;
    border-radius: 12px;
    background: #f7efea;
    color: #b12c3a;
    margin-bottom: 18px;
  }
  .warning :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
  }
  .warning strong {
    font-size: 0.9375rem;
  }
  .warning p {
    margin-top: 4px;
    color: var(--ink);
  }
  .warning button {
    white-space: nowrap;
    margin-left: auto;
  }
  footer.footer {
    min-height: 84px;
  }
  .footer .link:first-child {
    padding-left: 0;
    min-width: 0;
    flex: 0 1 auto;
  }
  .footer .link:has(span) {
    min-width: 0;
  }
  .footer .link span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .defer {
    color: var(--ink);
    margin-left: auto;
    flex-shrink: 0;
  }
  .primary {
    flex-shrink: 0;
  }
  .body {
    overflow-wrap: anywhere;
    font-size: 0.9375rem;
  }
  .body h3,
  .body p + p {
    margin-top: 16px;
  }
  .body ul {
    margin-block: 8px 16px;
    padding-left: 18px;
  }
  .notice {
    padding: 16px;
    background: var(--tint);
    border-radius: 12px;
    color: var(--ink);
  }
  .empty {
    margin: auto;
    display: grid;
    gap: 18px;
    justify-items: center;
    padding: var(--pad);
  }
  @media (max-width: 1439px), (max-height: 850px) {
    header {
      min-height: 88px;
      padding: 8px 0;
    }
    .side-by-side {
      padding-block: 12px;
    }
    .warning {
      padding: 12px;
      margin-bottom: 8px;
    }
    h2 {
      margin-block: 6px;
    }
    dl {
      row-gap: 6px;
    }
  }
  @media (max-width: 56rem) {
    .side-by-side {
      grid-template-columns: 1fr;
    }
    header,
    .warning,
    footer.footer {
      flex-wrap: wrap;
    }
  }
</style>
