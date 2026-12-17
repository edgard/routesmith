<script lang="ts">
  import { revealFocus } from './focus'
  import { tick } from 'svelte'
  import {
    ArrowLeft,
    ArrowRight,
    Check,
    ChevronLeft,
    CircleCheck,
    Copy,
    List,
    LockKeyhole,
    MapPin,
    Mountain,
    X,
  } from '@lucide/svelte'
  import { altitude, distance, measure } from './geo'
  import { draftKey, eligible, toggle, type Draft } from './review'
  import type { Pair, Route, Suggestion, Entry } from './types'
  import type { Plan } from './bridge'
  import MapPanel from './MapPanel.svelte'
  import Modal from './Modal.svelte'
  import Track from './Track.svelte'

  let {
    routes,
    suggestions,
    start,
    active = $bindable(null),
    drafts = $bindable({}),
    account,
    imperial,
    pairs,
    names = {},
    onback,
    onpair,
    onapply,
    writable,
    synthetic,
    interrupted,
    runs,
    onhistory,
  }: {
    routes: Route[]
    suggestions: Record<string, Suggestion>
    start: string | null
    active?: string | null
    drafts?: Record<string, Draft>
    account: string
    imperial: boolean
    pairs: Pair[]
    names?: Record<string, string>
    onback: () => void
    onpair: (pair: Pair) => void
    onapply: (plan: Plan) => void
    writable: boolean
    synthetic: boolean
    interrupted?: string
    runs: Entry[]
    onhistory: (id: string) => void
  } = $props()

  let comparing = $state(false)
  let choice = $state('')
  let picking = $state(false)
  let picker = $state<HTMLDialogElement>()
  let scroll = $state<HTMLDivElement>()
  const queue = $derived(routes.filter((r) => !r.archived))
  const position = $derived(
    Math.max(
      0,
      queue.findIndex((r) => r.id === (active ?? start)),
    ),
  )
  const route = $derived(queue[position])
  const proposal = $derived(route && suggestions[route.id])
  const available = $derived(route ? eligible(route, proposal) : [])
  const waypoint = $derived(available.includes('stop') && proposal.waypoint)
  // The host supplies the exact recorded point. Preview it separately from the saved stop count.
  const preview = $derived(
    waypoint
      ? { ...route, stops: [{ ...waypoint, name: 'Suggested · ' + waypoint.name }, ...route.stops] }
      : route,
  )
  const offset = $derived(
    waypoint
      ? measure(route).samples.find(({ point }) => point.lat === waypoint.lat && point.lon === waypoint.lon)
          ?.km
      : undefined,
  )
  const key = $derived(route ? draftKey(account, route, proposal) : '')
  const draft = $derived(drafts[key] ?? { selected: available, title: proposal?.title ?? null })
  const titles = $derived(
    available.includes('title')
      ? [proposal.title, proposal.alternate].filter(
          (title): title is string => !!title && title !== route.title,
        )
      : [],
  )
  const last = $derived(runs.find((r) => r.changes?.some((c) => c.id === route?.id)))
  const routePairs = $derived(
    pairs.filter(
      (pair) =>
        !pair.copy.archived &&
        !pair.keeper.archived &&
        (pair.keeper.id === route?.id || pair.copy.id === route?.id),
    ),
  )
  const facts = $derived(
    route
      ? [
          route.visibility,
          route.folder && names[route.folder],
          ...route.tags.map((id) => names[id]),
          route.favorite && 'Favorite',
          route.place,
          'Account ' + account,
        ]
          .filter(Boolean)
          .join(' · ')
      : '',
  )
  const labels = { title: 'Title', description: 'Description', stop: 'Stop' }
  const name = (r: Route) => r.title || 'Untitled route'
  const length = $derived(route && distance(route.distance, imperial).split(' '))
  const gain = $derived(route && altitude(route.ascent, imperial).split(' '))
  const number = (n: number) => String(n).padStart(2, '0')

  function show(index: number) {
    if (!queue[index]) return
    active = queue[index].id
    if (scroll) scroll.scrollTop = 0
    if (picker?.open) picker.close()
  }
  async function openPicker() {
    picking = true
    await tick()
    picker?.showModal()
    picker?.querySelector<HTMLButtonElement>('[aria-current=true]')?.focus()
  }
  function navigate(event: KeyboardEvent, index: number) {
    const target =
      event.key === 'Home'
        ? 0
        : event.key === 'End'
          ? queue.length - 1
          : event.key === 'ArrowDown'
            ? index + 1
            : event.key === 'ArrowUp'
              ? index - 1
              : null
    if (target === null) return
    event.preventDefault()
    picker?.querySelectorAll<HTMLButtonElement>('.option')[target]?.focus()
  }
  function apply(titleOnly = false) {
    if (!writable) return
    const selected = titleOnly ? (['title'] as const) : draft.selected
    if (!selected.length) return
    const alternate =
      (titleOnly ? choice : draft.title) === proposal.alternate &&
      !!proposal.alternate &&
      selected.some((s) => s === 'title')
    comparing = false
    onapply({
      type: 'apply',
      id: route.id,
      fields: selected.map((field) => (field === 'stop' ? 'stops' : field)),
      alternate,
    })
  }
  function chooseTitle() {
    const selected = draft.selected.includes('title') ? draft : toggle(draft, 'title')
    drafts[key] = { ...selected, title: choice }
    comparing = false
  }
</script>

{#if route}
  <MapPanel routes={[preview]} {imperial} profile>
    {#snippet controls()}
      <button class="command" onclick={onback}><ArrowLeft size={16} />Back</button>
      <button class="command queue" aria-haspopup="dialog" onclick={openPicker}>
        <List size={16} />Full queue · {position + 1} of {queue.length}
      </button>
    {/snippet}
  </MapPanel>

  <div class="scroll" bind:this={scroll} onfocusin={revealFocus}>
    <header>
      <div class="grow">
        <h1 aria-live="polite">{name(route)}</h1>
        <p>
          {route.sport} · {#if route.visibility.toLowerCase() === 'private'}<LockKeyhole size={13} />
          {/if}{facts}
        </p>
      </div>
      <dl>
        <div>
          <dt>Distance</dt>
          <dd>{length[0]} <small>{length[1]}</small></dd>
        </div>
        <div>
          <dt>Ascent</dt>
          <dd>{gain[0]} <small>{gain[1]}</small></dd>
        </div>
        <div>
          <dt>Stops</dt>
          <dd title={route.stops.map((s) => s.name).join(', ')}>{route.stops.length}</dd>
        </div>
      </dl>
    </header>

    {#if proposal?.protection}
      <section>
        <h2><LockKeyhole size={17} /> Protected title</h2>
        <p>{proposal.protection}</p>
        {#if proposal.reason && proposal.reason !== proposal.protection}<p>{proposal.reason}</p>{/if}
      </section>
    {/if}
    {#if available.length}
      <div class="heading">
        <h2>Suggested edits</h2>
        <span class="muted" role="status"
          >{draft.selected.length} of {available.length} selected · This route only</span
        >
        {#if titles.length > 1}
          <button
            class="link"
            onclick={() => {
              choice = draft.title ?? titles[0]
              comparing = true
            }}>Compare titles</button
          >
        {/if}
      </div>
      {#if proposal.reason && !proposal.protection && !available.includes('title')}
        <p>{proposal.reason}</p>
      {/if}
      {#each available as field (field)}
        {@const checked = draft.selected.includes(field)}
        <label class="edit">
          <input
            type="checkbox"
            aria-label={labels[field]}
            aria-describedby={'review-' + field}
            {checked}
            onchange={() => (drafts[key] = toggle(draft, field))}
          />
          <span class="check"
            >{#if checked}<Check size={16} />{/if}</span
          >
          <strong>{labels[field]}</strong>
          <span id={'review-' + field}>
            {#if field === 'title'}
              <s>{name(route)}</s> <ArrowRight size={15} /> <b>{draft.title}</b>
            {:else if field === 'description'}
              <span class="muted">{route.description || 'Empty'}</span>
              <ArrowRight size={15} />
              {proposal.description}
            {:else}
              <MapPin size={16} /> Add <b>{proposal.stop}</b>{offset !== undefined
                ? ' at ' + distance(offset, imperial)
                : ''}
            {/if}
            <small>
              {#if field === 'description'}
                Based on the recorded distance, ascent and route details.
              {:else if field === 'stop'}
                {offset !== undefined
                  ? 'The proposed stop is marked on the track.'
                  : 'Stop location unavailable.'} Existing stops stay in place.
              {:else}
                {proposal.reason}
              {/if}
            </small>
          </span>
        </label>
      {/each}
    {:else if !proposal?.protection && !routePairs.length}
      <section>
        <h2>No proposed changes</h2>
        <p>No edits are available for this route.</p>
      </section>
    {/if}
    {#if interrupted}<button class="link" onclick={() => interrupted && onhistory(interrupted)}
        >Review recovery in History</button
      >{/if}
    {#if last}
      <section>
        <h2>Last recorded changes</h2>
        {#each last.changes.filter((change) => change.id === route.id) as change}
          <p>{change.field} · {change.status === 'applied' ? 'Verified' : change.status}</p>
        {/each}
        <button class="link" onclick={() => last && onhistory(last.id)}>View history</button>
      </section>
    {/if}
    {#if routePairs.length}
      <section>
        <h2><Copy size={18} /> Exact duplicate</h2>
        <p>Compare the original and the older copy before deciding what to keep.</p>
        {#each routePairs as pair (pair.copy.id)}
          <button class="secondary" onclick={() => onpair(pair)}>
            Compare copies{routePairs.length > 1
              ? ' · ' + name(pair.copy) + ' · ID ' + pair.copy.id
              : ''}<ArrowRight size={16} />
          </button>
        {/each}
      </section>
    {/if}
  </div>
  <footer class="footer">
    <span class="note"
      ><CircleCheck size={17} />{interrupted
        ? 'Verify the interrupted operation in History before making changes.'
        : writable
          ? synthetic
            ? 'Offline sample · Next route keeps your choices without saving.'
            : 'Apply to save to Komoot. Next route keeps your choices without saving.'
          : 'Wait for other work to finish or refresh the library before applying edits.'}</span
    >
    {#if position > 0}
      <button
        class="link"
        aria-label="Previous route"
        title="Previous route"
        onclick={() => show(position - 1)}><ChevronLeft size={19} /></button
      >
    {/if}
    {#if position + 1 < queue.length}
      <button class="link" data-next onclick={() => show(position + 1)}>Next route</button>
    {:else}
      <button class="link" data-next onclick={onback}>Finish</button>
    {/if}
    {#if available.length}
      <button
        class="link"
        onclick={() => {
          drafts[key] = { ...draft, selected: [] }
          if (position + 1 < queue.length) show(position + 1)
        }}>Keep current</button
      >
      <button class="primary" disabled={!writable || !draft.selected.length} onclick={() => apply()}
        >Apply {draft.selected.length} {draft.selected.length === 1 ? 'edit' : 'edits'}</button
      >
    {/if}
  </footer>

  <dialog bind:this={picker} aria-label="Full queue" onclose={() => (picking = false)}>
    <div class="picker-head kicker">
      Full queue / {position + 1} of {queue.length} · Account {account}
      <button aria-label="Close queue" onclick={() => picker?.close()}><X size={17} /></button>
    </div>
    {#if picking}
      <div class="options" onfocusin={revealFocus}>
        {#each queue as item, i (item.id)}
          <button
            class="option"
            aria-current={position === i ? 'true' : undefined}
            onclick={() => show(i)}
            onkeydown={(e) => navigate(e, i)}
          >
            <span class="trace"><Track route={item} selected={i === position} /></span>
            <span class="grow"
              ><b>{name(item)}</b>
              <small
                >{distance(item.distance, imperial)} · <Mountain size={14} />
                {altitude(item.ascent, imperial)}</small
              >
            </span>
            <span class="number">{position === i ? 'Here · ' : ''}{number(i + 1)}</span>
          </button>
        {/each}
      </div>
    {/if}
  </dialog>

  {#if comparing && titles.length > 1}
    <Modal
      title="Which name fits?"
      eyebrow={'Account ' + account + ' / Title'}
      description={'Choose a title for “' + name(route) + '” in this draft. Other selections stay unchanged.'}
      close={() => (comparing = false)}
    >
      {#each titles as title}
        <label class="title">
          <input name="proposal" type="radio" value={title} bind:group={choice} />
          <span><b>{title}</b></span>
        </label>
      {/each}
      <p>{proposal.reason}</p>
      {#snippet actions()}
        <button class="link" onclick={() => (comparing = false)}>Cancel</button>
        <button class="secondary" onclick={chooseTitle}>Use this title</button>
        <button class="primary" disabled={!writable} onclick={() => apply(true)}>Apply title only</button>
      {/snippet}
    </Modal>
  {/if}
{:else}
  <div class="scroll">
    <header><h1>Review complete</h1></header>
    <p>No routes remain in the queue for account {account}.</p>
  </div>
  <footer class="footer"><button class="primary" onclick={onback}>Back to Library</button></footer>
{/if}

<style>
  header,
  .heading,
  dl,
  .picker-head,
  .title,
  h2 {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  header {
    border-top: 1px solid var(--rule);
    padding: 22px 0 8px;
    margin-top: 6px;
  }
  .grow {
    min-width: 0;
  }
  header p {
    margin-top: 5px;
    font-weight: 500;
  }
  header :global(svg) {
    margin-right: 5px;
  }
  header :global(svg),
  .edit :global(svg),
  .option :global(svg) {
    vertical-align: -2px;
  }
  dl {
    gap: 38px;
    flex-shrink: 0;
  }
  dt {
    font-size: 0.8125rem;
    font-weight: 550;
    color: var(--slate);
  }
  dd {
    font-size: 1.75rem;
    font-weight: 770;
    letter-spacing: -0.05em;
    line-height: 1.25;
  }
  dd small {
    font-size: 0.9375rem;
    font-weight: 550;
    letter-spacing: 0;
  }
  section button {
    scroll-margin-block: 12px;
  }
  section {
    margin-top: 12px;
    padding: 20px 0;
    border-top: 1px solid var(--rule);
    display: grid;
    justify-items: start;
    gap: 8px;
  }
  h2 {
    gap: 8px;
  }
  .heading {
    min-height: 48px;
    flex-wrap: wrap;
  }
  .heading button {
    margin-left: auto;
  }
  .edit,
  .title {
    border-top: 1px solid var(--rule);
    min-height: 60px;
    font-size: 0.9375rem;
    cursor: pointer;
    overflow-wrap: anywhere;
  }
  .edit {
    display: grid;
    grid-template-columns: 22px 7.1875rem minmax(0, 1fr);
    align-items: center;
    gap: 16px;
    position: relative;
    padding: 8px 0;
  }
  .edit input {
    scroll-margin-block: 4rem;
    position: absolute;
    width: 22px;
    height: 22px;
    opacity: 0;
  }
  .edit .check {
    display: grid;
    place-items: center;
    border: 1px solid #99bcb3;
    width: 22px;
    height: 22px;
    border-radius: 7px;
  }
  .edit input:checked + .check {
    background: var(--pine);
    color: white;
    border-color: var(--pine);
  }
  .edit input:focus-visible + .check {
    outline: 2px solid var(--moss);
    outline-offset: 3px;
  }
  .edit input:hover + .check {
    border-color: var(--pine);
  }
  .edit :global(.lucide-arrow-right) {
    margin-inline: 8px;
  }
  .edit s {
    color: var(--slate);
  }
  .edit b,
  .title b {
    font-weight: 620;
  }
  .edit small {
    display: block;
    color: var(--slate);
    font-size: 0.75rem;
    font-weight: 500;
  }
  .title {
    padding: 16px 0;
  }
  .footer .note :global(svg) {
    flex: none;
  }
  .footer button {
    flex: none;
  }
  .footer .primary {
    min-width: 168px;
  }
  dialog {
    width: min(480px, 95vw);
    max-height: calc(100dvh - 48px);
    background: var(--pine);
    margin: auto;
    color: white;
    padding: 24px;
    border: 0;
    border-radius: 16px;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  dialog::backdrop {
    background: #012c26a3;
  }
  dialog button:focus-visible {
    outline-color: var(--accent);
    outline-offset: -3px;
  }
  .picker-head {
    color: var(--mist);
    padding: 0 12px 12px;
    min-height: 52px;
    justify-content: space-between;
  }
  .picker-head button {
    width: 36px;
    height: 36px;
    color: white;
  }
  .options {
    overflow: auto;
    scrollbar-width: thin;
  }
  .option {
    width: 100%;
    border-radius: 14px;
    min-height: 76px;
    padding: 10px 14px;
    text-align: left;
    gap: 18px;
  }
  .option[aria-current] {
    background: #105046;
  }
  .option b {
    display: block;
    font-size: 0.9375rem;
    font-weight: 630;
    overflow-wrap: anywhere;
  }
  .option small {
    display: block;
    color: var(--mist);
    font-size: 0.8125rem;
    font-weight: 500;
    margin-top: 4px;
  }
  .trace {
    width: 46px;
    height: 34px;
  }
  .option:not([aria-current]) .trace :global(path) {
    stroke: var(--mist);
  }
  .number {
    font: 500 0.75rem var(--mono);
    color: var(--mist);
    text-transform: uppercase;
    white-space: nowrap;
  }
  .option[aria-current] .number {
    color: var(--accent);
  }
  button.queue {
    background: var(--pine);
    color: white;
    border-color: transparent;
  }
  button.queue:hover {
    background: var(--moss);
  }
  footer.footer {
    min-height: 84px;
  }
  @media (max-width: 1439px), (max-height: 850px) {
    header {
      margin-top: 0;
      min-height: 88px;
      padding: 8px 0;
    }
    .heading {
      min-height: 36px;
    }
    .heading .link {
      min-height: 36px;
    }
    .edit {
      min-height: 44px;
      padding-block: 2px;
      line-height: 1.28;
    }
  }
  @media (max-width: 70rem) {
    dl {
      gap: 18px;
    }
    .footer {
      gap: 4px;
    }
    .heading {
      gap: 8px;
    }
    .edit {
      grid-template-columns: 22px 6.125rem minmax(0, 1fr);
      gap: 10px;
    }
  }
  @media (max-width: 52rem) {
    header {
      flex-wrap: wrap;
    }
    dl {
      width: 100%;
    }
    .edit {
      grid-template-columns: 22px minmax(0, 1fr);
    }
    .edit > span:last-child {
      grid-column: 2;
    }
    .footer {
      flex-wrap: wrap;
      padding: 6px 0;
    }
    .footer .note {
      flex-basis: 100%;
    }
  }
</style>
