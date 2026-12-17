<script lang="ts">
  import {
    List,
    LayoutGrid,
    Map as MapIcon,
    RefreshCw,
    Search,
    SlidersHorizontal,
    ArrowDownUp,
    FolderCog,
    ChevronDown,
    X,
  } from '@lucide/svelte'
  import { orders, blank } from './library'
  import type { View, Query } from './types'
  import Filters from './Filters.svelte'
  let {
    query = $bindable(),
    sort = $bindable(),
    view,
    onview,
    busy,
    onrefresh,
    onorganize,
    onsave,
    sports,
    imperial,
  }: {
    query: Query
    sort: number
    view: View
    onview: (view: View) => void
    busy: boolean
    onrefresh: () => void
    onorganize: () => void
    onsave: () => void
    sports: string[]
    imperial: boolean
  } = $props()
  let filters = $state(false)
  let input: HTMLInputElement
  const searchHint = 'Search routes, places or tags'
  let inputWidth = $state(0)
  let hintWidth = $state(0)
  const modes = [
    { value: 'list', title: 'List', icon: List },
    { value: 'grid', title: 'Grid', icon: LayoutGrid },
    { value: 'map', title: 'Map', icon: MapIcon },
  ] as const
  const filtering = $derived(!!(query.sport || query.status || query.ascent || query.distance || query.near))
  function keys(e: KeyboardEvent) {
    if (document.querySelector('dialog[open]')) return
    if (e.key === '/' && !e.metaKey && !e.ctrlKey && !(e.target instanceof HTMLInputElement)) {
      e.preventDefault()
      input.focus()
    }
    if (e.key === 'Escape') {
      if (filters) {
        filters = false
        e.stopImmediatePropagation()
      } else if (query.search || filtering) {
        query = blank(query.base)
        e.stopImmediatePropagation()
      }
    }
  }
</script>

<svelte:window onkeydown={keys} />
<div class="tools">
  <label class="search"
    ><Search size={16} /><span aria-hidden="true" class="hint" bind:offsetWidth={hintWidth}>{searchHint}</span
    ><input
      aria-label="Search routes"
      title={searchHint}
      placeholder={hintWidth && inputWidth > hintWidth ? searchHint : 'Search'}
      bind:clientWidth={inputWidth}
      bind:this={input}
      bind:value={query.search}
    />{#if query.search}<button aria-label="Clear search" onclick={() => (query.search = '')}
        ><X size={15} /></button
      >{:else}<kbd>/</kbd>{/if}</label
  >
  <button
    class="command"
    class:enabled={filters || filtering}
    aria-expanded={filters}
    aria-label="Filters"
    onclick={() => (filters = !filters)}><SlidersHorizontal size={16} /><span>Filters</span></button
  >
  <label class="sort" title={orders[sort]}
    ><ArrowDownUp size={16} /><span>{sort ? orders[sort] : 'Sort'}</span><select
      aria-label="Sort routes"
      bind:value={sort}
      >{#each orders as title, i}<option value={i}>{title}</option>{/each}</select
    ></label
  >
  <button class="tool" aria-label="Refresh" disabled={busy} onclick={onrefresh}
    ><RefreshCw size={16} /><span>Refresh</span></button
  >
  <button class="tool" aria-label="Organize" onclick={onorganize}
    ><FolderCog size={16} /><span>Organize</span></button
  >
  <div class="modes" role="group" aria-label="Library view">
    {#each modes as mode}
      <button aria-pressed={view === mode.value} aria-label={mode.title} onclick={() => onview(mode.value)}
        ><mode.icon size={16} /><span>{mode.title}</span></button
      >
    {/each}
  </div>
</div>
{#if filters}
  <div class="filterrow">
    <Filters bind:query {sports} {imperial} />
    <button class="link" onclick={() => (query = blank(query.base))}>Reset</button>
    <button class="link" onclick={onsave}>Save smart folder</button>
  </div>
{/if}

<style>
  .tools,
  .filterrow {
    margin: 0 var(--pad);
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .tools {
    min-height: var(--tools);
  }
  .filterrow {
    flex-wrap: wrap;
    padding-bottom: 10px;
  }
  .tools > * {
    flex: none;
  }
  .search,
  .sort {
    display: flex;
    align-items: center;
    gap: 10px;
    position: relative;
  }
  .tools .search {
    flex: 1;
    min-width: 120px;
    height: 40px;
    padding: 0 12px;
    color: var(--slate);
    border-radius: 11px;
    background: var(--tint);
    margin-right: 7px;
  }
  .search:focus-within,
  .sort:focus-within {
    outline: 2px solid var(--moss);
  }
  .tools .search input {
    padding: 0;
    min-width: 0;
    width: 100%;
    border: 0;
    background: transparent;
    outline: 0;
    color: var(--ink);
    font-weight: 500;
  }
  .search input::placeholder {
    color: var(--slate);
  }
  .search .hint {
    position: absolute;
    visibility: hidden;
    white-space: nowrap;
    font-weight: 500;
  }
  kbd {
    background: var(--paper);
    border-radius: 4px;
    padding: 0 5px;
    border: 1px solid var(--rule);
    font: 500 12px/18px var(--mono);
  }
  .tool,
  .sort {
    min-height: 40px;
    padding: 0 10px;
    font-weight: 650;
    border-radius: 8px;
  }
  .sort select {
    position: absolute;
    inset: 0;
    opacity: 0;
    width: 100%;
    cursor: pointer;
  }
  .modes {
    display: flex;
    background: var(--tint);
    border-radius: 12px;
    padding: 4px;
    margin-left: 10px;
  }
  .modes button {
    min-height: 36px;
    border-radius: 8px;
    color: var(--slate);
    padding: 4px 14px;
    gap: 8px;
  }
  .modes button[aria-pressed='true'],
  .tools button.enabled {
    color: white;
    background: var(--pine);
  }
  @media (max-width: 1439px) {
    .tool,
    .sort,
    .tools .command,
    .modes button {
      padding-inline: 8px;
    }
    .tools {
      gap: 4px;
    }
  }
  @media (max-width: 1220px) {
    .tools span {
      display: none;
    }
    .modes button {
      padding: 0 14px;
    }
    .tools button,
    .sort {
      padding-inline: 12px;
    }
  }
  @media (min-width: 1000px) and (max-width: 1199px) {
    .tools span {
      display: inline;
    }
    .tools button,
    .modes button,
    .sort {
      padding-inline: 8px;
    }
  }
</style>
