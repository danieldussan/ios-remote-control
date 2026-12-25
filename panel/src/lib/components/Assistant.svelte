<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { AGENTS, setup, type AgentId } from '$lib/mcp';
  import ErrorNote from './ErrorNote.svelte';
  import Segmented from './ui/Segmented.svelte';

  let { lang }: { lang: Lang } = $props();

  let command = $state<string | null>();
  let chosen = $state<AgentId>('claude');
  let copied = $state(false);
  const action = new Action();

  $effect(() => {
    action.run(api.mcp).then((r) => r && (command = r.command));
  });

  // Without a stable path (AppImage) the installer downloads its own copy of the agent.
  const INSTALLER = 'curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-mcp.sh | bash';
  const guide = $derived(command ? setup(chosen, command) : null);

  async function copy(text: string) {
    await action.run(() => navigator.clipboard.writeText(text));
    if (action.error) return;
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<p class="hint">{t(lang, 'ai_d')}</p>

{#if command === null}
  <p class="hint">{t(lang, 'ai_installer')}</p>
  <pre>{INSTALLER}</pre>
  <button class="primary" onclick={() => copy(INSTALLER)}>{t(lang, copied ? 'copied' : 'copy')}</button>
{:else if guide}
  <p class="hint">{t(lang, 'ai_which')}</p>
  <Segmented legend={t(lang, 'ai_which')} options={AGENTS.map((a) => ({ value: a.id, label: a.name }))} bind:value={chosen} />
  <p class="hint">{t(lang, guide.file ? 'ai_file' : chosen === 'other' ? 'ai_config' : 'ai_terminal')}</p>
  {#if guide.file}<p class="hint path">{guide.file}</p>{/if}
  <pre>{guide.code}</pre>
  <button class="primary" onclick={() => copy(guide.code)}>{t(lang, copied ? 'copied' : 'copy')}</button>
  <p class="hint">{t(lang, 'ai_then')}</p>
  <p class="example">“{t(lang, 'ai_example')}”</p>
  <p class="hint">{t(lang, 'ai_privacy')}</p>
{/if}

{#if action.error}<ErrorNote {lang} raw={action.error} />{/if}

<style>
  pre { margin: 0; padding: 12px; background: var(--bg); border: 1px solid var(--line); border-radius: 10px; font-size: 0.8125rem; white-space: pre-wrap; overflow-wrap: anywhere; user-select: all; }
  .path { overflow-wrap: anywhere; }
  .example { font-size: 0.875rem; }
</style>
