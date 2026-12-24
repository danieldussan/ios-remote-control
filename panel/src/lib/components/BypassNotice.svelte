<script lang="ts">
  import type { Secrets } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { Order } from '$lib/order.svelte';
  import { bypassNotice, orderUrl, ownerNonce } from '$lib/secrets';
  import OrderFailed from './OrderFailed.svelte';

  let { lang, secrets }: { lang: Lang; secrets: Secrets } = $props();
  const notice = $derived(bypassNotice(secrets)!);
  const failures = $derived(secrets.unsaved ?? 0);

  const nonce = ownerNonce();
  const order = new Order();

  // Leaving is the answer to "off"; another failure is the answer to a retry.
  $effect(() => {
    void failures;
    return () => order.reset();
  });
</script>

<div class="notice" role="status">
  <p>{t(lang, notice.text)}</p>
  {#if nonce}
    <button disabled={order.waiting} onclick={() => order.send(orderUrl('bypass', 'off', nonce))}>{t(lang, notice.action)}</button>
  {/if}
  <OrderFailed {lang} {order} />
</div>

<style>
  .notice { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: var(--s-2) var(--s-3); padding: var(--s-2) var(--s-4); font-size: 0.8125rem; color: var(--danger); border-bottom: 1px solid var(--border); }
</style>
