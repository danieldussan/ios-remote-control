<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api, type RemoteInfo } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import ErrorNote from './ErrorNote.svelte';

  let { lang }: { lang: Lang } = $props();

  let info = $state<RemoteInfo | null>(null);
  let reveal = $state(false);
  let copied = $state('');
  const action = new Action();

  $effect(() => {
    action.run(api.remote).then((r) => r && (info = r));
  });

  async function toggle() {
    const next = await action.run(info?.enabled ? api.disableRemote : api.enableRemote);
    if (next) info = next;
  }

  async function copy(what: string, text: string) {
    await action.run(() => navigator.clipboard.writeText(text));
    if (action.error) return;
    copied = what;
    setTimeout(() => (copied = ''), 1500);
  }
</script>

<section aria-labelledby="remote-title">
  <h3 id="remote-title">{t(lang, 'remote')}</h3>
  <p class="hint">{t(lang, 'remote_d')}</p>

  {#if info && !info.tailscale}
    <p class="hint">{t(lang, 'no_tailscale')}</p>
  {:else if info}
    <button class={info.enabled ? '' : 'primary'} disabled={action.busy} onclick={toggle}>
      {t(lang, info.enabled ? 'remote_off' : 'remote_on')}
    </button>

    {#if info.enabled && info.panel_url}
      <p class="status"><span class="dot" aria-hidden="true"></span>{t(lang, 'remote_active')}</p>
      <label>{t(lang, 'remote_url')}
        <div class="row">
          <input readonly value={info.panel_url} />
          <button onclick={() => copy('url', info!.panel_url!)}>{t(lang, copied === 'url' ? 'copied' : 'copy')}</button>
        </div>
      </label>
      <label>{t(lang, 'key')}
        <div class="row">
          <input readonly type={reveal ? 'text' : 'password'} value={info.key} />
          <button onclick={() => (reveal = !reveal)}>{t(lang, reveal ? 'hide' : 'show')}</button>
          <button onclick={() => copy('key', info!.key)}>{t(lang, copied === 'key' ? 'copied' : 'copy')}</button>
        </div>
      </label>
      <div class="qr">
        <img src="/api/remote/qr" alt={t(lang, 'qr')} width="168" height="168" />
        <span class="hint">{t(lang, 'scan')}</span>
      </div>
      <p class="hint">{t(lang, 'remote_steps')}</p>
    {/if}
  {/if}

  {#if action.error}
    <ErrorNote {lang} raw={action.error} />
    {#if info}<p class="hint">{t(lang, 'perm_hint')} <code>{info.operator_hint}</code></p>{/if}
  {/if}
</section>

<style>
  section { display: flex; flex-direction: column; gap: var(--s-3); padding-top: var(--s-4); border-top: 1px solid var(--border); }
  label { display: flex; flex-direction: column; gap: 6px; font-size: 0.875rem; color: var(--muted-fg); }
  .row { display: flex; gap: 6px; }
  .row input { flex: 1; }
  .status { display: flex; align-items: center; gap: var(--s-2); font-size: 0.875rem; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--ok); }
  code { background: var(--background); padding: 2px 6px; border-radius: 6px; user-select: all; overflow-wrap: anywhere; }
  .qr { display: flex; flex-direction: column; align-items: center; gap: var(--s-2); text-align: center; }
  .qr img { background: #fff; border-radius: var(--r-md); padding: 6px; }
</style>
