<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api, type Account } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { graceText } from '$lib/grace';
  import ErrorNote from './ErrorNote.svelte';

  let { lang, account }: { lang: Lang; account: Account } = $props();

  let confirming = $state(false);
  const action = new Action();
</script>

<section aria-labelledby="account-title">
  <h3 id="account-title">{t(lang, 'account')}</h3>
  <p class="hint">{account.grace_until ? graceText(lang, account.grace_until) : t(lang, 'signed_in')}</p>

  {#if !agent.isLocal}
    <p class="hint">{t(lang, 'local_only')}</p>
  {:else if confirming}
    <p role="alert">{t(lang, 'sign_out_confirm')}</p>
    <div class="row">
      <!-- svelte-ignore a11y_autofocus -->
      <button autofocus onclick={() => (confirming = false)}>{t(lang, 'cancel')}</button>
      <button class="danger" disabled={action.busy} onclick={() => action.run(api.accountLogout)}>{t(lang, 'sign_out')}</button>
    </div>
  {:else}
    <button onclick={() => (confirming = true)}>{t(lang, 'sign_out')}</button>
  {/if}
  {#if action.error}<ErrorNote {lang} raw={action.error} />{/if}
</section>

<style>
  section { display: flex; flex-direction: column; gap: var(--s-2); padding-top: var(--s-4); border-top: 1px solid var(--border); }
  p { font-size: 0.875rem; }
  .row { display: flex; gap: var(--s-2); }
  .row button { flex: 1; }
</style>
