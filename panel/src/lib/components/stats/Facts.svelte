<script lang="ts">
  import type { Fact } from '$lib/stats';

  let { title, rows }: { title: string; rows: Fact[] } = $props();
</script>

<section class="card">
  <h2>{title}</h2>
  <dl>
    {#each rows as row (row.label)}
      <div>
        <dt>{row.label}</dt>
        <dd class={row.tone}>{row.value}</dd>
      </div>
    {/each}
  </dl>
</section>

<style>
  dl { margin: 0; }
  dl > div { display: flex; justify-content: space-between; gap: 16px; padding: 7px 0; border-top: 1px solid var(--line); }
  dl > div:first-child { border-top: 0; }
  dt { color: var(--fg-2); }
  dd { min-width: 0; margin: 0; text-align: right; overflow-wrap: anywhere; }
  .warn { color: var(--warn); }
  .err { color: var(--err); }
</style>
