<script lang="ts">
  import { CircleCheck, LockKeyhole } from '@lucide/svelte'
  import type { Route, Snapshot } from './types'
  import { scheduleLabel, outcome } from './maintenance'
  import Modal from './Modal.svelte'

  let {
    snapshot,
    routes,
    onsettings,
    oncheck,
    onhistory,
    blocked,
    onpermission,
    onpair,
    busy,
  }: {
    snapshot: Snapshot
    routes: Route[]
    onsettings: () => void
    oncheck: () => void
    onhistory: () => void
    blocked: boolean
    onpermission: () => void
    onpair: () => void
    busy: boolean
  } = $props()
  let help = $state(false)
  const prefs = $derived(snapshot.preferences)
  const enabled = $derived(snapshot.policy.enabled)
  const edits = $derived(prefs.titles || prefs.descriptions || prefs.stops)
  const count = $derived(snapshot.pairs.length)
  const keeper = $derived(routes.find((route) => route.id === snapshot.pairs[0]?.keeper))
  const last = $derived(snapshot.history.find((run) => /auto|daily/i.test(run.source)))
  const gated = $derived(!snapshot.synthetic && !snapshot.connected && (edits || enabled))
  const categories = $derived([
    {
      title: 'Route titles',
      on: prefs.titles,
      detail: prefs.titles
        ? 'Keep first-seen titles, manual edits and restored names protected.'
        : 'Leave all route names unchanged.',
    },
    {
      title: 'Descriptions',
      on: prefs.descriptions,
      detail: prefs.descriptions
        ? 'Fill gaps and refresh generated text. Keep handwritten notes.'
        : 'Leave descriptions unchanged, including blank ones.',
    },
    {
      title: 'Stops',
      on: prefs.stops,
      detail: prefs.stops
        ? 'Add points of interest while preserving stops you’ve edited.'
        : 'Leave all saved stops and route notes as they are.',
    },
  ])
</script>

<div class="scroll">
  <div class="scope">
    <span><CircleCheck size={16} />All active routes · Filters, selections and Review skips don’t apply</span>
    <span
      ><LockKeyhole size={15} />{snapshot.synthetic ? 'Offline' : 'Komoot'} account {snapshot.account}</span
    >
  </div>
  <div class="section">
    <h2>Automatic edits</h2>
    <button class="link" onclick={onsettings}>Manage automation</button>
  </div>
  {#each categories as category (category.title)}
    <div class="row">
      <div>
        <h3>{category.title}</h3>
        <p>{category.detail}</p>
      </div>
      <span
        >{#if category.on}<CircleCheck size={16} />Automatic{:else}Off{/if}</span
      >
    </div>
  {/each}
  <div class="section">
    <h2>Run preferences</h2>
    <button class="link" onclick={() => (help = true)}>How it works</button>
  </div>
  <div class="row">
    <div>
      <h3>Daily sync</h3>
      <p>
        {scheduleLabel(snapshot.schedule)} · {last
          ? 'Last run ' + new Date(last.at).toLocaleString() + ' · ' + outcome(last)
          : 'No previous runs'}
      </p>
    </div>
    <button class="link" onclick={onsettings}>{snapshot.schedule?.enabled ? 'On' : 'Off'} · Manage</button>
  </div>
  <div class="row">
    <div>
      <h3>Exact duplicates</h3>
      <p>
        {count === 0
          ? 'No pending pairs in the available tracks.'
          : enabled
            ? count +
              ' older ' +
              (count === 1 ? 'copy is' : 'copies are') +
              ' eligible for permanent removal.'
            : keeper && count === 1
              ? 'Both copies of ' + keeper.title + ' will stay in Komoot.'
              : 'Both copies stay in your library until you decide.'}
      </p>
    </div>
    {#if count}
      <button class="link" onclick={onpair}>Review {count} {count === 1 ? 'pair' : 'pairs'}</button>
    {/if}
  </div>
  <div class="row">
    <div>
      <h3>Automatic deletion is {enabled ? 'on' : 'off'}</h3>
      <p>
        {enabled
          ? 'Permission applies to manual and daily Full Auto. Older exact copies can be removed permanently.'
          : 'Only a separate opt-in allows Full Auto to delete older exact copies.'}
      </p>
    </div>
    <button class="link" onclick={onpermission}>{enabled ? 'Turn off deletion' : 'Review permission…'}</button
    >
  </div>
</div>

<footer class="footer">
  {#if blocked}
    <span class="note">Resolve any interrupted work in History or retry the library refresh.</span>
    <button class="primary" onclick={onhistory}>View history</button>
  {:else if gated}
    <span class="note"
      >Remote changes are unavailable. Turn off all edits and deletion for read-only checks.</span
    >
    <button class="primary" onclick={onsettings}>Set up checks</button>
  {:else}
    <span class="note"
      >{snapshot.synthetic ? 'Offline sample · ' : ''}{edits
        ? 'Edits apply immediately.' + (prefs.titles && !snapshot.synthetic ? ' AI charges may apply.' : '')
        : enabled
          ? 'No paid analysis.'
          : 'Check routes without changing Komoot or using AI.'}
      {enabled ? 'Exact copies may be permanently deleted.' : ''}</span
    >
    <button
      class={enabled && count ? 'danger' : 'primary'}
      onclick={oncheck}
      disabled={busy || !routes.some((route) => !route.archived)}
    >
      {busy
        ? 'Working…'
        : enabled && count
          ? 'Run and delete ' + count + ' ' + (count === 1 ? 'copy…' : 'copies…')
          : edits
            ? 'Run Full Auto'
            : 'Check routes'}
    </button>
  {/if}
</footer>

{#if help}
  <Modal
    eyebrow={'Full Auto / Account ' + snapshot.account}
    title="How it works"
    close={() => (help = false)}
  >
    <div class="stack">
      <p>
        Checks include all active planned routes, even private rides. Archived routes are excluded. Your
        Library filters and checked rows only affect local actions.
      </p>
      <p>
        To run checks, turn off the three edit categories in Automation. Routesmith refreshes the inventory
        and checks for exact duplicate tracks without spending AI credits or changing Komoot.
      </p>
      <p>
        Run preferences apply to foreground and registered daily runs. Saving preferences never starts a job.
      </p>
    </div>
    {#snippet actions()}
      <button class="primary" onclick={() => (help = false)}>Done</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .scope,
  .section,
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .scope {
    min-height: 72px;
    border-bottom: 1px solid var(--rule);
    flex-wrap: wrap;
    padding-block: 8px;
  }
  span {
    display: inline-flex;
    gap: 8px;
    align-items: center;
    color: var(--slate);
    font-weight: 500;
  }
  .scope span:last-child {
    font-size: 0.8125rem;
  }
  .section {
    min-height: 68px;
    padding-top: 8px;
  }
  .row {
    min-height: 80px;
    padding-block: 10px;
    border-top: 1px solid var(--rule);
  }
  .row h3 {
    font-size: 1rem;
    letter-spacing: -0.015em;
  }
  .row p {
    margin-top: 3px;
  }
  .row button,
  .row span {
    flex-shrink: 0;
  }
  .stack p {
    font-size: 0.9375rem;
  }
  .footer .primary {
    min-width: 166px;
    flex-shrink: 0;
  }
  @media (max-width: 52rem) {
    .section,
    .row {
      flex-wrap: wrap;
    }
  }
</style>
