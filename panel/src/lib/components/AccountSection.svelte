<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api, type Account } from '$lib/agent.svelte';
  import { graceText } from '$lib/grace';
  import { t, type Lang } from '$lib/i18n';
  import ErrorNote from './ErrorNote.svelte';

  let { lang, account }: { lang: Lang; account: Account } = $props();

  let confirming = $state(false);
  const action = new Action();
</script>

<div class="line">
  <div>
    <b>{t(lang, 'account')}</b>
    <small>{account.grace_until ? graceText(lang, account.grace_until) : t(lang, 'signed_in')}</small>
  </div>
  {#if agent.isLocal && !confirming}<button onclick={() => (confirming = true)}>{t(lang, 'sign_out')}</button>{/if}
</div>
{#if !agent.isLocal}
  <p class="hint">{t(lang, 'local_only')}</p>
{:else if confirming}
  <p role="alert">{t(lang, 'sign_out_confirm')}</p>
  <div class="end">
    <!-- svelte-ignore a11y_autofocus -->
    <button autofocus onclick={() => (confirming = false)}>{t(lang, 'cancel')}</button>
    <button class="danger" disabled={action.busy} onclick={() => action.run(api.accountLogout)}>{t(lang, 'sign_out')}</button>
  </div>
{/if}
{#if action.error}<ErrorNote {lang} raw={action.error} />{/if}
