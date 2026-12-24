<script lang="ts">
  import { t, type Lang } from '$lib/i18n';
  import { Order } from '$lib/order.svelte';
  import { orderUrl, ownerNonce } from '$lib/secrets';
  import OrderFailed from './OrderFailed.svelte';

  let { lang }: { lang: Lang } = $props();

  const nonce = ownerNonce();
  const order = new Order();

  // It is only mounted while the bypass is on, so leaving it is the answer.
  $effect(() => () => order.reset());
</script>

<div class="notice" role="status">
  <p>{t(lang, 'bypass_active')}</p>
  {#if nonce}
    <button disabled={order.waiting} onclick={() => order.send(orderUrl('bypass', 'off', nonce))}>{t(lang, 'bypass_off')}</button>
  {/if}
  <OrderFailed {lang} {order} />
</div>

<style>
  .notice { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: var(--s-2) var(--s-3); padding: var(--s-2) var(--s-4); font-size: 0.8125rem; color: var(--danger); border-bottom: 1px solid var(--border); }
</style>
