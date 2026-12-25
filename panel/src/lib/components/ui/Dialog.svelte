<script lang="ts">
  import { onMount, type Snippet } from 'svelte';

  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();

  const id = $props.id();
  let dialog: HTMLDialogElement;

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    dialog.showModal();
    return () => {
      dialog.close();
      before?.focus();
    };
  });
</script>

<!-- The sheet fills the dialog, so a click on the dialog itself is a click on the backdrop. -->
<dialog
  bind:this={dialog}
  aria-labelledby="{id}-title"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
  onclick={(e) => e.target === dialog && onclose()}
>
  <div class="sheet">
    <h2 id="{id}-title">{title}</h2>
    {@render children()}
  </div>
</dialog>

<style>
  dialog { width: min(440px, calc(100% - 32px)); max-height: calc(100dvh - 32px); padding: 0; border: 1px solid var(--line); border-radius: 18px; background: var(--panel); color: var(--fg); box-shadow: 0 30px 80px #0008; overscroll-behavior: contain; }
  dialog[open] { transition: opacity 200ms var(--out), transform 200ms var(--out); @starting-style { opacity: 0; transform: scale(0.96); } }
  dialog::backdrop { background: #040812b3; backdrop-filter: blur(3px); }
  .sheet { display: flex; flex-direction: column; gap: 14px; padding: 22px; }
  h2 { overflow-wrap: anywhere; }
</style>
