<script lang="ts">
  import { agent, type DeviceState } from '$lib/agent.svelte';
  import AppCard from '$lib/components/AppCard.svelte';
  import Assistant from '$lib/components/Assistant.svelte';
  import Remote from '$lib/components/Remote.svelte';
  import ThisIphone from '$lib/components/ThisIphone.svelte';
  import { t, type Lang } from '$lib/i18n';
  import PageHead from './PageHead.svelte';

  let { lang, devices }: { lang: Lang; devices: DeviceState[] } = $props();
</script>

<div class="view">
  <PageHead {lang} title={t(lang, 'nav_ajustes')} />
  <div class="cols">
    <ThisIphone {lang} {devices} />
    <section class="card">
      <h3>{t(lang, 'ai')}</h3>
      <!-- The commands hold paths of the computer that runs the app. -->
      {#if agent.isLocal}<Assistant {lang} />{:else}<p class="hint">{t(lang, 'local_only')}</p>{/if}
    </section>
    {#if agent.isLocal}
      <section class="card">
        <h3>{t(lang, 'remote')}</h3>
        <Remote {lang} />
      </section>
    {/if}
    <AppCard {lang} />
  </div>
</div>
