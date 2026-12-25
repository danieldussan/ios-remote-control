<script lang="ts">
  import Icon from '$lib/components/ui/Icon.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { ui } from '$lib/ui.svelte';
  import type { Snippet } from 'svelte';

  let { lang, title, subtitle, children }: { lang: Lang; title: string; subtitle?: string; children?: Snippet } = $props();
</script>

<header>
  <div class="grow">
    <h1>{title}</h1>
    {#if subtitle}<p>{subtitle}</p>{/if}
  </div>
  {@render children?.()}
  <button onclick={() => (ui.palette = true)} aria-keyshortcuts="Control+K Meta+K">
    <Icon name="search" /><span class="word">{t(lang, 'search')}</span> <kbd aria-hidden="true">Ctrl K</kbd>
  </button>
</header>

<style>
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .grow { flex: 1; min-width: 180px; overflow-wrap: anywhere; }
  @media (max-width: 760px) {
    .grow { min-width: 0; }
    .word { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
    kbd { display: none; }
  }
</style>
