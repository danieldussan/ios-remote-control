<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api, type DeviceConfig, type Peer } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { deviceErrors } from '$lib/device-errors';
  import ErrorNote from './ErrorNote.svelte';

  let { lang, id, name, onsaved }: { lang: Lang; id: string; name?: string; onsaved: () => void } = $props();

  let conn = $state<DeviceConfig | null>(null);
  let peers = $state<Peer[]>([]);
  let mode = $state<DeviceConfig['mode']>('usb');
  let host = $state('');
  let port = $state(49152);
  const loading = new Action();
  const action = new Action();

  const modes = [
    ['auto', 'mode_auto', 'mode_auto_d'],
    ['usb', 'mode_usb', 'mode_usb_d'],
    ['network', 'mode_network', 'mode_network_d']
  ] as const;

  async function load() {
    const c = await loading.run(async () => (await api.devices()).devices.find((d) => d.id === id));
    if (!c) return;
    conn = c;
    mode = c.mode;
    host = c.host ?? '';
    port = c.port;
  }

  $effect(() => {
    load();
    // Optional helper list: typing the address still works without it.
    api.peers().then((p) => (peers = p)).catch(() => {});
  });

  async function pair() {
    const c = await action.run(() => api.pair(id, host || null, port));
    if (!c) return;
    conn = c;
    host = c.host ?? host;
  }

  async function save(e: Event) {
    e.preventDefault();
    if (await action.run(() => api.setConnection(id, { mode, host: host || null, port }))) onsaved();
  }
</script>

{#if name}<h3>{t(lang, 'connection_of').replace('{name}', () => name)}</h3>{/if}

{#if loading.error}
  <ErrorNote {lang} raw={loading.error} />
  <button onclick={load}>{t(lang, 'retry')}</button>
{:else if !conn}
  <p class="muted" role="status">{t(lang, 'loading')}</p>
{:else}
  <form onsubmit={save}>
    <fieldset>
      <legend class="sr-only">{t(lang, 'mode')}</legend>
      {#each modes as [value, name, detail]}
        <label class="option">
          <input class="sr-only" type="radio" name="mode" {value} bind:group={mode} />
          <span><b>{t(lang, name)}</b><small>{t(lang, detail)}</small></span>
        </label>
      {/each}
    </fieldset>

    {#if mode !== 'usb'}
      <p class="status">
        <span class="dot" class:on={conn.paired} aria-hidden="true"></span>
        {conn.paired ? `${t(lang, 'paired')}: ${conn.name ?? conn.udid}` : t(lang, 'not_paired')}
      </p>
      <p class="hint">{name ? t(lang, 'pair_hint_named').replace('{name}', () => name) : t(lang, 'pair_hint')}</p>
      <button type="button" disabled={action.busy} onclick={pair}>{t(lang, 'pair')}</button>

      {#if peers.length}
        <fieldset>
          <legend>{t(lang, 'peers')}</legend>
          {#each peers as p}
            <label class="option">
              <input class="sr-only" type="radio" name="peer" value={p.ip} bind:group={host} />
              <span><b>{p.name}</b><small><span class="dot" class:on={p.online} aria-hidden="true"></span> {t(lang, p.online ? 'online' : 'offline')} · {p.ip}</small></span>
            </label>
          {/each}
        </fieldset>
      {/if}
      <label class="field">{t(lang, 'host')}<input bind:value={host} placeholder="100.x.y.z" autocapitalize="off" spellcheck="false" /></label>
      <details>
        <summary>{t(lang, 'advanced')}</summary>
        <label class="field">{t(lang, 'port')}<input type="number" inputmode="numeric" min="1" max="65535" required bind:value={port} /></label>
      </details>
    {/if}

    {#if action.error}<ErrorNote {lang} raw={action.error} message={deviceErrors[action.code ?? ''] ?? 'action_failed'} />{/if}
    <button class="primary" disabled={action.busy}>{t(lang, 'save')}</button>
  </form>
{/if}

<style>
  h3 { overflow-wrap: anywhere; }
  form, fieldset { display: flex; flex-direction: column; gap: var(--s-3); }
  fieldset { gap: var(--s-2); border: 0; margin: 0; padding: 0; min-width: 0; }
  legend { padding: 0; margin-bottom: var(--s-2); font-size: 0.875rem; font-weight: 600; }
  .option { display: flex; gap: var(--s-3); align-items: center; padding: var(--s-3); border: 1px solid var(--border); border-radius: var(--r-md); cursor: pointer; transition: background-color 150ms; }
  .option::before { content: ''; flex: none; width: 16px; height: 16px; border-radius: 50%; border: 1px solid var(--muted-fg); }
  .option:hover { background: var(--hover); }
  .option:has(:checked) { border-color: var(--primary); background: color-mix(in oklab, var(--primary) 10%, transparent); }
  .option:has(:checked)::before { border: 5px solid var(--primary); }
  .option:has(:focus-visible) { outline: 2px solid var(--ring); outline-offset: 2px; }
  .option > span { min-width: 0; overflow-wrap: anywhere; }
  b { display: block; font-size: 0.875rem; }
  small { display: block; color: var(--muted-fg); font-size: 0.8125rem; }
  .field { display: flex; flex-direction: column; gap: 6px; font-size: 0.875rem; color: var(--muted-fg); }
  .status { display: flex; align-items: center; gap: var(--s-2); font-size: 0.875rem; }
  .dot { display: inline-block; flex: none; width: 8px; height: 8px; border-radius: 50%; border: 2px solid var(--muted-fg); }
  .dot.on { border: 0; background: var(--ok); }
</style>
