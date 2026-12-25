<script lang="ts">
  let {
    label,
    description,
    checked,
    disabled = false,
    onchange
  }: { label: string; description?: string; checked: boolean; disabled?: boolean; onchange: (to: boolean) => void } = $props();

  const id = $props.id();
</script>

<div class="line">
  <div>
    <b id="{id}-label">{label}</b>
    {#if description}<small id="{id}-note">{description}</small>{/if}
  </div>
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    aria-labelledby="{id}-label"
    aria-describedby={description ? `${id}-note` : undefined}
    {disabled}
    onclick={() => onchange(!checked)}
  ></button>
</div>

<style>
  /* The button is the hit area; the track is drawn inside it. */
  button { position: relative; flex: none; width: 44px; min-width: 44px; height: 44px; padding: 0; border: 0; background: none; }
  button::before { content: ''; position: absolute; inset: 9px 0; border: 1px solid var(--line); border-radius: 99px; background: var(--panel-2); transition: background-color 150ms, border-color 150ms; }
  button::after { content: ''; position: absolute; left: 4px; top: 13px; width: 18px; height: 18px; border-radius: 50%; background: var(--fg-2); transition: transform 180ms var(--out); }
  button[aria-checked='true']::before { background: var(--sig); border-color: var(--sig); }
  button[aria-checked='true']::after { transform: translateX(18px); background: var(--sig-fg); }
</style>
