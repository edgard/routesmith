<script lang="ts">
  import { ArrowRight } from '@lucide/svelte'
  import { distance } from './geo'
  import Modal from './Modal.svelte'
  import type { Pair, Route } from './types'

  let {
    pairs,
    target,
    allowed,
    imperial,
    close,
    oncompare,
    onrevoke,
  }: {
    pairs: Pair[]
    target: { keeper: string; copy: string }
    allowed: boolean
    imperial: boolean
    close: () => void
    oncompare: (p: Pair) => void
    onrevoke: () => void
  } = $props()

  const pair = $derived(pairs.find((p) => p.keeper.id === target.keeper && p.copy.id === target.copy))
  const note = (route: Route) =>
    [
      route.visibility,
      route.stops.length + (route.stops.length === 1 ? ' stop' : ' stops'),
      route.description && 'Description',
      'ID ' + route.id,
    ]
      .filter(Boolean)
      .join(' · ')

  function differences({ keeper, copy }: Pair) {
    const fields = []
    if (keeper.title !== copy.title) fields.push('titles')
    if (keeper.visibility !== copy.visibility) fields.push('visibility')
    if (JSON.stringify(keeper.stops) !== JSON.stringify(copy.stops)) fields.push('stops')
    if (keeper.description !== copy.description) fields.push('notes')
    return fields.length
      ? ' Their ' +
          new Intl.ListFormat('en').format(fields) +
          (fields.length === 1 && fields[0] === 'visibility' ? ' differs.' : ' differ.')
      : ''
  }
</script>

{#if pair}
  <Modal
    compact
    eyebrow="Duplicates / One match"
    title={pair.keeper.description === pair.copy.description
      ? 'Same track, two copies'
      : 'Same track, different notes'}
    description={'Both copies follow the same ' +
      distance(pair.keeper.distance, imperial) +
      ' route.' +
      differences(pair)}
    {close}
  >
    {#each [pair.keeper, pair.copy] as route, index (route.id)}
      <div class="record">
        <div>
          <strong>{route.title || 'Untitled route'}</strong>
          <p>{note(route)}</p>
        </div>
        <span>{index ? 'Older' : 'Keep'}</span>
      </div>
    {/each}
    <p class="policy">
      Keeping both skips this review only.
      {#if allowed}
        Automatic deletion is on. The next Full Auto run can permanently remove the older copy.
        <button class="link" onclick={onrevoke}>Turn off deletion</button>
      {:else}
        Automatic deletion is off. Turning it on allows Full Auto to remove the older copy.
      {/if}
    </p>
    {#snippet actions()}
      <button class="link" onclick={close}>Keep both for now</button>
      <button class="primary" onclick={() => pair && oncompare(pair)}
        >Compare copies <ArrowRight size={16} /></button
      >
    {/snippet}
  </Modal>
{:else}
  <Modal
    compact
    eyebrow="Duplicates"
    title="This pair is no longer available"
    description="The active matches changed. No other pair was selected."
    {close}
  >
    {#snippet actions()}<button class="primary" onclick={close}>Done</button>{/snippet}
  </Modal>
{/if}

<style>
  .record {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 20px;
    border-bottom: 1px solid var(--rule);
    padding: 16px 0;
  }
  .record:not(.record + .record) {
    margin-top: 24px;
    border-top: 1px solid var(--rule);
  }
  .record > div {
    min-width: 0;
  }
  .record strong {
    font-size: 0.9375rem;
  }
  p {
    color: var(--slate);
    margin-top: 4px;
  }
  .policy {
    margin-top: 16px;
  }
</style>
