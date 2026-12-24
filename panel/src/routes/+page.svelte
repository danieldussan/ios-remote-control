<script lang="ts">
  import { agent, api } from '$lib/agent.svelte';
  import { detectLang, isKey, t, type Key, type Lang } from '$lib/i18n';
  import Settings from '$lib/components/Settings.svelte';
  import Login from '$lib/components/Login.svelte';
  import { onMount } from 'svelte';

  const lang: Lang = detectLang();
  let showSettings = $state(false);
  let frame = $state<HTMLIFrameElement>();
  // True once the viewer says it can stand in for this header.
  let embedded = $state(false);

  function fromViewer({ source, data }: MessageEvent) {
    if (!frame || source !== frame.contentWindow) return;
    if (data?.iosrc === 'settings') showSettings = true;
    if (data?.iosrc === 'ready') {
      embedded = true;
      frame.contentWindow?.postMessage({ iosrc: 'device', name: agent.snap.device?.name ?? t(lang, 'app') }, '*');
    }
  }

  onMount(() => {
    agent.start();
    return () => agent.stop();
  });

  type View = { title: Key; detail?: Key | string; spinner?: boolean; action?: { label: Key; run: () => void }; steps?: boolean };

  const s = $derived(agent.snap);
  const dev = $derived(s.device);

  const view = $derived.by((): View | null => {
    if (!agent.online) return { title: 'agent_down', spinner: true };
    switch (s.stage) {
      case 'devmode':
        switch (s.state) {
          case 'no_usbmuxd': return { title: 'no_usbmuxd_t', detail: 'no_usbmuxd_d' };
          case 'no_device': return { title: 'no_device_t', detail: 'no_device_d', spinner: true };
          case 'not_trusted': return { title: 'not_trusted_t', detail: 'not_trusted_d', spinner: true };
          case 'ready': return { title: 'ready_t', detail: 'ready_d', action: { label: 'activate', run: () => api.activate() } };
          case 'waiting':
            return { title: (`${s.phase}_t`) as Key, detail: (`${s.phase}_d`) as Key, spinner: true, steps: true };
          case 'error': return { title: 'error_t', detail: s.detail };
          default: return { title: 'working_t', spinner: true };
        }
      case 'mounting': return { title: 'mounting_t', detail: 'mounting_d', spinner: true };
      case 'starting_viewer': return { title: 'viewer_t', spinner: true };
      case 'connecting': return { title: 'connecting_t', detail: s.detail, spinner: true };
      case 'unreachable': return { title: 'unreachable_t', detail: s.detail, spinner: true };
      case 'reconnecting': return { title: 'reconnecting_t', spinner: true };
      case 'unsupported': return { title: 'unsupported_t', detail: s.detail };
      case 'error': return { title: 'error_t', detail: s.detail, action: { label: 'retry', run: () => api.restart() } };
      case 'streaming': return null;
      default: return { title: 'starting', spinner: true };
    }
  });

  const phases = ['settings', 'rebooting', 'locked', 'confirm'] as const;
  const stepKey: Record<string, Key> = { settings: 'step_settings', rebooting: 'step_reboot', locked: 'step_unlock', confirm: 'step_confirm' };
  const text = (d?: string) => (d && isKey(d) ? t(lang, d) : d);
</script>

<svelte:window onmessage={fromViewer} />

<div class="shell">
  <header class:hidden={agent.authRequired} class:gone={embedded && s.stage === 'streaming' && agent.online}>
    <div class="brand"><span class="logo"></span>{t(lang, 'app')}</div>
    <div class="right">
      {#if dev}
        <span class="chip"><span class="dot" class:on={s.stage === 'streaming'}></span>{dev.name}{dev.ios ? ` · iOS ${dev.ios}` : ''}</span>
      {/if}
      {#if s.stage === 'streaming'}
        <button class="ghost" onclick={() => api.restart()}>{t(lang, 'restart_viewer')}</button>
      {/if}
      <button class="ghost" onclick={() => (showSettings = true)}>{t(lang, 'settings')}</button>
    </div>
  </header>

  <main>
    {#if agent.authRequired}
      <Login {lang} />
    {:else if s.stage === 'streaming' && agent.online && agent.viewerSrc()}
      <iframe bind:this={frame} title="iPhone" src={agent.viewerSrc()} allow="autoplay; fullscreen; clipboard-read; clipboard-write"></iframe>
    {:else if view}
      <section class="card">
        {#if view.spinner}<div class="spin"></div>{/if}
        <h1>{t(lang, view.title)}</h1>
        {#if view.detail}<p>{text(view.detail)}</p>{/if}
        {#if view.steps}
          <ol class="steps">
            {#each phases as p, i}
              <li class:done={phases.indexOf(s.phase as (typeof phases)[number]) > i} class:cur={s.phase === p}>
                <span>{i + 1}</span>{t(lang, stepKey[p])}
              </li>
            {/each}
          </ol>
        {/if}
        {#if view.action}
          <button class="primary" onclick={view.action.run}>{t(lang, view.action.label)}</button>
        {/if}
        {#if view.steps || s.stage === 'devmode'}<p class="tip">{t(lang, 'keep_awake')}</p>{/if}
      </section>
    {/if}
  </main>

  {#if showSettings}<Settings {lang} onclose={() => (showSettings = false)} />{/if}
</div>

<style>
  :global(:root) { --bg: #0d1017; --panel: #141923; --fg: #e8ecf3; --muted: #8e98ab; --line: #232b3a; --accent: #4c8dff; --ok: #3ecf8e; --bad: #ff6b6b; color-scheme: dark; }
  :global(body) { margin: 0; background: var(--bg); color: var(--fg); font: 15px/1.5 system-ui, -apple-system, 'Segoe UI', sans-serif; }
  :global(button) { font: inherit; cursor: pointer; border-radius: 10px; border: 1px solid var(--line); background: var(--panel); color: var(--fg); padding: 9px 14px; transition: background .15s, transform .05s; }
  :global(button:hover:not(:disabled)) { background: #1b2230; }
  :global(button:active:not(:disabled)) { transform: translateY(1px); }
  :global(button:disabled) { opacity: .5; cursor: default; }
  :global(button.primary) { background: var(--accent); border-color: var(--accent); color: #fff; font-weight: 600; }
  :global(button.primary:hover:not(:disabled)) { background: #6aa0ff; }
  :global(button.ghost) { background: transparent; }

  .shell { height: 100vh; display: flex; flex-direction: column; }
  header { display: flex; justify-content: space-between; align-items: center; padding: 10px 16px; border-bottom: 1px solid var(--line); gap: 12px; }
  .brand { display: flex; align-items: center; gap: 10px; font-weight: 600; }
  .logo { width: 14px; height: 14px; border-radius: 4px; background: linear-gradient(135deg, var(--accent), #8b5cf6); }
  header.hidden { visibility: hidden; }
  header.gone { display: none; }
  .right { display: flex; align-items: center; gap: 8px; }
  .chip { display: inline-flex; align-items: center; gap: 8px; font-size: 13px; color: var(--muted); padding: 5px 10px; border: 1px solid var(--line); border-radius: 999px; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: #666; }
  .dot.on { background: var(--ok); }

  main { flex: 1; min-height: 0; display: grid; place-items: center; }
  iframe { width: 100%; height: 100%; border: 0; background: #000; }
  .card { width: min(460px, calc(100% - 32px)); text-align: center; display: flex; flex-direction: column; align-items: center; gap: 12px; padding: 32px 28px; background: var(--panel); border: 1px solid var(--line); border-radius: 18px; animation: pop .2s ease-out; }
  @keyframes pop { from { opacity: 0; transform: translateY(6px); } }
  h1 { margin: 4px 0 0; font-size: 20px; }
  p { margin: 0; color: var(--muted); }
  .tip { font-size: 12.5px; margin-top: 6px; }
  .spin { width: 28px; height: 28px; border-radius: 50%; border: 3px solid var(--line); border-top-color: var(--accent); animation: spin .9s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .steps { list-style: none; padding: 0; margin: 8px 0 4px; display: flex; gap: 8px; }
  .steps li { display: flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--muted); padding: 5px 9px; border-radius: 999px; border: 1px solid var(--line); }
  .steps li span { width: 18px; height: 18px; display: grid; place-items: center; border-radius: 50%; background: var(--line); font-size: 11px; }
  .steps li.cur { color: var(--fg); border-color: var(--accent); }
  .steps li.cur span { background: var(--accent); color: #fff; }
  .steps li.done span { background: var(--ok); color: #04210f; }
  @media (max-width: 640px) {
    header { padding: 8px 10px; }
    .brand { font-size: 14px; }
    .chip { display: none; }
    .steps { flex-wrap: wrap; justify-content: center; }
  }
  @media (prefers-reduced-motion: reduce) { .spin, .card, :global(aside) { animation: none !important; } }
</style>
