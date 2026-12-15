<script lang="ts">
  import { AlertTriangle } from "@lucide/svelte";

  let {
    open,
    title,
    message,
    confirmLabel = "Confirm",
    cancelLabel = "Cancel",
    danger = true,
    checkboxLabel = "",
    checkboxChecked = $bindable(false),
    onConfirm,
    onCancel,
  }: {
    open: boolean;
    title: string;
    message: string;
    confirmLabel?: string;
    cancelLabel?: string;
    danger?: boolean;
    checkboxLabel?: string;
    checkboxChecked?: boolean;
    onConfirm: () => void;
    onCancel: () => void;
  } = $props();

  function onKeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") {
      onCancel();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if open}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4" role="dialog" aria-modal="true" aria-labelledby="confirm-modal-title">
    <button
      type="button"
      aria-label="Close modal"
      onclick={onCancel}
      class="fixed inset-0 bg-black/60 backdrop-blur-xs"
    ></button>

    <div class="glass-card relative z-10 w-full max-w-md p-5 shadow-2xl space-y-4">
      <div class="flex items-start gap-3">
        <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl {danger ? 'bg-rose-500/15 text-rose-500' : 'bg-sky-500/15 text-sky-500'}">
          <AlertTriangle class="h-5 w-5" />
        </div>
        <div class="min-w-0 flex-1 space-y-1">
          <h3 id="confirm-modal-title" class="text-sm font-semibold">{title}</h3>
          <p class="text-xs leading-relaxed text-slate-500 dark:text-slate-400">{message}</p>
        </div>
      </div>

      {#if checkboxLabel}
        <label class="flex cursor-pointer items-center gap-2 rounded-xl border border-rose-500/25 bg-rose-500/5 px-3 py-2 text-xs text-rose-600 dark:text-rose-300">
          <input type="checkbox" bind:checked={checkboxChecked} class="h-4 w-4 accent-rose-600" />
          <span>{checkboxLabel}</span>
        </label>
      {/if}

      <div class="flex justify-end gap-2 pt-1">
        <button type="button" onclick={onCancel} class="btn-secondary py-1.5 text-xs">
          {cancelLabel}
        </button>
        <button
          type="button"
          onclick={onConfirm}
          class={danger
            ? "inline-flex items-center justify-center gap-1.5 rounded-xl bg-rose-600 px-4 py-1.5 text-xs font-medium text-white shadow-sm transition hover:bg-rose-500"
            : "btn-primary py-1.5 text-xs"}
        >
          {confirmLabel}
        </button>
      </div>
    </div>
  </div>
{/if}