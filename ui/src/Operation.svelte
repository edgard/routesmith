<script lang="ts">
  import { CircleCheck, ArrowRight, LockKeyhole, TriangleAlert } from '@lucide/svelte'
  import { call } from './bridge'
  import Coverage from './Coverage.svelte'
  import Modal from './Modal.svelte'
  import { changes, label, outcome, quantity, usage, type Activity } from './maintenance'
  import type { Entry, Snapshot, Progress } from './types'
  let {
    snapshot,
    activity,
    busy,
    progress,
    result,
    error,
    queued,
    protectedCount,
    onclose,
    onreview,
    onhistory,
    onretry,
    onrevoke,
    onnext,
    detail,
  }: {
    snapshot: Snapshot
    activity: Activity
    busy: boolean
    progress: Progress | null
    result: Entry | null
    error: string
    queued: number
    protectedCount: number
    onclose: () => void
    onreview: () => void
    onhistory: () => void
    onretry: () => void
    onrevoke: () => Promise<void>
    onnext?: () => void
    detail?: boolean
  } = $props()
  let stopping = $state(false)
  let alert = $state('')
  let primary = $state<HTMLButtonElement>()
  $effect(() => {
    if (!working && primary && primary.closest('dialog')?.open) primary.focus({ preventScroll: true })
  })
  const analysis = $derived(activity === 'analyze')
  const working = $derived(!error && !result)
  const pending = $derived(result && ['unresolved', 'paused'].includes(result.status))
  const failed = $derived((!working && !result) || (result && ['failed', 'stopped'].includes(result.status)))
  const current = $derived(progress?.account === snapshot.account ? progress : null)
  const title = $derived.by(() => {
    if (working) {
      if (stopping) return 'Stopping safely'
      return analysis ? 'Checking route suggestions' : current?.phase || 'Checking changes'
    }
    if (!result) return 'Unable to finish'
    if (pending) return 'Review the result in History'
    if (failed) return outcome(result)
    if (result.deferred && (!analysis || !queued)) return 'Some checks were deferred'
    if (analysis) return queued ? quantity(queued, 'route') + ' to review' : 'No decisions to review'
    if (result.status === 'unchanged') return 'No changes needed'
    if (result.deleted && activity === 'remove') return 'Older copy removed'
    if (activity === 'restore') return 'Restore complete'
    return result.updated ? 'Changes verified' : 'Check complete'
  })
  async function stop() {
    if (!current || current.finished || stopping) return
    stopping = true
    try {
      await call({ type: 'stop', account: snapshot.account, job: current.job })
    } catch (e) {
      alert = typeof e === 'string' ? e : 'Unable to request a stop. Check progress.'
      stopping = false
    }
  }
</script>

<Modal
  eyebrow={label[activity] + ' / Account ' + snapshot.account}
  {title}
  close={() => {
    if (!working) onclose()
  }}
>
  {#if working}
    <p>
      {analysis
        ? 'Compare titles, descriptions and stops without changing routes. ' +
          (snapshot.synthetic
            ? 'Offline sample. No provider requests or charges.'
            : 'Sent requests may incur charges.')
        : 'Each operation checks the recorded track, sport and visibility before reporting its result.'}
    </p>
    <div class="phase" role="status">
      <strong>{current?.phase || 'Preparing'}</strong>
      <span>{current?.total ? current.completed + ' of ' + current.total : 'Starting…'}</span>
      <progress
        aria-label="Operation progress"
        value={current?.total ? current.completed : undefined}
        max={current?.total || 1}
      ></progress>
    </div>
    {#if analysis}
      <section>
        <LockKeyhole size={18} />
        <div>
          <h3>Your edits stay protected</h3>
          <p>Manual and restored titles and handwritten notes stay as they are.</p>
        </div>
      </section>
    {:else}
      <section>
        <CircleCheck size={18} />
        <div>
          <h3>{current?.verified ?? 0} verified</h3>
          <p>
            Stopping prevents new requests. A save already in progress may still complete. Check History
            before trying again.
          </p>
        </div>
      </section>
    {/if}
    {#if snapshot.policy.enabled}
      <section>
        <TriangleAlert size={18} />
        <div>
          <h3>Automatic deletion is on</h3>
          <p>Turning it off blocks future automatic removals. A request already sent cannot be withdrawn.</p>
          <button class="link" onclick={onrevoke}>Turn off deletion</button>
        </div>
      </section>
    {/if}
  {:else if result}
    <p role="status">
      {result.message ||
        (analysis && !failed
          ? quantity(result.proposed, 'route') +
            ' with suggestions · ' +
            protectedCount +
            ' protected · ' +
            quantity(result.pairs, 'exact pair') +
            '. No routes changed.'
          : outcome(result))}
    </p>
    {#if analysis}
      <section>
        <CircleCheck size={18} />
        <div>
          <h3>{quantity(result.checked, 'active route')} checked</h3>
          {#if result.message || failed}<p>
              {result.proposed} with suggestions · {protectedCount} protected · {quantity(
                result.pairs,
                'exact pair',
              )}
            </p>{/if}
          <p>{result.archived} archived skipped · {result.deferred} deferred.</p>
        </div>
      </section>
    {:else}
      <section>
        <CircleCheck size={18} />
        <div>
          <h3>{changes(result)}</h3>
          {#each (result.changes ?? []).slice(0, 4) as change}
            <p>{change.title} · {change.field} · {change.status}</p>
          {/each}
          {#if result.deferred}<p>{result.deferred} deferred</p>{/if}
        </div>
      </section>
    {/if}
    <Coverage run={result} {snapshot} />
    <section>
      <div>
        <h3>{usage(result)}</h3>
        <p>
          {snapshot.synthetic
            ? 'Offline sample · No real routes or charges.'
            : 'Review request details and outcomes in History.'}
        </p>
      </div>
    </section>
    {#if pending}<p>Check the last request in History. No remaining work will restart automatically.</p>{/if}
  {/if}
  {#if error || alert}<p role="alert">{error || alert}</p>{/if}
  {#snippet actions()}
    {#if working}
      <button class="secondary" disabled={!current || current.finished || stopping || !busy} onclick={stop}>
        {stopping ? 'Stopping…' : analysis ? 'Cancel' : 'Stop after this save'}
      </button>
    {:else}
      <button bind:this={primary} class="link" onclick={onclose}
        >{analysis ? 'Done' : detail ? 'Back to details' : 'Close'}</button
      >
      {#if result || !analysis}
        <button class={pending ? 'primary' : 'link'} onclick={onhistory}>View history</button>
      {/if}
      {#if analysis && !pending}
        {#if failed || result?.deferred}
          <button class="secondary" onclick={onretry}>Retry analysis…</button>
        {/if}
        {#if queued}<button class="primary" onclick={onreview}
            >Review {quantity(queued, 'route')}<ArrowRight size={17} /></button
          >{/if}
      {:else if onnext && !failed && !pending}
        <button class="primary" onclick={onnext}>Next route</button>
      {/if}
    {/if}
  {/snippet}
</Modal>

<style>
  .phase {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 12px;
    padding: 20px 0;
  }
  .phase span {
    color: var(--slate);
  }
  progress {
    grid-column: span 2;
    width: 100%;
    height: 8px;
    accent-color: var(--moss);
    border: none;
  }
  progress[value] {
    appearance: none;
    border-radius: 4px;
    overflow: hidden;
    background: var(--rule);
  }
  progress::-webkit-progress-bar {
    background: var(--rule);
  }
  progress::-webkit-progress-value {
    background: var(--moss);
    border-radius: 4px;
  }
  section {
    display: flex;
    gap: 14px;
    padding-top: 16px;
    margin-top: 16px;
    border-top: 1px solid var(--rule);
  }
  section :global(svg) {
    flex: none;
    color: var(--moss);
    margin-top: 3px;
  }
  section h3 {
    margin-bottom: 5px;
  }
  [role='alert'] {
    color: #a1272b;
    margin-top: 12px;
  }
</style>
