<script lang="ts">
  import { agent } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';

  let { lang }: { lang: Lang } = $props();
  let key = $state('');
  let bad = $state(false);
  let busy = $state(false);

  async function submit(e: Event) {
    e.preventDefault();
    busy = true;
    bad = !(await agent.login(key.trim()));
    busy = false;
  }
</script>

<form class="card" onsubmit={submit}>
  <h1>{t(lang, 'login_t')}</h1>
  <p>{t(lang, 'login_d')}</p>
  <input type="password" bind:value={key} placeholder={t(lang, 'key')} autocomplete="current-password" />
  {#if bad}<p class="err">{t(lang, 'bad_key')}</p>{/if}
  <button class="primary" disabled={busy || !key.trim()}>{t(lang, 'enter')}</button>
</form>

<style>
  .card { width: min(420px, calc(100% - 32px)); text-align: center; display: flex; flex-direction: column; gap: 12px; padding: 28px; background: var(--panel); border: 1px solid var(--line); border-radius: 18px; }
  h1 { margin: 0; font-size: 20px; }
  p { margin: 0; color: var(--muted); }
  input { background: var(--bg); color: var(--fg); border: 1px solid var(--line); border-radius: 10px; padding: 11px 12px; font: inherit; }
  .err { color: var(--bad); font-size: 13px; }
</style>
