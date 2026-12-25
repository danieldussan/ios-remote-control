<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api, type DeviceState } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import { actionError } from '$lib/device-errors';
  import { modelOf } from '$lib/devices';
  import { tileActions, type TileAction, type TileState } from '$lib/fleet';
  import { forDevice, t, type Key, type Lang } from '$lib/i18n';
  import { nav } from '$lib/nav.svelte';
  import { watchThumb } from '$lib/thumbs';
  import { toast } from '$lib/toast.svelte';

  let { lang, device, state: status, name }: { lang: Lang; device: DeviceState; state: TileState; name: string } = $props();

  const action = new Action();
  let picture = $state('');
  const id = $derived(device.id);
  const model = $derived(modelOf(device));
  $effect(() => watchThumb(id, (url) => (picture = url)));

  const word = $derived(t(lang, `state_${status}`, model));
  const facts = $derived(
    [device.ios && forDevice(`iOS ${device.ios}`, model), device.battery !== undefined && `${device.battery} %`].filter(Boolean).join(' · ')
  );
  const label: Record<TileAction, Key> = { shot: 'shot', lock: 'lock', unlock: 'unlock', retry: 'retry' };

  async function save() {
    const url = URL.createObjectURL(await api.screenshot(id));
    Object.assign(document.createElement('a'), { href: url, download: `${name.replace(/[^\p{L}\p{N} _-]/gu, '')}.png` }).click();
    // Revoking at once can cancel the download.
    setTimeout(() => URL.revokeObjectURL(url), 10_000);
  }

  const run: Record<TileAction, [() => Promise<unknown>, Key?]> = {
    shot: [save, 'shot_saved'],
    lock: [() => api.lock(id), 'locked_done'],
    unlock: [() => api.unlock(id), 'unlocked_done'],
    retry: [() => api.restart(id)]
  };

  async function act(which: TileAction) {
    const [fn, done] = run[which];
    const ok = await action.run(() => fn().then(() => true));
    if (!ok) toast.show(`${name}: ${t(lang, actionError(action.code), model)}`, true);
    else if (done) toast.show(t(lang, done, model));
  }

  function open() {
    chosen.select(id);
    nav.go('control');
  }
</script>

<article>
  <button class="open" onclick={open} aria-label={t(lang, 'open_control').replace('{name}', () => name).replace('{state}', () => word)}>
    <span class="shot">
      <span class="mini" class:off={status === 'disconnected'} class:dim={status === 'locked'}>
        {#if picture}<img src={picture} alt="" />{/if}
      </span>
    </span>
    <span class="meta">
      <span class="row"><span class="led {status}" aria-hidden="true"></span><span class="name">{name}</span></span>
      <span class="word {status}">{word}</span>
      {#if facts}<span class="facts">{facts}</span>{/if}
      {#if device.data_saver}<span class="facts">{t(lang, 'data_saver')}</span>{/if}
      {#if device.unlock_failed && status === 'locked'}<span class="facts">{t(lang, 'unlock_failed_note', model)}</span>{/if}
    </span>
  </button>
  {#if tileActions(device, status).length}
    <div class="actions">
      {#each tileActions(device, status) as which (which)}
        <button disabled={action.busy} onclick={() => act(which)}>{t(lang, label[which])}<span class="sr-only"> {name}</span></button>
      {/each}
    </div>
  {/if}
</article>

<style>
  article { display: flex; flex-direction: column; overflow: hidden; background: var(--panel); border: 1px solid var(--line); border-radius: 16px; }
  .open { flex: 1; display: flex; flex-direction: column; align-items: stretch; justify-content: flex-start; gap: 0; padding: 0; border: 0; border-radius: 0; background: none; text-align: left; white-space: normal; }
  .open:focus-visible { outline-offset: -3px; }
  .open:active:not(:disabled) { transform: scale(0.99); }
  .shot { display: flex; justify-content: center; align-items: flex-end; height: 210px; padding-top: 16px; overflow: hidden; background: radial-gradient(120% 80% at 50% 0, var(--sig-soft), transparent), var(--panel-2); }
  .mini { width: 112px; height: 100%; overflow: hidden; border: 3px solid #060a12; border-bottom: 0; border-radius: 20px 20px 0 0; background: var(--line); transition: filter 200ms; }
  .mini img { display: block; width: 100%; height: 100%; object-fit: cover; object-position: top; }
  .mini.off { filter: grayscale(1) opacity(0.4); }
  .mini.dim { filter: brightness(0.45); }
  .meta { display: flex; flex-direction: column; gap: 4px; min-width: 0; padding: 12px 14px; border-top: 1px solid var(--line); }
  .row { display: flex; align-items: center; gap: 8px; font-weight: 600; }
  .name { min-width: 0; overflow-wrap: anywhere; }
  .word { color: var(--fg-2); }
  .word.ai { color: var(--ai); }
  .word.locked { color: var(--warn); }
  .word.attention { color: var(--err); }
  .facts { color: var(--fg-2); font-size: 12px; font-weight: 400; }
  .actions { display: flex; gap: 6px; padding: 0 14px 12px; }
  .actions button { flex: 1; min-height: 32px; font-size: 12px; }
  @media (max-width: 760px), (pointer: coarse) {
    .actions button { min-height: 44px; }
  }
  @media (max-width: 760px) {
    .open { display: grid; grid-template-columns: 76px minmax(0, 1fr); align-items: center; }
    .shot { height: 100%; min-height: 92px; padding-top: 10px; }
    .mini { width: 48px; border-width: 2px; border-radius: 10px 10px 0 0; }
    .meta { border: 0; }
    .actions { padding-top: 8px; border-top: 1px solid var(--line); }
  }
</style>
