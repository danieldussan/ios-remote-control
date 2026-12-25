<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api, type RemoteInfo } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { toast } from '$lib/toast.svelte';
  import { onMount } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';
  import Dialog from './ui/Dialog.svelte';
  import Switch from './ui/Switch.svelte';

  let { lang }: { lang: Lang } = $props();

  let info = $state<RemoteInfo | null>(null);
  let reveal = $state(false);
  let qr = $state(false);
  const action = new Action();

  onMount(() => void action.run(api.remote).then((r) => r && (info = r)));

  async function toggle() {
    const next = await action.run(info?.enabled ? api.disableRemote : api.enableRemote);
    if (next) info = next;
  }

  async function copy(text: string) {
    await action.run(() => navigator.clipboard.writeText(text));
    if (!action.error) toast.show(t(lang, 'copied'));
  }
</script>

<p class="hint">{t(lang, 'remote_d')}</p>

{#if info && !info.tailscale}
  <p class="hint">{t(lang, 'no_tailscale')}</p>
{:else if info}
  <Switch label={t(lang, 'remote_switch')} description={t(lang, 'remote_switch_d')} checked={info.enabled} disabled={action.busy} onchange={toggle} />

  {#if info.enabled && info.panel_url}
    <label>{t(lang, 'remote_url')}
      <span class="row">
        <input readonly value={info.panel_url} />
        <button onclick={() => copy(info!.panel_url!)}>{t(lang, 'copy')}<span class="sr-only"> {t(lang, 'remote_url')}</span></button>
      </span>
    </label>
    <label>{t(lang, 'key')}
      <span class="row">
        <input readonly type={reveal ? 'text' : 'password'} value={info.key} />
        <button aria-pressed={reveal} onclick={() => (reveal = !reveal)}>{t(lang, reveal ? 'hide' : 'show')}</button>
        <button onclick={() => copy(info!.key)}>{t(lang, 'copy')}<span class="sr-only"> {t(lang, 'key')}</span></button>
      </span>
    </label>
    <button onclick={() => (qr = true)}>{t(lang, 'show_qr')}</button>
    <p class="hint">{t(lang, 'remote_steps')}</p>
  {/if}
{:else if !action.error}
  <p class="hint" role="status">{t(lang, 'loading')}</p>
{/if}

{#if action.error}
  <ErrorNote {lang} raw={action.error} />
  {#if info}<p class="hint">{t(lang, 'perm_hint')} <code>{info.operator_hint}</code></p>{/if}
{/if}

{#if qr}
  <Dialog title={t(lang, 'qr')} onclose={() => (qr = false)}>
    <img src="/api/remote/qr" alt={t(lang, 'qr')} width="220" height="220" />
    <p class="hint">{t(lang, 'scan')}</p>
    <div class="end"><button onclick={() => (qr = false)}>{t(lang, 'close')}</button></div>
  </Dialog>
{/if}

<style>
  label { display: flex; flex-direction: column; gap: 6px; font-weight: 600; }
  .row { display: flex; flex-wrap: wrap; gap: 6px; font-weight: 400; }
  .row input { flex: 1; min-width: 140px; }
  code { padding: 2px 6px; border-radius: 6px; background: var(--panel-2); font-family: var(--mono); user-select: all; overflow-wrap: anywhere; }
  img { align-self: center; max-width: 100%; height: auto; padding: 6px; border-radius: 10px; background: #fff; }
</style>
