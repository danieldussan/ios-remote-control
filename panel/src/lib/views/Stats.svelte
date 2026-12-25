<script lang="ts">
  import { agent, api, type DeviceState, type Stats } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import Events from '$lib/components/stats/Events.svelte';
  import Facts from '$lib/components/stats/Facts.svelte';
  import Traffic from '$lib/components/stats/Traffic.svelte';
  import Verdict from '$lib/components/stats/Verdict.svelte';
  import Dialog from '$lib/components/ui/Dialog.svelte';
  import Icon from '$lib/components/ui/Icon.svelte';
  import Segmented from '$lib/components/ui/Segmented.svelte';
  import { deviceName, hasList, modelOf } from '$lib/devices';
  import { noIphones } from '$lib/fleet';
  import { forDevice, t, type Lang } from '$lib/i18n';
  import { nav } from '$lib/nav.svelte';
  import { diagnosis, facts, suggestsSaver, verdict } from '$lib/stats';
  import { toast } from '$lib/toast.svelte';
  import { ui } from '$lib/ui.svelte';
  import { onMount } from 'svelte';
  import PageHead from './PageHead.svelte';

  let { lang, devices }: { lang: Lang; devices: DeviceState[] } = $props();

  const EVERY = 5000;

  let period = $state('5');
  let answer = $state.raw<{ id: string; stats: Stats }>();
  let failed = $state(false);
  let version = '';
  let manual = $state('');

  const loaded = $derived(!!agent.snap.devices);
  const empty = $derived(loaded && noIphones(devices));
  const id = $derived(empty ? undefined : chosen.device?.id);
  const model = $derived(modelOf(chosen.device));
  // The numbers of another iPhone are never shown under this one.
  const stats = $derived(answer && answer.id === id ? answer.stats : undefined);
  const saver = $derived(chosen.device?.data_saver);
  const rows = $derived(stats && facts(lang, stats, model, saver));
  const judged = $derived(stats && verdict(stats));
  const nothing = $derived(!!stats && !stats.events.length && stats.link.last_contact === null && stats.points.every((p) => !p));

  onMount(() => {
    api.version().then((v) => (version = v.version ?? '')).catch(() => {});
  });

  // One request at a time, while this screen is mounted and the page is in sight.
  $effect(() => {
    const device = id;
    const minutes = Number(period);
    if (!device) return;
    const gone = new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    let busy = false;
    failed = false;
    async function ask() {
      clearTimeout(timer);
      if (busy || document.hidden) return;
      busy = true;
      try {
        const next = await api.stats(device!, minutes, AbortSignal.any([gone.signal, AbortSignal.timeout(15_000)]));
        if (gone.signal.aborted) return;
        answer = { id: device!, stats: next };
        failed = false;
      } catch {
        if (gone.signal.aborted) return;
        failed = true;
      }
      busy = false;
      timer = setTimeout(ask, EVERY);
    }
    document.addEventListener('visibilitychange', ask);
    ask();
    return () => {
      gone.abort();
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', ask);
    };
  });

  async function copy() {
    const text = diagnosis(lang, stats!, version, model, saver);
    try {
      await navigator.clipboard.writeText(text);
      toast.show(t(lang, 'stats_copied'));
    } catch {
      manual = text;
    }
  }
</script>

<div class="view">
  <PageHead {lang} title={t(lang, 'nav_estadisticas')}>
    {#if hasList(devices) && id}
      <Segmented
        legend={t(lang, 'stats_iphone')}
        options={devices.map((d) => ({ value: d.id, label: deviceName(d, devices, t(lang, 'iphone_new')) }))}
        value={id}
        onchange={(next) => chosen.select(next)}
      />
    {/if}
  </PageHead>

  {#if !agent.online}
    <p class="notice" role="status">{t(lang, 'agent_down')}</p>
  {:else if failed && stats}
    <p class="notice" role="status">{t(lang, 'stats_stale')}</p>
  {/if}

  {#if empty}
    <section class="card stand">
      <Icon name="phone" />
      <h2>{t(lang, 'fleet_first_t')}</h2>
      <p>{t(lang, 'fleet_first_d')}</p>
      <button class="primary" onclick={() => (ui.add = true)}><Icon name="plus" />{t(lang, 'add_iphone')}</button>
    </section>
  {:else if nothing}
    <section class="card stand">
      <Icon name="chart" />
      <h2>{t(lang, 'stats_empty_t')}</h2>
      <p>{forDevice(t(lang, 'stats_empty_d'), model)}</p>
    </section>
  {:else if stats && rows && judged}
    <Verdict {lang} {model} verdict={judged} oncopy={copy} onsave={suggestsSaver(judged, stats.link.route, saver) ? () => nav.go('ajustes') : undefined} />
    <Traffic {lang} {model} {stats} bind:period />
    <div class="cols">
      <Facts title={t(lang, 'stats_connection')} rows={rows.connection} />
      <Facts title={t(lang, 'stats_video')} rows={rows.video} />
    </div>
    <div class="cols">
      <Facts title={t(lang, 'stats_orders')} rows={rows.orders} />
      <Events {lang} {model} events={stats.events} />
    </div>
    <p class="hint">{t(lang, 'stats_note')}</p>
  {:else if failed}
    <section class="card stand" role="status"><p>{t(lang, 'stats_failed_load')}</p></section>
  {:else if agent.online}
    <div class="skeleton" role="status">
      <span class="sr-only">{t(lang, 'loading')}</span>
      <div class="card short"></div>
      <div class="card tall"></div>
      <div class="cols"><div class="card mid"></div><div class="card mid"></div></div>
    </div>
  {/if}
</div>

{#if manual}
  <Dialog title={t(lang, 'stats_copy')} onclose={() => (manual = '')}>
    <p>{t(lang, 'stats_copy_manual')}</p>
    <textarea readonly rows="12" aria-label={t(lang, 'stats_copy')} {@attach (node: HTMLTextAreaElement) => node.select()}>{manual}</textarea>
    <div class="end"><button onclick={() => (manual = '')}>{t(lang, 'close')}</button></div>
  </Dialog>
{/if}

<style>
  .view :global(.cols) { align-items: stretch; }
  .stand { align-self: center; }
  .notice { padding: 10px 14px; border: 1px solid var(--warn); border-radius: 12px; color: var(--fg); }
  .skeleton { display: flex; flex-direction: column; gap: 18px; }
  .short { height: 84px; }
  .tall { height: 340px; }
  .mid { height: 190px; }
  .skeleton .card { animation: pulse 1.4s infinite; }
  textarea { width: 100%; padding: 10px; border: 1px solid var(--line); border-radius: 10px; background: var(--panel-2); color: var(--fg); font: 12px/1.5 var(--mono); resize: vertical; }
</style>
