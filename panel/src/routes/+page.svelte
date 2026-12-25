<script lang="ts">
  import '$lib/theme.css';
  import { agent } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import AddWizard from '$lib/components/AddWizard.svelte';
  import AccountScreen from '$lib/components/AccountScreen.svelte';
  import Login from '$lib/components/Login.svelte';
  import Notices from '$lib/components/Notices.svelte';
  import SecretRequest from '$lib/components/SecretRequest.svelte';
  import Shell from '$lib/components/Shell.svelte';
  import TypeSecret from '$lib/components/TypeSecret.svelte';
  import Toast from '$lib/components/ui/Toast.svelte';
  import { startDecoder } from '$lib/decoder';
  import { deviceName, hasList } from '$lib/devices';
  import { detectLang, t, type Lang } from '$lib/i18n';
  import { startView, viewFromHash } from '$lib/nav';
  import { nav } from '$lib/nav.svelte';
  import { ui } from '$lib/ui.svelte';
  import { toView } from '$lib/view';
  import Control from '$lib/views/Control.svelte';
  import Fleet from '$lib/views/Fleet.svelte';
  import Secrets from '$lib/views/Secrets.svelte';
  import Settings from '$lib/views/Settings.svelte';
  import Soon from '$lib/views/Soon.svelte';
  import Stats from '$lib/views/Stats.svelte';
  import { onMount } from 'svelte';

  const lang: Lang = detectLang();
  document.documentElement.lang = lang;

  const s = $derived(agent.snap);
  const devices = $derived(s.devices ?? []);
  const device = $derived(chosen.device);
  const several = $derived(hasList(s.devices));
  const fallback = t(lang, 'iphone_new');
  // What the panel and the viewer call the chosen iPhone.
  const name = $derived(
    !device ? undefined : several ? deviceName(device, s.devices!, fallback) : (device.name ?? device.device?.name)
  );
  const view = $derived(
    toView({ online: agent.online, authRequired: agent.authRequired, streamReady: !!agent.viewerSrc(device), stage: s.stage, account: s.account, device })
  );

  // The first list of iPhones says where to start.
  $effect(() => {
    if (s.devices && !viewFromHash(location.hash)) nav.start(startView(s.devices.length));
  });
  // Until then the status card says what is going on.
  const shown = $derived(s.devices ? (nav.view ?? startView(devices.length)) : (nav.view ?? 'control'));

  // The agent takes pictures to decode only from the app on its own computer.
  let decoder: ReturnType<typeof startDecoder> | undefined;
  $effect(() => {
    if (agent.online) decoder?.retry();
  });

  onMount(() => {
    agent.start();
    if (agent.isLocal) decoder = startDecoder();
    return () => {
      agent.stop();
      decoder?.stop();
    };
  });
</script>

<svelte:head><title>{t(lang, 'app')}</title></svelte:head>

{#if view.kind === 'key' || view.kind === 'account'}
  <div class="alone">
    <Notices {lang} />
    <main>
      {#if view.kind === 'key'}
        <Login {lang} />
      {:else}
        <AccountScreen {lang} state={view.state} contactUrl={s.account?.contact_url} />
      {/if}
    </main>
  </div>
{:else}
  <Shell {lang} {devices}>
    {#if shown === 'control'}
      <Control {lang} {view} {device} {name} />
    {:else if shown === 'flota'}
      <Fleet {lang} {devices} />
    {:else if shown === 'automatizar' || shown === 'asistente'}
      <Soon {lang} view={shown} />
    {:else if shown === 'secretos'}
      <Secrets {lang} {devices} />
    {:else if shown === 'estadisticas'}
      <Stats {lang} {devices} />
    {:else}
      <Settings {lang} {devices} />
    {/if}
  </Shell>
{/if}
{#if ui.typeSecret && view.kind !== 'key' && view.kind !== 'account'}
  <TypeSecret {lang} id={ui.typeSecret} onclose={() => (ui.typeSecret = '')} />
{/if}
{#if ui.add && view.kind !== 'key' && view.kind !== 'account'}
  <AddWizard {lang} {devices} onclose={() => (ui.add = false)} />
{/if}
<SecretRequest {lang} />
<Toast />

<style>
  .alone { height: 100dvh; display: flex; flex-direction: column; padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left); }
  main { flex: 1; min-height: 0; overflow: auto; display: grid; justify-items: center; align-content: safe center; }
</style>
