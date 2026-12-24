<script lang="ts">
  import { t, type Lang } from '$lib/i18n';
  import type { Order } from '$lib/order.svelte';

  let { lang, order }: { lang: Lang; order: Order } = $props();
</script>

{#if order.failed}
  <div class="failed" role="alert">
    <p>{t(lang, 'order_failed')}</p>
    <button onclick={() => order.retry()}>{t(lang, 'retry')}</button>
  </div>
{/if}

<style>
  .failed { display: flex; align-items: center; justify-content: space-between; gap: var(--s-2); color: var(--danger); font-size: 0.875rem; }
</style>
