<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api } from '$lib/agent.svelte';
  import { t, type Key, type Lang } from '$lib/i18n';
  import { pinProblem } from '$lib/pin';
  import { toast } from '$lib/toast.svelte';
  import { onDestroy } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';
  import Dialog from './ui/Dialog.svelte';

  let { lang, id, name, model, enabled, onclose }: { lang: Lang; id: string; name: string; model?: string; enabled: boolean; onclose: () => void } = $props();

  let pin = $state('');
  let again = $state('');
  let tried = $state(false);
  const action = new Action();
  const problem = $derived(pinProblem(pin, again));
  const messages: Record<string, Key> = { bad_pin: 'err_bad_pin', key_store: 'secret_key_store', local_only: 'local_only', unsupported_model: 'err_unsupported_model', pin_left: 'err_pin_left' };
  const warnings = ['unlock_warn_ai', 'unlock_warn_attempt', 'unlock_warn_reboot'] as const;

  const clear = () => (pin = again = '');
  onDestroy(clear);

  async function send(unlock: Parameters<typeof api.setUnlock>[1]) {
    const ok = await action.run(() => api.setUnlock(id, unlock).then(() => true));
    clear();
    tried = false;
    if (!ok) return;
    toast.show(t(lang, unlock.enabled ? 'unlock_saved' : 'unlock_deleted', model));
    onclose();
  }

  function save(e: Event) {
    e.preventDefault();
    tried = true;
    if (!problem) send({ enabled: true, pin });
  }
</script>

<Dialog title={t(lang, 'unlock_of').replace('{name}', () => name)} {onclose}>
  <ul>
    {#each warnings as warning (warning)}<li>{t(lang, warning, model)}</li>{/each}
  </ul>
  <form onsubmit={save} novalidate>
    <label>{t(lang, 'pin', model)}
      <input type="password" inputmode="numeric" autocomplete="off" maxlength="6" bind:value={pin} aria-invalid={tried && problem === 'format'} aria-describedby={tried && problem ? 'pin-problem' : undefined} />
    </label>
    <label>{t(lang, 'pin_again', model)}
      <input type="password" inputmode="numeric" autocomplete="off" maxlength="6" bind:value={again} aria-invalid={tried && problem === 'mismatch'} aria-describedby={tried && problem ? 'pin-problem' : undefined} />
    </label>
    {#if tried && problem}<p class="bad" id="pin-problem" role="alert">{t(lang, `pin_${problem}`, model)}</p>{/if}
    {#if action.error}<ErrorNote {lang} {model} raw={action.error} message={messages[action.code ?? ''] ?? 'action_failed'} />{/if}
    <div class="end">
      <button type="button" onclick={onclose}>{t(lang, 'cancel')}</button>
      <button class="primary" disabled={action.busy || !pin || !again}>{t(lang, 'unlock_save')}</button>
    </div>
  </form>
  {#if enabled}
    <div class="line">
      <p class="hint">{t(lang, 'unlock_disable_d', model)}</p>
      <button class="danger" disabled={action.busy} onclick={() => send({ enabled: false })}>{t(lang, 'unlock_disable')}</button>
    </div>
  {/if}
</Dialog>

<style>
  ul { margin: 0; padding-left: 18px; color: var(--warn); }
  form, label { display: flex; flex-direction: column; gap: 6px; }
  form { gap: 10px; }
  .bad { color: var(--err); }
</style>
