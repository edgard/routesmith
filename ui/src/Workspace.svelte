<script lang="ts">
  import {
    Menu,
    ArrowRight,
    CircleCheck,
    Archive,
    Folder,
    Tag,
    Download,
    X,
    Undo2,
    TriangleAlert,
    RefreshCw,
    MapPin,
    Plus,
    Pencil,
    Trash2,
    ArrowLeft,
  } from '@lucide/svelte'
  import { onMount, tick, untrack } from 'svelte'
  import { call } from './bridge'
  import Cover from './Cover.svelte'
  import Navigation from './Navigation.svelte'
  import Modal from './Modal.svelte'
  import { mapSettings } from './mapsettings.svelte'
  import Operation from './Operation.svelte'
  import { geocodingDisclosure, categories, quantity, type Activity } from './maintenance'
  import { eligible, draftKey, remainingDraft } from './review'
  import LibraryBar from './LibraryBar.svelte'
  import RefreshNotice from './RefreshNotice.svelte'
  import Filters from './Filters.svelte'
  import Results from './Results.svelte'
  import Review from './Review.svelte'
  import AutoView from './AutoView.svelte'
  import Duplicates from './Duplicates.svelte'
  import PairSummary from './PairSummary.svelte'
  import MapView from './MapView.svelte'
  import MapPanel from './MapPanel.svelte'
  import History from './History.svelte'
  import Settings from './Settings.svelte'
  import { project, blank, metric, height, intersect, type RefreshIssue } from './library'
  import { distance, altitude, hasTrack, type Area } from './geo'
  import type {
    Snapshot,
    Progress,
    Preview,
    Tab,
    Page,
    View,
    Pair,
    Route,
    Collection,
    Query,
    Entry,
  } from './types'
  import type { Scoped, Edit, Plan, Work } from './bridge'
  import type { Draft } from './review'

  let {
    snapshot,
    nativeCounts,
    request,
    execute,
    mutate,
    load,
    refresh,
    login,
    revoke,
    busy,
    progress,
    attached,
    backgroundResult = $bindable(null),
    issue,
    error = $bindable(),
  }: {
    snapshot: Snapshot
    nativeCounts: boolean
    execute: (a: Work) => Promise<Entry>
    request: <T>(a: Scoped) => Promise<T>
    mutate: (a: Scoped) => Promise<boolean>
    load: () => Promise<void>
    refresh: () => Promise<boolean>
    login: (email: string, password: string) => Promise<boolean>
    revoke: () => Promise<void>
    busy: boolean
    progress: Progress | null
    attached: string | null
    backgroundResult: string | null
    issue: RefreshIssue | null
    error: string
  } = $props()
  $effect(() => {
    mapSettings.source = snapshot.preferences.map_path
      ? {
          scope: { account: snapshot.account, version: snapshot.version },
          path: snapshot.preferences.map_path,
        }
      : null
    return () => {
      mapSettings.source = null
    }
  })
  const suggestions = $derived(snapshot.suggestions ?? {})
  let stoppingJob = $state<string | null>(null)
  async function stopAttached() {
    if (!attached || stoppingJob === attached) return
    stoppingJob = attached
    try {
      await call({ type: 'stop', account: snapshot.account, job: attached })
    } catch (e) {
      stoppingJob = null
      report(e)
    }
  }
  let activity = $state<Activity | null>(null),
    result = $state<Entry | null>(null),
    failure = $state(''),
    runId = $state<string | null>(null)
  let nextId = $state<string | null>(null),
    detailApply = $state(false),
    needKey = $state(false)
  // A background reload can change route scope, service destinations or
  // deletion permission while the user is reading an approval dialog.
  let reviewedVersion = $state('')
  const approvalChanged = $derived(reviewedVersion !== snapshot.version)
  const pending = $derived(
    snapshot.history.find((item) => item.status === 'paused' || item.status === 'unresolved'),
  )
  const writable = $derived(!busy && !issue)
  const canEdit = $derived(writable && !pending)
  const lib = $derived(project(snapshot, suggestions)),
    prefs = $derived(snapshot.preferences),
    imperial = $derived(prefs.imperial)
  const queue = $derived.by(() => {
    const copies = new Set(lib.pairs.map((p) => p.copy.id))
    return lib.active.filter((r) => suggestions[r.id] || copies.has(r.id))
  })
  let reviewStart = $state<string | null>(null)
  let reviewDrafts = $state<Record<string, Draft>>({})
  let page = $state<Page>('library'),
    tab = $state<Tab>('library'),
    view = $state<View>(untrack(() => snapshot.preferences.view))
  let query = $state<Query>(blank()),
    sort = $state(0),
    selected = $state<string[]>([]),
    offset = $state(0)
  let reference = $state<string | null>(null)
  type Match = { keeper: string; copy: string }
  let quick = $state<Match | null>(null)
  let selectedPair = $state<Match | null>(null)
  let removed = $state<Match | null>(null)
  const kept = $derived(removed && lib.active.find((r) => r.id === removed?.keeper))
  let previous = $state<Page>('library'),
    reviewOrigin = $state<Page>('library')
  let priorView = $state<'list' | 'grid'>('list'),
    pendingFocus = $state<string | null>(null)
  // Map is temporarily unmounted for Review, inspection and pair comparison.
  // Keep the accepted area and visibility separate from the bulk selection.
  let hiddenTracks = $state(new Set<string>())
  let mapArea = $state<Area | null>(null)
  let mapOffset = $state(0)
  const matches = $derived(lib.search(query, sort)),
    archived = $derived(lib.archived.has(query.base))
  const sports = $derived([...new Set(lib.routes.map((r) => r.sport))].filter(Boolean).sort())
  const total = $derived(matches.reduce((a, r) => a + r.distance, 0)),
    climb = $derived(matches.reduce((a, r) => a + r.ascent, 0))
  const totalText = $derived(
    matches.length +
      (matches.length === 1 ? ' route' : ' routes') +
      '  ·  ' +
      metric(total, imperial) +
      (imperial ? ' mi' : ' km') +
      '  ·  ' +
      height(climb, imperial) +
      (imperial ? ' ft' : ' m') +
      ' ascent',
  )
  const privateCount = $derived(lib.active.filter((r) => r.visibility.toLowerCase() === 'private').length)
  const autoSummary = $derived(
    lib.active.length +
      ' active routes  ·  ' +
      privateCount +
      ' private  ·  ' +
      (lib.routes.length - lib.active.length) +
      ' archived routes skipped',
  )
  const refreshed = $derived(snapshot.inventory.refreshed)
  const missingTracks = $derived(matches.reduce((n, route) => (hasTrack(route) ? n : n + 1), 0))
  const freshness = $derived(
    refreshed
      ? 'Refreshed ' +
          new Date(refreshed).toLocaleString(undefined, {
            month: 'short',
            day: 'numeric',
            hour: '2-digit',
            minute: '2-digit',
          })
      : 'Refresh to load route data',
  )
  const status = $derived(
    busy
      ? progress && !progress.finished && progress.total
        ? 'Checking ' + progress.completed + ' of ' + progress.total + ' routes…'
        : 'Working…'
      : issue && !refreshed
        ? 'No complete library'
        : freshness,
  )
  const isMap = $derived(page === 'library' && view === 'map')
  let small = $state(false),
    drawer = $state<HTMLDialogElement>()
  let token: string | undefined
  let dirty = $state(false),
    notice = $state(''),
    working = $state(false)
  let timer: ReturnType<typeof setTimeout>
  type Popup =
    | 'none'
    | 'info'
    | 'analyze'
    | 'fullauto'
    | 'organize'
    | 'collection'
    | 'bulk'
    | 'details'
    | 'decision'
    | 'backup'
    | 'switch'
  let popup = $state<Popup>('none'),
    heading = $state(''),
    body = $state(''),
    action = $state(''),
    danger = $state(false),
    removal = $state(false)
  let decision: () => Promise<void> = async () => {}
  let editId = $state(''),
    name = $state(''),
    kind = $state<Collection['kind']>('folder'),
    criteria = $state<Query>(blank())
  let bulk = $state<'move' | 'tag'>('move'),
    target = $state(''),
    adding = $state(true)
  let verifiedDetails = $state(false)
  let focusId = $state(''),
    email = $state(''),
    password = $state('')
  const focus = $derived(lib.routes.find((r) => r.id === focusId)),
    focusPairs = $derived(lib.pairs.filter((p) => p.keeper.id === focusId || p.copy.id === focusId))
  const accountLabel = $derived(
    (snapshot.synthetic ? 'Offline sample' : 'Komoot') + '   /   Account ' + snapshot.account,
  )
  const missingHome = $derived(!prefs.home && (query.near || query.base === 'near'))
  const filtered = $derived(
    !!(query.search || query.status || query.near || query.distance || query.ascent || query.sport),
  )
  $effect(() => {
    if (page !== 'duplicates') {
      removed = null
      selectedPair = null
    }
    if (!lib.buckets.has(query.base)) {
      query = blank()
      selected = []
      reference = null
    }
    const keep = intersect(selected, matches)
    if (keep.length !== selected.length) selected = keep
  })
  // WebKitGTK exposes the status but Orca needs a native announcement.
  // Debounce the two counts together so filtering can settle the selection.
  let countsFailed = $state(false)
  const nativeResults = $derived(nativeCounts && !countsFailed && view !== 'map')
  const matchingCount = $derived(matches.length)
  const selectedCount = $derived(selected.length)
  let lastCounts: { matching: number; selected: number } | undefined
  function countsActive() {
    return !document.hidden && document.hasFocus() && !document.querySelector('dialog[open]')
  }
  $effect(() => {
    if (!nativeResults || page !== 'library' || !refreshed || popup !== 'none' || activity || quick) {
      lastCounts = undefined
      return
    }
    const counts = { matching: matchingCount, selected: selectedCount }
    if (!lastCounts || !countsActive()) {
      lastCounts = counts
      return
    }
    if (counts.matching === lastCounts.matching && counts.selected === lastCounts.selected) return
    const timeout = setTimeout(() => {
      lastCounts = counts
      if (!countsActive()) return
      void call({ type: 'announceCounts', ...counts }).catch(() => {
        countsFailed = true
      })
    }, 400)
    return () => clearTimeout(timeout)
  })
  $effect(() => {
    void query.base
    void query.search
    void query.sport
    void query.ascent
    void query.distance
    void query.status
    void query.near
    void sort
    offset = 0
    mapOffset = 0
    mapArea = null
    hiddenTracks = new Set()
  })
  let areaRoutes: Route[] | null = null
  $effect(() => {
    // An area is relative to the projected track extents. A new inventory or
    // changed smart-folder membership can move that origin underneath it.
    const previous = areaRoutes
    areaRoutes = mapArea ? matches : null
    if (
      mapArea &&
      previous &&
      (previous.length !== matches.length ||
        previous.some((r, i) => r.id !== matches[i].id || r.revision !== matches[i].revision))
    ) {
      mapArea = null
      hiddenTracks = new Set()
    }
  })
  onMount(() => {
    const m = window.matchMedia('(max-width:1199px)')
    const update = () => {
      small = m.matches
      if (!small) drawer?.close()
    }
    update()
    m.addEventListener('change', update)
    return () => {
      clearTimeout(timer)
      m.removeEventListener('change', update)
    }
  })
  function notify(s: string) {
    notice = s
    clearTimeout(timer)
    timer = setTimeout(() => (notice = ''), 4200)
  }
  function close() {
    if (token) {
      void call({ type: 'cancel', token }).catch(report)
      token = undefined
    }
    popup = 'none'
    error = ''
    password = ''
  }
  function report(msg: unknown) {
    error = typeof msg === 'string' ? msg : 'The operation could not be completed.'
  }
  async function attempt<T>(fn: () => Promise<T>): Promise<T | undefined> {
    if (working) return
    working = true
    error = ''
    try {
      return await fn()
    } catch (e) {
      report(e)
    } finally {
      working = false
    }
  }
  function ask(
    title: string,
    desc: string,
    label: string,
    callback: () => Promise<void>,
    destructive = false,
    manualRemoval = false,
  ) {
    heading = title
    body = desc
    action = label
    decision = callback
    danger = destructive
    removal = manualRemoval
    popup = 'decision'
  }
  function info(title: string, description: string) {
    heading = title
    body = description
    popup = 'info'
  }
  function leave(fn: () => void) {
    drawer?.close()
    if (dirty)
      ask(
        'Discard unsaved changes?',
        'The saved preferences will stay in effect.',
        'Discard changes',
        async () => {
          dirty = false
          close()
          fn()
        },
        true,
      )
    else {
      close()
      fn()
    }
  }
  function go(p: Page, t: Tab = 'library') {
    if (p === 'settings' && page === 'settings') {
      drawer?.close()
      return
    }
    leave(() => {
      if (p === 'duplicates' && page !== 'duplicates')
        previous = page === 'review' && reviewOrigin === 'duplicates' ? 'library' : page
      page = p
      tab = t
    })
  }
  function choose(id: string) {
    leave(() => {
      page = 'library'
      query = blank(id)
      sort = 0
      selected = []
      offset = 0
      reference = null
    })
  }
  function compare(p: Pair) {
    quick = { keeper: p.keeper.id, copy: p.copy.id }
  }
  function openMatches() {
    if (lib.pairs.length === 1) compare(lib.pairs[0])
    else go('duplicates')
  }
  function fullComparison(p: Pair) {
    selectedPair = { keeper: p.keeper.id, copy: p.copy.id }
    quick = null
    go('duplicates')
  }
  function details(r: Route, verified = false) {
    verifiedDetails = verified
    if (verified)
      void tick().then(() => document.querySelector<HTMLButtonElement>('dialog[open] [data-done]')?.focus())
    focusId = r.id
    popup = 'details'
  }
  function inspect(r: Route) {
    focusId = r.id
    reviewOrigin = page
    go('inspect')
  }
  function review(r?: Route) {
    if (!r && !Object.keys(suggestions).length && lib.pairs[0]) {
      compare(lib.pairs[0])
      return
    }
    reviewStart = r?.id ?? null
    reviewOrigin = page === 'duplicates' && previous === 'review' ? 'library' : page
    go('review')
  }
  function history(id: string | null) {
    activity = null
    runId = id
    go('history')
  }
  async function begin(kind: Activity, action: Work) {
    if (busy || activity) return
    if ((kind === 'auto' || kind === 'analyze') && approvalChanged) return
    close()
    activity = kind
    result = null
    failure = ''
    try {
      result = await execute(action)
      if (kind === 'analyze') reviewDrafts = {}
      if (kind === 'apply' && !queue.some((r) => r.id === reviewStart) && nextId) reviewStart = nextId
    } catch (e) {
      failure = typeof e === 'string' ? e : 'Unable to verify the result. Check History.'
    }
  }
  async function requestPlan(plan: Plan, detail = false) {
    if (!writable || activity || working) return
    if (pending && !(plan.type === 'restore' && plan.resume)) {
      info('Check History first', 'Resolve the interrupted operation in History before making changes.')
      return
    }
    const prior = plan.type === 'apply' ? queue.find((route) => route.id === plan.id) : undefined
    const proposal = prior && suggestions[prior.id]
    const preview = await attempt(() => request<Preview>(plan))
    if (!preview) return
    detailApply = detail
    nextId =
      plan.type === 'apply' && !detail
        ? (queue[queue.findIndex((r) => r.id === plan.id) + 1]?.id ?? null)
        : null
    if (plan.type === 'apply') reviewStart = plan.id
    token = preview.token
    const title =
      plan.type === 'remove'
        ? 'Delete the older copy?'
        : plan.type === 'restore'
          ? (preview.title ?? (plan.resume ? 'Resume this restore?' : 'Restore earlier values?'))
          : 'Apply selected edits?'
    const label =
      plan.type === 'remove'
        ? 'Delete older copy'
        : plan.type === 'restore'
          ? plan.resume
            ? 'Resume restore'
            : 'Restore changes'
          : 'Apply ' + quantity(plan.fields.length, 'edit')
    ask(
      title,
      preview.message,
      label,
      async () => {
        token = undefined
        await begin(plan.type, { type: 'confirm', token: preview.token, export: false })
        if (
          plan.type === 'remove' &&
          result?.deleted === 1 &&
          result.changes.some(
            (change) => change.id === plan.copy && change.field === 'deletion' && change.status === 'applied',
          ) &&
          !lib.routes.some((r) => r.id === plan.copy)
        ) {
          removed = { keeper: plan.keeper, copy: plan.copy }
        }
        if (prior && proposal && result?.changes.some((c) => c.id === prior.id && c.status === 'applied')) {
          const route = queue.find((route) => route.id === prior.id)
          const next = suggestions[prior.id]
          if (route && next) {
            const draft = reviewDrafts[draftKey(snapshot.account, prior, proposal)]
            reviewDrafts[draftKey(snapshot.account, route, next)] = remainingDraft(
              route,
              proposal,
              next,
              draft,
            )
          }
        }
      },
      plan.type !== 'apply',
      plan.type === 'remove',
    )
  }
  function recover(run: string, end: boolean) {
    ask(
      end ? 'End remaining work?' : 'Check the last request?',
      end
        ? 'Leave unissued changes untouched. Already verified changes stay recorded in History.'
        : 'Read back the last result without issuing another change.',
      end ? 'End remaining work' : 'Check status',
      async () => begin('resolve', { type: 'resolve', run, end }),
      end,
    )
  }
  async function analyze() {
    if (!refreshed || busy || working) return
    reviewedVersion = snapshot.version
    needKey = false
    if (!snapshot.synthetic) {
      const available = await attempt(() =>
        request<boolean>({ type: 'provider', provider: 'ai', change: false, key: null }),
      )
      needKey = !available
    }
    popup = 'analyze'
  }
  function closeActivity() {
    const kind = activity
    activity = null
    if ((kind === 'resolve' || kind === 'restore') && result) runId = result.id
    if (kind === 'apply' && detailApply && focus) details(focus, !!result?.updated)
    else if (kind === 'apply' || kind === 'remove') {
      void tick().then(() =>
        document
          .querySelector<HTMLButtonElement>('main .footer button[data-next], main [data-duplicates-back]')
          ?.focus(),
      )
    }
  }
  function switchView(v: View) {
    const replaceControls = (view === 'map') !== (v === 'map')
    if (v === 'map') {
      if (view !== 'map') priorView = view
      if (reference && hiddenTracks.has(reference)) {
        const shown = new Set(hiddenTracks)
        shown.delete(reference)
        hiddenTracks = shown
        mapArea = null
      }
    } else {
      pendingFocus = reference && matches.some((r) => r.id === reference) ? reference : null
      reference = null
    }
    view = v
    // Map replaces the entire switcher. A comparison instead restores its route in Results.
    if (replaceControls && !pendingFocus) {
      void tick().then(() => {
        if (page === 'library' && view === v && !document.querySelector('dialog[open]'))
          document.querySelector<HTMLButtonElement>('main .modes [aria-pressed=true]')?.focus()
      })
    }
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && !document.querySelector('dialog[open]') && !e.defaultPrevented) {
      if (page === 'library' && view !== 'map' && !filtered) selected = []
      else if (page === 'inspect' || page === 'review') go(reviewOrigin)
    }
  }
  function editCollection(type: Collection['kind'], c?: Collection) {
    editId = c?.id ?? ''
    kind = type
    name = c?.name ?? ''
    criteria = { ...(c?.query || query) }
    popup = 'collection'
  }
  async function edit(change: Edit, text: string, clear = false) {
    if (await mutate({ type: 'edit', edit: change })) {
      close()
      notify(text)
      if (clear) selected = []
      return true
    }
    return false
  }
  async function saveCollection() {
    const data = { name: name.trim(), query: kind === 'smart' ? criteria : null }
    await edit(
      editId ? { type: 'change', id: editId, ...data } : { type: 'create', kind, ...data },
      'Collection saved on this device.',
    )
  }
  function remove(c: Collection) {
    const count = lib.routes.filter((r) => r.folder === c.id || r.tags.includes(c.id)).length
    const root = archived ? 'archive' : 'all'
    const dep = lib.collections.find((x) => x.query?.base === c.id)
    if (dep) {
      info('This collection is in use', 'Edit or remove “' + dep.name + '” first.')
      return
    }
    ask(
      'Delete “' + c.name + '”?',
      c.kind === 'smart'
        ? 'Only this saved search will be removed.'
        : count +
            ' routes, including archived members, will ' +
            (c.kind === 'folder' ? 'become unfiled.' : 'lose this tag.') +
            ' No routes or History will be deleted.',
      'Delete collection',
      async () => {
        if ((await edit({ type: 'delete', id: c.id }, 'Collection deleted.')) && query.base === c.id)
          choose(root)
      },
      true,
    )
  }
  function archive() {
    const ids = [...selected],
      restoring = archived
    ask(
      (restoring ? 'Restore ' : 'Archive ') + ids.length + (ids.length === 1 ? ' route?' : ' routes?'),
      restoring
        ? 'These routes will join the active library and become eligible for future maintenance. No sync runs now.'
        : 'These routes stay in Komoot. Routesmith keeps your folders, tags and History and excludes these routes from Review, Full Auto and duplicate removal.',
      restoring ? 'Restore locally' : 'Archive locally',
      async () => {
        await edit(
          { type: 'archive', ids, value: !restoring },
          restoring ? 'Restored to All routes.' : 'Archived locally.',
          true,
        )
      },
    )
  }
  function assign(type: 'move' | 'tag') {
    bulk = type
    target = type === 'tag' ? (lib.collections.find((c) => c.kind === 'tag')?.id ?? '') : ''
    adding = true
    popup = 'bulk'
  }
  async function submitBulk() {
    await edit(
      bulk === 'move'
        ? { type: 'move', ids: selected, folder: target || null }
        : { type: 'tag', ids: selected, tag: target, add: adding },
      'Updated ' + selected.length + ' routes.',
      true,
    )
  }
  async function prepare(a: Scoped, title: string, label: string, destructive = true) {
    const preview = await attempt(() => request<Preview | null>(a))
    if (!preview) return
    token = preview.token
    ask(
      title,
      preview.message,
      label,
      async () => {
        token = undefined
        const msg = await request<string | null>({
          type: 'confirm',
          token: preview.token,
          export: a.type === 'export',
        })
        close()
        if (msg) {
          await load()
          if (a.type === 'export') {
            selected = []
            info('GPX export results', msg)
          } else notify(msg)
        }
      },
      destructive,
    )
  }
  async function pickMap() {
    return request<string | null>({ type: 'map' })
  }
  function permission() {
    if (snapshot.policy.enabled) {
      void revoke()
      return
    }
    if (dirty) {
      info(
        'Save or revert your changes',
        'Review the effective Automation settings before granting permission.',
      )
      return
    }
    void prepare({ type: 'grant' }, 'Allow permanent deletion?', 'Allow automatic deletion')
  }
  async function switchAccount() {
    const p = password
    password = ''
    if (await login(email, p)) {
      close()
      dirty = false
      choose('all')
    }
  }
  function showSwitch() {
    if (snapshot.synthetic) {
      info('Offline sample', 'This session uses generated routes and cannot connect to Komoot.')
      return
    }
    email = ''
    password = ''
    popup = 'switch'
  }
  async function runCheck() {
    if (!canEdit || working || activity) return
    reviewedVersion = snapshot.version
    if (!snapshot.synthetic && prefs.titles) {
      const available = await attempt(() =>
        request<boolean>({ type: 'provider', provider: 'ai', change: false, key: null }),
      )
      if (!available) {
        needKey = true
        popup = 'analyze'
        return
      }
    }
    popup = 'fullauto'
  }
</script>

<svelte:window onkeydown={key} />
{#snippet navigation()}
  <Navigation
    {page}
    {lib}
    base={query.base}
    onchoose={choose}
    onpage={go}
    oncreate={(k) =>
      leave(() => {
        page = 'library'
        editCollection(k)
      })}
    close={() => drawer?.close()}
  />
{/snippet}
<div class="shell">
  {#if small}
    <dialog class="drawer" bind:this={drawer} aria-label="Library navigation">{@render navigation()}</dialog>
    <button
      class="command menu"
      class:overmap={isMap}
      class:overroute={page === 'duplicates' || page === 'review' || page === 'inspect'}
      onclick={() => drawer?.showModal()}><Menu size={17} />Menu</button
    >
  {:else}{@render navigation()}{/if}
  <main>
    {#if page === 'library'}
      {#if view === 'map' && refreshed}
        <MapView
          revision={snapshot.version}
          routes={matches}
          bind:hidden={hiddenTracks}
          bind:selection={mapArea}
          bind:scroll={mapOffset}
          {status}
          empty={!lib.routes.length}
          {issue}
          {busy}
          onrefresh={() => refresh()}
          onreconnect={showSwitch}
          returnView={priorView}
          {imperial}
          {reference}
          scope={lib.labels[query.base]}
          pairs={archived ? [] : lib.pairs}
          onview={switchView}
          ondetails={details}
          onpair={compare}
          onreview={review}
        />
      {:else}
        <Cover
          print
          eyebrow={snapshot.synthetic ? 'Offline sample   /   Library' : 'Komoot   /   Library'}
          title={lib.labels[query.base]}
          summary={refreshed ? totalText : 'Your planned rides, together.'}
        />
        <LibraryBar
          bind:query
          bind:sort
          {view}
          onview={switchView}
          {busy}
          {imperial}
          {sports}
          onrefresh={() => refresh()}
          onorganize={() => (popup = 'organize')}
          onsave={() => editCollection('smart')}
        />
        <span
          class="counts"
          role="status"
          aria-label="Library results"
          aria-live={nativeResults ? 'off' : undefined}
          aria-atomic="true"
        >
          {#if refreshed}{quantity(matches.length, 'matching route')} · {selected.length} selected{/if}
        </span>
        {#if issue && refreshed}
          <div class="warning">
            <RefreshNotice {issue} {busy} onrefresh={() => refresh()} onreconnect={showSwitch} />
          </div>
        {/if}
        {#if matches.length}
          <Results
            revision={snapshot.version}
            {matches}
            names={lib.labels}
            {imperial}
            grid={view === 'grid'}
            {selected}
            bind:offset
            bind:pendingFocus
            onselect={(ids) => (selected = ids)}
            ondetails={details}
            onfavorite={(r) =>
              edit(
                { type: 'favorite', id: r.id, value: !r.favorite },
                r.favorite ? 'Removed from Favorites.' : 'Added to Favorites.',
              )}
          />
        {:else}
          <div class="empty">
            {#if busy}<h2>Reading your planned routes…</h2>
            {:else if !refreshed}
              <h2>{issue?.label ?? 'Library unavailable'}</h2>
              <p role="status">
                {issue?.message ??
                  'Refresh to load your planned routes. Your collections and History are stored separately.'}
              </p>
              {#if issue?.reconnect}
                <button class="link" onclick={showSwitch}>Reconnect</button>
              {/if}
              <button class="command" onclick={() => refresh()}>Retry refresh</button>
            {:else if !lib.routes.length && issue}
              <h2>No routes in the last complete library</h2>
              <p>Retry to check for new routes.</p>
            {:else if !lib.routes.length}<h2>No planned routes yet</h2>
              <p>Save a route in Komoot, then refresh your library to see it here.</p>
            {:else if missingHome}<MapPin size={28} />
              <h2>Choose your home area</h2>
              <p>Routesmith checks the distance to your tracks on this device.</p>
              <button class="secondary" onclick={() => go('settings')}>Set home area</button>
            {:else}<h2>{filtered ? 'No matching routes' : 'No routes here'}</h2>
              <p>
                {query.near || query.base === 'near'
                  ? 'Only verified tracks can be matched near home.'
                  : 'Try another collection or change your filters.'}
              </p>
              <div class="center">
                {#if filtered}<button class="secondary" onclick={() => (query = blank(query.base))}
                    >Reset filters</button
                  >{/if}<button class="link" onclick={() => choose('all')}>Show all routes</button>
              </div>
            {/if}
          </div>
        {/if}
        <footer class="footer">
          {#if selected.length}
            <div class="note">
              <button aria-label="Clear selection" onclick={() => (selected = [])}><X size={18} /></button
              >{selected.length} selected
            </div>
            <button class="command" onclick={() => assign('tag')}><Tag size={16} />Tag</button>
            <button class="command" onclick={() => assign('move')}><Folder size={16} />Move</button>
            <button class="command" onclick={archive}
              >{#if archived}<Undo2 size={16} />Restore{:else}<Archive size={16} />Archive{/if}</button
            >
            <button
              class="primary"
              onclick={() =>
                prepare({ type: 'export', ids: selected }, 'Export GPX files?', 'Choose folder', false)}
              ><Download size={16} />Export GPX</button
            >
          {:else}
            <div class="note" role="status">
              {#if busy}
                <RefreshCw size={16} />
              {:else if refreshed && !issue}
                {#if missingTracks}<TriangleAlert size={16} />{:else}<CircleCheck size={16} />{/if}
              {/if}
              <span
                >{status}{!busy && !issue && missingTracks
                  ? ' · ' + quantity(missingTracks, 'track') + ' unavailable'
                  : ''}</span
              >
            </div>
            {#if !archived && refreshed && lib.active.length}
              <button class="link" disabled={!writable} onclick={analyze}>Analyze routes…</button>
              {#if queue.length}<button class="primary" disabled={!writable} onclick={() => review()}
                  >{filtered || query.base !== 'all'
                    ? 'Open full queue · '
                    : 'Review '}{queue.length}{filtered || query.base !== 'all'
                    ? ''
                    : queue.length === 1
                      ? ' route'
                      : ' routes'}<ArrowRight size={17} /></button
                >{/if}
            {/if}
          {/if}
        </footer>
      {/if}
    {:else if page === 'duplicates'}
      <Duplicates
        backLabel={previous === 'review'
          ? 'Back to Review'
          : previous === 'history'
            ? 'Back to History'
            : previous === 'auto'
              ? 'Back to Full Auto'
              : 'Back to Library'}
        pairs={lib.pairs}
        selected={selectedPair}
        {removed}
        keeper={kept || null}
        oninspect={details}
        {imperial}
        names={lib.labels}
        account={snapshot.account}
        allowed={snapshot.policy.enabled}
        onback={() => go(previous)}
        onrevoke={revoke}
        onreview={review}
        writable={canEdit}
        onremove={(p) => requestPlan({ type: 'remove', keeper: p.keeper.id, copy: p.copy.id })}
      />
    {:else if page === 'review'}
      <Review
        routes={queue}
        synthetic={snapshot.synthetic}
        {suggestions}
        names={lib.labels}
        start={reviewStart}
        bind:active={reviewStart}
        bind:drafts={reviewDrafts}
        writable={canEdit}
        interrupted={pending?.id}
        onapply={requestPlan}
        runs={snapshot.history}
        onhistory={history}
        account={snapshot.account}
        {imperial}
        pairs={lib.pairs}
        onback={() => go(reviewOrigin)}
        onpair={compare}
      />
    {:else if page === 'inspect' && focus}
      <MapPanel routes={[focus]} {imperial} profile>
        {#snippet controls()}<button class="command" onclick={() => go(reviewOrigin)}
            ><ArrowLeft size={16} />Back</button
          >{/snippet}
      </MapPanel>
      <div class="scroll">
        <div class="inspect">
          <h1>{focus.title || 'Untitled route'}</h1>
          <p>
            {focus.sport} · {focus.visibility} · {distance(focus.distance, imperial)} · {altitude(
              focus.ascent,
              imperial,
            )} ascent
          </p>
        </div>
        <h2>Route details</h2>
        <p>{focus.description || 'No description available.'}</p>
        {#each focus.stops as stop}<p>{stop.name}</p>{/each}
      </div>
      <footer class="footer">
        <div class="note">Track inspection only. No pending edits.</div>
        <button class="primary" onclick={() => go(reviewOrigin)}>Done</button>
      </footer>
    {:else if page === 'auto'}
      <Cover print title="Full Auto" eyebrow={accountLabel} summary={autoSummary} />
      <AutoView
        {snapshot}
        routes={lib.routes}
        onsettings={() => go('settings', 'automation')}
        oncheck={runCheck}
        onresolve={() => (pending ? history(pending.id) : go('library'))}
        blocked={pending ? 'history' : issue ? 'refresh' : null}
        onpermission={permission}
        onpair={openMatches}
        {busy}
      />
    {:else if page === 'history'}
      <Cover
        title="History"
        eyebrow={accountLabel}
        summary="Review route changes and restore earlier values."
      />
      <History
        {snapshot}
        bind:runId
        {writable}
        onrestore={requestPlan}
        onresolve={recover}
        onpair={openMatches}
        onback={() => go('library')}
      />
    {:else if page === 'settings'}
      <Cover
        title="Settings"
        eyebrow="Routesmith   /   This device"
        summary="Manage your library, Full Auto and connected services."
      />
      <Settings
        {snapshot}
        routes={lib.routes}
        {tab}
        onmap={pickMap}
        onreload={load}
        onschedule={(enabled) => mutate({ type: 'schedule', enabled })}
        onpage={go}
        ondirty={(d) => (dirty = d)}
        onsave={(prefs) => mutate({ type: 'preferences', prefs })}
        onpermission={permission}
        onclear={() =>
          ask(
            'Clear downloads?',
            'Remove downloaded route and track data for every account on this device. Refresh to download it again. Your organization, History, backups and exports stay intact.',
            'Clear downloads',
            async () => {
              if (await mutate({ type: 'clear' })) {
                selected = []
                close()
                notify('Downloads cleared.')
              }
            },
            true,
          )}
        onbackup={() => (popup = 'backup')}
        onconnect={showSwitch}
        ondisconnect={() =>
          ask(
            snapshot.synthetic ? 'Disconnect the offline sample?' : 'Disconnect Komoot?',
            snapshot.synthetic
              ? 'Return to the welcome screen. No Komoot account is connected.'
              : 'Remove the Komoot session for ' +
                  snapshot.account +
                  ' and revoke automatic deletion. Local records stay private until you sign in again. Other service keys stay in the vault. No Komoot routes are changed.',
            'Disconnect',
            async () => {
              await mutate({ type: 'disconnect' })
            },
            true,
          )}
        onkey={(provider, key) => mutate({ type: 'provider', provider, change: true, key })}
        keyStatus={(provider) => request<boolean>({ type: 'provider', provider, change: false, key: null })}
      />
    {/if}
    {#if attached && progress && !progress.finished}
      <section class="worker" aria-label="Background activity">
        <p role="status">
          Account {progress.account} · {progress.phase || 'Checking routes'} · {progress.total
            ? progress.completed + ' of ' + progress.total
            : 'Starting…'} · {progress.verified || 0} verified
        </p>
        {#if snapshot.policy.enabled}<button class="link" onclick={revoke}>Turn off deletion</button>{/if}
        <button class="command" disabled={stoppingJob === attached} onclick={stopAttached}
          >{stoppingJob === attached ? 'Stopping…' : 'Stop safely'}</button
        >
      </section>
    {:else if backgroundResult}
      <section class="worker" aria-label="Background activity">
        <p role="status">Background operation finished for account {snapshot.account}.</p>
        <button
          class="link"
          onclick={() =>
            leave(() => {
              runId = backgroundResult
              backgroundResult = null
              page = 'history'
            })}>View history</button
        >
        <button
          class="command"
          aria-label="Dismiss background result"
          onclick={() => (backgroundResult = null)}><X size={15} /></button
        >
      </section>
    {/if}
  </main>
</div>

{#snippet cancel()}<button class="link" disabled={working || busy} onclick={close}>Cancel</button>{/snippet}
{#snippet feedback()}{#if error}<p class="error" role="alert">{error}</p>{/if}{/snippet}
{#if quick}
  <PairSummary
    pairs={lib.pairs}
    target={quick}
    {imperial}
    allowed={snapshot.policy.enabled}
    onrevoke={revoke}
    close={() => (quick = null)}
    oncompare={fullComparison}
  />
{/if}
{#if activity === 'remove' && kept && !lib.pairs.length && result?.status === 'completed'}
  <Modal
    compact
    eyebrow="Duplicates / All clear"
    title="No exact duplicates"
    description={quantity(lib.active.length, 'active route') +
      ' remaining. The older copy of ' +
      (kept.title || 'Untitled route') +
      ' was removed and can’t be restored.'}
    close={closeActivity}
  >
    <p class="kept">
      <CircleCheck size={17} />
      {kept.title || 'Untitled route'} kept ·
      {quantity(kept.stops.length, 'stop')} · {kept.visibility}
    </p>
    {#snippet actions()}
      <button class="primary" onclick={closeActivity}>Done</button>
    {/snippet}
  </Modal>
{:else if activity}
  <Operation
    {snapshot}
    {activity}
    {busy}
    {progress}
    {result}
    error={failure}
    queued={queue.length}
    protectedCount={queue.filter((r) => r.status === 'protected').length}
    onrevoke={revoke}
    detail={activity === 'apply' && detailApply}
    onclose={closeActivity}
    onhistory={() => history(result?.id ?? null)}
    onretry={() => {
      activity = null
      void analyze()
    }}
    onreview={() => {
      activity = null
      review()
      void tick().then(() => document.querySelector<HTMLButtonElement>('main .queue')?.focus())
    }}
    onnext={activity === 'apply' && nextId && queue.some((r) => r.id === nextId)
      ? () => {
          activity = null
          reviewStart = nextId
          void tick().then(() =>
            document.querySelector<HTMLButtonElement>('main .footer [data-next]')?.focus(),
          )
        }
      : undefined}
  />
{:else if (popup === 'analyze' || popup === 'fullauto') && approvalChanged}
  <Modal title="Library or settings changed" eyebrow={accountLabel} {close}>
    <p>No run started. Reopen this action to review the latest routes, services and permissions.</p>
    {#snippet actions()}<button class="primary" onclick={close}>Close</button>{/snippet}
  </Modal>
{:else if popup === 'analyze'}
  <Modal
    eyebrow={'Library / Account ' + snapshot.account}
    title={needKey ? 'Choose an AI provider' : 'Analyze active routes?'}
    {close}
  >
    <p>
      Check all {lib.active.length} active routes, including private rides. Library filters and selections do not
      limit this check. {lib.routes.length - lib.active.length} archived routes stay excluded.
    </p>
    <div class="detail">
      {#if page === 'auto'}
        <strong>Full Auto needs a key to suggest titles</strong>
        <p>Connect an AI provider or turn off automatic titles. No changes were made.</p>
      {:else}
        <strong>Suggestions only</strong>
        <p>Compare titles, descriptions and stops. Review exact copies separately. No edits or deletions.</p>
      {/if}
    </div>
    <div class="detail">
      <strong>{snapshot.synthetic ? 'Offline sample' : prefs.ai + ' · ' + prefs.model}</strong>
      {#if snapshot.synthetic}<p>Uses local sample data. No provider requests or charges.</p>
      {:else}<p>
          Sport, distance, ascent and place names can reveal where you ride. Requests may incur charges.
        </p>
        <p>Approximate route areas go to {prefs.overpass}. Public IDs go to {prefs.wikidata}.</p>
        {#if prefs.nextgis}<p>NextGIS may receive approximate route areas as a fallback.</p>{/if}
        {#if prefs.geocoder}<p>{geocodingDisclosure(prefs, lib.active.length)}</p>{/if}
        {#if needKey}<p>
            Configure a provider key in Connections. You can browse your routes without one.
          </p>{/if}
      {/if}
    </div>
    {@render feedback()}
    {#snippet actions()}
      {#if !needKey}<button class="link" onclick={() => go('settings', 'connections')}>Configure</button>{/if}
      {@render cancel()}
      {#if needKey}<button class="primary" onclick={() => go('settings', 'connections')}>Set up AI</button>
      {:else}<button class="primary" disabled={busy} onclick={() => begin('analyze', { type: 'analyze' })}
          >{snapshot.synthetic
            ? 'Preview suggestions'
            : 'Analyze ' + quantity(lib.active.length, 'route')}</button
        >{/if}
    {/snippet}
  </Modal>
{:else if popup === 'fullauto'}
  <Modal title="Run Full Auto?" eyebrow={accountLabel} destructive={snapshot.policy.enabled} {close}>
    <p>{autoSummary}</p>
    <div class="detail">
      <strong>All active routes</strong>
      <p>
        Filters, selection and Review skips do not apply. {categories(prefs)
          ? 'Apply saved edits immediately for ' + categories(prefs) + '.'
          : 'No editing or paid analysis.'}
      </p>
      <p>
        {snapshot.synthetic
          ? 'Offline sample only. No charges or changes to Komoot.'
          : prefs.titles
            ? 'AI requests to ' + prefs.ai + ' may incur charges.'
            : 'No paid title analysis.'}
      </p>
      {#if !snapshot.synthetic && (prefs.titles || prefs.stops)}
        <p>Approximate route areas go to {prefs.overpass}. Public IDs go to {prefs.wikidata}.</p>
        {#if prefs.nextgis}<p>NextGIS may receive approximate route areas as a fallback.</p>{/if}
        {#if prefs.titles}
          <p>Sport, distance, ascent and place names can reveal where you ride.</p>
          {#if prefs.geocoder}<p>{geocodingDisclosure(prefs)}</p>{/if}
        {/if}
      {/if}
    </div>
    <div class="detail">
      <strong>{snapshot.policy.enabled ? 'Automatic deletion is on' : 'Keep all exact copies'}</strong>
      <p>
        {quantity(lib.pairs.length, 'pending pair')}. {snapshot.policy.enabled
          ? 'Only these older copies can be removed permanently.'
          : 'Nothing will be deleted.'}
      </p>
      {#if snapshot.policy.enabled}
        {#each lib.pairs as pair (pair.copy.id)}<p>
            {pair.copy.title} ({pair.copy.id}) → Keep {pair.keeper.title} ({pair.keeper.id})
          </p>{/each}
        <button class="link" onclick={revoke}>Turn off deletion</button>
      {/if}
    </div>
    {#snippet actions()}{@render cancel()}
      <button
        class={snapshot.policy.enabled && lib.pairs.length ? 'danger' : 'primary'}
        disabled={!canEdit}
        onclick={() => begin('auto', { type: 'auto' })}
      >
        {snapshot.policy.enabled && lib.pairs.length
          ? 'Run and delete ' + lib.pairs.length + ' ' + (lib.pairs.length === 1 ? 'copy' : 'copies')
          : 'Run now'}
      </button>
    {/snippet}
  </Modal>
{:else if popup === 'info'}
  <Modal title={heading} eyebrow={accountLabel} description={body} {close}>
    {#snippet actions()}<button class="primary" onclick={close}>Done</button>{/snippet}
  </Modal>
{:else if popup === 'decision'}
  <Modal
    title={heading}
    eyebrow={removal ? 'Duplicates / Account ' + snapshot.account : accountLabel}
    description={removal ? 'Both tracks will be checked again before the older copy is removed.' : body}
    wide={removal}
    {close}
    destructive={danger}
  >
    {#if removal}
      <section class="loss" aria-label="Permanent deletion">
        <h3><TriangleAlert size={18} />This cannot be undone</h3>
        <p>{body}</p>
      </section>
    {/if}
    {@render feedback()}
    {#snippet actions()}{@render cancel()}<button
        class={danger ? 'danger' : 'primary'}
        disabled={working || busy}
        onclick={() => attempt(decision)}>{working ? 'Working…' : action}</button
      >{/snippet}
  </Modal>
{:else if popup === 'details' && focus}
  <Modal
    title={focus.title || 'Untitled route'}
    eyebrow={accountLabel}
    {close}
    wide
    description={[
      focus.sport,
      focus.place,
      focus.visibility,
      focus.archived ? 'Archived' : '',
      focus.favorite ? 'Favorite' : '',
    ]
      .filter(Boolean)
      .join(' · ')}
  >
    <div class="detail">
      <strong>{distance(focus.distance, imperial)} · {altitude(focus.ascent, imperial)} ascent</strong>
      <p>
        {hasTrack(focus) ? 'Recorded track available' : 'Track unavailable'} · {focus.stops.length
          ? focus.stops.map((s) => s.name).join(' · ')
          : 'No stops recorded'}
      </p>
    </div>
    <div class="detail">
      <strong>{focus.folder ? lib.labels[focus.folder] : 'No folder'}</strong>
      <p>{focus.tags.map((id) => lib.labels[id]).join(' · ') || 'No tags'}</p>
    </div>
    {@const record = snapshot.history.find((item) => item.changes?.some((c) => c.id === focusId))}
    {#if record}
      <div class="detail">
        <strong>Last recorded changes</strong>
        {#each record.changes.filter((c) => c.id === focusId) as change}
          <p>{change.field} · {change.status === 'applied' ? 'Verified' : change.status}</p>
        {/each}
        <button class="link" onclick={() => history(record.id)}>View history</button>
      </div>
    {/if}
    {#if pending}<button class="link" onclick={() => history(pending?.id ?? null)}
        >Review recovery in History</button
      >{/if}
    {#if focus.description}<div class="detail"><p>{focus.description}</p></div>{/if}
    <div class="detail">
      {#if focus.archived}<p>Restore this route in Archive to include it in maintenance.</p>
      {:else if suggestions[focus.id] || focusPairs.length}
        {#if suggestions[focus.id]}
          {@const current = focus}
          {@const item = suggestions[current.id]}
          {#if item.protection}<p>{item.protection}</p>{/if}
          {#each eligible(current, item) as field}
            {@const label = field === 'stop' ? 'stop' : field}
            <div class="detail">
              <strong>Suggested {label}</strong>
              <p>{item[field]}</p>
              <p>{item.reason}</p>
              <button class="link" onclick={close}>Keep current</button>
              <button
                class="command"
                disabled={!canEdit}
                onclick={() =>
                  requestPlan(
                    {
                      type: 'apply',
                      id: current.id,
                      fields: [field === 'stop' ? 'stops' : field],
                      alternate: false,
                    },
                    true,
                  )}>Apply {label} only</button
              >
            </div>
          {/each}
          <button class="link" onclick={() => focus && review(focus)}
            >Review route <ArrowRight size={16} /></button
          >{/if}
        {#each focusPairs as pair (pair.copy.id)}
          <button class="link" onclick={() => compare(pair)}>
            Compare exact copies{focusPairs.length > 1
              ? ' · ' + (pair.copy.title || 'Untitled route') + ' · ID ' + pair.copy.id
              : ''}
            <ArrowRight size={16} />
          </button>
        {/each}
      {:else}<p>No current analysis. Your Komoot route is unchanged.</p>{/if}
    </div>
    {#snippet actions()}
      <button data-done class="link" onclick={close}>{verifiedDetails ? 'Done' : 'Back'}</button>
      {#if hasTrack(focus)}<button class="link" onclick={() => focus && inspect(focus)}>Inspect track</button
        ><button
          class="primary"
          onclick={() => {
            close()
            reference = focusId
            switchView('map')
          }}>Compare on map <ArrowRight size={17} /></button
        >{/if}
    {/snippet}
  </Modal>
{:else if popup === 'organize'}
  <Modal
    title="Organize your library"
    eyebrow="Library   /   This device"
    {close}
    description="Changes to folders and tags stay on this device."
  >
    {#each lib.collections as c}
      <div class="manage">
        <div class="grow">
          <strong>{c.name}</strong>
          <p>
            {c.kind === 'smart' ? 'Smart folder' : c.kind === 'tag' ? 'Tag' : 'Folder'} · {lib.buckets.get(
              c.id,
            )?.length || 0} routes
          </p>
        </div>
        <button class="command" aria-label={'Edit ' + c.name} onclick={() => editCollection(c.kind, c)}
          ><Pencil size={16} /></button
        >
        <button class="command" aria-label={'Delete ' + c.name} onclick={() => remove(c)}
          ><Trash2 size={16} /></button
        >
      </div>
    {/each}
    <div class="create">
      <button class="link" onclick={() => editCollection('folder')}><Plus size={16} />Folder</button>
      <button class="link" onclick={() => editCollection('tag')}><Plus size={16} />Tag</button>
      <button class="link" onclick={() => editCollection('smart')}><Plus size={16} />Smart folder</button>
    </div>
    {#snippet actions()}<button class="primary" onclick={close}>Done</button>{/snippet}
  </Modal>
{:else if popup === 'collection'}
  <Modal
    title={(editId ? 'Edit ' : 'New ') + (kind === 'smart' ? 'smart folder' : kind)}
    eyebrow="Organize   /   This device"
    {close}
  >
    <form
      id="collection"
      class="stack"
      onsubmit={(e) => {
        e.preventDefault()
        void saveCollection()
      }}
    >
      <label>Name<input required maxlength="80" bind:value={name} /></label>
      {#if kind === 'smart'}
        <label
          >Search within<select bind:value={criteria.base}>
            {#each Object.entries(lib.labels) as [id, title]}{#if id !== editId}<option value={id}
                  >{title}</option
                >{/if}{/each}
          </select></label
        >
        <label>Search text<input type="search" bind:value={criteria.search} /></label>
        <Filters bind:query={criteria} {imperial} {sports} compact />
        <p>Membership follows the saved criteria as your library changes.</p>
      {/if}
      {@render feedback()}
    </form>
    {#snippet actions()}{@render cancel()}<button
        class="primary"
        disabled={!name.trim() || busy}
        form="collection">{editId ? 'Save changes' : 'Create'}</button
      >{/snippet}
  </Modal>
{:else if popup === 'bulk'}
  <Modal
    title={bulk === 'move' ? 'Move selected routes' : 'Tag selected routes'}
    eyebrow={selected.length + ' selected   /   This device'}
    {close}
  >
    {#if bulk === 'tag'}<label
        >Action<select bind:value={adding}
          ><option value={true}>Add a tag</option><option value={false}>Remove a tag</option></select
        ></label
      >{/if}
    <label
      >{bulk === 'move' ? 'Folder' : 'Tag'}
      <select bind:value={target}
        >{#if bulk === 'move'}<option value="">No folder</option>{/if}
        {#each lib.collections.filter((c) => c.kind === (bulk === 'move' ? 'folder' : 'tag')) as c}<option
            value={c.id}>{c.name}</option
          >{/each}
      </select>
    </label>
    <button class="link" onclick={() => editCollection(bulk === 'move' ? 'folder' : 'tag')}
      >Create a {bulk === 'move' ? 'folder' : 'tag'} first</button
    >
    {@render feedback()}
    {#snippet actions()}{@render cancel()}<button
        class="primary"
        onclick={submitBulk}
        disabled={busy || !selected.length || (bulk === 'tag' && !target)}>Apply to {selected.length}</button
      >{/snippet}
  </Modal>
{:else if popup === 'switch'}
  <Modal
    title="Connect Komoot"
    eyebrow={accountLabel}
    description="Sign in to verify and refresh this or another account. Switching accounts turns off deletion permission and daily sync. The first refresh makes no edits or paid requests."
    {close}
  >
    <form
      id="switch"
      onsubmit={(e) => {
        e.preventDefault()
        void switchAccount()
      }}
    >
      <label>Email address<input type="email" required bind:value={email} autocomplete="username" /></label>
      <label
        >Password<input
          type="password"
          required
          bind:value={password}
          autocomplete="current-password"
        /></label
      >
      {@render feedback()}
    </form>
    {#snippet actions()}{@render cancel()}<button
        class="primary"
        form="switch"
        disabled={busy || snapshot.synthetic}>Sign in and refresh</button
      >{/snippet}
  </Modal>
{:else if popup === 'backup'}
  <Modal
    title="Library organization"
    eyebrow={accountLabel}
    description="Save folders, tags, smart folders, favorites and Archive membership for this account. Route files, credentials, permissions and History stay separate. Store the backup privately."
    {close}
  >
    {@render feedback()}
    {#snippet actions()}
      {@render cancel()}<button
        class="link"
        disabled={working}
        onclick={() => prepare({ type: 'replace' }, 'Replace library organization?', 'Replace organization')}
        >Restore…</button
      >
      <button
        class="primary"
        disabled={working}
        onclick={() =>
          attempt(async () => {
            const result = await request<string | null>({ type: 'backup' })
            if (result) {
              close()
              notify(result)
            }
          })}>Back up…</button
      >
    {/snippet}
  </Modal>
{/if}
{#if (error && popup === 'none') || notice}
  <div class="toast" role="status">
    {error || notice}<button
      aria-label="Dismiss"
      onclick={() => {
        notice = ''
        error = ''
      }}><X size={16} /></button
    >
  </div>
{/if}

<style>
  .counts {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .loss {
    margin-top: 20px;
    padding: 16px;
    border-radius: 12px;
    background: #f8efeb;
  }
  .loss p {
    white-space: pre-line;
    font-size: 0.9375rem;
    color: var(--ink);
  }
  .loss h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    color: #a62132;
    margin-bottom: 8px;
  }
  .worker {
    display: flex;
    align-items: center;
    padding: 6px var(--pad);
    background: var(--tint);
    gap: 12px;
  }
  .worker p {
    margin-right: auto;
  }
  .worker button {
    flex: none;
  }
  .shell {
    height: 100dvh;
    display: flex;
  }
  main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }
  .drawer {
    border: 0;
    padding: 0;
    max-height: 100dvh;
    max-width: 100vw;
    margin: 0;
  }
  .drawer::backdrop {
    background: #012d27aa;
  }
  button.menu {
    position: fixed;
    right: 24px;
    top: var(--toolbar-inset);
    z-index: 5;
  }
  button.menu.overmap {
    right: calc(212px + 6rem);
  }
  button.menu.overroute {
    right: 148px;
  }
  .empty {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: auto;
    align-items: center;
    justify-content: center;
    flex-direction: column;
    gap: 12px;
    padding: 24px;
    text-align: center;
  }
  .empty h2 {
    font-size: 1.55rem;
  }
  .warning {
    margin-inline: var(--pad);
  }
  .error {
    color: #ae2936;
    margin-top: 12px;
  }
  .kept {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 20px;
    color: var(--slate);
  }
  .kept :global(svg) {
    flex-shrink: 0;
  }
  .detail,
  .manage {
    margin-top: 16px;
    border-top: 1px solid var(--rule);
    padding-top: 16px;
    overflow-wrap: anywhere;
    font-size: 0.95rem;
  }
  .manage,
  .create {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .create {
    flex-wrap: wrap;
    margin-top: 16px;
  }
  .toast {
    position: fixed;
    left: calc(50% + var(--rail) / 2);
    transform: translateX(-50%);
    bottom: calc(var(--foot) + 10px);
    display: flex;
    align-items: center;
    gap: 12px;
    background: var(--pine);
    color: white;
    box-shadow: 0 10px 24px #04352e30;
    z-index: 9;
    border-radius: 12px;
    padding: 12px 18px;
    font-weight: 600;
  }
  .toast button {
    color: var(--accent);
  }
  label {
    display: grid;
    gap: 6px;
    margin-block: 8px;
    font-weight: 650;
  }
  .inspect {
    padding: 24px 0;
  }
</style>
