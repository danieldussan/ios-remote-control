<script lang="ts">
  import { agent } from '$lib/agent.svelte';
  import { chosen } from '$lib/chosen.svelte';
  import { deviceName, hasList } from '$lib/devices';
  import { t, type Lang } from '$lib/i18n';
  import Assistant from './Assistant.svelte';
  import AccountSection from './AccountSection.svelte';
  import ConnectionForm from './ConnectionForm.svelte';
  import DevicesSection from './DevicesSection.svelte';
  import Remote from './Remote.svelte';
  import SecretsSection from './SecretsSection.svelte';

  let { lang, ai = false, onclose }: { lang: Lang; ai?: boolean; onclose: () => void } = $props();

  const devices = $derived(agent.snap.devices ?? []);
  const id = $derived(chosen.device?.id);
  // Named even when it is the only one: the choice below is this iPhone's, not the cabled one's.
  const name = $derived(
    !chosen.device ? undefined : hasList(devices) ? deviceName(chosen.device, devices, t(lang, 'iphone_new')) : (chosen.device.name ?? undefined)
  );

  let dialog: HTMLDialogElement;
  $effect(() => dialog.showModal());
</script>

<!-- The sheet fills the dialog, so a click on the dialog itself is a click on the backdrop. -->
<dialog bind:this={dialog} aria-labelledby="connection-title" {onclose} onclick={(e) => e.target === dialog && dialog.close()}>
  <div class="sheet">
    <header>
      <h2 id="connection-title">{t(lang, ai ? 'ai' : 'settings')}</h2>
      <button onclick={() => dialog.close()}>{t(lang, 'close')}</button>
    </header>
    {#if ai}
      <!-- The commands hold paths of the computer that runs the app. -->
      {#if agent.isLocal}<Assistant {lang} />{:else}<p class="hint">{t(lang, 'local_only')}</p>{/if}
    {:else}
      {#if id}
        {#key id}<ConnectionForm {lang} {id} {name} onsaved={() => dialog.close()} />{/key}
      {:else}
        <p class="muted" role="status">{t(lang, 'loading')}</p>
      {/if}
      <DevicesSection {lang} {devices} onadded={() => dialog.close()} />
      {#if agent.isLocal}<Remote {lang} />{/if}
      {#if agent.snap.secrets}<SecretsSection {lang} secrets={agent.snap.secrets} />{/if}
      {#if agent.snap.account}<AccountSection {lang} account={agent.snap.account} />{/if}
    {/if}
  </div>
</dialog>

<style>
  dialog { position: fixed; inset: 0 0 0 auto; width: min(400px, 100%); height: 100dvh; max-width: 100%; max-height: 100dvh; margin: 0 0 0 auto; padding: 0; border: 0; border-left: 1px solid var(--border); background: var(--card); color: var(--foreground); }
  dialog[open] { animation: slide 200ms var(--ease-out); }
  dialog::backdrop { background: rgb(0 0 0 / 0.5); }
  @keyframes slide { from { opacity: 0; transform: translateX(24px); } }
  .sheet { display: flex; flex-direction: column; gap: var(--s-4); height: 100%; overflow: auto; overscroll-behavior: contain; padding: max(var(--s-4), env(safe-area-inset-top)) max(var(--s-4), env(safe-area-inset-right)) max(var(--s-6), env(safe-area-inset-bottom)) var(--s-4); }
  .sheet > :global(*) { flex: none; }
  header { display: flex; justify-content: space-between; align-items: center; }
  @media (max-width: 640px) {
    dialog { width: 100%; border: 0; }
  }
</style>
