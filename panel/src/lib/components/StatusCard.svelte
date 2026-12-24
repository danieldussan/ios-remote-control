<script lang="ts">
  import type { Action } from '$lib/action.svelte';
  import { api } from '$lib/agent.svelte';
  import { t, type Lang } from '$lib/i18n';
  import { phases, type Status } from '$lib/view';
  import ErrorNote from './ErrorNote.svelte';

  let { lang, view, id, phase, tip, control }: { lang: Lang; view: Status; id?: string; phase?: string | null; tip: boolean; control: Action } =
    $props();

  const stepKey = { settings: 'step_settings', rebooting: 'step_reboot', locked: 'step_unlock', confirm: 'step_confirm' } as const;
  const current = $derived(phases.findIndex((p) => p === phase));
  const actionKey = { activate: 'activate', restart: 'retry' } as const;
</script>

<section class="card" aria-live="polite">
  {#if view.spinner}<div class="spin" aria-hidden="true"></div>{/if}
  <h1>{t(lang, view.title)}</h1>
  {#if view.detail}<p class="muted">{t(lang, view.detail)}</p>{/if}
  {#if view.steps}
    <ol aria-label={t(lang, 'steps')}>
      {#each phases as p, i}
        <li class:done={current > i} aria-current={current === i ? 'step' : undefined}>
          <span aria-hidden="true">{current > i ? '✓' : i + 1}</span>{t(lang, stepKey[p])}
        </li>
      {/each}
    </ol>
  {/if}
  {#if view.action}
    {@const action = view.action}
    <button class="primary" disabled={control.busy} onclick={() => id && control.run(() => api[action](id))}>{t(lang, actionKey[action])}</button>
  {/if}
  {#if control.error}<ErrorNote {lang} raw={control.error} />{/if}
  {#if view.raw}
    <details>
      <summary>{t(lang, 'technical')}</summary>
      <pre>{view.raw}</pre>
    </details>
  {/if}
  {#if tip}<p class="hint">{t(lang, 'keep_awake')}</p>{/if}
</section>

<style>
  ol { list-style: none; padding: 0; margin: var(--s-2) 0 0; display: flex; flex-wrap: wrap; justify-content: center; gap: var(--s-2); }
  li { display: flex; align-items: center; gap: 6px; padding: 5px 10px; border: 1px solid var(--border); border-radius: 999px; font-size: 0.8125rem; color: var(--muted-fg); }
  li span { width: 18px; height: 18px; display: grid; place-items: center; border-radius: 50%; border: 1px solid var(--border); font-size: 0.6875rem; }
  li[aria-current] { color: var(--foreground); border-color: var(--primary); }
  li[aria-current] span { background: var(--primary); border-color: var(--primary); color: var(--on-primary); }
  details { align-self: stretch; }
  pre { margin: 0; padding: var(--s-2); text-align: left; white-space: pre-wrap; overflow-wrap: anywhere; font-size: 0.75rem; background: var(--background); border-radius: var(--r-md); }
</style>
