<script lang="ts">
  import { api, type RemoteInfo } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';

  let { lang }: { lang: Lang } = $props();

  let info = $state<RemoteInfo | null>(null);
  let busy = $state(false);
  let err = $state('');
  let reveal = $state(false);
  let copied = $state('');

  $effect(() => {
    api.remote().then((r) => (info = r)).catch((e) => (err = e.message));
  });

  async function toggle() {
    busy = true;
    err = '';
    try {
      info = info?.enabled ? await api.disableRemote() : await api.enableRemote();
    } catch (e) {
      err = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  async function copy(what: string, text: string) {
    await navigator.clipboard.writeText(text);
    copied = what;
    setTimeout(() => (copied = ''), 1500);
  }
</script>

<section>
  <h3>{t(lang, 'remote')}</h3>
  <p class="hint">{t(lang, 'remote_d')}</p>

  {#if info && !info.tailscale}
    <p class="err">{t(lang, 'no_tailscale')}</p>
  {:else if info}
    <button class={info.enabled ? '' : 'primary'} disabled={busy} onclick={toggle}>
      {info.enabled ? t(lang, 'remote_off') : t(lang, 'remote_on')}
    </button>

    {#if info.enabled && info.panel_url}
      <p class="status"><span class="dot on"></span>{t(lang, 'remote_active')}</p>
      <label>{t(lang, 'remote_url')}
        <div class="row">
          <input readonly value={info.panel_url} />
          <button onclick={() => copy('url', info!.panel_url!)}>{copied === 'url' ? t(lang, 'copied') : t(lang, 'copy')}</button>
        </div>
      </label>
      <label>{t(lang, 'key')}
        <div class="row">
          <input readonly type={reveal ? 'text' : 'password'} value={info.key} />
          <button onclick={() => (reveal = !reveal)}>{reveal ? t(lang, 'hide') : t(lang, 'show')}</button>
          <button onclick={() => copy('key', info!.key)}>{copied === 'key' ? t(lang, 'copied') : t(lang, 'copy')}</button>
        </div>
      </label>
      <div class="qr">
        <img src="/api/remote/qr" alt="QR" width="168" height="168" />
        <span class="hint">{t(lang, 'scan')}</span>
      </div>
      <p class="hint">{t(lang, 'remote_steps')}</p>
    {/if}
  {/if}

  {#if err}
    <p class="err">{err}</p>
    {#if info}<p class="hint">{t(lang, 'perm_hint')} <code>{info.operator_hint}</code></p>{/if}
  {/if}
</section>

<style>
  section { display: flex; flex-direction: column; gap: 12px; padding: 14px; border: 1px solid var(--line); border-radius: 12px; }
  h3 { margin: 0; font-size: 15px; }
  label { display: flex; flex-direction: column; gap: 6px; font-size: 13px; color: var(--muted); }
  .row { display: flex; gap: 6px; }
  .row input { flex: 1; min-width: 0; background: var(--bg); color: var(--fg); border: 1px solid var(--line); border-radius: 8px; padding: 9px 10px; font: inherit; }
  .status { display: flex; align-items: center; gap: 8px; margin: 0; font-size: 14px; }
  .dot { width: 9px; height: 9px; border-radius: 50%; background: var(--ok); }
  .hint { margin: 0; font-size: 12.5px; color: var(--muted); }
  .err { color: var(--bad); font-size: 13px; margin: 0; white-space: pre-wrap; }
  code { background: var(--bg); padding: 2px 6px; border-radius: 6px; user-select: all; }
  .qr { display: flex; flex-direction: column; align-items: center; gap: 8px; }
  .qr img { background: #fff; border-radius: 10px; padding: 6px; }
</style>
