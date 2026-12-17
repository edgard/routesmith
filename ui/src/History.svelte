<script lang="ts">
  import Coverage from './Coverage.svelte'
  import Modal from './Modal.svelte'
  import { hasTrack } from './geo'
  import { ArrowLeft, CircleCheck, History as Clock, Undo2, ShieldCheck, TriangleAlert } from '@lucide/svelte'
  import type { Entry, Snapshot, EditField } from './types'
  import type { Plan } from './bridge'
  import {
    changes,
    cost,
    date,
    fieldNames,
    outcome,
    quantity,
    restorable,
    summary,
    usage,
  } from './maintenance'

  let {
    snapshot,
    onpair,
    onback,
    runId = $bindable(null),
    writable,
    onrestore,
    onresolve,
  }: {
    snapshot: Snapshot
    onpair: () => void
    onback: () => void
    runId: string | null
    writable: boolean
    onrestore: (action: Plan) => void
    onresolve: (run: string, end: boolean) => void
  } = $props()
  let restoring = $state(false)
  let ids = $state<string[]>([])
  let fields = $state<EditField[]>([])
  let acceptArchive = $state(false)
  const latest = $derived(snapshot.history[0])
  const selected = $derived(snapshot.history.find((item) => item.id === runId))
  const original = $derived(snapshot.history.find((item) => item.id === selected?.parent))
  const pending = $derived(snapshot.history.find((item) => ['unresolved', 'paused'].includes(item.status)))
  const resume = $derived(selected?.status === 'paused')
  const missingTracks = $derived(
    new Set(snapshot.inventory.routes.filter((route) => !hasTrack(route)).map((route) => route.id)),
  )
  const availableEdits = (run: Entry) => restorable(run).filter((edit) => !missingTracks.has(edit.id))
  const candidates = $derived(selected ? availableEdits(selected) : [])
  const options = $derived([...new Map(candidates.map((c) => [c.id, c])).values()])
  const available = $derived([
    ...new Set(candidates.map((c) => c.field).filter((f): f is EditField => f !== 'deletion')),
  ])
  const included = $derived(
    candidates.filter((c) => ids.includes(c.id) && c.field !== 'deletion' && fields.includes(c.field)),
  )
  const archived = $derived(
    options.filter(
      (c) => included.some((i) => i.id === c.id) && snapshot.organization.assignments[c.id]?.archived,
    ),
  )
  const activePairs = $derived(snapshot.pairs.length)
  function details(run: Entry | null) {
    restoring = false
    runId = run?.id ?? null
  }
  function choose(run: Entry) {
    runId = run.id
    ids = options.map((item) => item.id)
    fields = [...available]
    acceptArchive = false
    restoring = true
  }
  function preview() {
    if (!selected || !included.length || !writable || (archived.length && !acceptArchive)) return
    const plan: Plan = {
      type: 'restore',
      run: selected.id,
      resume,
      ids: [...new Set(included.map((item) => item.id))],
      fields: fields.slice(),
    }
    details(null)
    onrestore(plan)
  }
  function resolve(end: boolean) {
    if (!selected) return
    const run = selected.id
    details(null)
    onresolve(run, end)
  }
</script>

{#snippet status(run: Entry)}
  <span class="center muted"
    >{#if ['completed', 'unchanged'].includes(run.status) || !run.status}<CircleCheck
        size={16}
      />{:else}<TriangleAlert size={16} />{/if}{outcome(run)}</span
  >
{/snippet}
<div class="scroll">
  {#if pending}
    <div class="row pending">
      <div>
        <h3>{pending.status === 'paused' ? 'Restore paused' : 'Check the last request'}</h3>
        <p>Inspect this run before starting more changes. Nothing will automatically resume it.</p>
      </div>
      <button class="command" onclick={() => details(pending)}>Review recovery</button>
    </div>
  {/if}
  {#if latest}
    <div class="section">
      <h2>Latest run</h2>
      <button class="link" onclick={() => details(latest)}>Run details</button>
    </div>
    <dl class="metrics">
      <div>
        <dt>Checked</dt>
        <dd><strong>{latest.checked}</strong> {latest.checked === 1 ? 'route' : 'routes'}</dd>
      </div>
      <div>
        <dt>Updated</dt>
        <dd><strong>{latest.updated ?? 0}</strong> {latest.updated === 1 ? 'route' : 'routes'}</dd>
      </div>
      <div>
        <dt>Deleted</dt>
        <dd><strong>{latest.deleted ?? 0}</strong> {latest.deleted === 1 ? 'route' : 'routes'}</dd>
      </div>
      <div>
        <dt>AI requests</dt>
        <dd><strong>{latest.requests ?? 0}</strong> {latest.requests === 1 ? 'request' : 'requests'}</dd>
      </div>
      <div>
        <dt>Estimated cost</dt>
        <dd>
          {#if latest.requests && latest.cost != null}<strong>${latest.cost.toFixed(3)}</strong> USD{:else}{cost(
              latest,
            )}{/if}
        </dd>
      </div>
    </dl>
    <div class="row">
      <div>
        <h3>{date.format(latest.at)} · {latest.source}</h3>
        <p>{latest.message || changes(latest)}</p>
        <p><span>{latest.archived} skipped</span> in Archive · {latest.deferred || 0} deferred</p>
      </div>
      {@render status(latest)}
      {#if availableEdits(latest).length && !pending}
        <button class="command" disabled={!writable} onclick={() => choose(latest)}
          ><Undo2 size={16} />Restore changes…</button
        >
      {/if}
    </div>
  {:else}
    <div class="empty">
      <Clock size={30} />
      <h2>No runs yet</h2>
      <p>After a check, review the results here. Browsing your library doesn’t start a run.</p>
    </div>
  {/if}
  {#if activePairs}
    <div class="row">
      <div>
        <h3>{quantity(activePairs, 'pair')} {activePairs === 1 ? 'needs' : 'need'} review</h3>
        <p>These exact matches are still active in your library.</p>
      </div>
      <button class="link" onclick={onpair}>Compare copies</button>
    </div>
  {/if}
  {#if snapshot.history.length > 1}
    <div class="section"><h2>Earlier runs</h2></div>
    {#each snapshot.history.slice(1) as run (run.id)}
      <div class="row" role="group" aria-label={date.format(run.at) + ' · ' + run.source}>
        <div>
          <h3>{date.format(run.at)} · {run.source}</h3>
          <p>{changes(run)} · {usage(run)}</p>
        </div>
        {@render status(run)}
        <button class="link" onclick={() => details(run)}>Run details</button>
      </div>
    {/each}
  {/if}
</div>
<footer class="footer">
  <span class="note"
    ><ShieldCheck size={17} />Changed routes and conflicting titles are skipped during a restore.</span
  >
  <button class="primary" onclick={onback}><ArrowLeft size={17} />Back to library</button>
</footer>

{#if selected}
  {@const run = selected}
  {#if restoring}
    <Modal
      title={resume ? 'Resume this restore?' : 'Restore earlier values?'}
      eyebrow={'History / Account ' + snapshot.account}
      close={() => details(null)}
      description="Choose the routes and fields to restore. Changed values and conflicting titles are skipped. Deleted routes cannot be recovered."
    >
      <h3 class="sub">Fields</h3>
      {#each available as field}
        <label
          ><input
            type="checkbox"
            value={field}
            bind:group={fields}
            onchange={() => (acceptArchive = false)}
          />
          <span
            ><b>{fieldNames[field]}</b><small
              >{field === 'title'
                ? 'Keep restored names protected until track or sport changes.'
                : 'Pause description and stop updates until track or sport changes.'}</small
            ></span
          ></label
        >
      {/each}
      <h3 class="sub">Routes</h3>
      {#each options as item (item.id)}
        <label
          ><input type="checkbox" value={item.id} bind:group={ids} onchange={() => (acceptArchive = false)} />
          <span
            ><b>{item.title}</b><small
              >ID {item.id} · {candidates
                .filter((c) => c.id === item.id)
                .map((c) => fieldNames[c.field])
                .join(' · ')}</small
            ></span
          ></label
        >
      {/each}
      {#if archived.length}
        <label
          ><input type="checkbox" bind:checked={acceptArchive} />
          <span
            >Allow this restore in Archive for {archived.map((item) => item.title).join(', ')}.
            <small>These routes stay archived. Future automatic edits remain off for them.</small></span
          ></label
        >
      {/if}
      <p role="status">{summary(included)}</p>
      {#snippet actions()}
        <button class="link" onclick={() => (restoring = false)}>Cancel</button>
        <button
          class="primary"
          disabled={!included.length || !writable || (!!archived.length && !acceptArchive)}
          onclick={preview}>Preview restore</button
        >
      {/snippet}
    </Modal>
  {:else}
    <Modal
      eyebrow={run.source + ' / ' + date.format(run.at)}
      title={outcome(run)}
      wide
      close={() => details(null)}
    >
      <div class="body">
        <p>{run.message || changes(run)}</p>
        <dl>
          <div>
            <dt>Run ID</dt>
            <dd>{run.id}</dd>
          </div>
          <div>
            <dt>Routes</dt>
            <dd>{changes(run)}</dd>
          </div>
          <div>
            <dt>Skipped</dt>
            <dd>{run.archived} archived · {run.deferred || 0} deferred</dd>
          </div>
          <div>
            <dt>Exact matches at the time</dt>
            <dd>{quantity(run.pairs, 'pair')}</dd>
          </div>
          <div>
            <dt>Estimated cost</dt>
            <dd>{usage(run)}</dd>
          </div>
          {#if run.requests}<div>
              <dt>Tokens</dt>
              <dd>{run.input_tokens} input · {run.output_tokens} output</dd>
            </div>{/if}
        </dl>
        <Coverage {run} {snapshot} />
        {#if original}<button class="link" onclick={() => original && details(original)}
            >Original run · {original.id}</button
          >{/if}
        {#each run.changes ?? [] as change}
          <section>
            <h3>{change.title} · {fieldNames[change.field]}</h3>
            <p>
              ID {change.id} · {change.status}{snapshot.organization.assignments[change.id]?.archived
                ? ' · Archived'
                : ''}
            </p>
            {#if change.status === 'skipped'}
              <p>{change.after || 'No change was sent.'}</p>
            {:else}
              <p>
                {change.before || 'Empty'} → {change.after ||
                  (['applied', 'restored'].includes(change.status) ? 'Empty' : 'Unverified')}
              </p>
            {/if}
            {#if change.field === 'deletion' && change.status === 'applied'}<small
                >Deletion cannot be undone.</small
              >{/if}
          </section>
        {/each}
        {#if candidates.length < restorable(run).length}
          <p>Some tracks are unavailable. Refresh to verify the track before restoring those edits.</p>
        {:else if !candidates.length && !['paused', 'unresolved'].includes(run.status)}<p>
            No reversible edits remain for this run.
          </p>{/if}
        {#if candidates.length}
          <p>{summary(candidates)} available to {resume ? 'resume' : 'restore'}.</p>
          {#if !writable}<p>Wait for other work to finish or refresh the library before restoring.</p>{/if}
        {/if}
        {#if activePairs && run.pairs}<button
            class="link"
            onclick={() => {
              details(null)
              onpair()
            }}>Compare copies</button
          >{/if}
      </div>
      {#snippet actions()}
        <button class="link" onclick={() => details(null)}>Close</button>
        {#if run.status === 'unresolved'}
          <button class="primary" onclick={() => resolve(false)}>Check status</button>
        {:else if resume}
          <button class="link" disabled={!writable} onclick={() => resolve(true)}>End remaining work</button>
          <button class="primary" disabled={!writable || !candidates.length} onclick={() => choose(run)}
            >Resume restore…</button
          >
        {:else if candidates.length && !pending}
          <button class="primary" disabled={!writable} onclick={() => choose(run)}>Restore changes…</button>
        {/if}
      {/snippet}
    </Modal>
  {/if}
{/if}

<style>
  .section,
  .row,
  .body dl div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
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
  .row > div {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .row button,
  .row span {
    flex-shrink: 0;
  }
  .metrics {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    align-items: center;
    min-height: 96px;
    padding-block: 8px;
    border-top: 1px solid var(--rule);
  }
  dt {
    color: var(--slate);
    font-weight: 500;
  }
  .metrics dt {
    font-size: 0.8125rem;
  }
  .metrics strong {
    font-size: 1.75rem;
    letter-spacing: -0.05em;
    font-weight: 780;
    margin-right: 2px;
  }
  dd {
    font-weight: 600;
  }
  .empty {
    display: grid;
    justify-items: center;
    text-align: center;
    gap: 10px;
    margin: 13vh auto;
  }
  .empty :global(svg) {
    color: var(--moss);
  }
  .body {
    overflow-wrap: anywhere;
    font-size: 0.9375rem;
  }
  .body dl {
    margin-block: 18px;
  }
  .body dl div {
    min-height: 48px;
    border-top: 1px solid var(--rule);
  }
  .body dd {
    text-align: right;
  }
  @media (max-width: 46rem) {
    .section,
    .row {
      flex-wrap: wrap;
    }
    .metrics {
      grid-template-columns: 1fr;
      gap: 12px;
    }
  }
  .pending {
    background: var(--tint);
    padding-inline: 16px;
    border: 0;
    border-radius: 12px;
  }
  .sub {
    margin-top: 20px;
  }
  section,
  label {
    border-top: 1px solid var(--rule);
    padding-block: 14px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 14px;
    cursor: pointer;
  }
  small {
    display: block;
    color: var(--slate);
    font-size: 0.875rem;
  }
  @media (max-width: 76rem) {
    .metrics {
      grid-template-columns: repeat(3, minmax(0, 1fr));
      row-gap: 12px;
    }
  }
</style>
