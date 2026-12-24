<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api, type DeviceList, type DeviceState } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import { deviceErrors } from '$lib/device-errors';
  import { deviceName } from '$lib/devices';
  import { t, type Lang } from '$lib/i18n';
  import { tick } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';

  let { lang, devices, onadded }: { lang: Lang; devices: DeviceState[]; onadded: () => void } = $props();

  let list = $state<DeviceList | null>(null);
  let open = $state<{ id: string; kind: 'rename' | 'remove' } | null>(null);
  let draft = $state('');
  let search = $state<HTMLButtonElement>();
  const rows: Record<string, HTMLLIElement> = {};
  const loading = new Action();
  const action = new Action();

  const full = $derived(!!list && devices.length >= list.limit);
  const label = (d: DeviceState) => deviceName(d, devices, t(lang, 'iphone_new'));

  async function load() {
    const next = await loading.run(api.devices);
    if (next) list = next;
  }

  $effect(() => {
    load();
  });

  async function show(id: string, kind: 'rename' | 'remove') {
    action.error = null;
    draft = devices.find((d) => d.id === id)?.name ?? '';
    open = { id, kind };
    await tick();
    rows[id]?.querySelector<HTMLElement>('[data-first]')?.focus();
  }

  async function cancel() {
    if (!open) return;
    const { id, kind } = open;
    open = null;
    action.error = null;
    await tick();
    rows[id]?.querySelector<HTMLElement>(`[data-${kind}]`)?.focus();
  }

  // Escape closes the small form, not the whole drawer.
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    cancel();
  }

  async function rename(e: Event, id: string) {
    e.preventDefault();
    if (await action.run(() => api.renameDevice(id, draft.trim()))) await cancel();
  }

  async function remove(id: string) {
    if (!(await action.run(() => api.removeDevice(id).then(() => true)))) return;
    open = null;
    search?.focus();
    await load();
  }

  async function add(udid: string) {
    const added = await action.run(() => api.addDevice(udid));
    if (!added) return load();
    // Its status card takes over: trust, then Developer Mode.
    chosen.select(added.id);
    onadded();
  }
</script>

<section aria-labelledby="devices-title">
  <h3 id="devices-title">{t(lang, 'iphones')}</h3>

  <ul>
    {#each devices as d (d.id)}
      <li bind:this={rows[d.id]}>
        {#if open?.id === d.id && open.kind === 'rename'}
          <form onsubmit={(e) => rename(e, d.id)}>
            <label>{t(lang, 'secret_name')}
              <input data-first bind:value={draft} {onkeydown} required maxlength="64" autocomplete="off" />
            </label>
            <div class="row">
              <button type="button" onclick={cancel} {onkeydown}>{t(lang, 'cancel')}</button>
              <button class="primary" disabled={action.busy || !draft.trim()} {onkeydown}>{t(lang, 'rename_save')}</button>
            </div>
          </form>
        {:else}
          <p class="name">{label(d)}</p>
          {#if open?.id === d.id}
            <p role="alert">{t(lang, 'remove_confirm').replace('{name}', () => label(d))}</p>
            <div class="row">
              <button data-first onclick={cancel} {onkeydown}>{t(lang, 'cancel')}</button>
              <button class="danger" disabled={action.busy} onclick={() => remove(d.id)} {onkeydown}>{t(lang, 'remove')}</button>
            </div>
          {:else}
            <div class="row">
              <button data-rename onclick={() => show(d.id, 'rename')}>{t(lang, 'rename')}<span class="sr-only"> {label(d)}</span></button>
              <button data-remove class="danger" onclick={() => show(d.id, 'remove')}>{t(lang, 'remove')}<span class="sr-only"> {label(d)}</span></button>
            </div>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>

  <h4>{t(lang, 'found_t')}</h4>
  {#if full && list}
    <p class="hint" role="status">{t(lang, 'limit_reached').replace('{limit}', String(list.limit))}</p>
  {/if}
  {#if loading.error}
    <ErrorNote {lang} raw={loading.error} />
  {:else if list && !list.found.length}
    <p class="hint" role="status">{t(lang, 'found_empty')}</p>
  {:else if list}
    <ul>
      {#each list.found as f (f.udid)}
        {@const name = f.name ?? `${t(lang, 'iphone_new')} · ${f.udid.slice(-4)}`}
        <li class="found">
          <p class="name">{name}</p>
          <button disabled={full || action.busy} onclick={() => add(f.udid)}>{t(lang, 'add')}<span class="sr-only"> {name}</span></button>
        </li>
      {/each}
    </ul>
  {/if}
  <!-- Not `disabled`: that drops the focus a removal has just put here. -->
  <button bind:this={search} aria-disabled={loading.busy} onclick={() => loading.busy || load()}>{t(lang, loading.busy ? 'searching' : 'search_again')}</button>

  {#if action.error}
    {#if action.code === 'limit' && list}
      <p class="hint" role="alert">{t(lang, 'limit_reached').replace('{limit}', String(list.limit))}</p>
    {:else}
      <ErrorNote {lang} raw={action.error} message={deviceErrors[action.code ?? ''] ?? 'action_failed'} />
    {/if}
  {/if}
</section>

<style>
  section, form { display: flex; flex-direction: column; gap: var(--s-3); }
  section { padding-top: var(--s-4); border-top: 1px solid var(--border); }
  form { gap: var(--s-2); }
  h4 { margin: var(--s-2) 0 0; font-size: 0.8125rem; font-weight: 600; color: var(--muted-fg); }
  ul { display: flex; flex-direction: column; gap: var(--s-2); margin: 0; padding: 0; list-style: none; }
  li { display: flex; flex-direction: column; gap: var(--s-2); padding: var(--s-3); border: 1px solid var(--border); border-radius: var(--r-md); }
  li.found { flex-direction: row; align-items: center; justify-content: space-between; }
  p { font-size: 0.875rem; overflow-wrap: anywhere; }
  .name { min-width: 0; font-weight: 600; }
  label { display: flex; flex-direction: column; gap: 6px; font-size: 0.875rem; color: var(--muted-fg); }
  .row { display: flex; gap: var(--s-2); }
  .row button { flex: 1; }
</style>
