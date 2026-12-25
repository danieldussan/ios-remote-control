<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import ErrorNote from './ErrorNote.svelte';

  let { lang }: { lang: Lang } = $props();
  let key = $state('');
  let bad = $state(false);
  const action = new Action();

  async function submit(e: Event) {
    e.preventDefault();
    bad = false;
    bad = (await action.run(() => agent.login(key.trim()))) === false;
  }
</script>

<form class="card stand" onsubmit={submit}>
  <img src="/favicon.svg" alt="" width="64" height="64" />
  <h1>{t(lang, 'key_t')}</h1>
  <p class="muted">{t(lang, 'key_d')}</p>
  <input type="password" bind:value={key} aria-label={t(lang, 'key')} aria-invalid={bad} aria-describedby={bad ? 'key-error' : undefined} placeholder={t(lang, 'key')} autocomplete="current-password" />
  {#if bad}<p id="key-error" class="danger" role="alert">{t(lang, 'bad_key')}</p>{/if}
  {#if action.error}<ErrorNote {lang} raw={action.error} />{/if}
  <button class="primary" disabled={action.busy || !key.trim()}>{t(lang, 'enter')}</button>
</form>
