<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api, type DeviceState } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import { deviceErrors } from '$lib/device-errors';
  import { deviceName, hasList, modelOf } from '$lib/devices';
  import { t, unsupportedKey, type Lang } from '$lib/i18n';
  import { toast } from '$lib/toast.svelte';
  import { tick } from 'svelte';
  import ConnectionForm from './ConnectionForm.svelte';
  import ErrorNote from './ErrorNote.svelte';
  import UnlockDialog from './UnlockDialog.svelte';
  import Dialog from './ui/Dialog.svelte';
  import Segmented from './ui/Segmented.svelte';
  import Switch from './ui/Switch.svelte';

  let { lang, devices }: { lang: Lang; devices: DeviceState[] } = $props();

  const device = $derived(chosen.device);
  const id = $derived(device?.id);
  const model = $derived(modelOf(device));
  const offered = $derived(device?.unlock_supported !== false);
  const label = (d: DeviceState) => deviceName(d, devices, t(lang, 'iphone_new'));

  let draft = $state('');
  let unlocking = $state(false);
  let removing = $state(false);
  let title = $state<HTMLHeadingElement>();
  const action = new Action();

  // Another iPhone, or a rename made elsewhere, restarts the field.
  const saved = $derived(device?.name ?? '');
  $effect(() => {
    void id;
    draft = saved;
    action.error = null;
  });

  async function rename(e: Event) {
    e.preventDefault();
    if (id && (await action.run(() => api.renameDevice(id, draft.trim())))) toast.show(t(lang, 'saved'));
  }

  async function setPrompts(enabled: boolean) {
    if (id && (await action.run(() => api.setPrompts(id, enabled)))) toast.show(t(lang, 'saved'));
  }

  async function setDataSaver(enabled: boolean) {
    if (id && (await action.run(() => api.setDataSaver(id, enabled)))) toast.show(t(lang, 'saved'));
  }

  async function remove() {
    const done = id && (await action.run(() => api.removeDevice(id)));
    if (!done) return;
    if (done.pin_left) toast.show(t(lang, 'err_pin_left', model));
    removing = false;
    await tick();
    // The button that opened the question left with its iPhone.
    title?.focus();
  }
</script>

<section class="card">
  <h3 bind:this={title} tabindex="-1">{t(lang, 'this_iphone', model)}</h3>
  {#if !device || !id}
    <p class="hint" role="status">{t(lang, 'loading')}</p>
  {:else}
    {#if hasList(devices)}
      <Segmented legend={t(lang, 'which_iphone')} options={devices.map((d) => ({ value: d.id, label: label(d) }))} value={id} onchange={(to) => chosen.select(to)} />
    {/if}
    <form onsubmit={rename}>
      <label>{t(lang, 'secret_name')}
        <span class="row">
          <input bind:value={draft} required maxlength="64" autocomplete="off" placeholder={t(lang, 'iphone_new')} />
          <button disabled={action.busy || !draft.trim() || draft.trim() === saved}>{t(lang, 'rename_save')}</button>
        </span>
      </label>
    </form>
    {#key id}<ConnectionForm {lang} {id} {model} name={label(device)} />{/key}
    {#if device.data_saver !== undefined}
      <Switch label={t(lang, 'data_saver')} description={t(lang, 'data_saver_d', model)} checked={device.data_saver} disabled={action.busy} onchange={(on) => setDataSaver(on)} />
    {/if}
    {#if !offered}
      <p class="hint">{t(lang, 'auto_unlock', model)}: {t(lang, unsupportedKey(model), model)}</p>
    {/if}
    <!-- One turned on before the model was known can still be turned off. -->
    {#if !offered && !device.auto_unlock}
      <!-- Not offered. -->
    {:else if agent.isLocal}
      <Switch label={t(lang, 'auto_unlock', model)} description={t(lang, 'auto_unlock_d', model)} checked={!!device.auto_unlock} onchange={() => (unlocking = true)} />
    {:else}
      <p class="hint">{t(lang, 'auto_unlock', model)}: {t(lang, 'local_only', model)}</p>
    {/if}
    <!-- Face ID iPhones only. -->
    {#if !offered || model?.startsWith('iPad')}
      <!-- Not offered. -->
    {:else if !agent.isLocal}
      <p class="hint">{t(lang, 'complete_prompts', model)}: {t(lang, 'local_only', model)}</p>
    {:else if !device.auto_unlock}
      <p class="hint">{t(lang, 'complete_prompts', model)}: {t(lang, 'complete_prompts_needs', model)}</p>
    {:else}
      <Switch label={t(lang, 'complete_prompts', model)} description={t(lang, 'complete_prompts_d', model)} checked={!!device.complete_prompts} disabled={action.busy} onchange={(on) => setPrompts(on)} />
    {/if}
    {#if action.error && !removing}<ErrorNote {lang} {model} raw={action.error} message={deviceErrors[action.code ?? ''] ?? 'action_failed'} />{/if}
    <button class="danger" onclick={() => ((action.error = null), (removing = true))}>{t(lang, 'remove')}<span class="sr-only"> {label(device)}</span></button>
  {/if}
</section>

{#if unlocking && device}
  <UnlockDialog {lang} {model} id={device.id} name={label(device)} enabled={!!device.auto_unlock} onclose={() => (unlocking = false)} />
{/if}

{#if removing && device}
  <Dialog title={t(lang, 'remove_t').replace('{name}', () => label(device))} onclose={() => (removing = false)}>
    <p>{t(lang, 'remove_confirm').replace('{name}', () => label(device))}</p>
    {#if action.error}<ErrorNote {lang} {model} raw={action.error} message={deviceErrors[action.code ?? ''] ?? 'action_failed'} />{/if}
    <div class="end">
      <!-- svelte-ignore a11y_autofocus -->
      <button autofocus onclick={() => (removing = false)}>{t(lang, 'cancel')}</button>
      <button class="danger" disabled={action.busy} onclick={remove}>{t(lang, 'remove')}</button>
    </div>
  </Dialog>
{/if}

<style>
  label { display: flex; flex-direction: column; gap: 6px; font-weight: 600; }
  .row { display: flex; flex-wrap: wrap; gap: 8px; font-weight: 400; }
  .row input { flex: 1; min-width: 140px; }
</style>
