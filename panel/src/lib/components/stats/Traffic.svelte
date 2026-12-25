<script lang="ts">
  import type { Stats } from '$lib/agent.svelte';
  import Segmented from '$lib/components/ui/Segmented.svelte';
  import { forDevice, t, type Lang } from '$lib/i18n';
  import { areas, CHART, gaps, periodKey, rates, size, speed, total } from '$lib/stats';

  let { lang, stats, model, period = $bindable() }: { lang: Lang; stats: Stats; model?: string; period: string } = $props();

  /** The scale never goes under 40 KB/s, so idle noise stays flat. */
  const drawn = $derived(areas(stats.points, 40_000 * stats.step));
  const cuts = $derived(gaps(stats.points));
  const now = $derived(rates(stats.points, stats.step));
  const range = $derived(t(lang, periodKey(stats.minutes)));
  const series = $derived([
    { id: 'video', label: t(lang, 'stats_video'), rate: speed(lang, now.video) },
    { id: 'captures', label: t(lang, 'stats_captures'), rate: speed(lang, now.captures) },
    { id: 'rest', label: t(lang, 'stats_rest'), rate: speed(lang, now.rest) }
  ]);
  const summary = $derived(
    t(lang, 'stats_chart')
      .replace('{period}', range)
      .replace('{video}', series[0].rate)
      .replace('{captures}', series[1].rate)
      .replace('{rest}', series[2].rate)
      .replace('{cuts}', t(lang, cuts.length ? 'stats_has_cuts' : 'stats_without_cuts'))
  );
</script>

<section class="card">
  <div class="head">
    <h2>{forDevice(t(lang, 'stats_traffic'), model)}</h2>
    <Segmented legend={t(lang, 'stats_period')} options={[5, 30, 60].map((m) => ({ value: String(m), label: t(lang, periodKey(m)) }))} bind:value={period} />
  </div>
  <ul>
    {#each series as s (s.id)}
      <li><i class={s.id} aria-hidden="true"></i>{s.label}<b>{s.rate}</b></li>
    {/each}
  </ul>
  <div class="plot">
    <span class="peak">{speed(lang, drawn.max / stats.step)}</span>
    <svg viewBox="0 0 {CHART.width} {CHART.height}" preserveAspectRatio="none" role="img" aria-label={summary}>
      {#each [0.25, 0.5, 0.75] as at (at)}
        <line x1="0" x2={CHART.width} y1={CHART.height * at} y2={CHART.height * at} />
      {/each}
      {#each cuts as cut (cut.x)}
        <rect x={cut.x} width={cut.width} height={CHART.height} />
      {/each}
      <!-- The tallest goes first, the lower layers cover its base. -->
      <path class="video" d={drawn.video} />
      <path class="captures" d={drawn.captures} />
      <path class="rest" d={drawn.rest} />
    </svg>
  </div>
  <div class="axis"><span>{t(lang, 'stats_ago').replace('{time}', range)}</span><span>{t(lang, 'stats_now')}</span></div>
  <p>{t(lang, 'stats_total').replace('{value}', size(lang, total(stats.points)))}</p>
</section>

<style>
  .head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; }
  ul { display: flex; flex-wrap: wrap; gap: 6px 16px; margin: 0; padding: 0; list-style: none; color: var(--fg-2); }
  i { display: inline-block; width: 10px; height: 10px; margin-right: 6px; border-radius: 3px; }
  b { margin-left: 6px; color: var(--fg); font: 500 13px var(--mono); font-variant-numeric: tabular-nums; }
  .video { --c: var(--sig); }
  .captures { --c: var(--ai); }
  .rest { --c: var(--fg-2); }
  i { background: var(--c); }
  path { fill: color-mix(in srgb, var(--c) 55%, var(--panel)); }
  line { stroke: var(--line); vector-effect: non-scaling-stroke; }
  rect { fill: var(--err); opacity: 0.14; }
  svg { display: block; width: 100%; height: 190px; }
  .plot { padding-top: 18px; position: relative; }
  .peak { position: absolute; top: 0; left: 0; }
  .peak, .axis { font: 12px var(--mono); color: var(--fg-2); }
  .axis { display: flex; justify-content: space-between; margin-top: -6px; }
</style>
