<script lang="ts">
  import { t, type Key, type Lang } from '$lib/i18n';

  let { lang, raw, message = 'action_failed' }: { lang: Lang; raw: string; message?: Key } = $props();
</script>

<div class="note" role="alert">
  <p>{t(lang, message)}</p>
  <details>
    <summary>{t(lang, 'technical')}</summary>
    <pre>{raw}</pre>
  </details>
</div>

<style>
  .note { align-self: stretch; }
  p { color: var(--danger); font-size: 0.875rem; }
  pre { margin: 0; padding: var(--s-2); text-align: left; white-space: pre-wrap; overflow-wrap: anywhere; font-size: 0.75rem; background: var(--background); border-radius: var(--r-md); }
</style>
