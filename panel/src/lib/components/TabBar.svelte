<script lang="ts">
  import { t, type Lang } from '$lib/i18n';
  import NavButtons from './NavButtons.svelte';

  let { lang }: { lang: Lang } = $props();
</script>

<nav aria-label={t(lang, 'nav')}><NavButtons {lang} /></nav>

<style>
  nav { display: none; }
  @media (max-width: 760px) {
    nav { display: grid; grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr); background: var(--panel); border-top: 1px solid var(--line); padding-bottom: env(safe-area-inset-bottom); }
    nav :global(button) { flex-direction: column; justify-content: center; gap: 2px; min-width: 0; min-height: 56px; padding: 0; border: 0; border-radius: 0; font-size: 10px; }
    nav :global(button[data-view='automatizar']),
    nav :global(button[data-view='asistente']) { display: none; }
  }
</style>
