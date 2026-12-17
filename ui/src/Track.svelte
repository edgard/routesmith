<script lang="ts">
  import type { Route } from './types'
  import { elevation, measure, projection, trace } from './geo'

  let {
    route,
    profile = false,
    selected = false,
  }: {
    route: Route
    profile?: boolean
    selected?: boolean
  } = $props()

  const chart = $derived(profile ? elevation(measure(route)) : null)
  const line = $derived(profile ? '' : trace(route, projection([route], 58, 42, 4).project))
  const label = $derived(profile ? 'Elevation profile' : 'Route trace')
</script>

{#if chart?.stroke}
  <svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={label}>
    <path d={chart.fill} fill="#e1ead6" />
    <path
      d={chart.stroke}
      fill="none"
      stroke="#286b5a"
      stroke-width="1.8"
      vector-effect="non-scaling-stroke"
      stroke-linejoin="round"
    />
  </svg>
{:else if line}
  <svg viewBox="0 0 58 42" role="img" aria-label={label}>
    <path
      d={line}
      fill="none"
      stroke={selected ? 'var(--accent)' : 'var(--moss)'}
      stroke-width="2.1"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
{:else}
  <span role="img" title={label + ' unavailable'} aria-label={label + ' unavailable'}>—</span>
{/if}

<style>
  svg,
  span {
    width: 100%;
    height: 100%;
    display: block;
  }
  span {
    display: grid;
    place-items: center;
  }
</style>
