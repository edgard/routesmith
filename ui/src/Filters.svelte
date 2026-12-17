<script lang="ts">
  import type { Query } from './types'
  let {
    query = $bindable(),
    imperial,
    sports,
    compact = false,
  }: { query: Query; imperial: boolean; sports: string[]; compact?: boolean } = $props()
</script>

<div class="filters" class:compact>
  <select aria-label="Sport" bind:value={query.sport}>
    <option value="">All sports</option>{#each sports as sport}<option>{sport}</option>{/each}
  </select>
  <select aria-label="Distance" bind:value={query.distance}
    ><option value="">Any distance</option><option value="lt30">Under {imperial ? '18.6 mi' : '30 km'}</option
    ><option value="lt50">Under {imperial ? '31.1 mi' : '50 km'}</option><option value="ge50"
      >{imperial ? '31.1 mi' : '50 km'} or more</option
    ></select
  >
  <select aria-label="Ascent" bind:value={query.ascent}
    ><option value="">Any ascent</option><option value="lt500">Under {imperial ? '1,640 ft' : '500 m'}</option
    ><option value="ge500">{imperial ? '1,640 ft' : '500 m'} or more</option></select
  >
  <select aria-label="Review status" bind:value={query.status}>
    <option value="">All statuses</option><option value="suggestion">Suggestions</option><option
      value="protected">Protected titles</option
    ><option value="duplicate">Exact copies</option><option value="unanalyzed">Not analyzed</option>
  </select>
  <label class="center"><input type="checkbox" bind:checked={query.near} /> Near home</label>
</div>

<style>
  .filters {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  select {
    flex: 1;
    max-width: 210px;
  }
  .compact {
    display: grid;
    grid-template-columns: 1fr 1fr;
  }
  .compact select {
    max-width: none;
  }
</style>
