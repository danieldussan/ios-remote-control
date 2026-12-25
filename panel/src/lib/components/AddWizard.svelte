<!-- Adds an iPhone. The step shown is the one the status asks for, so it can be closed and resumed. -->
<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api, type DeviceList, type DeviceState } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import { deviceErrors } from '$lib/device-errors';
  import { modelOf } from '$lib/devices';
  import { t, type Lang } from '$lib/i18n';
  import { toast } from '$lib/toast.svelte';
  import { toView } from '$lib/view';
  import { pickTarget, steps, wizardStep } from '$lib/wizard';
  import { onMount } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';
  import StatusCard from './StatusCard.svelte';
  import Dialog from './ui/Dialog.svelte';

  const EVERY = 3000;
  const LIMIT = 10;
  // Lasts as long as this window: an add abandoned days ago must not come back.
  const KEY = 'ares.adding';

  let { lang, devices, onclose }: { lang: Lang; devices: DeviceState[]; onclose: () => void } = $props();

  const stored = (): { id: string; skipped: boolean } => {
    try {
      return JSON.parse(sessionStorage.getItem(KEY) ?? '') ?? { id: '', skipped: false };
    } catch {
      return { id: '', skipped: false };
    }
  };
  const before = stored();
  // svelte-ignore state_referenced_locally
  let target = $state(pickTarget(devices, before.id));
  // svelte-ignore state_referenced_locally
  let skipped = $state(target === before.id && before.skipped);
  let list = $state<DeviceList | null>(null);
  let paired = $state(false);
  let draft = $state<string | null>(null);
  const loading = new Action();
  const action = new Action();
  const control = new Action();

  const device = $derived(devices.find((d) => d.id === target));
  const model = $derived(modelOf(device));
  const step = $derived(wizardStep(device, { paired, skipped }));
  const full = $derived(!target && devices.length >= (list?.limit ?? LIMIT));
  const number = $derived(steps.findIndex((s) => s === step) + 1);
  const view = $derived(
    toView({ online: agent.online, authRequired: false, streamReady: false, stage: device?.stage ?? 'starting', device })
  );
  const title = $derived(t(lang, 'add_iphone'));

  $effect(() => {
    try {
      if (target) sessionStorage.setItem(KEY, JSON.stringify({ id: target, skipped }));
    } catch {
      // Blocked storage: resuming falls back to the iPhone without a name.
    }
  });
  // A failure belongs to the step it happened in.
  $effect(() => {
    void step;
    action.error = control.error = null;
  });

  async function load() {
    const next = await loading.run(api.devices);
    if (!next) return;
    list = next;
    paired ||= !!next.devices.find((d) => d.id === target)?.paired;
  }

  onMount(() => {
    load();
    // Only an iPhone still to be chosen needs watching the cable.
    const timer = setInterval(() => !target && load(), EVERY);
    return () => clearInterval(timer);
  });

  async function add(udid: string) {
    const added = await action.run(() => api.addDevice(udid));
    if (added) target = added.id;
    else load();
  }

  async function pair() {
    const done = await action.run(() => api.pair(target, null, 49152));
    if (done) paired = true;
  }

  async function finish(e: Event) {
    e.preventDefault();
    const name = (draft ?? device?.name ?? '').trim();
    if (name && name !== device?.name && !(await action.run(() => api.renameDevice(target, name)))) return;
    try {
      sessionStorage.removeItem(KEY);
    } catch {
      // Nothing was stored either.
    }
    chosen.select(target);
    toast.show(t(lang, 'added', model));
    onclose();
  }
</script>

<Dialog {title} {onclose}>
  {#if full}
    <p role="status">{t(lang, 'limit_reached').replace('{limit}', String(list?.limit ?? LIMIT))}</p>
  {:else}
    {#if step !== 'unsupported'}
      <ol aria-label={t(lang, 'wizard_step').replace('{n}', String(number))}>
        {#each steps as s, i (s)}<li class:done={i < number}></li>{/each}
      </ol>
    {/if}

    {#if step === 'cable' && !target}
      <h3>{t(lang, 'wizard_cable_t')}</h3>
      {#if list?.found.length}
        <p>{t(lang, 'wizard_pick')}</p>
        {#each list.found as f (f.udid)}
          <button disabled={action.busy} onclick={() => add(f.udid)}>{t(lang, 'add')} {f.name ?? `${t(lang, 'iphone_new')} · ${f.udid.slice(-4)}`}</button>
        {/each}
      {:else}
        <p>{t(lang, 'wizard_cable_d')}</p>
        <div class="search" role="status"><span class="spin" aria-hidden="true"></span>{t(lang, 'wizard_search')}</div>
        <p class="hint">{t(lang, 'wizard_check')}</p>
      {/if}
      {#if loading.error}<ErrorNote {lang} raw={loading.error} />{/if}
    {:else if step === 'pairing'}
      <h3>{t(lang, 'wizard_pair_t', model)}</h3>
      <p>{t(lang, 'wizard_pair_d', model)}</p>
      <div class="end">
        <button onclick={() => (skipped = true)}>{t(lang, 'wizard_skip')}</button>
        <button class="primary" disabled={action.busy} onclick={pair}>{t(lang, 'wizard_pair')}</button>
      </div>
    {:else if step === 'name'}
      <h3>{t(lang, 'wizard_name_t', model)}</h3>
      <p id="wizard-name-d">{t(lang, 'wizard_name_d', model)}</p>
      <form onsubmit={finish}>
        <input aria-label={t(lang, 'secret_name')} aria-describedby="wizard-name-d" value={draft ?? device?.name ?? ''} oninput={(e) => (draft = e.currentTarget.value)} maxlength="64" autocomplete="off" />
        <div class="end"><button class="primary" disabled={action.busy}>{t(lang, 'wizard_done')}</button></div>
      </form>
    {:else if view.kind === 'status'}
      <StatusCard {lang} {view} {model} id={target} phase={device?.phase} tip={false} {control} bare />
    {/if}

    {#if action.error}
      {#if action.code === 'limit'}
        <p class="hint" role="alert">{t(lang, 'limit_reached').replace('{limit}', String(list?.limit ?? LIMIT))}</p>
      {:else}
        <ErrorNote {lang} {model} raw={action.error} message={deviceErrors[action.code ?? ''] ?? 'action_failed'} />
      {/if}
    {/if}
  {/if}
  <div class="end"><button class="ghost" onclick={onclose}>{t(lang, 'close')}</button></div>
</Dialog>

<style>
  ol { display: flex; gap: 6px; margin: 0; padding: 0; list-style: none; }
  li { flex: 1; height: 4px; border-radius: 4px; background: var(--line); transition: background-color 200ms; }
  li.done { background: var(--sig); }
  form { display: flex; flex-direction: column; gap: 12px; }
  .search { display: flex; align-items: center; gap: 12px; }
  .spin { width: 20px; height: 20px; }
</style>
