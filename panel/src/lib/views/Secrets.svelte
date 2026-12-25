<script lang="ts">
  import { agent, type DeviceState } from '$lib/agent.svelte';
  import Approvals from '$lib/components/Approvals.svelte';
  import SavedSecrets from '$lib/components/SavedSecrets.svelte';
  import UnlockDialog from '$lib/components/UnlockDialog.svelte';
  import { deviceName, modelOf } from '$lib/devices';
  import { t, unsupportedKey, type Lang } from '$lib/i18n';
  import PageHead from './PageHead.svelte';

  let { lang, devices }: { lang: Lang; devices: DeviceState[] } = $props();

  let unlocking = $state('');
  const target = $derived(devices.find((d) => d.id === unlocking));
  const label = (d: DeviceState) => deviceName(d, devices, t(lang, 'iphone_new'));
</script>

<div class="view">
  <PageHead {lang} title={t(lang, 'secrets')} subtitle={t(lang, 'secrets_d')} />
  {#if !agent.isLocal}
    <section class="card"><p>{t(lang, 'local_only')}</p></section>
  {:else}
    <div class="cols">
      <SavedSecrets {lang} />
      <section class="card">
        <h3>{t(lang, 'unlock_pin_t')}</h3>
        {#each devices as d (d.id)}
          <div class="line">
            {#if d.unlock_supported === false && !d.auto_unlock}
              <div><b>{label(d)}</b><small>{t(lang, unsupportedKey(modelOf(d)), modelOf(d))}</small></div>
            {:else}
              <div><b>{label(d)}</b><small>{t(lang, d.auto_unlock ? 'unlock_on' : 'unlock_off', modelOf(d))}{d.unlock_supported === false ? ` · ${t(lang, unsupportedKey(modelOf(d)), modelOf(d))}` : ''}{d.unlock_failed ? ` · ${t(lang, 'unlock_failed_note', modelOf(d))}` : ''}</small></div>
              <button onclick={() => (unlocking = d.id)}>{t(lang, 'change')}<span class="sr-only"> {label(d)}</span></button>
            {/if}
          </div>
        {/each}
      </section>
      {#if agent.snap.secrets}<Approvals {lang} secrets={agent.snap.secrets} />{/if}
    </div>
  {/if}
</div>

{#if target}
  <UnlockDialog {lang} model={modelOf(target)} id={target.id} name={label(target)} enabled={!!target.auto_unlock} onclose={() => (unlocking = '')} />
{/if}
