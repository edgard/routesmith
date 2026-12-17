<script lang="ts">
  import type { Entry, Snapshot } from './types'
  import { quantity } from './maintenance'
  let { run, snapshot }: { run: Entry; snapshot: Snapshot } = $props()
  const gaps = $derived(Object.entries(run.gaps ?? {}))
  const titles = $derived(new Map(snapshot.inventory.routes.map((route) => [route.id, route.title])))
</script>

{#if gaps.length}
  <section aria-label="Deferred routes">
    <h3>{quantity(gaps.length, 'route')} with incomplete evidence</h3>
    <p>
      These fields were skipped. Check your map services and retry analysis when more information is
      available.
    </p>
    {#each gaps as [id, items] (id)}
      <h4>{titles.get(id) || 'Route'} · ID {id}</h4>
      <ul>
        {#each items as item}<li>{item}</li>{/each}
      </ul>
    {/each}
  </section>
{/if}

<style>
  section {
    margin-top: 16px;
    border-top: 1px solid var(--rule);
    padding: 16px 0;
  }
  h4 {
    margin-top: 12px;
  }
  ul {
    padding-left: 22px;
  }
  li,
  p {
    color: var(--slate);
    margin-top: 4px;
  }
</style>
