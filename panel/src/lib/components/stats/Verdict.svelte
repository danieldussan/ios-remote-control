<script lang="ts">
  import { t, type Lang } from '$lib/i18n';
  import { sentence, title, type Verdict } from '$lib/stats';

  let { lang, verdict, model, oncopy, onsave }: { lang: Lang; verdict: Verdict; model?: string; oncopy: () => void; onsave?: () => void } = $props();
</script>

<section class="card verdict {verdict.level}">
  <span class="dot" aria-hidden="true"></span>
  <div>
    <h2>{title(lang, verdict)}</h2>
    <p>{sentence(lang, verdict, model)}</p>
    {#if onsave}
      <p class="save">{t(lang, 'stats_save_why')} <button onclick={onsave}>{t(lang, 'stats_save', model)}</button></p>
    {/if}
  </div>
  <button class="primary" onclick={oncopy}>{t(lang, 'stats_copy')}</button>
  <!-- Its text changes with the verdict only, so the numbers every 5 s stay quiet. -->
  <span class="sr-only" role="status">{title(lang, verdict)}</span>
</section>

<style>
  .verdict { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 12px 16px; }
  .dot { width: 12px; height: 12px; margin: 5px; border-radius: 50%; background: var(--c); box-shadow: 0 0 0 5px color-mix(in srgb, var(--c) 18%, transparent); }
  .stable { --c: var(--ok); }
  .unstable { --c: var(--warn); }
  .off { --c: var(--err); }
  .measuring { --c: var(--sig); }
  h2 { font-size: 17px; }
  .save { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin-top: 8px; }
  @media (max-width: 760px) {
    .verdict { grid-template-columns: auto minmax(0, 1fr); }
    .primary { grid-column: 1 / -1; }
  }
</style>
