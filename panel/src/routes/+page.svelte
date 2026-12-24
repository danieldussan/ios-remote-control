<script lang="ts">
  import '$lib/theme.css';
  import { Action } from '$lib/action.svelte';
  import { agent, api } from '$lib/agent.svelte';
  import AccountScreen from '$lib/components/AccountScreen.svelte';
  import BypassNotice from '$lib/components/BypassNotice.svelte';
  import ErrorNote from '$lib/components/ErrorNote.svelte';
  import Header from '$lib/components/Header.svelte';
  import Login from '$lib/components/Login.svelte';
  import SecretRequest from '$lib/components/SecretRequest.svelte';
  import Settings from '$lib/components/Settings.svelte';
  import StatusCard from '$lib/components/StatusCard.svelte';
  import UpdateBanner from '$lib/components/UpdateBanner.svelte';
  import { graceText } from '$lib/grace';
  import { detectLang, t, type Lang } from '$lib/i18n';
  import { bypassNotice } from '$lib/secrets';
  import { toView } from '$lib/view';
  import { onMount } from 'svelte';

  const lang: Lang = detectLang();
  document.documentElement.lang = lang;

  let showSettings = $state<'connection' | 'ai' | null>(null);
  let frame = $state<HTMLIFrameElement>();
  // True once the viewer says it can stand in for this header.
  let embedded = $state(false);
  const control = new Action();

  const s = $derived(agent.snap);
  const src = $derived(agent.viewerSrc());
  const view = $derived(toView({ online: agent.online, authRequired: agent.authRequired, streamReady: !!src, snap: s }));
  const signedOut = $derived(view.kind === 'key' || view.kind === 'account');

  // A failure belongs to the stage it happened in; the drawer does not survive signing out.
  $effect(() => {
    if (s.stage) control.error = null;
  });
  $effect(() => {
    if (signedOut) showSettings = null;
  });

  function fromViewer({ source, data }: MessageEvent) {
    if (!frame || source !== frame.contentWindow) return;
    if (data?.iosrc === 'settings') showSettings = 'connection';
    if (data?.iosrc === 'ai') showSettings = 'ai';
    if (data?.iosrc === 'ready') {
      embedded = true;
      frame.contentWindow?.postMessage({ iosrc: 'device', name: agent.snap.device?.name ?? t(lang, 'app') }, '*');
    }
  }

  onMount(() => {
    agent.start();
    return () => agent.stop();
  });
</script>

<svelte:head><title>{t(lang, 'app')}</title></svelte:head>
<svelte:window onmessage={fromViewer} />

<div class="shell">
  {#if !(embedded && view.kind === 'stream')}
    <Header
      {lang}
      controls={!signedOut}
      connected={s.stage === 'streaming' && agent.online}
      device={s.device}
      busy={control.busy}
      onrestart={() => control.run(api.restart)}
      onsettings={() => (showSettings = 'connection')}
      onai={() => (showSettings = 'ai')}
    />
  {/if}
  <UpdateBanner {lang} />
  {#if agent.online && s.secrets && bypassNotice(s.secrets)}<BypassNotice {lang} secrets={s.secrets} />{/if}
  {#if s.account?.state === 'active' && s.account.grace_until}
    <p class="notice" role="status">{graceText(lang, s.account.grace_until)}</p>
  {/if}
  {#if view.kind === 'stream' && control.error}
    <div class="notice"><ErrorNote {lang} raw={control.error} /></div>
  {/if}

  <main>
    {#if view.kind === 'key'}
      <Login {lang} />
    {:else if view.kind === 'account'}
      <AccountScreen {lang} state={view.state} contactUrl={s.account?.contact_url} />
    {:else if view.kind === 'stream'}
      <iframe bind:this={frame} title="iPhone" {src} allow="autoplay; fullscreen; clipboard-read; clipboard-write"></iframe>
    {:else}
      <StatusCard {lang} {view} phase={s.phase} tip={!!view.steps || s.stage === 'devmode'} {control} />
    {/if}
  </main>

  {#if showSettings}<Settings {lang} ai={showSettings === 'ai'} onclose={() => (showSettings = null)} />{/if}
  <SecretRequest {lang} />
</div>

<style>
  .shell { height: 100dvh; display: flex; flex-direction: column; padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left); }
  .notice { padding: var(--s-2) var(--s-4); text-align: center; font-size: 0.8125rem; color: var(--muted-fg); border-bottom: 1px solid var(--border); }
  main { flex: 1; min-height: 0; overflow: auto; display: grid; justify-items: center; align-content: safe center; }
  iframe { width: 100%; height: 100%; border: 0; background: #000; }
  main:has(iframe) { align-content: stretch; }
</style>
