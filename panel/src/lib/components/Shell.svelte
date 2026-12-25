<script lang="ts">
  import type { DeviceState } from '$lib/agent.svelte';
  import type { Lang } from '$lib/i18n';
  import type { Snippet } from 'svelte';
  import Notices from './Notices.svelte';
  import Palette from './Palette.svelte';
  import Sidebar from './Sidebar.svelte';
  import TabBar from './TabBar.svelte';

  let { lang, devices, children }: { lang: Lang; devices: DeviceState[]; children: Snippet } = $props();
</script>

<div class="app">
  <Sidebar {lang} {devices} />
  <div class="content">
    <Notices {lang} />
    <main>{@render children()}</main>
  </div>
  <TabBar {lang} />
</div>
<Palette {lang} {devices} />

<style>
  .app { display: grid; grid-template-columns: 232px minmax(0, 1fr); grid-template-rows: minmax(0, 1fr); height: 100dvh; padding: env(safe-area-inset-top) env(safe-area-inset-right) 0 env(safe-area-inset-left); }
  .content { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  main { flex: 1; min-height: 0; overflow: auto; }
  @media (max-width: 760px) {
    .app { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr) auto; }
  }
</style>
