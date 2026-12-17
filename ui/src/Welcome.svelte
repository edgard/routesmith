<script lang="ts">
  import { ArrowRight } from '@lucide/svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import Cover from './Cover.svelte'
  let {
    onlogin,
    synthetic,
    error,
    busy,
  }: {
    onlogin: (email: string, password: string) => Promise<boolean>
    synthetic: boolean
    error: string
    busy: boolean
  } = $props()
  let form = $state(false),
    email = $state(''),
    password = $state('')
  function submit(e: SubmitEvent) {
    e.preventDefault()
    const p = password
    password = ''
    void onlogin(email, p)
  }
</script>

<div class="welcome" data-tauri-drag-region={'__ROUTESMITH_OVERLAY__' in window ? 'true' : undefined}>
  <article>
    <Cover print eyebrow="Welcome   /   Library" title="Routesmith" summary="Your planned rides, together." />
    <section>
      <div class="kicker muted">
        {synthetic ? 'Development   /   Isolated account' : 'First launch   /   This device'}
      </div>
      <h2>{synthetic ? 'Explore an offline library' : 'Connect your Komoot account'}</h2>
      {#if synthetic}
        <p>
          These generated routes stay in a temporary library. Closing the app discards this session. No
          account or network is used.
        </p>
      {:else if !form}
        <p>
          Sign in to load your planned routes. This first refresh makes no edits or paid requests. Save
          changes to Komoot later through Review or Full Auto.
        </p>
      {:else}
        <p>
          Sign in directly with Komoot to read your planned routes, including private and friends-only rides.
          Your password is never saved. Your session stays in your system’s secure storage.
        </p>
        <form id="login" onsubmit={submit} class="stack">
          <label
            >Email address<input required type="email" autocomplete="username" bind:value={email} /></label
          >
          <label
            >Password<input
              required
              type="password"
              autocomplete="current-password"
              bind:value={password}
            /></label
          >
        </form>
      {/if}
      {#if !form}
        <div class="tip">
          <h3>Your library stays personal</h3>
          <p>
            Folders, tags, favorites and Archive stay on this device. Other apps and their scheduled jobs can
            still change Komoot.
          </p>
        </div>
        <div class="tip">
          {#if synthetic}
            <h3>Try Review and Full Auto</h3>
            <p>Edits and deletions affect only the sample routes. No paid services or daily jobs run.</p>
          {:else}
            <h3>You control every connection</h3>
            <p>
              Set up AI and map services separately. Daily sync and automatic deletion each need your
              approval.
            </p>
          {/if}
        </div>
      {/if}
      {#if error}<p role="alert">{error}</p>{/if}
      <footer>
        <button
          class="link"
          disabled={busy}
          onclick={() => {
            if (form) {
              password = ''
              form = false
            } else void getCurrentWindow().close()
          }}>Cancel</button
        >
        {#if form}<button type="submit" form="login" class="primary" disabled={busy}
            >{busy ? 'Connecting…' : 'Sign in and refresh'} <ArrowRight size={17} /></button
          >
        {:else}<button
            class="primary"
            disabled={busy}
            onclick={() => (synthetic ? onlogin('', '') : (form = true))}
            >{synthetic ? 'Open offline library' : 'Connect Komoot'} <ArrowRight size={17} /></button
          >{/if}
      </footer>
    </section>
  </article>
</div>

<style>
  .welcome {
    height: 100dvh;
    display: flex;
    padding: 24px;
    overflow: auto;
    background: radial-gradient(ellipse at 86% 20%, #105447, transparent 65%), var(--pine);
  }
  :global(.mac-overlay) .welcome {
    padding-block: 40px;
  }
  article {
    width: min(672px, 100%);
    margin: auto;
    box-shadow: 0 24px 88px #00201980;
    border-radius: 18px;
    overflow: hidden;
    background: var(--paper);
  }
  section {
    padding: 32px;
  }
  h2 {
    font-size: 1.75rem;
    font-weight: 760;
    letter-spacing: -0.035em;
    margin: 12px 0;
    line-height: 1.25;
  }
  section > p {
    font-size: 0.9375rem;
    margin-bottom: 24px;
  }
  .tip {
    border-top: 1px solid var(--rule);
    padding: 15px 0;
  }
  .tip h3 {
    margin-bottom: 5px;
    font-size: 0.96875rem;
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: end;
    gap: 16px;
    margin-top: 24px;
  }
  label {
    display: grid;
    font-weight: 650;
    gap: 6px;
  }
  [role='alert'] {
    color: #a22636;
    margin: 12px 0;
  }
</style>
