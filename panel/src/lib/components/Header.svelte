<script lang="ts">
  import type { Device } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';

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
  <img src="/favicon.svg" alt="" width="28" height="28" />
  <strong>{t(lang, 'app')}</strong>
  {#if controls && device}
    <p class="pill">
      <span class="dot" class:on={connected} aria-hidden="true"></span>
      <span class="text">{t(lang, connected ? 'connected' : 'disconnected')} · {device.name}{device.ios ? ` · iOS ${device.ios}` : ''}</span>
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
    <button onclick={onai}>{t(lang, 'ai')}</button>
    <button onclick={onsettings}>{t(lang, 'settings')}</button>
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
  @media (max-width: 640px) {
    header { gap: var(--s-2); padding-inline: var(--s-3); }
    .pill { border: 0; padding: 0; }
    .text, .label { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  }
</style>
