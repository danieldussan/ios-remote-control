<!-- The chosen iPhone is away and another one is on the cable: without this, adding it is hidden in the settings. -->
<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api, type DeviceList } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import { deviceErrors } from '$lib/device-errors';
  import { t, type Lang } from '$lib/i18n';
  import { onMount } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';

  const EVERY = 3000;

  let { lang }: { lang: Lang } = $props();

  let found = $state<DeviceList['found']>([]);
  const action = new Action();

  async function load() {
    // A failed look is not worth a message here: the next one is seconds away.
    const list = await api.devices().catch(() => null);
    if (list) found = list.devices.length < list.limit ? list.found : [];
  }

  async function add(udid: string) {
    const added = await action.run(() => api.addDevice(udid));
    if (added) chosen.select(added.id);
  }

  onMount(() => {
    load();
    const timer = setInterval(load, EVERY);
    return () => clearInterval(timer);
  });
</script>

{#if found.length}
  <aside aria-label={t(lang, 'found_t')}>
    <p role="status">{t(lang, 'found_prompt')}</p>
    {#each found as f (f.udid)}
      <button class="primary" disabled={action.busy} onclick={() => add(f.udid)}>
        {t(lang, 'add')} {f.name ?? `${t(lang, 'iphone_new')} · ${f.udid.slice(-4)}`}
      </button>
    {/each}
    {#if action.error}<ErrorNote {lang} raw={action.error} message={deviceErrors[action.code ?? ''] ?? 'action_failed'} />{/if}
  </aside>
{/if}

<style>
  aside { display: flex; flex-direction: column; align-items: center; gap: var(--s-2); padding: var(--s-4); text-align: center; }
  p { font-size: 0.875rem; color: var(--muted-fg); }
</style>
