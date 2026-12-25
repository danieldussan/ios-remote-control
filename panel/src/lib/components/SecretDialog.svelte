<!-- Adds a secret, or replaces the value of one. The old value is never shown. -->
<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api } from '$lib/agent.svelte';
  import { t, type Key, type Lang } from '$lib/i18n';
  import { toName, validName } from '$lib/secrets';
  import { toast } from '$lib/toast.svelte';
  import { onDestroy } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';
  import Dialog from './ui/Dialog.svelte';

  let { lang, names, editing = '', onsaved, onclose }: { lang: Lang; names: string[]; editing?: string; onsaved: () => void; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally
  let name = $state(editing);
  let value = $state('');
  const action = new Action();

  const tooLong = $derived(new TextEncoder().encode(value).length > 1024);
  const badName = $derived(name !== '' && !validName(name));
  const messages: Record<string, Key> = { bad_name: 'secret_bad_name', bad_value: 'secret_bad_value', key_store: 'secret_key_store', local_only: 'local_only' };

  onDestroy(() => (value = ''));

  function typeName(e: Event & { currentTarget: HTMLInputElement }) {
    const input = e.currentTarget;
    const caret = input.selectionStart;
    input.value = name = toName(input.value);
    input.setSelectionRange(caret, caret);
  }

  async function save(e: Event) {
    e.preventDefault();
    const ok = await action.run(() => api.saveSecret(name, value).then(() => true));
    value = '';
    if (!ok) return;
    toast.show(t(lang, 'secret_saved'));
    onsaved();
  }
</script>

<Dialog title={editing || t(lang, 'secret_new')} {onclose}>
  <form onsubmit={save}>
    <label>{t(lang, 'secret_name')}
      <input value={name} oninput={typeName} readonly={!!editing} required maxlength="64" autocomplete="off" spellcheck="false" autocapitalize="characters" aria-invalid={badName} aria-describedby="secret-name-note" />
    </label>
    <p class="hint" class:bad={badName} id="secret-name-note">
      {t(lang, editing ? 'secret_replace_d' : names.includes(name) ? 'secret_exists' : 'secret_name_hint')}
    </p>
    <label>{t(lang, 'secret_value')}
      <input bind:value type="password" required autocomplete="new-password" spellcheck="false" autocapitalize="off" aria-invalid={tooLong} aria-describedby={tooLong ? 'secret-value-note' : undefined} />
    </label>
    {#if tooLong}<p class="hint bad" id="secret-value-note">{t(lang, 'secret_bad_value')}</p>{/if}
    {#if action.error}<ErrorNote {lang} raw={action.error} message={messages[action.code ?? ''] ?? 'action_failed'} />{/if}
    <div class="end">
      <button type="button" onclick={onclose}>{t(lang, 'cancel')}</button>
      <button class="primary" disabled={action.busy || !validName(name) || !value || tooLong}>{t(lang, 'secret_add')}</button>
    </div>
  </form>
</Dialog>

<style>
  form { display: flex; flex-direction: column; gap: 8px; }
  label { display: flex; flex-direction: column; gap: 6px; }
  input[readonly] { color: var(--fg-2); }
  .bad { color: var(--err); }
</style>
