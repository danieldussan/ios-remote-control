<!-- What must be seen on every screen. -->
<script lang="ts">
  import { agent } from '$lib/agent.svelte';
  import { graceText } from '$lib/grace';
  import type { Lang } from '$lib/i18n';
  import { bypassNotice } from '$lib/secrets';
  import BypassNotice from './BypassNotice.svelte';
  import UpdateBanner from './UpdateBanner.svelte';

  let { lang }: { lang: Lang } = $props();
  const s = $derived(agent.snap);
</script>

<UpdateBanner {lang} />
{#if agent.online && s.secrets && bypassNotice(s.secrets)}<BypassNotice {lang} secrets={s.secrets} />{/if}
{#if s.account?.state === 'active' && s.account.grace_until}
  <p role="status">{graceText(lang, s.account.grace_until)}</p>
{/if}

<style>
  p { padding: 8px 16px; text-align: center; font-size: 13px; border-bottom: 1px solid var(--line); }
</style>
