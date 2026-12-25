<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { ownerNonce } from '$lib/secrets';
  import { checkResult, type CheckResult } from '$lib/update';
  import { onMount } from 'svelte';
  import AccountSection from './AccountSection.svelte';
  import ErrorNote from './ErrorNote.svelte';
  import Switch from './ui/Switch.svelte';

  let { lang }: { lang: Lang } = $props();

  let version = $state('');
  let keep = $state<boolean | null>(null);
  const action = new Action();
  // Only the app window can ask the desktop app.
  const inApp = !!ownerNonce();
  let check = $state<CheckResult | 'checking' | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  function finish(result: CheckResult) {
    clearTimeout(timer);
    check = result;
  }

  function search() {
    check = 'checking';
    timer = setTimeout(() => finish('failed'), 20_000);
    // The desktop app cancels this navigation and looks.
    location.href = 'ares-connect://check';
  }

  onMount(() => {
    // An older agent has neither: the lines stay out.
    api.version().then((v) => (version = v.version ?? '')).catch(() => {});
    if (agent.isLocal) api.settings().then((s) => (keep = s.keep_activity ?? null)).catch(() => {});
  });

  $effect(() => {
    const done = (e: Event) => finish(checkResult((e as CustomEvent).detail, !!window.__aresUpdate));
    window.addEventListener('ares:update-checked', done);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('ares:update-checked', done);
    };
  });

  async function setKeep(to: boolean) {
    if (await action.run(() => api.setSettings(to).then(() => true))) keep = to;
  }
</script>

<section class="card">
  <h3>{t(lang, 'application')}</h3>
  {#if version || inApp}
    <div class="line">
      <div>
        {#if version}<b>{t(lang, 'version').replace('{version}', () => version)}</b>{/if}
        <small role="status">{check && check !== 'checking' ? t(lang, `update_${check}`) : ''}</small>
      </div>
      {#if inApp}<button disabled={check === 'checking'} onclick={search}>{t(lang, check === 'checking' ? 'update_checking' : 'update_check')}</button>{/if}
    </div>
  {/if}
  {#if keep !== null}
    <Switch label={t(lang, 'keep_activity')} description={t(lang, 'keep_activity_d')} checked={keep} disabled={action.busy} onchange={setKeep} />
    {#if action.error}<ErrorNote {lang} raw={action.error} />{/if}
  {/if}
  {#if agent.snap.account}<AccountSection {lang} account={agent.snap.account} />{/if}
</section>
