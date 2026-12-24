<script lang="ts">
  import type { Device } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  // Inlined: this header is still up when the agent, which serves the files, is down.
  import logo from '../../../static/favicon.svg?inline';

  let {
    lang,
    controls,
    connected,
    device,
    busy,
    onrestart,
    onsettings,
    onai
  }: {
    lang: Lang;
    /** False on the sign-in screens: only the brand. */
    controls: boolean;
    connected: boolean;
    device?: Device | null;
    busy: boolean;
    onrestart: () => void;
    onsettings: () => void;
    onai: () => void;
  } = $props();
</script>

<header>
  <img src={logo} alt="" width="28" height="28" />
  <strong>{t(lang, 'app')}</strong>
  {#if controls && device}
    <p class="pill">
      <span class="dot" class:on={connected} aria-hidden="true"></span>
      <span class="text"><span class="label">{t(lang, connected ? 'connected' : 'disconnected')}{' · '}</span>{device.name}{#if device.ios}<span class="label">{` · iOS ${device.ios}`}</span>{/if}</span>
    </p>
  {/if}
  <span class="space"></span>
  {#if controls}
    {#if connected}
      <button class="restart" disabled={busy} onclick={onrestart}>
        <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-2.6-6.4L21 8M21 3v5h-5" /></svg>
        <span class="label">{t(lang, 'restart_viewer')}</span>
      </button>
    {/if}
    <button onclick={onai}>
      <svg class="narrow" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11 4l1.8 5.2L18 11l-5.2 1.8L11 18l-1.8-5.2L4 11l5.2-1.8zM18 16v5M15.5 18.5h5" /></svg>
      <span class="label">{t(lang, 'ai')}</span>
    </button>
    <button onclick={onsettings}>
      <svg class="narrow" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h9M19 7h1M4 17h1M11 17h9M16 4v6M8 14v6" /></svg>
      <span class="label">{t(lang, 'settings')}</span>
    </button>
  {/if}
</header>

<style>
  header { display: flex; align-items: center; gap: var(--s-3); min-height: 60px; padding: var(--s-2) var(--s-4); background: var(--card); border-bottom: 1px solid var(--border); }
  strong { white-space: nowrap; letter-spacing: -0.01em; }
  .space { flex: 1; }
  .pill { display: flex; align-items: center; gap: var(--s-2); min-width: 0; padding: 4px 10px; border-radius: 999px; border: 1px solid var(--border); font-size: 0.8125rem; color: var(--muted-fg); }
  .text { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dot { flex: none; width: 8px; height: 8px; border-radius: 50%; border: 2px solid var(--muted-fg); }
  .dot.on { border: 0; background: var(--ok); }
  button { flex: none; }
  .narrow { display: none; }
  @media (max-width: 640px) {
    header { gap: var(--s-2); padding-inline: var(--s-3); }
    button { padding-inline: var(--s-3); }
    .narrow { display: block; }
    .pill { border: 0; padding: 0; }
    /* The name of the iPhone takes the room of the app's. */
    header:has(.pill) strong, .label { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  }
</style>
