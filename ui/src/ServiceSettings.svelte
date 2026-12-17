<script lang="ts">
  import { revealFocus } from './focus'
  import { onDestroy, tick, untrack } from 'svelte'
  import { CircleCheck, KeyRound, MapPin } from '@lucide/svelte'
  import { publicService, publicHost } from './maintenance'
  import type { Page, Preferences, Provider, Snapshot } from './types'

  interface Props {
    snapshot: Snapshot
    onpage: (page: Page) => void
    onsave: (prefs: Preferences) => Promise<boolean>
    onmap: () => Promise<string | null>
    onconnect: () => void
    ondisconnect: () => void
    onkey: (provider: Provider, key: string | null) => Promise<boolean>
    keyStatus: (provider: Provider) => Promise<boolean>
  }
  let { snapshot, onmap, onpage, onsave, onconnect, ondisconnect, onkey, keyStatus }: Props = $props()
  const headings = {
    komoot: 'Komoot account',
    ai: 'AI provider',
    nextgis: 'NextGIS',
    advanced: 'Advanced preferences',
    prices: 'Models and pricing',
    maps: 'Maps and location sharing',
    remove: 'Remove saved key?',
  }
  type Mode = keyof typeof headings
  type Status = 'checking' | 'absent' | 'saved' | 'locked' | 'offline'
  const providers: Provider[] = ['ai', 'nextgis']
  const names = { ai: 'AI provider', nextgis: 'NextGIS' }
  let status = $state<Record<Provider, Status>>({ ai: 'checking', nextgis: 'checking' })
  let mode = $state<Mode>('advanced')
  let provider = $state<Provider>('ai')
  let editor = $state<Preferences>(untrack(() => ({ ...snapshot.preferences })))
  let endpointChanged = $derived(editor.ai !== snapshot.preferences.ai)
  let overpassChanged = $derived(editor.overpass !== snapshot.preferences.overpass)
  let wikidataChanged = $derived(editor.wikidata !== snapshot.preferences.wikidata)
  let consent = $state(false)
  type Geocoder = 'off' | 'public' | 'custom'
  let kind = $state<Geocoder>('off')
  let locationConsent = $state(false)
  const geocoderChanged = $derived((editor.geocoder || '') !== (snapshot.preferences.geocoder || ''))

  async function pickMap() {
    if (busy) return
    busy = true
    issue = ''
    try {
      const path = await onmap()
      if (path) editor.map_path = path
    } catch (e) {
      issue = typeof e === 'string' ? e : 'Choose an attributed raster MBTiles package.'
    } finally {
      busy = false
    }
  }
  function changeGeocoder(value: string) {
    editor.geocoder = value
    locationConsent = false
    editor.private_points = false
  }
  let idsConsent = $state(false)
  let secret = $state('')
  let issue = $state('')
  let busy = $state(false)
  let dialog: HTMLDialogElement
  let fields: HTMLDivElement
  let closeButton: HTMLButtonElement
  let saved = $derived(snapshot.preferences)
  let destination = $derived(provider === 'ai' ? saved.ai : 'NextGIS Overpass')
  let keyRevision = $state(0)
  let baseline = $state('')
  let disposed = false
  onDestroy(() => {
    disposed = true
    secret = ''
  })

  $effect(() => {
    if (busy) return
    keyRevision
    const account = snapshot.account
    const endpoint = saved.ai
    const offline = snapshot.synthetic
    let cancelled = false
    for (const id of providers) status[id] = offline ? 'offline' : 'checking'
    // Both vault queries take the same native lock. Wait for one to finish
    // before issuing the next, including after saving a model and a key.
    async function checkKeys() {
      for (const id of providers) {
        if (cancelled) return
        let result: Status
        try {
          result = (await keyStatus(id)) ? 'saved' : 'absent'
        } catch {
          result = 'locked'
        }
        if (
          !cancelled &&
          account === snapshot.account &&
          (id !== 'ai' || endpoint === snapshot.preferences.ai)
        )
          status[id] = result
      }
    }
    if (!offline) untrack(checkKeys)
    return () => {
      cancelled = true
    }
  })

  async function show(name: Mode) {
    if (busy) return
    baseline = JSON.stringify(saved)
    editor = { ...saved }
    secret = ''
    consent = false
    idsConsent = false
    issue = ''
    kind = !saved.geocoder ? 'off' : saved.geocoder === publicService ? 'public' : 'custom'
    locationConsent = false
    mode = name
    if (name === 'ai' || name === 'nextgis') provider = name
    await tick()
    if (!dialog.open) dialog.showModal()
    fields.scrollTop = 0
    closeButton.focus()
  }
  function dismiss() {
    if (busy) return
    secret = ''
    dialog.close()
  }
  function returnToParent() {
    if (mode === 'prices' || mode === 'maps') show('advanced')
    else if (mode === 'remove') show(provider)
    else dismiss()
  }
  function endpointError(s: string) {
    const invalid = 'Use an HTTPS address without credentials, queries or fragments.'
    try {
      const url = new URL(s)
      // Personal NextGIS links carry a key in the path. Never repeat them
      // in a consent label or save them in plain endpoint preferences.
      if (/(^|\.)nextgis\.com\.*$/i.test(url.hostname))
        return 'Save personal NextGIS links in Connections using the secure NextGIS field.'
      if (!/^https:\/\/[^/]/.test(s) || url.username || url.password || /[?#\\\s\p{Cc}]/u.test(s))
        return invalid
      return ''
    } catch {
      return invalid
    }
  }
  function rate(value: number | null) {
    return value == null || (Number.isFinite(value) && value >= 0)
  }
  function validLabel(value: string) {
    return !/\p{Cc}/u.test(value) && new TextEncoder().encode(value).length <= 200
  }
  const validation = $derived.by(() => {
    if (!busy && (editing || mode === 'remove') && baseline !== JSON.stringify(saved))
      return 'Settings changed in another window. Reopen this dialog before saving.'
    if (mode === 'nextgis' && secret.trim()) {
      try {
        const url = new URL(secret.trim())
        if (
          url.protocol !== 'https:' ||
          !/(^|\.)nextgis\.com$/i.test(url.hostname) ||
          url.username ||
          url.password ||
          url.hash ||
          url.port ||
          url.pathname === '/' ||
          /[\s\p{Cc}#]/u.test(secret.trim())
        )
          throw new Error()
      } catch {
        return 'Paste your full personal HTTPS Overpass link from NextGIS ID.'
      }
    }
    if (mode === 'ai') {
      const error = endpointError(editor.ai)
      if (error) return error
    }
    if (mode === 'maps') {
      const error =
        endpointError(editor.overpass) ||
        endpointError(editor.wikidata) ||
        (editor.geocoder && endpointError(editor.geocoder))
      if (error) return error
    }
    if (mode === 'maps' && kind === 'custom' && editor.geocoder && publicHost(editor.geocoder))
      return 'Choose a custom HTTPS destination or select Public Nominatim.'
    if (mode === 'ai' && (!editor.model.trim() || !validLabel(editor.model)))
      return 'Enter a model name up to 200 bytes.'
    if (mode === 'maps' && (!editor.agent.trim() || !validLabel(editor.agent)))
      return 'Enter a user agent up to 200 bytes.'
    if (mode === 'prices' && !validLabel(editor.analyst))
      return 'Shorten the analyst name to 200 bytes or less.'
    if (
      mode === 'prices' &&
      (!rate(editor.input_rate) ||
        !rate(editor.output_rate) ||
        !rate(editor.analyst_input ?? null) ||
        !rate(editor.analyst_output ?? null))
    )
      return 'Enter nonnegative rates or leave them blank.'
    return ''
  })
  const editing = $derived(['ai', 'nextgis', 'prices', 'maps'].includes(mode))
  const valid = $derived.by(() => {
    if (busy || validation || providers.some((id) => status[id] === 'checking')) return false
    if (mode === 'maps')
      return (
        (kind !== 'custom' || !!editor.geocoder) &&
        (!overpassChanged || consent) &&
        (!wikidataChanged || idsConsent) &&
        (!geocoderChanged || !editor.geocoder || locationConsent)
      )
    if (mode === 'ai') return !endpointChanged || consent
    if (mode === 'nextgis') return !snapshot.synthetic && !!secret.trim() && consent
    return true
  })
  async function save() {
    if (!valid) return
    const account = snapshot.account
    busy = true
    issue = ''
    try {
      if (mode === 'remove') {
        if (!(await onkey(provider, null))) {
          issue = 'Could not verify key removal. Unlock secure storage and retry.'
          return
        }
      } else {
        const prefs = $state.snapshot(editor)
        if (mode === 'ai') prefs.model = prefs.model.trim()
        if (mode === 'maps') prefs.agent = prefs.agent.trim()
        if (mode === 'prices') {
          prefs.analyst = prefs.analyst.trim()
          prefs.input_rate ??= null
          prefs.output_rate ??= null
          prefs.analyst_input ??= null
          prefs.analyst_output ??= null
          if (!prefs.analyst || prefs.analyst === prefs.model) {
            prefs.analyst_input = null
            prefs.analyst_output = null
          }
        }
        if (mode === 'ai' && (endpointChanged || prefs.model !== saved.model)) {
          prefs.input_rate = null
          prefs.output_rate = null
          if (endpointChanged) {
            prefs.analyst = ''
            prefs.analyst_input = null
            prefs.analyst_output = null
          }
        }
        // Never submit a key on a destination change. Save the new endpoint
        // first, then require a fresh, explicit key entry for that endpoint.
        const credential = (mode === 'ai' && !endpointChanged) || mode === 'nextgis' ? secret.trim() : ''
        secret = ''
        if (mode !== 'nextgis' && JSON.stringify(saved) !== JSON.stringify(prefs) && !(await onsave(prefs))) {
          issue = 'Could not save your preferences. Check the addresses and values and retry.'
          return
        }
        if (credential) {
          // A combined model and key edit reloads the account after saving
          // preferences. Never give the key to a different profile or host.
          await tick()
          if (disposed) return
          if (snapshot.account !== account || (mode === 'ai' && saved.ai !== prefs.ai)) {
            issue = 'The account or destination changed. The key was not saved.'
            return
          }
          if (!(await onkey(provider, credential))) {
            issue = 'The key was not verified. Unlock secure storage and enter the key again.'
            return
          }
        }
      }
      dialog.close()
    } catch {
      issue = 'Could not verify this change. Check your connection settings and retry.'
    } finally {
      busy = false
    }
  }
</script>

<div class="group">
  <h2>Connected services</h2>
  <button class="link" onclick={() => show('advanced')}>Advanced…</button>
</div>
<div class="setting">
  <div>
    <h3>Komoot</h3>
    <p>
      {snapshot.synthetic
        ? 'Generated routes only. No Komoot account is connected.'
        : 'Account ' + snapshot.account + ' · Includes private and friends-only routes.'}
    </p>
  </div>
  <div class="center">
    <span class="center muted"
      ><CircleCheck size={17} />{snapshot.synthetic ? 'Offline account' : 'Connected'}</span
    >
    <button class="link" onclick={() => show('komoot')}>Manage</button>
  </div>
</div>
{#each providers as id}
  <div class="setting">
    <div>
      <h3>{names[id]}</h3>
      {#if id === 'ai'}<p>{saved.ai} · {saved.model} · Shares place names. Charges may apply.</p>
      {:else}<p>Optional backup for map lookups when the main service is unavailable.</p>{/if}
    </div>
    <div class="center">
      <span class="center muted" aria-live="polite">
        {#if status[id] === 'saved'}<CircleCheck size={17} /> Key saved
        {:else if status[id] === 'absent'}No key
        {:else if status[id] === 'checking'}Checking…
        {:else if status[id] === 'locked'}Vault unavailable
        {:else if status[id] === 'offline'}Offline
        {/if}
      </span>
      <button class="link" aria-label={'Configure ' + names[id]} onclick={() => show(id)}>
        {status[id] === 'absent' ? 'Connect…' : 'Configure'}
      </button>
    </div>
  </div>
{/each}
<div class="group"><h2>Privacy and access</h2></div>
<div class="setting">
  <div>
    <h3>Credentials</h3>
    <p>Account tokens and API keys are kept in your operating system’s secure storage.</p>
  </div>
  <KeyRound size={18} />
</div>
<div class="setting">
  <div>
    <h3>Private locations</h3>
    <p>Place names can reveal private rides. Review map sharing in Advanced.</p>
  </div>
  <MapPin size={18} />
</div>
<div class="setting">
  <div>
    <h3>Request history</h3>
    <p>Review run details. Estimates are unavailable without token usage and pricing.</p>
  </div>
  <button class="link" onclick={() => onpage('history')}>View history</button>
</div>

<dialog
  bind:this={dialog}
  class:wide={mode === 'maps' || mode === 'advanced'}
  aria-labelledby="services-title"
  oncancel={(event) => {
    if (busy) event.preventDefault()
  }}
  onclose={() => {
    secret = ''
  }}
>
  <form
    onsubmit={(e) => {
      e.preventDefault()
      if (editing) save()
    }}
  >
    <header>
      <div class="kicker">Connections / Account {snapshot.account}</div>
      <h2 id="services-title">{headings[mode]}</h2>
    </header>
    <div class="fields" bind:this={fields} onfocusin={revealFocus}>
      {#if mode === 'komoot'}
        {#if snapshot.synthetic}
          <p>Review and Full Auto change only the sample routes. This session cannot access Komoot.</p>
        {:else}
          <p>
            Routesmith reads the planned routes you own, including private and friends-only routes. Edits and
            deletions you approve apply to Komoot. Automatic deletion needs separate approval.
          </p>
          <div class="pref">
            <div>
              <h3>Switching accounts</h3>
              <p>
                Each account keeps its own library and History. Switching turns off daily sync and automatic
                deletion.
              </p>
            </div>
          </div>
        {/if}
        <div class="pref">
          <div>
            <h3>Disconnect</h3>
            <p>Remove this account’s session on this device.</p>
          </div>
          <button
            type="button"
            class="link"
            onclick={() => {
              dismiss()
              ondisconnect()
            }}>Disconnect…</button
          >
        </div>
      {:else if mode === 'ai' || mode === 'nextgis'}
        {#if mode === 'ai'}
          <p>
            Each service endpoint needs its own API key. Place names can reveal the area of a private ride. AI
            requests may incur charges.
          </p>
          <label class="pref">
            <span>Service endpoint<small>OpenAI-compatible API base URL</small></span>
            <input
              aria-label="Service endpoint"
              type="url"
              required
              autocomplete="off"
              spellcheck="false"
              bind:value={editor.ai}
              oninput={() => {
                secret = ''
                consent = false
              }}
            />
          </label>
          <label class="pref">
            <span>Model<small>Route naming and descriptions</small></span>
            <input aria-label="Model" required maxlength="200" bind:value={editor.model} />
          </label>
          {#if endpointChanged || editor.model !== saved.model}
            <p class="notice">Changing the endpoint or model clears the current pricing override.</p>
          {/if}
          {#if endpointChanged && !endpointError(editor.ai)}
            <p class="notice">
              Save this destination, then reopen Configure to manage its own key. The previous key stays in
              the vault for its original endpoint.
            </p>
            <label class="consent"
              ><input type="checkbox" bind:checked={consent} /> Allow {editor.ai} to receive route facts and place
              names.</label
            >
          {/if}
        {:else}
          <p>
            Paste the complete personal HTTPS link from NextGIS ID → Software and services → Overpass API. The
            link contains your key and stays in secure storage. NextGIS receives approximate route areas on
            fallback, including private rides. Your home center is excluded.
          </p>
          {#if !snapshot.synthetic}
            <label class="consent"
              ><input type="checkbox" bind:checked={consent} /> Allow NextGIS to receive approximate areas when
              map lookups fail.</label
            >
          {/if}
        {/if}
        {#if !endpointChanged}
          <label class="pref">
            <span
              >{mode === 'nextgis' ? 'Overpass API link' : 'API key'}<small>
                {snapshot.synthetic
                  ? 'The offline account does not use the system vault.'
                  : status[provider] === 'saved'
                    ? 'Leave blank to keep your saved key.'
                    : 'Saved only in your system’s secure storage.'}
              </small></span
            >
            <input
              type="password"
              aria-label={mode === 'nextgis' ? 'Overpass API link' : 'API key'}
              autocomplete="new-password"
              spellcheck="false"
              disabled={snapshot.synthetic || busy}
              placeholder={status[provider] === 'saved'
                ? 'Key stored'
                : mode === 'nextgis'
                  ? 'Paste link'
                  : 'Enter a key'}
              bind:value={secret}
            />
          </label>
          {#if status[provider] === 'saved' || status[provider] === 'locked'}
            <div class="pref">
              <div>
                <h3>{status[provider] === 'locked' ? 'Secure storage unavailable' : 'Saved key'}</h3>
                <p>{destination}</p>
              </div>
              {#if status[provider] === 'locked'}
                <button type="button" class="link" onclick={() => keyRevision++}>Retry vault</button>
              {:else}
                <button type="button" class="link" onclick={() => show('remove')}>Remove…</button>
              {/if}
            </div>
          {/if}
        {/if}
      {:else if mode === 'remove'}
        <p>Remove the {names[provider]} key for {destination} from this account’s secure storage?</p>
        <div class="pref">
          <div>
            <h3>Dependent work will pause</h3>
            <p>
              Reconnect this service to use it again. Komoot, other services, local organization and History
              remain available.
            </p>
          </div>
        </div>
      {:else if mode === 'advanced'}
        <p>
          Review services and local data locations. Changes to a provider require review before the next
          scheduled run.
        </p>
        <div class="pref">
          <div>
            <h3>AI analyst and pricing</h3>
            <p>Model override and cost estimates</p>
          </div>
          <button
            type="button"
            aria-label="Configure models and pricing"
            class="link"
            onclick={() => show('prices')}>Configure…</button
          >
        </div>
        <div class="pref">
          <div>
            <h3>Maps and location sharing</h3>
            <p>Map evidence services and private locations</p>
          </div>
          <button type="button" aria-label="Configure map services" class="link" onclick={() => show('maps')}
            >Configure…</button
          >
        </div>
        <div class="pref">
          <div>
            <h3>Library and History</h3>
            <p>{snapshot.data}</p>
          </div>
        </div>
        <div class="pref">
          <div>
            <h3>Downloaded data</h3>
            <p>{snapshot.cache}</p>
          </div>
        </div>
      {:else if mode === 'prices'}
        <p>
          Override the title analyst for {saved.ai}. Enter USD per million tokens for {saved.model}. Your
          provider determines the final cost.
        </p>
        <label class="pref"
          ><span>Title analyst<small>Leave blank to use the main model.</small></span>
          <input
            aria-label="Title analyst"
            maxlength="200"
            bind:value={editor.analyst}
            oninput={() => {
              editor.analyst_input = null
              editor.analyst_output = null
            }}
            placeholder={saved.model}
          />
        </label>
        <label class="pref"
          ><span>Input rate</span><input
            aria-label="Input rate"
            type="number"
            step="any"
            min="0"
            placeholder="Unavailable"
            bind:value={editor.input_rate}
          /></label
        >
        <label class="pref"
          ><span>Output rate</span><input
            aria-label="Output rate"
            type="number"
            step="any"
            min="0"
            placeholder="Unavailable"
            bind:value={editor.output_rate}
          /></label
        >
        {#if editor.analyst.trim() && editor.analyst.trim() !== editor.model}
          <label class="pref"
            ><span>Analyst input rate<small>{editor.analyst}</small></span><input
              aria-label="Analyst input rate"
              type="number"
              step="any"
              min="0"
              placeholder="Unavailable"
              bind:value={editor.analyst_input}
            /></label
          >
          <label class="pref"
            ><span>Analyst output rate</span><input
              aria-label="Analyst output rate"
              type="number"
              step="any"
              min="0"
              placeholder="Unavailable"
              bind:value={editor.analyst_output}
            /></label
          >
          {#if editor.analyst_input == null || editor.analyst_output == null}<p>
              Analyst estimate unavailable until both rates are supplied.
            </p>{/if}
        {/if}
        <p class="notice">
          {#if editor.input_rate == null || editor.output_rate == null}
            Cost estimate unavailable. Both rates and token usage are required.
          {:else}
            Estimates use these rates when token usage is available.
          {/if}
        </p>
        <button
          type="button"
          class="link"
          onclick={() => {
            editor.input_rate = null
            editor.output_rate = null
            editor.analyst = ''
            editor.analyst_input = null
            editor.analyst_output = null
          }}>Clear overrides</button
        >
      {:else if mode === 'maps'}
        <p>
          View recorded tracks without sending map tile requests. Map lookups may disclose approximate ride
          areas.
        </p>
        <div class="pref">
          <div>
            <h3>Map background</h3>
            <p>{editor.map_path || 'Track only'} · Attributed raster MBTiles, stored locally.</p>
          </div>
          <div class="center">
            {#if editor.map_path}<button type="button" class="link" onclick={() => (editor.map_path = '')}
                >Track only</button
              >{/if}
            <button type="button" class="command" onclick={pickMap} disabled={busy}>Choose file…</button>
          </div>
        </div>
        <label class="pref">
          <span>Overpass endpoint<small>Receives approximate route areas.</small></span>
          <input
            aria-label="Overpass endpoint"
            type="url"
            autocomplete="off"
            spellcheck="false"
            required
            bind:value={editor.overpass}
            oninput={() => (consent = false)}
          />
        </label>
        <label class="pref">
          <span>Wikidata endpoint<small>Receives public IDs.</small></span>
          <input
            aria-label="Wikidata endpoint"
            type="url"
            autocomplete="off"
            spellcheck="false"
            required
            bind:value={editor.wikidata}
            oninput={() => (idsConsent = false)}
          />
        </label>
        <label class="pref">
          <span>User agent<small>For map requests.</small></span>
          <input aria-label="User agent" required maxlength="200" bind:value={editor.agent} />
        </label>
        <label class="pref">
          <span
            >Reverse geocoding<small>Starts, ends and farthest points. Your home center is excluded.</small
            ></span
          >
          <select
            aria-label="Reverse geocoding"
            value={kind}
            onchange={(event) => {
              kind = event.currentTarget.value as Geocoder
              changeGeocoder(kind === 'public' ? publicService : '')
            }}
          >
            <option value="off">Off</option>
            <option value="public">Public Nominatim</option>
            <option value="custom">Custom endpoint</option>
          </select>
        </label>
        {#if kind === 'custom'}
          <label class="pref"
            ><span>Geocoding endpoint<small>Use a trusted private service.</small></span>
            <input
              aria-label="Geocoding endpoint"
              type="url"
              autocomplete="off"
              spellcheck="false"
              required
              value={editor.geocoder || ''}
              oninput={(event) => changeGeocoder(event.currentTarget.value)}
            />
          </label>
        {/if}
        {#if kind !== 'off'}
          <p>
            {kind === 'public'
              ? 'Public Nominatim is used only for public rides during manual analysis of five or fewer active routes. Automatic runs skip it.'
              : 'Public routes only unless you separately approve private locations for a saved custom service.'}
          </p>
          {#if geocoderChanged && editor.geocoder && !endpointError(editor.geocoder)}
            <label class="consent"
              ><input type="checkbox" bind:checked={locationConsent} />Allow {editor.geocoder} to receive exact
              points for public rides.</label
            >
          {:else if kind === 'custom' && !geocoderChanged && saved.geocoder && !publicHost(saved.geocoder)}
            <label class="consent"
              ><input type="checkbox" bind:checked={editor.private_points} />Allow {saved.geocoder} to receive precise
              start, end and farthest points for private and friends-only rides, including daily sync.</label
            >
          {/if}
        {/if}
        {#if editor.nextgis}
          <label class="consent"
            ><input type="checkbox" bind:checked={editor.nextgis} />Allow NextGIS to receive approximate route
            areas as a fallback.</label
          >
        {/if}
        {#if overpassChanged && !endpointError(editor.overpass)}
          <label class="consent"
            ><input type="checkbox" bind:checked={consent} /> Allow {editor.overpass} to receive approximate route
            areas.</label
          >
        {/if}
        {#if wikidataChanged && !endpointError(editor.wikidata)}
          <label class="consent"
            ><input type="checkbox" bind:checked={idsConsent} /> Allow {editor.wikidata} to receive public IDs.</label
          >
        {/if}
      {/if}
      {#if validation}<p role="alert">{validation}</p>{/if}
      {#if issue}<p role="alert">{issue}</p>{/if}
    </div>
    <div class="actions">
      <button
        type="button"
        bind:this={closeButton}
        class={mode === 'advanced' ? 'primary' : 'link'}
        disabled={busy}
        onclick={returnToParent}
      >
        {mode === 'advanced' ? 'Done' : mode === 'komoot' ? 'Close' : 'Cancel'}
      </button>
      {#if mode === 'komoot' && !snapshot.synthetic}
        <button
          type="button"
          class="primary"
          onclick={() => {
            dismiss()
            onconnect()
          }}>Reconnect or switch…</button
        >
      {:else if mode === 'remove'}
        <button type="button" class="danger" disabled={!valid} onclick={save}>Remove key</button>
      {:else if editing}
        <button type="submit" class="primary" disabled={!valid}
          >{busy ? 'Saving…' : mode === 'nextgis' ? 'Save key' : 'Save settings'}</button
        >
      {/if}
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(580px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    padding: 0;
    margin: auto;
    border: 0;
    border-radius: 16px;
    background: var(--paper);
    color: var(--ink);
    overflow: hidden;
    box-shadow: 0 12px 64px #04282044;
  }
  dialog.wide {
    width: min(670px, calc(100vw - 48px));
  }
  dialog::backdrop {
    background: #012c26a3;
  }
  form {
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 48px);
  }
  header {
    padding: 32px 32px 12px;
  }
  .kicker {
    color: var(--slate);
  }
  header h2 {
    margin-top: 12px;
    line-height: 1.22;
    font-size: 1.75rem;
    letter-spacing: -0.035em;
    font-weight: 760;
  }
  .fields {
    padding: 0 32px;
    min-height: 0;
    overflow: auto;
    scrollbar-width: thin;
  }
  .fields > p:first-child {
    margin-bottom: 24px;
    font-size: 0.9375rem;
  }
  .pref {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    border-top: 1px solid var(--rule);
    min-height: 80px;
    padding: 12px 0;
  }
  .pref > span,
  .pref h3 {
    font-size: 0.96875rem;
    font-weight: 700;
  }
  .pref p,
  .pref small {
    display: block;
    color: var(--slate);
    line-height: 1.45;
    font-size: 0.875rem;
    margin-top: 5px;
    font-weight: 400;
  }
  .pref > span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .pref > div {
    min-width: 0;
  }
  p,
  .consent {
    overflow-wrap: anywhere;
  }
  .pref > select {
    flex: none;
    max-width: 55%;
  }
  .pref > input {
    width: 50%;
    font-weight: 550;
  }
  .pref button {
    flex-shrink: 0;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    padding: 20px 32px 32px;
    gap: 10px;
    flex-wrap: wrap;
  }
  .consent {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-block: 12px;
  }
  .notice {
    margin: 8px 0;
  }
  p[role='alert'] {
    color: #a62235;
    margin-top: 10px;
  }
  @media (max-width: 40rem) {
    .pref {
      flex-wrap: wrap;
    }
    .pref > input {
      width: 100%;
    }
    header {
      padding-top: 16px;
    }
    .actions {
      padding: 12px 22px;
    }
  }
</style>
