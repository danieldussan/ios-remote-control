<!-- "Search": iPhones and sections. Also owns the panel's keyboard shortcuts. -->
<script lang="ts">
  import { agent, type DeviceState } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import { deviceName } from '$lib/devices';
  import { tileState } from '$lib/fleet';
  import { t, type Key, type Lang } from '$lib/i18n';
  import { VIEWS, type ViewName } from '$lib/nav';
  import { nav } from '$lib/nav.svelte';
  import { filterByLabel } from '$lib/palette';
  import { ui } from '$lib/ui.svelte';
  import Dialog from './ui/Dialog.svelte';

  let { lang, devices }: { lang: Lang; devices: DeviceState[] } = $props();

  let query = $state('');
  let active = $state(0);

  const sections: Record<ViewName, Key> = { flota: 'nav_flota', control: 'nav_control', secretos: 'secrets', estadisticas: 'nav_estadisticas', automatizar: 'nav_automatizar', asistente: 'nav_asistente', ajustes: 'nav_ajustes' };

  function openDevice(id: string) {
    chosen.select(id);
    nav.go('control');
  }

  const items = $derived([
    ...devices.map((d) => ({ key: `d-${d.id}`, label: deviceName(d, devices, t(lang, 'iphone_new')), led: tileState(d, agent.online), run: () => openDevice(d.id) })),
    ...VIEWS.map((v) => ({ key: `v-${v}`, label: t(lang, sections[v]), led: null, run: () => nav.go(v) }))
  ]);
  const shown = $derived(filterByLabel(items, query));

  function close() {
    ui.palette = false;
    query = '';
    active = 0;
  }

  function pick(item: (typeof items)[number] | undefined) {
    if (!item) return;
    close();
    item.run();
  }

  function move(e: KeyboardEvent) {
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (step && shown.length) {
      e.preventDefault();
      active = (active + step + shown.length) % shown.length;
      document.getElementById(`palette-${shown[active].key}`)?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter') {
      e.preventDefault();
      pick(shown[active]);
    }
  }

  const typing = (target: EventTarget | null) => target instanceof HTMLElement && !!target.closest('input, textarea, [contenteditable]');

  function shortcut(e: KeyboardEvent) {
    // A question on screen comes first.
    if (document.querySelector('dialog[open]')) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      ui.palette = true;
    } else if (!e.ctrlKey && !e.metaKey && !e.altKey && !e.repeat && /^[1-9]$/.test(e.key) && !typing(e.target)) {
      const d = devices[Number(e.key) - 1];
      if (d) openDevice(d.id);
    }
  }
</script>

<svelte:window onkeydown={shortcut} />

{#if ui.palette}
  <Dialog title={t(lang, 'palette_t')} onclose={close}>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      autofocus
      role="combobox"
      aria-expanded="true"
      aria-controls="palette-list"
      aria-activedescendant={shown[active] ? `palette-${shown[active].key}` : undefined}
      aria-label={t(lang, 'palette_label')}
      placeholder={t(lang, 'palette_label')}
      autocomplete="off"
      spellcheck="false"
      bind:value={query}
      oninput={() => (active = 0)}
      onkeydown={move}
    />
    <ul id="palette-list" role="listbox" aria-label={t(lang, 'palette_t')}>
      {#each shown as item, i (item.key)}
        <!-- The keys are handled by the combobox, which keeps the focus. -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li id="palette-{item.key}" role="option" aria-selected={i === active} onclick={() => pick(item)} onpointermove={() => (active = i)}>
          {#if item.led}<span class="led {item.led}" aria-hidden="true"></span>{/if}{item.label}
        </li>
      {/each}
    </ul>
    {#if !shown.length}<p role="status">{t(lang, 'palette_none')}</p>{/if}
  </Dialog>
{/if}

<style>
  ul { display: flex; flex-direction: column; gap: 2px; max-height: 320px; margin: 0; padding: 0; overflow: auto; list-style: none; }
  li { display: flex; flex: none; align-items: center; gap: 8px; min-height: 40px; padding: 8px 12px; border-radius: 10px; cursor: pointer; overflow-wrap: anywhere; }
  li[aria-selected='true'] { background: var(--sig-soft); color: var(--sig); }
</style>
