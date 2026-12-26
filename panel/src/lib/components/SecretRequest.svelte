<script lang="ts">
  import { agent } from '$lib/agent.svelte';
  import { deviceName, hasList, modelOf } from '$lib/devices';
  import { t, type Lang } from '$lib/i18n';
  import { Order } from '$lib/order.svelte';
  import { orderUrl, ownerNonce } from '$lib/secrets';
  import OrderFailed from './OrderFailed.svelte';

  let { lang }: { lang: Lang } = $props();

  const nonce = ownerNonce();
  const order = new Order();
  const pending = $derived(agent.online ? agent.snap.secrets?.pending : undefined);
  const id = $derived(pending?.id);
  const model = $derived(modelOf(agent.snap.devices?.find((d) => d.id === pending?.device)));
  // With several iPhones the question says which one, whatever is on screen.
  const target = $derived.by(() => {
    const devices = agent.snap.devices;
    if (!pending || !hasList(devices)) return;
    const found = devices!.find((d) => d.id === pending.device);
    return pending.device_name || (found && deviceName(found, devices!, t(lang, 'iphone_new')));
  });
  // Replacer functions: a `$` in a name is only text.
  const title = $derived(
    pending &&
      t(lang, pending.prompt ? (target ? 'prompt_t_on' : 'prompt_t') : target ? 'request_t_on' : 'request_t', model)
        .replace('{name}', () => pending.name)
        .replace('{device}', () => target ?? '')
  );

  let dialog: HTMLDialogElement;
  let deny = $state<HTMLButtonElement>();
  // A key press or click meant for something else must not approve.
  let armed = $state(false);
  let announced = '';

  $effect(() => {
    order.reset();
    armed = false;
    if (!id) {
      dialog.close();
      return;
    }
    if (!dialog.open) dialog.showModal();
    deny?.focus();
    const attention = orderUrl('attention', null, nonce);
    if (attention && id !== announced) location.href = attention;
    announced = id;
    const timer = setTimeout(() => (armed = true), 600);
    return () => {
      clearTimeout(timer);
      order.reset();
    };
  });

  const decide = (kind: 'allow' | 'deny') => id && order.send(orderUrl(kind, id, nonce));

  // Escape denies. Without the app there is nothing to decide, so it only closes.
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !nonce) return;
    e.preventDefault();
    if (!e.repeat) decide('deny');
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="request-title"
  aria-describedby="request-text"
  {onkeydown}
  oncancel={(e) => nonce && e.preventDefault()}
  onclose={() => nonce && id && !dialog.open && dialog.showModal()}
>
  {#if pending}
    <h2 id="request-title">{title}</h2>
    <p id="request-text">{t(lang, pending.prompt ? 'prompt_d' : 'request_d', model)}</p>
    {#if nonce}
      <div class="row">
        <button bind:this={deny} onclick={() => decide('deny')}>{t(lang, 'deny')}</button>
        <button class="primary" disabled={!armed || order.waiting} onclick={() => decide('allow')}>{t(lang, 'allow')}</button>
      </div>
      <OrderFailed {lang} {order} />
    {:else}
      <p class="hint">{t(lang, 'request_window')}</p>
    {/if}
  {/if}
</dialog>

<style>
  dialog { width: min(440px, calc(100% - 32px)); padding: 22px; border: 1px solid var(--line); border-radius: 18px; background: var(--panel); color: var(--fg); box-shadow: 0 30px 80px #0008; }
  dialog[open] { display: flex; flex-direction: column; gap: 14px; transition: opacity 200ms var(--out), transform 200ms var(--out); @starting-style { opacity: 0; transform: scale(0.96); } }
  dialog::backdrop { background: #040812b3; backdrop-filter: blur(3px); }
  h2 { overflow-wrap: anywhere; }
  .row { display: flex; gap: 8px; }
  .row button { flex: 1; min-height: 44px; }
</style>
