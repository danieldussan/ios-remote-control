<script lang="ts">
  import { agent, type Secrets } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { Order } from '$lib/order.svelte';
  import { asksApproval, bypassFor, orderUrl, ownerNonce } from '$lib/secrets';
  import OrderFailed from './OrderFailed.svelte';
  import Switch from './ui/Switch.svelte';

  let { lang, secrets }: { lang: Lang; secrets: Secrets } = $props();

  const nonce = ownerNonce();
  const order = new Order();
  const ask = $derived(asksApproval(secrets));
  const blocked = $derived(!nonce ? 'order_window' : !secrets.owner ? 'order_not_owner' : null);
  let confirming = $state(false);

  $effect(() => {
    void ask;
    confirming = false;
    order.reset();
    return () => order.reset();
  });

  const set = (to: boolean) => order.send(orderUrl('bypass', bypassFor(to), nonce));
</script>

<section class="card">
  <h3>{t(lang, 'approvals')}</h3>
  <Switch
    label={t(lang, 'ask_approval')}
    description={t(lang, 'ask_approval_d')}
    checked={ask}
    disabled={!!blocked || order.waiting || !agent.online}
    onchange={(to) => (to ? set(true) : (confirming = !confirming))}
  />
  {#if blocked}<p class="hint">{t(lang, blocked)}</p>{/if}
  {#if !ask}
    <p class="hint">{t(lang, 'bypass_warning')}</p>
  {:else if confirming}
    <p class="bad" role="alert">{t(lang, 'bypass_warning')}</p>
    <div class="end">
      <!-- svelte-ignore a11y_autofocus -->
      <button autofocus onclick={() => (confirming = false)}>{t(lang, 'cancel')}</button>
      <button class="danger" disabled={order.waiting} onclick={() => set(false)}>{t(lang, 'bypass_on')}</button>
    </div>
  {/if}
  <OrderFailed {lang} {order} />
</section>

<style>
  .bad { color: var(--err); }
</style>
