<script lang="ts">
  import { Globe } from "@lucide/svelte";

  let {
    code,
    size = "md",
  }: {
    code?: string | null;
    size?: "sm" | "md" | "lg";
  } = $props();

  let iso = $derived(
    code && /^[a-zA-Z]{2}$/.test(code.trim()) ? code.trim().toLowerCase() : null
  );

  // Exact 4:3 dimensions matching flag-icons SVG aspect ratio (no top/bottom gaps)
  const sizeClass = $derived(
    size === "sm"
      ? "w-5 h-[15px] rounded-[3px]"
      : size === "lg"
        ? "w-9 h-[27px] rounded-md"
        : "w-7 h-[21px] rounded"
  );
</script>

{#if iso}
  <span
    class="fi fi-{iso} inline-block shrink-0 overflow-hidden border border-black/15 !bg-cover bg-center shadow-xs dark:border-white/15 {sizeClass}"
    title={code?.toUpperCase()}
    aria-label={code?.toUpperCase()}
  ></span>
{:else}
  <span
    class="inline-flex shrink-0 items-center justify-center rounded border border-slate-300/60 bg-slate-500/10 text-slate-400 dark:border-slate-700 {sizeClass}"
    aria-label="Unknown"
  >
    <Globe class="h-3.5 w-3.5" />
  </span>
{/if}