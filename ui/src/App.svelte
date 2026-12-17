<script lang="ts">
  import { onMount } from 'svelte'
  import { listen } from '@tauri-apps/api/event'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import Modal from './Modal.svelte'
  import { call, type Scoped, type Work } from './bridge'
  import { acceptProgress, refreshIssue, type RefreshIssue } from './library'
  import type { Entry, Progress, Snapshot } from './types'
  import Welcome from './Welcome.svelte'
  import Workspace from './Workspace.svelte'
  let snapshot = $state.raw<Snapshot | null>(null),
    loading = $state(true),
    synthetic = $state(false),
    nativeCounts = $state(false),
    busy = $state(false)
  let error = $state(''),
    issue = $state<RefreshIssue | null>(null),
    progress = $state<Progress | null>(null)
  const scope = $derived(snapshot ? { account: snapshot.account, version: snapshot.version } : null)
  let generation = 0,
    nonce: number | null = null
  let attached = $state<string | null>(null)
  let backgroundResult = $state<string | null>(null)
  let running = $state(false)
  let closing = $state<'none' | 'confirm' | 'stopping'>('none')
  let closeError = $state('')
  async function stopAndClose() {
    if (closing !== 'confirm' || !progress || progress.finished) return
    closing = 'stopping'
    try {
      await call({ type: 'stop', account: progress.account, job: progress.job })
    } catch (e) {
      closing = 'confirm'
      closeError = message(e)
    }
  }
  // Wait for the command (including readback and journal persistence) before
  // destroying this webview. A progress count alone cannot establish completion.
  $effect(() => {
    if (busy || closing === 'none') return
    if (closing === 'stopping')
      void getCurrentWindow()
        .destroy()
        .catch((e) => {
          error = message(e)
        })
    closing = 'none'
  })
  async function receive([ticket, p]: [number, Progress]) {
    if (
      (ticket !== nonce && p.job !== attached) ||
      !snapshot ||
      !acceptProgress(p, progress, snapshot.account)
    )
      return
    progress = p
    if (p.finished && p.job === attached) await finishAttached()
  }
  async function finishAttached() {
    const job = attached
    if (!job) return
    attached = null
    progress = null
    const prior = snapshot?.history[0]
    const account = snapshot?.account
    try {
      await load()
      const latest = snapshot?.history[0]
      if (snapshot?.account === account && latest && latest.id !== prior?.id) backgroundResult = latest.id
    } catch (e) {
      error = message(e)
    } finally {
      busy = false
    }
  }
  // Another process may start and finish a job without webview events.
  // Never claim a job in the middle of a foreground request or account change.
  async function poll() {
    if (!snapshot || (busy && !attached)) return
    const ticket = generation,
      job = attached,
      account = snapshot.account
    const p = await call<Progress | null>({ type: 'progress' })
    if (ticket !== generation || snapshot?.account !== account || attached !== job || (busy && !attached))
      return
    if (job && (!p || p.account !== account || p.job !== job)) {
      await finishAttached()
      return
    }
    if (!p || p.account !== account || p.sequence <= 0 || (!job && p.finished)) {
      if (!job && snapshot?.stamp) {
        const prior = snapshot.stamp
        const current = await call<string>({ type: 'stamp' })
        if (ticket === generation && !busy && current !== prior) {
          try {
            await load()
          } catch (e) {
            // An account switch may have left another profile unavailable.
            // Never leave the previous private library visible in this window.
            if (generation === ticket + 1) {
              snapshot = null
              error = message(e)
            }
          }
        }
      }
      return
    }
    if (!job) {
      progress = null
      backgroundResult = null
      attached = p.job
      busy = true
    }
    await receive([0, p])
  }
  async function load() {
    const ticket = ++generation
    const response = await call<{ snapshot: Snapshot | null; synthetic: boolean; nativeCounts?: boolean }>({
      type: 'open',
    })
    if (ticket !== generation) return
    if (response.snapshot?.account !== snapshot?.account) {
      progress = null
      issue = null
      nonce = null
      backgroundResult = null
      attached = null
    }
    snapshot = response.snapshot
    synthetic = response.synthetic
    nativeCounts = response.nativeCounts === true
  }
  function message(e: unknown) {
    return typeof e === 'string' ? e : 'Unable to reach the desktop host. Reopen Routesmith.'
  }
  async function boot() {
    try {
      await load()
      await poll()
    } catch (e) {
      error = message(e)
      busy = false
    } finally {
      loading = false
    }
  }
  onMount(() => {
    const closeListener = getCurrentWindow()
      .onCloseRequested((event) => {
        if (!busy || (!running && !attached)) return
        event.preventDefault()
        if (closing === 'none') {
          closeError = ''
          closing = 'confirm'
        }
      })
      .catch(() => undefined)
    const unlisten = listen<[number, Progress]>('library-progress', (e) => void receive(e.payload)).catch(
      () => undefined,
    )
    let disposed = false
    let timer: ReturnType<typeof setTimeout>
    const schedule = () => {
      if (disposed) return
      timer = setTimeout(
        async () => {
          try {
            await poll()
          } catch (e) {
            if (attached) error = message(e)
          } finally {
            schedule()
          }
        },
        attached ? 700 : 2000,
      )
    }
    void unlisten.then(boot).then(schedule)
    return () => {
      disposed = true
      clearTimeout(timer)
      void closeListener.then((f) => f?.())
      void unlisten.then((f) => f?.())
    }
  })
  async function request<T>(action: Scoped): Promise<T> {
    if (!scope) throw 'Connect Komoot first.'
    return call<T>({ ...action, scope })
  }
  async function mutate(action: Scoped) {
    if (busy) return false
    busy = true
    error = ''
    try {
      await request(action)
      await load()
      return true
    } catch (e) {
      error = message(e)
      // Suspending a registration can succeed before the account or credential
      // update fails. Show the effective state without discarding local drafts.
      if (['disconnect', 'schedule', 'preferences', 'provider'].includes(action.type))
        await load().catch(() => {
          if (action.type === 'disconnect') snapshot = null
        })
      return false
    } finally {
      busy = false
    }
  }
  async function refresh() {
    if (!snapshot || busy) return false
    const account = snapshot.account
    busy = true
    progress = null
    error = ''
    nonce = crypto.getRandomValues(new Uint32Array(1))[0]
    try {
      await request({ type: 'refresh', nonce })
      await load()
      issue = null
      return true
    } catch (e) {
      await load().catch(() => {
        snapshot = null
      })
      if (snapshot?.account === account) issue = refreshIssue(message(e))
      return false
    } finally {
      busy = false
      nonce = null
    }
  }
  async function execute(action: Work): Promise<Entry> {
    if (!snapshot || busy) throw 'Wait for the current operation to finish.'
    busy = true
    running = true
    progress = null
    error = ''
    const account = snapshot.account
    const last = snapshot.history[0]
    nonce = crypto.getRandomValues(new Uint32Array(1))[0]
    try {
      const completed = await request<Entry | string>(
        action.type === 'resolve' ? action : { ...action, nonce },
      )
      await load()
      if (snapshot?.account !== account)
        throw 'The active account changed. Reopen History for the original account.'
      if (typeof completed !== 'string' && completed) return completed
      const result = snapshot.history[0]
      if (!result || (result.id === last?.id && JSON.stringify(result) === JSON.stringify(last)))
        throw completed || 'Check History before trying this operation again.'
      return result
    } catch (e) {
      await load().catch(() => {})
      throw message(e)
    } finally {
      busy = false
      running = false
      nonce = null
    }
  }
  async function login(email: string, password: string) {
    busy = true
    error = ''
    try {
      await call({ type: 'connect', previous: scope, email, password })
      await load()
    } catch (e) {
      error = message(e)
      if (scope)
        await load().catch(() => {
          snapshot = null
        })
      return false
    } finally {
      busy = false
    }
    await refresh()
    return true
  }
  async function revoke() {
    if (snapshot) {
      try {
        await call({ type: 'revoke', account: snapshot.account })
        await load()
      } catch (e) {
        error = message(e)
      }
    }
  }
</script>

{#if loading}
  <div class="loading" role="status">Opening Routesmith…</div>
{:else if snapshot}
  {#key snapshot.account}
    <Workspace
      {snapshot}
      {nativeCounts}
      {request}
      {execute}
      {mutate}
      {load}
      {refresh}
      {login}
      {revoke}
      {busy}
      {progress}
      {attached}
      bind:backgroundResult
      {issue}
      bind:error
    />
  {/key}
{:else}
  <Welcome {busy} {error} {synthetic} onlogin={login} />
{/if}

{#if closing !== 'none'}
  <Modal
    eyebrow={'Account ' + snapshot?.account}
    title={closing === 'stopping' ? 'Finishing safely' : 'Stop before closing?'}
    destructive
    close={() => {
      if (closing !== 'stopping') closing = 'none'
    }}
  >
    <p>
      Stop new work and check any request already sent. Routesmith will close after it records the outcome.
      Review pending changes in History when you return.
    </p>
    {#if closeError}<p role="alert">{closeError}</p>{/if}
    {#snippet actions()}
      <button class="link" disabled={closing === 'stopping'} onclick={() => (closing = 'none')}>Stay</button>
      <button
        class="primary"
        disabled={!progress || progress.finished || closing === 'stopping'}
        onclick={stopAndClose}
      >
        {closing === 'stopping' ? 'Stopping…' : 'Stop and close'}
      </button>
    {/snippet}
  </Modal>
{/if}

<div class="window-drag" data-tauri-drag-region aria-hidden="true"></div>

<style>
  .window-drag {
    display: none;
  }
  :global(.mac-overlay) .window-drag {
    display: block;
    position: fixed;
    inset: 0 0 auto;
    height: 24px;
    z-index: 6;
    user-select: none;
  }
  /* Map gestures belong to the map. The whole brand remains a drag handle. */
  @media (min-width: 1200px) {
    :global(.mac-overlay:has(.map-panel)) .window-drag {
      width: var(--rail);
    }
  }
  .loading {
    display: grid;
    place-items: center;
    height: 100dvh;
    background: var(--pine);
    color: white;
    font-weight: 650;
  }
</style>
