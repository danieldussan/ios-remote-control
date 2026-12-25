<!-- A person asks for a secret to be typed. The normal approval follows. -->
<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api } from '$lib/agent.svelte';
  import { modelOf } from '$lib/devices';
  import { t, type Key, type Lang } from '$lib/i18n';
  import { toast } from '$lib/toast.svelte';
  import { onMount } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';
  import Dialog from './ui/Dialog.svelte';

  let { lang, id, onclose }: { lang: Lang; id: string; onclose: () => void } = $props();

  const model = $derived(modelOf(agent.snap.devices?.find((d) => d.id === id)));
  let names = $state<string[] | null>(null);
  let pasted = $state(false);
  const loading = new Action();
  const action = new Action();
  const messages: Record<string, Key> = { key_store: 'secret_key_store_read', local_only: 'local_only', person_control: 'err_person_control', ai_busy: 'err_ai_busy', locked: 'err_locked', not_connected: 'err_not_connected' };

  onMount(() => {
    if (agent.isLocal) loading.run(api.secrets).then((r) => r && (names = r.names));
  });

  async function type(name: string) {
    const result = await action.run(() => api.typeSecret(name, id));
    if (!result) return;
    if (result.pasted) pasted = true;
    else {
      toast.show(t(lang, 'type_done'));
      onclose();
    }
  }
</script>

<Dialog title={t(lang, 'type_t')} {onclose}>
  {#if !agent.isLocal}
    <p>{t(lang, 'local_only')}</p>
  {:else if pasted}
    <p role="alert">{t(lang, 'type_pasted', model)}</p>
  {:else if loading.error}
    <ErrorNote {lang} raw={loading.error} message={loading.code === 'key_store' ? 'secret_key_store_read' : 'action_failed'} />
  {:else if !names}
    <p role="status">{t(lang, 'loading')}</p>
  {:else if !names.length}
    <p>{t(lang, 'secrets_empty')}</p>
  {:else}
    <p>{t(lang, 'type_d', model)}</p>
    <ul>
      {#each names as name (name)}
        <li><button disabled={action.busy} onclick={() => type(name)}>{name}</button></li>
      {/each}
    </ul>
    {#if action.busy}<p class="hint" role="status">{t(lang, 'type_wait')}</p>{/if}
  {/if}
  {#if action.error}<ErrorNote {lang} {model} raw={action.error} message={messages[action.code ?? ''] ?? 'action_failed'} />{/if}
  <div class="end"><button onclick={onclose}>{t(lang, 'close')}</button></div>
</Dialog>

<style>
  ul { display: flex; flex-direction: column; gap: 6px; max-height: 260px; margin: 0; padding: 2px; overflow: auto; list-style: none; }
  button { max-width: 100%; }
  li button { width: 100%; justify-content: flex-start; font: 500 13px var(--mono); white-space: normal; text-align: left; overflow-wrap: anywhere; }
</style>
