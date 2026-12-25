<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api, type DeviceConfig, type Peer } from '$lib/agent.svelte';
  import { deviceErrors } from '$lib/device-errors';
  import { t, type Lang } from '$lib/i18n';
  import { parsePort } from '$lib/port';
  import { toast } from '$lib/toast.svelte';
  import { onMount } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';
  import Segmented from './ui/Segmented.svelte';

  let { lang, id, name, model }: { lang: Lang; id: string; name: string; model?: string } = $props();

  let conn = $state<DeviceConfig | null>(null);
  let peers = $state<Peer[]>([]);
  let mode = $state<DeviceConfig['mode']>('usb');
  let host = $state('');
  let port = $state('49152');
  const loading = new Action();
  const action = new Action();
  const valid = $derived(parsePort(port));

  async function load() {
    const c = await loading.run(async () => (await api.devices()).devices.find((d) => d.id === id));
    if (!c) return;
    conn = c;
    mode = c.mode;
    host = c.host ?? '';
    port = String(c.port);
  }

  onMount(() => {
    load();
    // Optional helper list: typing the address still works without it.
    api.peers().then((p) => (peers = p)).catch(() => {});
  });

  async function pair() {
    if (!valid) return;
    const c = await action.run(() => api.pair(id, host || null, valid));
    if (!c) return;
    conn = c;
    host = c.host ?? host;
  }

  async function save(e: Event) {
    e.preventDefault();
    if (!valid) return;
    if (await action.run(() => api.setConnection(id, { mode, host: host || null, port: valid }))) toast.show(t(lang, 'saved'));
  }
</script>

{#if loading.error}
  <ErrorNote {lang} {model} raw={loading.error} />
  <button onclick={load}>{t(lang, 'retry')}</button>
{:else if !conn}
  <p class="hint" role="status">{t(lang, 'loading')}</p>
{:else}
  <form onsubmit={save}>
    <span class="label" aria-hidden="true">{t(lang, 'connection')}</span>
    <Segmented
      legend={t(lang, 'connection')}
      options={[
        { value: 'auto', label: t(lang, 'mode_auto') },
        { value: 'usb', label: t(lang, 'mode_usb') },
        { value: 'network', label: t(lang, 'mode_network') }
      ]}
      bind:value={mode}
    />
    <p class="hint">{t(lang, `mode_${mode}_d`, model)}</p>

    {#if mode !== 'usb'}
      <p class="status">
        <span class="led {conn.paired ? '' : 'disconnected'}" aria-hidden="true"></span>
        {conn.paired ? `${t(lang, 'paired')}: ${conn.name ?? conn.udid}` : t(lang, 'not_paired')}
      </p>
      <p class="hint">{t(lang, 'pair_hint_named', model).replace('{name}', () => name)}</p>
      <button type="button" disabled={action.busy || !valid} onclick={pair}>{t(lang, 'pair')}</button>

      {#if peers.length}
        <fieldset>
          <legend>{t(lang, 'peers')}</legend>
          {#each peers as p (p.ip)}
            <label class="option">
              <input class="sr-only" type="radio" name="peer-{id}" value={p.ip} bind:group={host} />
              <span><b>{p.name}</b><small><span class="led {p.online ? '' : 'disconnected'}" aria-hidden="true"></span> {t(lang, p.online ? 'online' : 'offline')} · {p.ip}</small></span>
            </label>
          {/each}
        </fieldset>
      {/if}
      <label class="field">{t(lang, 'host', model)}<input bind:value={host} placeholder="100.x.y.z" autocapitalize="off" spellcheck="false" /></label>
      <details>
        <summary>{t(lang, 'advanced')}</summary>
        <label class="field">{t(lang, 'port')}<input inputmode="numeric" maxlength="5" autocomplete="off" bind:value={port} aria-invalid={!valid} /></label>
      </details>
    {/if}

    {#if action.error}<ErrorNote {lang} {model} raw={action.error} message={deviceErrors[action.code ?? ''] ?? 'action_failed'} />{/if}
    <button class="primary" disabled={action.busy || !valid}>{t(lang, 'save')}</button>
  </form>
{/if}

<style>
  form, fieldset { display: flex; flex-direction: column; gap: 10px; }
  fieldset { gap: 8px; border: 0; margin: 0; padding: 0; min-width: 0; }
  legend { padding: 0; margin-bottom: 8px; font-weight: 600; }
  .label { font-weight: 600; }
  .option { display: flex; gap: 12px; align-items: center; padding: 10px 12px; border: 1px solid var(--line); border-radius: 10px; cursor: pointer; }
  .option::before { content: ''; flex: none; width: 16px; height: 16px; border-radius: 50%; border: 1px solid var(--fg-2); }
  .option:has(:checked) { border-color: var(--sig); background: var(--sig-soft); }
  .option:has(:checked)::before { border: 5px solid var(--sig); }
  .option:has(:focus-visible) { outline: 2px solid var(--sig); outline-offset: 2px; }
  .option > span { min-width: 0; overflow-wrap: anywhere; }
  b { display: block; }
  small { display: flex; align-items: center; gap: 6px; color: var(--fg-2); }
  .field { display: flex; flex-direction: column; gap: 6px; }
  .status { display: flex; align-items: center; gap: 8px; overflow-wrap: anywhere; }
</style>
