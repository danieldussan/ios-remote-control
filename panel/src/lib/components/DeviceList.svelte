<script lang="ts">
  import type { DeviceState } from '$lib/agent.svelte';
  import { connectionState, deviceName } from '$lib/devices';
  import { t, type Lang } from '$lib/i18n';

  let {
    lang,
    devices,
    current,
    online,
    onselect
  }: { lang: Lang; devices: DeviceState[]; current?: string; online: boolean; onselect: (id: string) => void } = $props();

  const buttons: Record<string, HTMLButtonElement> = {};
  const steps: Record<string, number> = { ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1 };

  // Arrows only move: switching opens a video, so it waits for Enter or a click.
  function onkeydown(e: KeyboardEvent, i: number) {
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? devices.length - 1 : e.key in steps ? i + steps[e.key] : null;
    if (to === null) return;
    e.preventDefault();
    buttons[devices[(to + devices.length) % devices.length].id]?.focus();
  }

  $effect(() => {
    if (current) buttons[current]?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  });
</script>

<nav aria-label={t(lang, 'iphones')}>
  <ul>
    {#each devices as d, i (d.id)}
      {@const state = online ? connectionState(d) : 'disconnected'}
      <li>
        <button
          bind:this={buttons[d.id]}
          aria-current={d.id === current ? 'true' : undefined}
          tabindex={d.id === current ? 0 : -1}
          onclick={() => onselect(d.id)}
          onkeydown={(e) => onkeydown(e, i)}
        >
          <span class="name">{deviceName(d, devices, t(lang, 'iphone_new'))}</span>
          <span class="meta">
            <span class="dot {state}" aria-hidden="true"></span>
            <span class="word">{t(lang, `state_${state}`)}</span>
            {#if online && d.busy === 'ai'}<span class="ai">{t(lang, 'ai_busy')}</span>{/if}
          </span>
        </button>
      </li>
    {/each}
  </ul>
</nav>

<style>
  nav { flex: none; display: flex; width: 208px; min-height: 0; background: var(--card); border-right: 1px solid var(--border); }
  /* The padding leaves room for the focus ring inside the scroll box. */
  ul { flex: 1; display: flex; flex-direction: column; gap: var(--s-1); margin: 0; padding: var(--s-2); overflow: auto; overscroll-behavior: contain; list-style: none; scrollbar-width: thin; scrollbar-color: var(--border) transparent; }
  li { flex: none; }
  button { width: 100%; min-height: 52px; flex-direction: column; align-items: flex-start; gap: 2px; padding: var(--s-2) var(--s-3); border-color: transparent; text-align: left; line-height: 1.3; }
  button[aria-current] { border-color: var(--primary); background: color-mix(in oklab, var(--primary) 10%, transparent); }
  /* Wraps before it cuts: the end of a repeated name is what tells two apart. */
  .name { max-width: 100%; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; white-space: normal; overflow-wrap: anywhere; font-weight: 600; }
  .meta { display: flex; align-items: center; gap: 6px; font-size: 0.75rem; font-weight: 400; color: var(--muted-fg); }
  .dot { flex: none; width: 8px; height: 8px; border-radius: 50%; border: 2px solid var(--muted-fg); }
  .dot.connected { border: 0; background: var(--ok); }
  .dot.connecting { border-color: var(--primary); animation: pulse 1.2s ease-in-out infinite alternate; }
  .dot.attention { border: 0; border-radius: 2px; background: var(--danger); }
  .ai { padding: 0 6px; border: 1px solid var(--primary); border-radius: 999px; font-weight: 600; color: var(--foreground); }
  @keyframes pulse { to { opacity: 0.3; } }
  @media (max-width: 640px) {
    nav { width: auto; min-width: 0; border-right: 0; border-bottom: 1px solid var(--border); }
    ul { flex-direction: row; }
    li { display: flex; }
    button { width: 168px; }
  }
</style>
