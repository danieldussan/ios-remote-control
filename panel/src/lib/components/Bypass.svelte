<script lang="ts">
  import { agent, type Secrets } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { Order } from '$lib/order.svelte';
  import { orderUrl, ownerNonce } from '$lib/secrets';
  import OrderFailed from './OrderFailed.svelte';

  let { lang, secrets }: { lang: Lang; secrets: Secrets } = $props();

  const nonce = ownerNonce();
  const order = new Order();
  const on = $derived(secrets.bypass);
  const blocked = $derived(!nonce ? 'order_window' : !secrets.owner ? 'order_not_owner' : null);
  let confirming = $state(false);

  $effect(() => {
    void on;
    confirming = false;
    order.reset();
    return () => order.reset();
  });

  const set = (to: 'on' | 'off') => order.send(orderUrl('bypass', to, nonce));
</script>

<div class="bypass">
  <button
    class="toggle"
    role="switch"
    aria-checked={on}
    aria-describedby={blocked ? 'bypass-blocked' : undefined}
    disabled={!!blocked || order.waiting || !agent.online}
    onclick={() => (on ? set('off') : (confirming = !confirming))}
  >
    <span>{t(lang, 'bypass')}</span>
    <span class="track" aria-hidden="true"></span>
  </button>
  {#if blocked}<p class="hint" id="bypass-blocked">{t(lang, blocked)}</p>{/if}
  {#if on}
    <p class="hint">{t(lang, 'bypass_warning')}</p>
  {:else if confirming}
    <p class="warning" role="alert">{t(lang, 'bypass_warning')}</p>
    <div class="row">
      <!-- svelte-ignore a11y_autofocus -->
      <button autofocus onclick={() => (confirming = false)}>{t(lang, 'cancel')}</button>
      <button class="danger" disabled={order.waiting} onclick={() => set('on')}>{t(lang, 'bypass_on')}</button>
    </div>
  {/if}
  <OrderFailed {lang} {order} />
</div>

<style>
  .bypass { display: flex; flex-direction: column; gap: var(--s-2); }
  .toggle { justify-content: space-between; gap: var(--s-3); white-space: normal; text-align: left; }
  .track { flex: none; width: 36px; height: 20px; padding: 2px; border-radius: 10px; background: var(--muted-fg); }
  .track::after { content: ''; display: block; width: 16px; height: 16px; border-radius: 50%; background: var(--card); transition: transform 150ms var(--ease-out); }
  [aria-checked='true'] .track { background: var(--danger); }
  [aria-checked='true'] .track::after { transform: translateX(16px); }
  .warning { color: var(--danger); font-size: 0.875rem; }
  .row { display: flex; gap: var(--s-2); }
  .row button { flex: 1; }
</style>
