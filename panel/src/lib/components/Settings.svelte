<script lang="ts">
  import { agent, api, type Connection, type Peer, type RemoteInfo } from '$lib/agent.svelte';
  import Remote from './Remote.svelte';
  import { t, type Lang } from '$lib/i18n';

  let { lang, onclose }: { lang: Lang; onclose: () => void } = $props();

  let conn = $state<Connection | null>(null);
  let peers = $state<Peer[]>([]);
  let mode = $state<Connection['mode']>('usb');
  let host = $state('');
  let port = $state(49152);
  let msg = $state('');
  let busy = $state(false);

  $effect(() => {
    api.connection().then((c) => {
      conn = c;
      mode = c.mode;
      host = c.host ?? '';
      port = c.port;
    });
    api.peers().then((p) => (peers = p)).catch(() => {});
  });

  async function run(fn: () => Promise<Connection>, ok?: () => void) {
    busy = true;
    msg = '';
    try {
      conn = await fn();
      host = conn.host ?? host;
      ok?.();
    } catch (e) {
      msg = (e as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

<div class="backdrop" role="presentation" onclick={onclose}></div>
<aside>
  <header>
    <h2>{t(lang, 'settings')}</h2>
    <button class="ghost" onclick={onclose}>{t(lang, 'close')}</button>
  </header>

  <label class="opt"><input type="radio" bind:group={mode} value="auto" /> {t(lang, 'mode_auto')}</label>
  <label class="opt"><input type="radio" bind:group={mode} value="usb" /> {t(lang, 'mode_usb')}</label>
  <label class="opt"><input type="radio" bind:group={mode} value="network" /> {t(lang, 'mode_network')}</label>

  {#if mode !== 'usb'}
    <section>
      <p class="status">
        <span class="dot" class:on={!!conn?.udid}></span>
        {conn?.udid ? `${t(lang, 'paired')}: ${conn.name ?? conn.udid}` : t(lang, 'not_paired')}
      </p>
      <p class="hint">{t(lang, 'pair_hint')}</p>
      <button disabled={busy} onclick={() => run(() => api.pair(host || null, port))}>{t(lang, 'pair')}</button>

      {#if peers.length}
        <label>{t(lang, 'peers')}
          <select onchange={(e) => (host = e.currentTarget.value)}>
            <option value="">{t(lang, 'pick_peer')}</option>
            {#each peers as p}
              <option value={p.ip} selected={p.ip === host}>{p.name} · {p.ip}{p.online ? '' : ' (offline)'}</option>
            {/each}
          </select>
        </label>
      {/if}
      <label>{t(lang, 'host')}<input bind:value={host} placeholder="100.x.y.z" /></label>
      <label>{t(lang, 'port')}<input type="number" bind:value={port} /></label>
    </section>
  {/if}

  {#if agent.isLocal}<Remote {lang} />{/if}

  {#if msg}<p class="err">{msg}</p>{/if}
  <button class="primary" disabled={busy} onclick={() => run(() => api.setConnection({ mode, host: host || null, port }), onclose)}>
    {t(lang, 'save')}
  </button>
</aside>

<style>
  .backdrop { position: fixed; inset: 0; background: #0008; z-index: 10; }
  aside { position: fixed; z-index: 11; top: 0; right: 0; bottom: 0; width: min(380px, 100%); background: var(--panel); border-left: 1px solid var(--line); padding: 20px; display: flex; flex-direction: column; gap: 14px; overflow: auto; animation: slide .18s ease-out; }
  @keyframes slide { from { transform: translateX(24px); opacity: 0; } }
  header { display: flex; justify-content: space-between; align-items: center; }
  h2 { margin: 0; font-size: 17px; }
  .opt { display: flex; gap: 8px; align-items: center; font-size: 14px; cursor: pointer; }
  section { display: flex; flex-direction: column; gap: 12px; padding: 14px; border: 1px solid var(--line); border-radius: 12px; }
  label { display: flex; flex-direction: column; gap: 6px; font-size: 13px; color: var(--muted); }
  input:not([type='radio']), select { background: var(--bg); color: var(--fg); border: 1px solid var(--line); border-radius: 8px; padding: 9px 10px; font: inherit; }
  .status { display: flex; align-items: center; gap: 8px; margin: 0; font-size: 14px; }
  .dot { width: 9px; height: 9px; border-radius: 50%; background: #666; }
  .dot.on { background: var(--ok); }
  .hint { margin: 0; font-size: 12.5px; color: var(--muted); }
  .err { color: var(--bad); font-size: 13px; margin: 0; white-space: pre-wrap; }
</style>
