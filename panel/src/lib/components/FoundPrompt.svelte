<!-- An iPhone that is not added is on the cable: without this, adding it is hidden. -->
<script lang="ts">
  import { api } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { ui } from '$lib/ui.svelte';
  import { onMount } from 'svelte';

  const EVERY = 3000;

  let { lang }: { lang: Lang } = $props();

  let found = $state(false);

  async function load() {
    // A failed look is not worth a message here: the next one is seconds away.
    const list = await api.devices().catch(() => null);
    if (list) found = list.devices.length < list.limit && list.found.length > 0;
  }

  onMount(() => {
    load();
    const timer = setInterval(load, EVERY);
    return () => clearInterval(timer);
  });
</script>

{#if found}
  <aside aria-label={t(lang, 'found_t')}>
    <p role="status">{t(lang, 'found_prompt')}</p>
    <button class="primary" onclick={() => (ui.add = true)}>{t(lang, 'add_iphone')}</button>
  </aside>
{/if}

<style>
  aside { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 16px; text-align: center; }
</style>
