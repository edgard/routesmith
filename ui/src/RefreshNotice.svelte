<script lang="ts">
  import type { RefreshIssue } from './library'

  let {
    issue,
    busy,
    onrefresh,
    onreconnect,
  }: { issue: RefreshIssue; busy: boolean; onrefresh: () => void; onreconnect: () => void } = $props()
</script>

<div role="status">
  <span>
    <strong>{issue.label} · Showing the last complete library. Remote changes are paused.</strong>
    {issue.message}
  </span>
  {#if issue.reconnect}
    <button class="link" disabled={busy} onclick={onreconnect}>Reconnect</button>
  {/if}
  <button class="command" disabled={busy} onclick={onrefresh}>Retry refresh</button>
</div>

<style>
  div {
    display: flex;
    align-items: center;
    gap: 12px;
    color: #953d14;
    padding-block: 4px;
  }
  span {
    margin-right: auto;
  }
  strong {
    display: block;
  }
  button {
    white-space: nowrap;
  }
</style>
