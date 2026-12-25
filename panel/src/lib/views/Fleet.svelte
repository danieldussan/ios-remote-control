<script lang="ts">
  import { agent, type DeviceState } from '$lib/agent.svelte';
  import DeviceTile from '$lib/components/DeviceTile.svelte';
  import FoundPrompt from '$lib/components/FoundPrompt.svelte';
  import Icon from '$lib/components/ui/Icon.svelte';
  import { deviceName } from '$lib/devices';
  import { noIphones, tileState } from '$lib/fleet';
  import { t, type Lang } from '$lib/i18n';
  import { ui } from '$lib/ui.svelte';
  import PageHead from './PageHead.svelte';

  let { lang, devices }: { lang: Lang; devices: DeviceState[] } = $props();

  const empty = $derived(noIphones(devices));
  const states = $derived(devices.map((d) => tileState(d, agent.online)));
  const count = (...of: string[]) => String(states.filter((s) => of.includes(s)).length);
  // An unknown lock state is not "unlocked", so no count until every connected iPhone reports one.
  const lockKnown = $derived(devices.every((d, i) => !['connected', 'ai', 'locked'].includes(states[i]) || d.locked !== undefined));
  const summary = $derived(
    empty
      ? t(lang, 'fleet_none')
      : t(lang, 'fleet_sub').replace('{on}', count('connected', 'ai', 'locked')).replace('{ai}', count('ai')) + (lockKnown ? t(lang, 'fleet_locked').replace('{locked}', count('locked')) : '')
  );
</script>

<div class="view">
  <PageHead {lang} title={t(lang, 'fleet_t')} subtitle={agent.online ? summary : t(lang, 'agent_down')}>
    {#if !empty}
      <button class="primary" onclick={() => (ui.add = true)}><Icon name="plus" />{t(lang, 'add_iphone')}</button>
    {/if}
  </PageHead>

  {#if empty}
    <section class="card first">
      <Icon name="phone" />
      <h2>{t(lang, 'fleet_first_t')}</h2>
      <p>{t(lang, 'fleet_first_d')}</p>
      <button class="primary" onclick={() => (ui.add = true)}><Icon name="plus" />{t(lang, 'add_iphone')}</button>
    </section>
  {:else}
    <ul>
      {#each devices as d, i (d.id)}
        <li><DeviceTile {lang} device={d} state={states[i]} name={deviceName(d, devices, t(lang, 'iphone_new'))} /></li>
      {/each}
    </ul>
  {/if}
  {#if agent.online && devices.some((d) => d.name)}<FoundPrompt {lang} />{/if}
</div>

<style>
  ul { display: grid; gap: 14px; grid-template-columns: repeat(auto-fill, minmax(196px, 1fr)); margin: 0; padding: 0; list-style: none; }
  li { display: grid; min-width: 0; }
  .first { align-items: center; padding: 56px 24px; text-align: center; }
  @media (max-width: 760px) {
    ul { grid-template-columns: minmax(0, 1fr); gap: 8px; }
  }
</style>
