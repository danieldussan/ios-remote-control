<script lang="ts">
  import { Action } from '$lib/action.svelte';
  import { api } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { onMount } from 'svelte';
  import ErrorNote from './ErrorNote.svelte';
  import SecretDialog from './SecretDialog.svelte';
  import Dialog from './ui/Dialog.svelte';

  let { lang }: { lang: Lang } = $props();

  let names = $state<string[] | null>(null);
  /** The name in the form: '' is a new one, null is no form. */
  let editing = $state<string | null>(null);
  let deleting = $state('');
  let add = $state<HTMLButtonElement>();
  const loading = new Action();
  const action = new Action();

  async function load() {
    const r = await loading.run(api.secrets);
    if (r) names = r.names;
  }
  onMount(() => void load());

  async function remove() {
    if (!(await action.run(() => api.deleteSecret(deleting).then(() => true)))) return;
    deleting = '';
    await load();
    // Its row, where the focus would go back to, is gone.
    add?.focus();
  }
</script>

<section class="card">
  <div class="head">
    <h3>{t(lang, 'secrets_saved_t')}</h3>
    <button bind:this={add} class="primary" onclick={() => (editing = '')}>{t(lang, 'secret_new')}</button>
  </div>
  {#if loading.error}
    <ErrorNote {lang} raw={loading.error} message={loading.code === 'key_store' ? 'secret_key_store_read' : 'action_failed'} />
    <button onclick={load}>{t(lang, 'retry')}</button>
  {:else if !names}
    <p class="hint" role="status">{t(lang, 'loading')}</p>
  {:else if !names.length}
    <p class="hint">{t(lang, 'secrets_empty')}</p>
  {:else}
    <ul>
      {#each names as name (name)}
        <li class="line">
          <code>{name}</code>
          <span class="end">
            <button onclick={() => (editing = name)}>{t(lang, 'secret_edit')}<span class="sr-only"> {name}</span></button>
            <button class="danger" onclick={() => ((action.error = null), (deleting = name))}>{t(lang, 'secret_delete')}<span class="sr-only"> {name}</span></button>
          </span>
        </li>
      {/each}
    </ul>
  {/if}
  <details>
    <summary>{t(lang, 'limits')}</summary>
    <p class="hint">{t(lang, 'limits_d')}</p>
  </details>
</section>

{#if editing !== null}
  <SecretDialog
    {lang}
    names={names ?? []}
    {editing}
    onclose={() => (editing = null)}
    onsaved={async () => {
      editing = null;
      await load();
    }}
  />
{/if}

{#if deleting}
  <Dialog title={t(lang, 'secret_delete_confirm').replace('{name}', () => deleting)} onclose={() => (deleting = '')}>
    {#if action.error}<ErrorNote {lang} raw={action.error} />{/if}
    <div class="end">
      <!-- svelte-ignore a11y_autofocus -->
      <button autofocus onclick={() => (deleting = '')}>{t(lang, 'cancel')}</button>
      <button class="danger" disabled={action.busy} onclick={remove}>{t(lang, 'secret_delete')}</button>
    </div>
  </Dialog>
{/if}

<style>
  .head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  ul { display: flex; flex-direction: column; gap: 10px; margin: 0; padding: 0; list-style: none; }
  li { flex-wrap: wrap; }
  code { font: 500 13px var(--mono); overflow-wrap: anywhere; }
  .end { margin-left: auto; }
</style>
