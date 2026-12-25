<script lang="ts" generics="V extends string">
  let {
    legend,
    options,
    value = $bindable(),
    disabled = false,
    onchange
  }: { legend: string; options: { value: V; label: string }[]; value: V; disabled?: boolean; onchange?: (value: V) => void } = $props();

  const id = $props.id();
</script>

<!-- Real radios: arrows, one tab stop and the group name come with them. -->
<fieldset {disabled}>
  <legend class="sr-only">{legend}</legend>
  {#each options as option (option.value)}
    <label>
      <input class="sr-only" type="radio" name={id} value={option.value} bind:group={value} onchange={() => onchange?.(option.value)} />
      <span>{option.label}</span>
    </label>
  {/each}
</fieldset>

<style>
  fieldset { display: flex; flex-wrap: wrap; gap: 3px; margin: 0; padding: 3px; min-width: 0; border: 1px solid var(--line); border-radius: 12px; background: var(--panel-2); }
  label { flex: 1 0 auto; display: flex; max-width: 100%; cursor: pointer; }
  span { flex: 1; display: grid; place-items: center; min-height: 36px; padding: 0 12px; border-radius: 9px; font-size: 13px; font-weight: 500; text-align: center; overflow-wrap: anywhere; transition: background-color 150ms; }
  input:checked + span { background: var(--panel); color: var(--sig); box-shadow: 0 1px 4px #0003; }
  input:focus-visible + span { outline: 2px solid var(--sig); outline-offset: 1px; }
  fieldset:disabled { opacity: 0.5; }
  fieldset:disabled label { cursor: default; }
</style>
