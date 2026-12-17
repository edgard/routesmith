<script lang="ts">
  import { revealFocus } from './focus'
  import { categories, scheduleLabel, geocodingDisclosure } from './maintenance'
  import { tick, untrack } from 'svelte'
  import { ArrowLeft, CircleCheck, Library, Link2, LockKeyhole, Zap } from '@lucide/svelte'
  import type { Page, Preferences, Provider, Route, Snapshot, Tab } from './types'
  import { distance, altitude } from './geo'
  import { nearHome } from './library'
  import { places, resolveHome } from './home'
  import ServiceSettings from './ServiceSettings.svelte'

  interface Props {
    snapshot: Snapshot
    routes: Route[]
    tab: Tab
    onpage: (page: Page) => void
    ondirty: (dirty: boolean) => void
    onsave: (prefs: Preferences) => Promise<boolean>
    onpermission: () => void
    onclear: () => void
    onbackup: () => void
    onmap: () => Promise<string | null>
    onreload: () => Promise<void>
    onschedule: (enabled: boolean) => Promise<boolean>
    onconnect: () => void
    ondisconnect: () => void
    onkey: (provider: Provider, key: string | null) => Promise<boolean>
    keyStatus: (provider: Provider) => Promise<boolean>
  }
  let {
    snapshot,
    routes,
    tab,
    onpage,
    ondirty,
    onsave,
    onpermission,
    onclear,
    onbackup,
    onconnect,
    onmap,
    onreload,
    onschedule,
    ondisconnect,
    onkey,
    keyStatus,
  }: Props = $props()
  const registration = $derived(snapshot.schedule)
  const enabled = $derived(!!registration?.enabled)
  let scheduleError = $state('')
  const tabs = [
    { key: 'library', name: 'Library & data', icon: Library },
    { key: 'automation', name: 'Automation', icon: Zap },
    { key: 'connections', name: 'Connections', icon: Link2 },
  ] as const
  const edits = [
    ['titles', 'Route titles', 'Suggest distinctive names. Keep manual and restored titles protected.'],
    ['descriptions', 'Descriptions', 'Fill gaps and refresh generated text. Keep handwritten notes.'],
    ['stops', 'Stops', 'Add points of interest while preserving stops you’ve edited.'],
  ] as const
  const opening = {
    list: 'Show routes in a list when you open the library.',
    grid: 'Show route cards in a grid when you open the library.',
    map: 'Compare route tracks on the map when you open the library.',
  }
  const starting = untrack(() => snapshot.preferences)
  let baseline = $state(JSON.stringify(starting))
  let current = $state<Tab>(untrack(() => tab))
  let draft = $state<Preferences>({ ...starting })
  let place = $state(starting.home?.name ?? '')
  let radius = $state(starting.home?.radius ?? 20)
  let resolved = $derived(resolveHome(place, radius, snapshot.preferences.home))
  let matches = $derived(
    resolved.home ? routes.filter((r) => !r.archived && nearHome(r, resolved.home)).length : 0,
  )
  let candidate = $derived({ ...draft, home: resolved.home })
  // Saving writes the whole preferences record, including the services and
  // location sharing options hidden on the Library and Automation tabs.
  const stale = $derived(current !== 'connections' && baseline !== JSON.stringify(snapshot.preferences))
  let dirty = $derived(
    current !== 'connections' && (stale || !!resolved.error || JSON.stringify(candidate) !== baseline),
  )
  let first = $derived(routes.find((r) => !r.archived))
  let saving = $state(false)
  let saved = $state(false)
  let panel = $state<'discard' | 'automation' | 'schedule'>('discard')
  let next: Tab = 'library'
  let dialog: HTMLDialogElement
  let scroller: HTMLElement
  const labelRadius = (value: number) => (draft.imperial ? distance(value, true) : value + ' km')
  const bytes = (value: number) =>
    value === 0
      ? '0 B'
      : value >= 1e6
        ? (value / 1e6).toLocaleString('en-US', { maximumFractionDigits: 1 }) + ' MB'
        : Math.ceil(value / 1e3) + ' KB'

  $effect(() => {
    if (dirty) saved = false
    ondirty(dirty)
  })
  function reset() {
    baseline = JSON.stringify(snapshot.preferences)
    draft = { ...snapshot.preferences }
    place = draft.home?.name ?? ''
    radius = draft.home?.radius ?? 20
  }
  function change(key: Tab) {
    saved = false
    reset()
    current = key
    scroller.scrollTop = 0
  }
  function select(key: Tab) {
    if (key === current || saving) return
    if (dirty) {
      next = key
      show('discard')
    } else change(key)
  }
  async function register(value?: boolean) {
    if (saving || (value && (dirty || !registration?.available))) return
    saving = true
    scheduleError = ''
    try {
      if (value === undefined) await onreload()
      else if (await onschedule(value)) dialog.close()
      else scheduleError = 'The device did not confirm the change. Check the registration again.'
    } catch (e) {
      scheduleError = typeof e === 'string' ? e : 'Unable to verify the device registration.'
    } finally {
      saving = false
    }
  }
  function show(view: typeof panel) {
    scheduleError = ''
    panel = view
    tick().then(() => {
      dialog.showModal()
      dialog.querySelector<HTMLButtonElement>('.actions button')?.focus()
    })
  }
  async function save() {
    if (saving || stale || !dirty || resolved.error || !draft.time) return
    saving = true
    try {
      if (await onsave($state.snapshot(candidate))) {
        await tick()
        reset()
        saved = true
      }
    } finally {
      saving = false
    }
  }
</script>

{#snippet toggle(field: 'titles' | 'stops' | 'descriptions' | 'notifications', name: string)}
  <button
    class="toggle"
    role="switch"
    aria-label={name}
    aria-checked={draft[field]}
    disabled={saving}
    onclick={() => (draft[field] = !draft[field])}
  >
    {draft[field] ? 'On' : 'Off'} <span></span>
  </button>
{/snippet}

<nav class="settings-nav" aria-label="Settings">
  {#each tabs as item}
    <button
      disabled={saving}
      aria-current={current === item.key ? 'page' : undefined}
      onclick={() => select(item.key)}
    >
      <item.icon size={17} />{item.name}
    </button>
  {/each}
  <span class="center"
    ><LockKeyhole size={15} /> {snapshot.synthetic ? 'Offline' : 'Komoot'} account {snapshot.account}</span
  >
</nav>
<div class="scroll settings" bind:this={scroller} onfocusin={revealFocus}>
  {#if current === 'library'}
    <div class="group"><h2>Browsing</h2></div>
    <div class="setting">
      <div>
        <h3>Opening view</h3>
        <p>{opening[draft.view]}</p>
      </div>
      <select aria-label="Opening view" bind:value={draft.view} disabled={saving}>
        <option value="list">List</option><option value="grid">Grid</option><option value="map">Map</option>
      </select>
    </div>
    <div class="setting">
      <div>
        <h3>Distance and elevation</h3>
        <p>
          {first
            ? (first.title || 'Untitled route') +
              ' · ' +
              distance(first.distance, draft.imperial) +
              ' · ' +
              altitude(first.ascent, draft.imperial) +
              ' ascent'
            : 'Example route · ' +
              distance(20, draft.imperial) +
              ' · ' +
              altitude(150, draft.imperial) +
              ' ascent'}
        </p>
      </div>
      <select aria-label="Distance and elevation" bind:value={draft.imperial} disabled={saving}>
        <option value={false}>Kilometers &amp; meters</option><option value={true}>Miles &amp; feet</option>
      </select>
    </div>
    <div class="setting">
      <div>
        <h3>Near home</h3>
        <p id="place-info" aria-live="polite" class:problem={!!resolved.error}>
          {#if resolved.error}{resolved.error}
          {:else if resolved.home}{matches}
            {matches === 1 ? 'route' : 'routes'} within {labelRadius(radius)} of {resolved.home.name} · Only on
            this device
          {:else}Optional · Choose a place or enter latitude, longitude. Stored locally.
          {/if}
        </p>
      </div>
      <div class="field-pair">
        <input
          aria-label="Near home"
          type="search"
          aria-describedby="place-info"
          aria-invalid={!!resolved.error}
          list="local-places"
          title="City or latitude, longitude"
          placeholder="City or coordinates"
          bind:value={place}
          disabled={saving}
          autocomplete="off"
          spellcheck="false"
        />
        <datalist id="local-places"
          >{#each places as town}<option value={town.label}></option>{/each}</datalist
        >
        <select aria-label="Home radius" bind:value={radius} disabled={saving || !place.trim()}>
          {#each [5, 10, 20, 30, 50] as r}<option value={r}>{labelRadius(r)}</option>{/each}
        </select>
      </div>
    </div>
    <div class="group">
      <h2>On this device</h2>
      <button class="link" onclick={onbackup}>Back up or restore…</button>
    </div>
    <div class="setting">
      <div>
        <h3>Library organization</h3>
        <p>Folders, tags, favorites and archived status stay in Routesmith.</p>
      </div>
      <button class="link" onclick={() => onpage('library')}>Open library</button>
    </div>
    <div class="setting">
      <div>
        <h3>Downloaded data</h3>
        <p>Cached GPX files, route details and map data for all accounts on this device.</p>
      </div>
      <div class="center">
        <span class="muted">{bytes(snapshot.bytes)}</span>
        <button class="link" disabled={!snapshot.bytes || saving} onclick={onclear}>Clear downloads…</button>
      </div>
    </div>
    <div class="setting">
      <div>
        <h3>Changes and recovery</h3>
        <p>Review verified changes and restore earlier titles, descriptions or stops.</p>
      </div>
      <button class="link" onclick={() => onpage('history')}>View history</button>
    </div>
  {:else if current === 'automation'}
    <div class="group">
      <h2>Automatic edits</h2>
      <button class="link" onclick={() => onpage('auto')}>Open Full Auto</button>
    </div>
    {#each edits as [field, name, detail]}
      <div class="setting">
        <div>
          <h3>{name}</h3>
          <p>{detail}</p>
        </div>
        {@render toggle(field, name)}
      </div>
    {/each}
    <div class="group">
      <h2>Unattended runs</h2>
      <button class="link" onclick={() => show('automation')}>How it works</button>
    </div>
    <div class="setting">
      <div>
        <h3>Daily sync</h3>
        <p>{scheduleLabel(registration)}</p>
        {#if dirty}<p>Save or revert these changes before enabling a schedule.</p>{/if}
      </div>
      <div class="field-pair">
        <input type="time" aria-label="Daily sync time" required bind:value={draft.time} disabled={saving} />
        <button class="link" onclick={() => show('schedule')}>Registration…</button>
        <button
          class="toggle"
          role="switch"
          aria-checked={enabled}
          aria-label="Daily sync"
          disabled={saving || (!enabled && (!registration?.available || dirty))}
          onclick={() => show('schedule')}>{enabled ? 'On' : 'Off'}<span></span></button
        >
      </div>
    </div>
    <div class="setting">
      <div>
        <h3>Run notifications</h3>
        <p>Show a summary when a run makes changes or needs attention.</p>
      </div>
      {@render toggle('notifications', 'Run notifications')}
    </div>
    <div class="setting">
      <div>
        <h3>Delete exact duplicates automatically</h3>
        <p>Separate permission needed for manual and scheduled Full Auto runs.</p>
      </div>
      <div class="center">
        <strong>{snapshot.policy.enabled ? 'On' : 'Off'}</strong>
        <button class="link" onclick={onpermission} disabled={!snapshot.policy.enabled && dirty}>
          {snapshot.policy.enabled ? 'Turn off deletion' : 'Review permission…'}
        </button>
      </div>
    </div>
  {:else}
    <ServiceSettings {onmap} {snapshot} {onsave} {onconnect} {ondisconnect} {onkey} {keyStatus} {onpage} />
  {/if}
</div>
<footer class="footer">
  <span class="note" role="status"
    ><CircleCheck size={17} />
    {#if stale && !saving}Settings changed in another window. Revert to load the latest settings.
    {:else if dirty}
      {!draft.time
        ? 'Enter a valid local time.'
        : resolved.error
          ? 'Choose or clear your home area before saving.'
          : 'Unsaved changes · Save or revert to update your preferences.'}
    {:else if saved}Preferences saved on this device.
    {:else if current === 'library'}Browsing preferences leave your Komoot routes unchanged.
    {:else if current === 'automation'}Saving these settings won’t start a run.
    {:else}You can update each service independently.{/if}
  </span>
  {#if current === 'connections'}
    <button class="primary" onclick={() => onpage('library')}><ArrowLeft size={17} />Back to library</button>
  {:else}
    <button class="link" disabled={!dirty || saving} onclick={reset}>Revert</button>
    <button
      class="primary"
      disabled={!dirty || stale || saving || !!resolved.error || !draft.time}
      onclick={save}>{saving ? 'Saving…' : 'Save changes'}</button
    >
  {/if}
</footer>

<dialog bind:this={dialog} aria-labelledby="setting-dialog-title">
  <span class="kicker">Settings / Account {snapshot.account}</span>
  {#if panel === 'discard'}
    <h2 id="setting-dialog-title">Discard unsaved changes?</h2>
    <p>
      Switching sections will discard this draft. Your saved settings and deletion permission will stay as
      they are.
    </p>
    <div class="actions">
      <button class="link" onclick={() => dialog.close()}>Keep editing</button>
      <button
        class="danger"
        onclick={() => {
          dialog.close()
          change(next)
        }}>Discard changes</button
      >
    </div>
  {:else if panel === 'schedule'}
    <h2 id="setting-dialog-title">Check daily sync</h2>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard access to the independently scrollable registration text.) -->
    <div class="binding" role="region" aria-label="Registration details" tabindex="0">
      <p>{registration?.message || 'No registration is available on this device.'}</p>
      <p>
        {snapshot.synthetic
          ? 'Offline sample schedule. No operating system job is installed.'
          : 'Signed-in user only. Missed runs do not catch up.'}
      </p>
      <h3>Device registration · {registration?.state || 'unavailable'}</h3>
      <p>
        Saved time {snapshot.preferences.time} local · {registration?.next
          ? 'Next ' + registration.next
          : 'No next run'}
      </p>
      {#if registration?.latest}<p>Last scheduled run · {registration.latest}</p>{/if}
      <h3>Approved services</h3>
      <p>
        {categories(snapshot.preferences)
          ? 'Edit ' + categories(snapshot.preferences) + ' on all active routes, including private rides.'
          : 'No automatic edits or paid analysis.'}
      </p>
      {#if !snapshot.synthetic && (snapshot.preferences.titles || snapshot.preferences.stops)}
        {#if snapshot.preferences.titles}
          <p>
            {snapshot.preferences.ai} · {snapshot.preferences.model}. Route facts and place names may reveal
            private rides. Charges may apply.
          </p>
        {/if}
        <p>{snapshot.preferences.overpass} · {snapshot.preferences.wikidata}</p>
        {#if snapshot.preferences.nextgis}<p>
            NextGIS may receive approximate route areas as a fallback.
          </p>{/if}
        {#if snapshot.preferences.titles && snapshot.preferences.geocoder}<p>
            {geocodingDisclosure(snapshot.preferences)}
          </p>{/if}
      {/if}
      <h3>Separate deletion permission</h3>
      <p>
        {snapshot.policy.enabled
          ? 'The next run can permanently remove older exact copies.'
          : 'Enabling or repairing the job never grants deletion.'}
      </p>
      {#if dirty}<p>Save or revert unsaved preferences before enabling a schedule.</p>{/if}
      {#if scheduleError}<p role="alert">{scheduleError}</p>{/if}
    </div>
    <div class="actions">
      <button class="link" disabled={saving} onclick={() => dialog.close()}>Close</button>
      <button class="link" disabled={saving} onclick={() => register()}>Check again</button>
      {#if enabled || registration?.state === 'suspended' || registration?.state === 'repair'}
        <button class="secondary" disabled={saving} onclick={() => register(false)}
          >Turn off daily sync</button
        >
      {/if}
      {#if !enabled && registration?.available}
        <button class="primary" disabled={saving || dirty} onclick={() => register(true)}>
          {registration.state === 'repair'
            ? 'Repair registration'
            : registration.state === 'suspended'
              ? 'Enable again'
              : 'Enable daily sync'}
        </button>
      {/if}
    </div>
  {:else}
    <h2 id="setting-dialog-title">How Full Auto works</h2>
    <p>
      Full Auto checks all active routes, including private rides. It skips archived routes and ignores
      Library filters and Review selections.
    </p>
    <p>
      It uses your saved edit categories. With all three off, the app checks for duplicates without paid
      editing requests. Automatic deletion always requires separate permission for this account.
    </p>
    <div class="actions"><button class="primary" onclick={() => dialog.close()}>Done</button></div>
  {/if}
</dialog>

<style>
  dialog[open] {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .binding {
    overflow: auto;
    min-height: 0;
    overflow-wrap: anywhere;
    scrollbar-width: thin;
  }
  dialog .actions {
    flex-shrink: 0;
  }
  dialog h3 {
    margin-top: 16px;
  }
  dialog .actions {
    flex-wrap: wrap;
  }
  .settings-nav {
    display: flex;
    align-items: stretch;
    gap: 36px;
    margin-inline: var(--pad);
    min-height: 72px;
    flex-shrink: 0;
    box-shadow: inset 0 -1px var(--rule);
    color: var(--slate);
  }
  .settings-nav button {
    font-size: 1rem;
    font-weight: 680;
    line-height: 1.2;
    padding-inline: 4px;
  }
  .settings-nav button[aria-current] {
    color: var(--pine);
    box-shadow: inset 0 -3px var(--pine);
  }
  .settings-nav span {
    margin-left: auto;
    font-size: 0.8125rem;
    font-weight: 550;
    overflow-wrap: anywhere;
  }
  .settings :global(.group),
  .settings :global(.setting) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding-block: 12px;
  }
  .settings :global(.group) {
    min-height: 68px;
    padding-block: 18px 10px;
  }
  .settings :global(.setting) {
    min-height: 80px;
    border-top: 1px solid var(--rule);
  }
  .settings :global(.setting > div:first-child) {
    min-width: 0;
  }
  .settings :global(.setting h3) {
    font-size: 0.96875rem;
    font-weight: 710;
    letter-spacing: -0.012em;
  }
  .settings :global(.setting p) {
    margin-top: 5px;
    line-height: 1.45;
  }
  .settings :global(.setting > button),
  .settings :global(.setting > .center) {
    flex-shrink: 0;
  }
  .settings :global(.setting > .center) {
    font-weight: 550;
  }
  .settings :global(.setting > .center strong) {
    font-weight: 600;
  }
  .setting > select {
    width: max(212px, 11rem);
    flex-shrink: 0;
  }
  .field-pair {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 100%;
  }
  .field-pair input[type='search'] {
    width: 272px;
  }
  .field-pair input[type='time'] {
    width: 155px;
  }
  .field-pair select {
    width: max(106px, 5.75rem);
  }
  .setting :is(input, select) {
    font-weight: 550;
  }
  .problem {
    color: #a62235;
  }
  .toggle {
    font-weight: 550;
    gap: 12px;
    min-height: 44px;
  }
  .toggle span {
    width: 44px;
    height: 26px;
    border-radius: 20px;
    background: var(--slate);
    padding: 3px;
    display: block;
  }
  .toggle span:before {
    display: block;
    content: '';
    border-radius: 50%;
    background: white;
    width: 20px;
    height: 20px;
  }
  .toggle[aria-checked='true'] span {
    background: var(--pine);
  }
  .toggle[aria-checked='true'] span:before {
    transform: translateX(18px);
  }
  .footer .primary {
    min-width: 171px;
  }
  .footer .link {
    min-width: 94px;
  }
  dialog {
    width: min(560px, calc(100vw - 48px));
    border: 0;
    border-radius: 16px;
    padding: 32px;
    margin: auto;
    background: var(--paper);
    color: var(--ink);
    max-height: calc(100vh - 48px);
  }
  dialog::backdrop {
    background: #012c26a3;
  }
  dialog h2 {
    margin-top: 12px;
    font-size: 1.75rem;
  }
  dialog p {
    margin-top: 12px;
    font-size: 0.9375rem;
  }
  dialog .kicker {
    color: var(--slate);
  }
  dialog .actions {
    margin-top: 24px;
    display: flex;
    gap: 10px;
    justify-content: flex-end;
    flex-wrap: wrap;
  }
  @media (max-width: 54rem) {
    .settings-nav {
      flex-wrap: wrap;
      gap: 0 12px;
    }
    .settings-nav button {
      min-height: 48px;
    }
    .settings-nav span {
      margin-left: 4px;
      padding-block: 8px;
    }
    .settings :global(.setting),
    .settings :global(.group) {
      flex-wrap: wrap;
      gap: 6px 12px;
    }
    .settings :global(.setting > .center),
    .field-pair {
      flex-wrap: wrap;
      max-width: 100%;
    }
    .field-pair input[type='search'] {
      width: min(270px, 100%);
    }
    .settings :global(.setting > .link) {
      padding-inline: 0;
    }
  }
</style>
