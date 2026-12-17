<script lang="ts">
  import {
    Library,
    Zap,
    Route,
    Heart,
    Archive,
    FolderSearch,
    Folder,
    Tag,
    Copy,
    History,
    Settings,
    Plus,
    X,
  } from '@lucide/svelte'
  import mark from './mark.svg'
  import type { LibraryIndex } from './library'
  import type { Collection, Page } from './types'
  let {
    lib,
    page,
    base,
    onchoose,
    onpage,
    oncreate,
    close,
  }: {
    lib: LibraryIndex
    page: Page
    base: string
    onchoose: (id: string) => void
    onpage: (p: Page) => void
    oncreate: (kind: Collection['kind']) => void
    close: () => void
  } = $props()
  const groups = [
    { kind: 'smart', label: 'Smart folders', icon: FolderSearch },
    { kind: 'folder', label: 'Folders', icon: Folder },
    { kind: 'tag', label: 'Tags', icon: Tag },
  ] as const
</script>

<nav aria-label="Routesmith">
  <div class="brand" data-tauri-drag-region={'__ROUTESMITH_OVERLAY__' in window ? 'deep' : undefined}>
    <img src={mark} width="41" alt="" /><span>Routesmith</span><button aria-label="Close menu" onclick={close}
      ><X size={20} /></button
    >
  </div>
  <div class="modes" role="group" aria-label="Workspace">
    <button
      aria-current={page === 'library' || page === 'review' || page === 'inspect' ? 'true' : undefined}
      onclick={() => onpage('library')}><Library size={16} />Library</button
    >
    <button aria-current={page === 'auto' ? 'true' : undefined} onclick={() => onpage('auto')}
      ><Zap size={16} />Full Auto</button
    >
  </div>
  {#snippet shelf(id: string, Icon: typeof Route)}
    <button
      class="shelf"
      aria-current={(page === 'library' || page === 'review') && base === id ? 'page' : undefined}
      onclick={() => onchoose(id)}
      ><Icon size={18} /><span title={lib.labels[id]}>{lib.labels[id]}</span><small
        >{lib.buckets.get(id)?.length ?? 0}</small
      ></button
    >
  {/snippet}
  <div class="collections">
    {@render shelf('all', Route)}{@render shelf('favorites', Heart)}{@render shelf('archive', Archive)}
    {#each groups as group}
      <div class="group kicker">
        {group.label}<button
          title={'New ' + group.label.slice(0, -1).toLowerCase()}
          aria-label={'New ' + group.label.slice(0, -1).toLowerCase()}
          onclick={() => oncreate(group.kind)}><Plus size={16} /></button
        >
      </div>
      {#if group.kind === 'smart'}
        {@render shelf('near', FolderSearch)}{@render shelf('gravel', FolderSearch)}{@render shelf(
          'unfiled',
          FolderSearch,
        )}
      {/if}
      {#each lib.collections.filter((c) => c.kind === group.kind) as c (c.id)}
        {@render shelf(c.id, group.icon)}
      {/each}
    {/each}
  </div>
  <div class="utilities">
    <button aria-current={page === 'duplicates' ? 'page' : undefined} onclick={() => onpage('duplicates')}
      ><Copy size={18} /> Duplicates {#if lib.pairs.length}<b>{lib.pairs.length}</b>{/if}</button
    >
    <button aria-current={page === 'history' ? 'page' : undefined} onclick={() => onpage('history')}
      ><History size={18} /> History</button
    >
    <button aria-current={page === 'settings' ? 'page' : undefined} onclick={() => onpage('settings')}
      ><Settings size={18} /> Settings</button
    >
  </div>
</nav>

<style>
  nav {
    --focus: var(--accent);
    display: flex;
    flex-direction: column;
    padding: 0 18px;
    height: 100dvh;
    width: var(--rail);
    background: var(--pine);
    color: white;
    flex: none;
  }
  nav :focus-visible {
    outline-color: var(--accent);
    outline-offset: -2px;
  }
  .brand img {
    flex: none;
    margin-inline: 5.5px;
  }
  :global(.mac-overlay) .brand {
    padding-block: 34px 14px;
    user-select: none;
  }
  .brand {
    display: flex;
    gap: 8px;
    align-items: center;
    min-height: 96px;
    padding-left: 4px;
  }
  .brand span {
    transform: skewX(-11deg);
    font-size: 1.75rem;
    letter-spacing: -0.045em;
    font-weight: 900;
  }
  .brand button {
    display: none;
    margin-left: auto;
  }
  .modes {
    display: grid;
    grid-template-columns: 1fr 1fr;
    padding: 4px;
    border-radius: 12px;
    background: #ffffff25;
    gap: 4px;
    margin-bottom: 16px;
  }
  .modes button {
    min-height: 40px;
    color: var(--mist);
    border-radius: 9px;
    gap: 8px;
  }
  .modes [aria-current] {
    background: var(--paper);
    color: var(--pine);
  }
  .collections {
    flex: 1;
    overflow-y: auto;
    scrollbar-width: thin;
    padding-bottom: 8px;
  }
  .shelf,
  .utilities button {
    justify-content: start;
    padding: 4px 12px;
    width: 100%;
    gap: 16px;
    min-height: 40px;
    border-radius: 10px;
    font-size: 0.9375rem;
    font-weight: 540;
  }
  .shelf span {
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
  }
  small {
    font-size: 0.8125rem;
    margin-left: auto;
    color: var(--mist);
  }
  .shelf :global(svg) {
    color: var(--mist);
  }
  .group {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 10px;
    min-height: 40px;
    color: #a6c6bd;
    padding-left: 12px;
  }
  .group button {
    width: 44px;
    height: 36px;
    border-radius: 10px;
  }
  .utilities {
    border-top: 1px solid #ffffff24;
    color: var(--mist);
    padding: 12px 0 18px;
  }
  .utilities button {
    min-height: 47px;
  }
  .utilities b {
    margin-left: auto;
    background: var(--accent);
    color: var(--pine);
    font-size: 0.8125rem;
    border-radius: 20px;
    min-width: 21px;
    padding: 2px 6px;
  }
  nav button[aria-current='page'] {
    background: #10564a;
    color: white;
  }
  nav [aria-current='page'] :global(svg) {
    color: var(--accent);
  }
  @media (max-width: 1439px), (max-height: 850px) {
    nav {
      padding: 0 12px;
    }
    .brand {
      min-height: 76px;
    }
    .brand span {
      font-size: 1.55rem;
    }
    .modes {
      margin-bottom: 8px;
    }
    .shelf {
      min-height: 34px;
    }
    .group {
      min-height: 32px;
      margin-top: 4px;
    }
    .utilities {
      padding: 8px 0;
    }
    .utilities button {
      min-height: 40px;
    }
  }
  @media (max-width: 1199px) {
    nav {
      width: min(304px, 95vw);
    }
    .brand button {
      display: flex;
      width: 40px;
      height: 40px;
    }
  }
</style>
