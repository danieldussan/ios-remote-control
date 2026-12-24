<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api } from '$lib/agent.svelte';
  import { t, type Key, type Lang } from '$lib/i18n';
  import type { AccountView } from '$lib/view';
  import ErrorNote from './ErrorNote.svelte';

  let { lang, state: account, contactUrl }: { lang: Lang; state: AccountView; contactUrl?: string } = $props();

  const action = new Action();
  let local = $state(agent.isLocal);
  let link = $state('');
  let copied = $state(false);

  const texts: Record<Exclude<AccountView, 'checking'>, [Key, Key]> = {
    signed_out: ['signed_out_t', 'signed_out_d'],
    signing_in: ['signing_in_t', 'signing_in_d'],
    inactive: ['inactive_t', 'inactive_d'],
    suspended: ['suspended_t', 'suspended_d'],
    offline: ['offline_t', 'offline_d']
  };
  const contact = $derived(contactUrl?.startsWith('https://') ? contactUrl : null);

  // Only the agent knows whether this request came through remote access.
  $effect(() => {
    api.account().then((a) => (local = a.local ?? agent.isLocal)).catch(() => {});
  });

  async function signIn() {
    const started = await action.run(api.accountLogin);
    if (started) link = started.url;
  }

  async function copy() {
    await action.run(() => navigator.clipboard.writeText(link));
    if (action.error) return;
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

{#if account === 'checking'}
  <div class="late" role="status">
    <div class="spin" aria-hidden="true"></div>
    <p class="muted">{t(lang, 'account_checking')}</p>
  </div>
{:else}
  <section class="card" aria-live="polite">
    <img src="/favicon.svg" alt="" width="64" height="64" />
    <h1>{t(lang, texts[account][0])}</h1>
    <p class="muted">{t(lang, texts[account][1])}</p>

    {#if !local}
      <p><strong>{t(lang, 'local_only')}</strong></p>
    {:else if account === 'signed_out'}
      <button class="primary" disabled={action.busy} onclick={signIn}>{t(lang, 'sign_in')}</button>
    {:else if account === 'signing_in'}
      <div class="spin" aria-hidden="true"></div>
      {#if link}<button onclick={copy}>{t(lang, copied ? 'copied' : 'copy_link')}</button>{/if}
      <button disabled={action.busy} onclick={signIn}>{t(lang, 'start_again')}</button>
    {:else if account === 'inactive'}
      {#if contact}<a class="button primary" href={contact} target="_blank" rel="noopener noreferrer">{t(lang, 'contact')}</a>{/if}
      <button disabled={action.busy} onclick={() => action.run(api.accountCheck)}>{t(lang, 'check_again')}</button>
      <button class="link" disabled={action.busy} onclick={signIn}>{t(lang, 'change_account')}</button>
    {:else if account === 'suspended'}
      <button disabled={action.busy} onclick={signIn}>{t(lang, 'change_account')}</button>
    {:else}
      <button class="primary" disabled={action.busy} onclick={() => action.run(api.accountCheck)}>{t(lang, 'retry')}</button>
    {/if}

    {#if action.error}<ErrorNote {lang} raw={action.error} />{/if}
  </section>
{/if}

<style>
  .late { display: flex; flex-direction: column; align-items: center; gap: var(--s-3); animation: late 150ms 400ms both; }
  @keyframes late { from { opacity: 0; } }
</style>
