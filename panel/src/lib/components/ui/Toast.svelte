<script lang="ts">
  import { toast } from '$lib/toast.svelte';
</script>

<!-- Always there: a live region that appears with its text is not read out. -->
<div role="status" class:on={toast.text} class:error={toast.error}>{toast.text}</div>

<style>
  div { position: fixed; left: 50%; bottom: calc(72px + env(safe-area-inset-bottom)); z-index: 9; width: max-content; max-width: calc(100% - 32px); padding: 9px 16px; border-radius: 10px; background: var(--fg); color: var(--bg); text-align: center; pointer-events: none; opacity: 0; transform: translate(-50%, 8px); transition: opacity 200ms var(--out), transform 200ms var(--out); }
  div.on { opacity: 1; transform: translate(-50%, 0); }
  div.error { background: var(--err); }
</style>
