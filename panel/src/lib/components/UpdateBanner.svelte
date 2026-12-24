<script lang="ts" module>
  declare global {
    interface Window {
      __aresUpdate?: { version: string; mode: 'install' | 'manual' };
    }
  }
</script>

<script lang="ts">
  import { t, type Lang } from '$lib/i18n';

  let { lang }: { lang: Lang } = $props();

  let version = $state(window.__aresUpdate?.version);
  // In memory on purpose: "later" lasts until the next start.
  let dismissed = $state('');

  $effect(() => {
    const read = () => (version = window.__aresUpdate?.version);
    window.addEventListener('ares:update', read);
    return () => window.removeEventListener('ares:update', read);
  });
</script>

{#if version && version !== dismissed}
  <aside>
    <p role="status">{t(lang, 'update_t').replace('{version}', version)}</p>
    <!-- The desktop app cancels this navigation and does the update. -->
    <button class="primary" onclick={() => (location.href = 'ares-connect://update')}>{t(lang, 'update')}</button>
    <button onclick={() => (dismissed = version ?? '')}>{t(lang, 'later')}</button>
  </aside>
{/if}

<style>
  aside { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: var(--s-2) var(--s-3); padding: var(--s-2) var(--s-4); background: var(--card); border-bottom: 1px solid var(--border); font-size: 0.875rem; }
  @media (max-width: 640px) {
    p { width: 100%; text-align: center; }
  }
</style>
