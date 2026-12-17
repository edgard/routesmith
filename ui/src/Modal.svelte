<script lang="ts">
  import { onMount, type Snippet } from 'svelte'
  let {
    title,
    eyebrow,
    description = '',
    children,
    actions,
    close,
    wide = false,
    compact = false,
    destructive = false,
  }: {
    title: string
    eyebrow: string
    description?: string
    children?: Snippet
    actions: Snippet
    close: () => void
    wide?: boolean
    compact?: boolean
    destructive?: boolean
  } = $props()
  let dialog: HTMLDialogElement
  onMount(() => {
    const origin = document.activeElement
    dialog.showModal()
    const target = dialog.querySelector<HTMLElement>(
      destructive ? 'footer button:first-child' : 'input:not([type=hidden]),select',
    )
    target?.focus()
    return () => {
      dialog.close()
      if (origin instanceof HTMLElement) origin.focus()
    }
  })
</script>

<dialog
  bind:this={dialog}
  class:wide
  class:compact
  aria-label={title}
  oncancel={(e) => {
    e.preventDefault()
    close()
  }}
>
  <section>
    <div class="kicker muted">{eyebrow}</div>
    <h2 aria-live="polite">{title}</h2>
    {#if description}<p>{description}</p>{/if}
    {#if children}{@render children()}{/if}
  </section>
  <footer>{@render actions()}</footer>
</dialog>

<style>
  dialog {
    margin: auto;
    padding: 0;
    border: none;
    border-radius: 16px;
    width: min(560px, 94vw);
    max-height: calc(100dvh - 48px);
    background: var(--paper);
    color: var(--ink);
    box-shadow: 0 12px 64px #04282044;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  dialog.wide {
    width: min(670px, 94vw);
  }
  dialog.compact {
    width: min(520px, 94vw);
  }
  dialog::backdrop {
    background: #012c26a3;
  }
  h2 {
    font-size: 1.75rem;
    line-height: 1.22;
    letter-spacing: -0.035em;
    font-weight: 760;
    margin: 12px 0;
  }
  section {
    padding: 32px 32px 0;
    overflow: auto;
    min-height: 0;
    overflow-wrap: anywhere;
  }
  p {
    white-space: pre-line;
    font-size: 0.9375rem;
  }
  section :global(:focus-visible) {
    scroll-margin-block: 12px;
  }
  footer {
    display: flex;
    gap: 16px;
    justify-content: flex-end;
    align-items: center;
    padding: 24px 32px 32px;
    flex-wrap: wrap;
    flex-shrink: 0;
  }
</style>
