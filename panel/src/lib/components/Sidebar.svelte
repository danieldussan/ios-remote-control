<script lang="ts">
  import { agent, type DeviceState } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import { deviceName } from '$lib/devices';
  import { tileState } from '$lib/fleet';
  import { t, type Lang } from '$lib/i18n';
  import { nav } from '$lib/nav.svelte';
  // Inlined: the shell is still up when the agent, which serves the files, is down.
  import logo from '../../../static/favicon.svg?inline';
  import { ui } from '$lib/ui.svelte';
  import Icon from './ui/Icon.svelte';
  import NavButtons from './NavButtons.svelte';

  const LIMIT = 10;

  let { lang, devices }: { lang: Lang; devices: DeviceState[] } = $props();

  const buttons: Record<string, HTMLButtonElement> = {};
  const current = $derived(chosen.device?.id);
  const onControl = $derived(nav.view === 'control');

  function open(id: string) {
    chosen.select(id);
    nav.go('control');
  }

  $effect(() => {
    if (current) buttons[current]?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  });
</script>

<aside>
  <div class="brand"><img src={logo} alt="" width="30" height="30" />{t(lang, 'app')}</div>
  <nav class="sections" aria-label={t(lang, 'nav')}><NavButtons {lang} /></nav>
  <h2>{t(lang, 'iphones_count').replace('{n}', String(devices.length)).replace('{limit}', String(LIMIT))}</h2>
  <ul aria-label={t(lang, 'iphones')}>
    {#each devices as d, i (d.id)}
      {@const status = tileState(d, agent.online)}
      <li>
        <button bind:this={buttons[d.id]} class="ghost dev" aria-current={onControl && d.id === current ? 'true' : undefined} onclick={() => open(d.id)}>
          <span class="led {status}" aria-hidden="true"></span>
          <span class="text"><b>{deviceName(d, devices, t(lang, 'iphone_new'))}</b><small>{t(lang, `state_${status}`)}</small></span>
          {#if i < 9}<kbd aria-hidden="true">{i + 1}</kbd>{/if}
        </button>
      </li>
    {/each}
    <li><button class="ghost add" onclick={() => (ui.add = true)}><Icon name="plus" />{t(lang, 'add_iphone')}</button></li>
  </ul>
  {#if agent.snap.account?.state === 'active'}
    <button class="ghost account" onclick={() => nav.go('ajustes')}>{t(lang, 'plan_active')}</button>
  {/if}
</aside>

<style>
  aside { display: flex; flex-direction: column; gap: 14px; min-height: 0; padding: 14px; background: var(--panel); border-right: 1px solid var(--line); }
  .brand { display: flex; align-items: center; gap: 10px; font-size: 16px; font-weight: 800; }
  .sections { display: grid; gap: 2px; }
  h2 { font-size: 13px; color: var(--fg-2); }
  ul { flex: 1; display: flex; flex-direction: column; gap: 4px; min-height: 0; margin: 0 -4px; padding: 4px; overflow: auto; list-style: none; }
  li { flex: none; }
  .dev { width: 100%; min-height: 50px; justify-content: flex-start; gap: 10px; padding: 6px 10px; text-align: left; }
  .dev[aria-current] { border-color: var(--sig); background: var(--sig-soft); }
  .text { min-width: 0; line-height: 1.25; white-space: normal; overflow-wrap: anywhere; }
  b { display: block; font-weight: 600; }
  small { display: block; font-size: 12px; font-weight: 400; color: var(--fg-2); }
  kbd { margin-left: auto; }
  .add { width: 100%; }
  .account { color: var(--fg-2); }
  @media (max-width: 760px) {
    aside { gap: 8px; min-width: 0; padding: 8px 12px; border-right: 0; border-bottom: 1px solid var(--line); }
    .brand, h2, .sections, .account, kbd { display: none; }
    ul { flex: none; flex-direction: row; }
    .dev { min-height: 44px; max-width: 240px; border-color: var(--line); }
    small { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
    b { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  }
</style>
