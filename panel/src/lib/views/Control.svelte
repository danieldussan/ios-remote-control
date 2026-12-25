<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api, type DeviceState } from '$lib/agent.svelte';
  import FoundPrompt from '$lib/components/FoundPrompt.svelte';
  import StatusCard from '$lib/components/StatusCard.svelte';
  import { actionError } from '$lib/device-errors';
  import { modelOf } from '$lib/devices';
  import { forDevice, t, type Lang } from '$lib/i18n';
  import { nav } from '$lib/nav.svelte';
  import { toast } from '$lib/toast.svelte';
  import { ui } from '$lib/ui.svelte';
  import type { View } from '$lib/view';

  let { lang, view, device, name }: { lang: Lang; view: View; device?: DeviceState; name?: string } = $props();

  let frame = $state<HTMLIFrameElement>();
  // The viewer says when it can take the name of its iPhone.
  let ready = $state(false);
  const control = new Action();

  const id = $derived(device?.id);
  const model = $derived(modelOf(device));
  const src = $derived(agent.viewerSrc(device));
  const stage = $derived(`${id} ${device?.stage ?? agent.snap.stage}`);

  // A failure belongs to the stage it happened in.
  $effect(() => {
    if (stage) control.error = null;
  });
  // Another iPhone has another viewer, which has not said it is ready.
  $effect(() => {
    void id;
    ready = false;
  });

  const nameViewer = () => frame?.contentWindow?.postMessage({ iosrc: 'device', name: name ?? t(lang, 'app') }, '*');
  // A rename reaches a viewer that is already open.
  $effect(() => {
    if (ready && name) nameViewer();
  });

  async function unlock() {
    if (!id) return;
    const done = await control.run(() => api.unlock(id).then(() => true));
    toast.show(t(lang, done ? 'unlocked_done' : actionError(control.code), model), !done);
    control.error = null;
  }

  function fromViewer({ source, data }: MessageEvent) {
    if (!frame || source !== frame.contentWindow) return;
    switch (data?.iosrc) {
      case 'settings':
        nav.go('ajustes');
        break;
      case 'palette':
        ui.palette = true;
        break;
      case 'secret':
        ui.typeSecret = id ?? '';
        break;
      case 'unlock':
        unlock();
        break;
      case 'ready':
        ready = true;
        nameViewer();
    }
  }
</script>

<svelte:window onmessage={fromViewer} />

{#if view.kind === 'stream'}
  <!-- A new frame per iPhone: switching drops the old page and its video. -->
  {#key id}
    <iframe bind:this={frame} title={name ?? forDevice('iPhone', model)} {src} allow="autoplay; fullscreen; clipboard-read; clipboard-write"></iframe>
  {/key}
{:else if view.kind === 'status'}
  <div class="waiting">
    <StatusCard {lang} {view} {id} {model} phase={device?.phase} tip={!!view.steps || device?.stage === 'devmode'} {control} />
    <!-- An unassigned entry takes the cabled iPhone by itself. -->
    {#if agent.online && device?.name}<FoundPrompt {lang} />{/if}
  </div>
{/if}

<style>
  iframe { display: block; width: 100%; height: 100%; border: 0; background: #000; }
  .waiting { min-height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: safe center; }
</style>
