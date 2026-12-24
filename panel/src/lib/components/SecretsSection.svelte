<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { agent, api, type Secrets } from '$lib/agent.svelte';
  import { t, type Key, type Lang } from '$lib/i18n';
  import { toName, validName } from '$lib/secrets';
  import { onDestroy, tick } from 'svelte';
  import Bypass from './Bypass.svelte';
  import ErrorNote from './ErrorNote.svelte';

  let { lang, secrets }: { lang: Lang; secrets: Secrets } = $props();

  let names = $state<string[] | null>(null);
  let name = $state('');
  let value = $state('');
  let replacing = $state(false);
  let deleting = $state('');
  let saved = $state(false);
  let valueInput = $state<HTMLInputElement>();
  let nameInput = $state<HTMLInputElement>();
  const loading = new Action();
  const action = new Action();

  const tooLong = $derived(new TextEncoder().encode(value).length > 1024);
  const exists = $derived(!!names?.includes(name));
  const badName = $derived(name !== '' && !validName(name));

  const messages: Record<string, Key> = { bad_name: 'secret_bad_name', bad_value: 'secret_bad_value', key_store: 'secret_key_store', local_only: 'local_only' };

  async function load() {
    const r = await loading.run(api.secrets);
    if (r) names = r.names;
  }

  $effect(() => {
    if (agent.isLocal) load();
  });
  onDestroy(() => (value = ''));

  function typeName(e: Event & { currentTarget: HTMLInputElement }) {
    const input = e.currentTarget;
    const caret = input.selectionStart;
    input.value = name = toName(input.value);
    input.setSelectionRange(caret, caret);
    saved = false;
  }

  async function replace(which: string) {
    name = which;
    value = '';
    replacing = true;
    saved = false;
    await tick();
    valueInput?.focus();
  }

  function clear() {
    name = value = '';
    replacing = false;
  }

  async function save(e: Event) {
    e.preventDefault();
    saved = false;
    const ok = await action.run(() => api.saveSecret(name, value).then(() => true));
    value = '';
    if (!ok) return;
    clear();
    saved = true;
    await load();
  }

  async function remove(which: string) {
    saved = false;
    if (!(await action.run(() => api.deleteSecret(which).then(() => true)))) return;
    deleting = '';
    if (name === which) clear();
    await load();
    nameInput?.focus();
  }
</script>

<section aria-labelledby="secrets-title">
  <h3 id="secrets-title">{t(lang, 'secrets')}</h3>
  <p class="hint">{t(lang, 'secrets_d')}</p>

  {#if !agent.isLocal}
    <p class="hint">{t(lang, 'local_only')}</p>
  {:else}
    {#if loading.error}
      <ErrorNote {lang} raw={loading.error} message={loading.code === 'key_store' ? 'secret_key_store_read' : 'action_failed'} />
      <button onclick={load}>{t(lang, 'retry')}</button>
    {:else if !names}
      <p class="hint" role="status">{t(lang, 'loading')}</p>
    {:else if !names.length}
      <p class="hint">{t(lang, 'secrets_empty')}</p>
    {:else}
      <ul>
        {#each names as item (item)}
          <li>
            <code>{item}</code>
            {#if deleting === item}
              <p role="alert">{t(lang, 'secret_delete_confirm').replace('{name}', item)}</p>
              <div class="row">
                <!-- svelte-ignore a11y_autofocus -->
                <button autofocus onclick={() => (deleting = '')}>{t(lang, 'cancel')}</button>
                <button class="danger" disabled={action.busy} onclick={() => remove(item)}>{t(lang, 'secret_delete')}</button>
              </div>
            {:else}
              <div class="row">
                <button onclick={() => replace(item)}>{t(lang, 'secret_replace')}<span class="sr-only"> {item}</span></button>
                <button class="danger" onclick={() => (deleting = item)}>{t(lang, 'secret_delete')}<span class="sr-only"> {item}</span></button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}

    <form onsubmit={save}>
      <label>{t(lang, 'secret_name')}
        <input
          bind:this={nameInput}
          value={name}
          oninput={typeName}
          readonly={replacing}
          required
          maxlength="64"
          autocomplete="off"
          spellcheck="false"
          autocapitalize="characters"
          aria-invalid={badName}
          aria-describedby="secret-name-note"
        />
      </label>
      <p class="hint" class:bad={badName} id="secret-name-note">
        {t(lang, replacing ? 'secret_replace_d' : exists ? 'secret_exists' : 'secret_name_hint')}
      </p>
      <label>{t(lang, 'secret_value')}
        <input
          bind:this={valueInput}
          bind:value
          oninput={() => (saved = false)}
          type="password"
          required
          autocomplete="new-password"
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={tooLong}
          aria-describedby={tooLong ? 'secret-value-note' : undefined}
        />
      </label>
      {#if tooLong}<p class="hint bad" id="secret-value-note">{t(lang, 'secret_bad_value')}</p>{/if}
      <div class="row">
        {#if replacing}<button type="button" onclick={clear}>{t(lang, 'cancel')}</button>{/if}
        <button class="primary" disabled={action.busy || !validName(name) || !value || tooLong}>{t(lang, 'secret_add')}</button>
      </div>
      {#if saved}<p class="hint" role="status">{t(lang, 'secret_saved')}</p>{/if}
    </form>
    {#if action.error}<ErrorNote {lang} raw={action.error} message={messages[action.code ?? ''] ?? 'action_failed'} />{/if}

    <Bypass {lang} {secrets} />
  {/if}

  <details>
    <summary>{t(lang, 'limits')}</summary>
    <p class="hint">{t(lang, 'limits_d')}</p>
  </details>
</section>

<style>
  section, form { display: flex; flex-direction: column; gap: var(--s-3); }
  section { padding-top: var(--s-4); border-top: 1px solid var(--border); }
  form { gap: var(--s-2); }
  ul { display: flex; flex-direction: column; gap: var(--s-2); margin: 0; padding: 0; list-style: none; }
  li { display: flex; flex-direction: column; gap: var(--s-2); padding: var(--s-3); border: 1px solid var(--border); border-radius: var(--r-md); }
  li p { font-size: 0.875rem; overflow-wrap: anywhere; }
  code { font-size: 0.875rem; overflow-wrap: anywhere; }
  label { display: flex; flex-direction: column; gap: 6px; font-size: 0.875rem; color: var(--muted-fg); }
  input[readonly] { color: var(--muted-fg); }
  input[aria-invalid='true'] { border-color: var(--danger); }
  .bad { color: var(--danger); }
  .row { display: flex; gap: var(--s-2); }
  .row button { flex: 1; }
</style>
