<script lang="ts">
  import type { StatsEvent } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { eventLine } from '$lib/stats';

  let { lang, events, model }: { lang: Lang; events: StatsEvent[]; model?: string } = $props();
</script>

<section class="card">
  <h2 id="stats-events">{t(lang, 'stats_events')}</h2>
  {#if events.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (it scrolls, so the keyboard needs it) -->
    <ol tabindex="0" aria-labelledby="stats-events">
      {#each events.map((e) => eventLine(lang, e, model)) as line, i (i)}
        <li><span class="time">{line.time}</span><span class={line.tone}>{line.text}</span></li>
      {/each}
    </ol>
  {:else}
    <p>{t(lang, 'stats_no_events')}</p>
  {/if}
</section>

<style>
  ol { max-height: 260px; margin: 0; padding: 0; overflow: auto; list-style: none; }
  li { display: grid; grid-template-columns: 52px minmax(0, 1fr); gap: 12px; padding: 7px 0; border-top: 1px solid var(--line); }
  li:first-child { border-top: 0; }
  .time { font-family: var(--mono); font-variant-numeric: tabular-nums; }
  .warn { color: var(--warn); }
  .err { color: var(--err); }
</style>
