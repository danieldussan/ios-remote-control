<script lang="ts">
  import { t, type Key, type Lang } from '$lib/i18n';
  import { VIEWS, type ViewName } from '$lib/nav';
  import { nav } from '$lib/nav.svelte';
  import Icon, { type IconName } from './ui/Icon.svelte';

  let { lang }: { lang: Lang } = $props();

  const items: Record<ViewName, [IconName, Key]> = {
    flota: ['grid', 'nav_flota'],
    control: ['phone', 'nav_control'],
    secretos: ['key', 'secrets'],
    estadisticas: ['chart', 'nav_estadisticas'],
    automatizar: ['clock', 'nav_automatizar'],
    asistente: ['spark', 'nav_asistente'],
    ajustes: ['gear', 'nav_ajustes']
  };
</script>

{#each VIEWS as view (view)}
  <button class="ghost" data-view={view} aria-current={nav.view === view ? 'page' : undefined} onclick={() => nav.go(view)}>
    <Icon name={items[view][0]} /><span>{t(lang, items[view][1])}</span>
  </button>
{/each}

<style>
  button { justify-content: flex-start; }
  button[aria-current] { background: var(--sig-soft); color: var(--sig); }
</style>
