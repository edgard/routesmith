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
  const descriptionId = $props.id()
  // Keep the initial announcement short. The complete preview, including
  // identifiers and before/after values, stays in the dialog's reading order.
  const concise = $derived(description && !description.includes('\n') && description.length <= 160)
  let dialog: HTMLDialogElement
  let body: HTMLElement
  let content: HTMLElement
  let scrollable = $state(false)
  function scrollDetails(event: KeyboardEvent) {
    // Some WebViews scroll the document instead of the newly focused region.
    // Preserve native shortcuts and the behavior of controls inside the body.
    if (
      event.target !== body ||
      event.defaultPrevented ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey ||
      (event.key !== 'Home' && event.key !== 'End')
    )
      return
    event.preventDefault()
    body.scrollTop = event.key === 'Home' ? 0 : body.scrollHeight
  }
  onMount(() => {
    const origin = document.activeElement
    dialog.showModal()
    // Both the available height and the contents can change while a dialog is open.
    const observer = new ResizeObserver(() => {
      scrollable = body.scrollHeight > body.clientHeight
    })
    observer.observe(body)
    observer.observe(content)
    const target = dialog.querySelector<HTMLElement>(
      destructive ? 'footer button:first-child' : 'input:not([type=hidden]),select',
    )
    target?.focus()
    return () => {
      observer.disconnect()
      dialog.close()
      if (origin instanceof HTMLElement) origin.focus()
    }
  })
</script>

<dialog
  bind:this={dialog}
  onkeydown={scrollDetails}
  class:wide
  class:compact
  aria-label={title}
  aria-describedby={concise ? descriptionId : undefined}
  oncancel={(e) => {
    e.preventDefault()
    close()
  }}
>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (An overflowing warning needs a keyboard scroll target separate from the fixed actions.) -->
  <section
    bind:this={body}
    aria-label={scrollable ? 'Dialog details' : undefined}
    tabindex={scrollable ? 0 : undefined}
  >
    <div bind:this={content}>
      <div class="kicker muted">{eyebrow}</div>
      <h2 aria-live="polite">{title}</h2>
      {#if description}<p id={descriptionId}>{description}</p>{/if}
      {#if children}{@render children()}{/if}
    </div>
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
  section:focus-visible {
    outline-offset: -5px;
    border-radius: 16px 16px 0 0;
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
