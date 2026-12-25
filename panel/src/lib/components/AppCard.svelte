<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { onMount } from 'svelte';
  import AccountSection from './AccountSection.svelte';
  import ErrorNote from './ErrorNote.svelte';
  import Switch from './ui/Switch.svelte';

  let { lang }: { lang: Lang } = $props();

  let version = $state('');
  let keep = $state<boolean | null>(null);
  const action = new Action();

  onMount(() => {
    // An older agent has neither: the lines stay out.
    api.version().then((v) => (version = v.version ?? '')).catch(() => {});
    if (agent.isLocal) api.settings().then((s) => (keep = s.keep_activity ?? null)).catch(() => {});
  });

  async function setKeep(to: boolean) {
    if (await action.run(() => api.setSettings(to).then(() => true))) keep = to;
  }
</script>

<section class="card">
  <h3>{t(lang, 'application')}</h3>
  {#if version}<div class="line"><b>{t(lang, 'version').replace('{version}', () => version)}</b></div>{/if}
  {#if keep !== null}
    <Switch label={t(lang, 'keep_activity')} description={t(lang, 'keep_activity_d')} checked={keep} disabled={action.busy} onchange={setKeep} />
    {#if action.error}<ErrorNote {lang} raw={action.error} />{/if}
  {/if}
  {#if agent.snap.account}<AccountSection {lang} account={agent.snap.account} />{/if}
</section>
