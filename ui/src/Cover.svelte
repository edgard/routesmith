<script lang="ts">
  let {
    title,
    summary,
    eyebrow,
    print = false,
  }: { title: string; summary: string; eyebrow: string; print?: boolean } = $props()
</script>

<header class:print>
  {#if !print}
    <svg viewBox="0 0 672 168" aria-hidden="true" fill="none" preserveAspectRatio="xMaxYMid slice">
      {#each Array(20) as _, i}
        <path
          d="M197 -67 Q302 213 476 147 T748 211"
          stroke="#95cebe"
          stroke-opacity=".12"
          transform={'translate(' + i * 14 + ' ' + i * -7 + ')'}
        />
      {/each}
      <path
        d="M66 180l84-46 17 2 14-14 40-4q18-1 35-13l53-39 49-10c11-2 17 10 5 16l-36 17c-14 7-8 22 7 19l100-24 64-39 69-2 17-28 53-32"
        stroke="var(--pine)"
        stroke-width="12"
        stroke-linejoin="round"
      />
      <path
        d="M66 180l84-46 17 2 14-14 40-4q18-1 35-13l53-39 49-10c11-2 17 10 5 16l-36 17c-14 7-8 22 7 19l100-24 64-39 69-2 17-28 53-32"
        stroke="var(--accent)"
        stroke-width="4"
        stroke-linejoin="round"
      />
      <circle cx="221" cy="118" r="7" stroke="white" fill="var(--pine)" stroke-width="3" />
      <circle cx="434" cy="84" r="13" fill="var(--accent)" stroke="var(--pine)" stroke-width="4" />
      <path d="m429 81 10 1-5 8Z" fill="var(--pine)" />
    </svg>
  {/if}
  <div class="kicker">{eyebrow}</div>
  <h1 {title}>{title}</h1>
  <div class="summary">{summary}</div>
</header>

<style>
  header {
    flex: none;
    min-height: var(--cover);
    padding: 16px var(--pad);
    background: linear-gradient(90deg, var(--pine) 46%, #0e5145);
    color: white;
    display: flex;
    flex-direction: column;
    justify-content: center;
    position: relative;
    isolation: isolate;
    overflow: hidden;
  }
  header.print {
    background:
      linear-gradient(
        90deg,
        #04352ee6,
        #04352ea8 max(28%, min(18rem, 60%)),
        transparent max(68%, min(32rem, 85%))
      ),
      url('./cycling.png') center/cover no-repeat,
      var(--pine);
  }
  svg {
    position: absolute;
    height: 100%;
    width: 60%;
    right: 0;
    top: 0;
    z-index: -1;
    mask-image: linear-gradient(to right, transparent max(0%, calc(25rem - 65%)), black 57%);
  }
  header,
  header.print {
    padding-top: 21px;
    background-position: center 73%;
  }
  .kicker {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .kicker:before {
    content: '';
    background: var(--accent);
    height: 3px;
    width: 24px;
  }
  h1 {
    font-size: 2.75rem;
    line-height: 1.1;
    letter-spacing: -0.043em;
    margin: 10px 0 8px;
    max-width: min(100%, 650px);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .summary {
    font-size: 0.9375rem;
    line-height: 1.5;
    font-weight: 500;
    white-space: pre-wrap;
    max-width: 70%;
  }
  header:not(.print) .summary {
    color: var(--mist);
  }
  @media (max-width: 1199px) {
    :global(.mac-overlay main) header {
      padding-block: 33px 6px;
    }
  }
  @media (max-width: 900px) {
    .summary {
      max-width: 88%;
    }
    h1 {
      max-width: 80%;
    }
    header.print {
      background-image:
        linear-gradient(90deg, #04352eef, #04352ea8 55%, transparent 90%), url('./cycling.png');
    }
  }
</style>
