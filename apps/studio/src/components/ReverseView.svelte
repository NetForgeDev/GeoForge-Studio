<script lang="ts">
  import { Shield, Copy, Download, Search, ClipboardPaste, X } from "@lucide/svelte";
  import { api, formatLatency, readClipboardText, saveTextWithDialog, writeClipboardText } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type {
    FirewallExportFormat,
    ProviderMeta,
    ReverseField,
    ReverseIpVersion,
    ReverseResult,
  } from "../lib/types";

  let {
    lang,
    providers,
    notify,
  }: {
    lang: Lang;
    providers: ProviderMeta[];
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  let reverseProviders = $derived(providers.filter((p) => p.capabilities.reverse));
  let sourceId = $state("");
  let field = $state<ReverseField>("country");
  let query = $state("IR");
  let ipVersion = $state<ReverseIpVersion>("both");
  let asCidr = $state(true);
  let limit = $state(5000);
  let loading = $state(false);
  let result = $state<ReverseResult | null>(null);

  let exportKind = $state("mikro_tik");
  let listName = $state("geoforge_list");
  let exportedText = $state("");

  $effect(() => {
    if (reverseProviders.length === 0) {
      sourceId = "";
    } else if (!reverseProviders.some((p) => p.id === sourceId)) {
      sourceId = reverseProviders[0].id;
    }
  });

  function buildFormat(): FirewallExportFormat {
    switch (exportKind) {
      case "plain_list":
        return { format: "plain_list" };
      case "json":
        return { format: "json" };
      case "csv":
        return { format: "csv" };
      case "nginx_allow":
        return { format: "nginx", action: "allow" };
      case "nginx_deny":
        return { format: "nginx", action: "deny" };
      case "iptables":
        return { format: "iptables", chain: "INPUT", target: "ACCEPT" };
      case "nftables":
        return { format: "nftables", table: "inet filter", set_name: listName || "geoforge" };
      case "sing_box":
        return { format: "sing_box" };
      default:
        return { format: "mikro_tik", list_name: listName || "geoforge_list" };
    }
  }

  async function refreshExport() {
    if (!result) return;
    exportedText = await api.exportReverseRules(result, buildFormat());
  }

  async function runReverse(e?: Event) {
    e?.preventDefault();
    if (!sourceId || !query.trim()) return;
    loading = true;
    try {
      result = await api.reverseLookup(sourceId, {
        field,
        query: query.trim(),
        ip_version: ipVersion,
        as_cidr: asCidr,
        limit,
      });
      await refreshExport();
    } catch (err) {
      notify(String(err), true);
    } finally {
      loading = false;
    }
  }

  function safeFileSegment(raw: string): string {
    return (
      raw
        .trim()
        .replace(/[^a-zA-Z0-9._-]+/g, "_")
        .replace(/^_+|_+$/g, "") || "export"
    );
  }

  async function copyOutput() {
    try {
      await writeClipboardText(exportedText);
      notify(t(lang, "copiedOk"));
    } catch (err) {
      notify(String(err), true);
    }
  }

  async function saveOutput() {
    const ext = exportKind === "json" || exportKind === "sing_box" ? "json" : exportKind === "csv" ? "csv" : "txt";
    try {
      if (await saveTextWithDialog(`geoforge-${safeFileSegment(query)}.${ext}`, exportedText)) {
        notify(t(lang, "savedOk"));
      }
    } catch (err) {
      notify(String(err), true);
    }
  }

  async function pasteQuery() {
    const res = await readClipboardText();
    const clip = res.text.trim();
    if (!clip) {
      notify(res.error ? `${t(lang, "clipboardEmpty")}: ${res.error}` : t(lang, "clipboardEmpty"), true);
      return;
    }
    query = clip;
  }
</script>

<div class="space-y-5">
  <form onsubmit={runReverse} class="glass-card p-5 space-y-4">
    <div class="flex items-center gap-2">
      <Shield class="h-5 w-5 text-sky-500" />
      <h2 class="text-base font-semibold">{t(lang, "reverseTitle")}</h2>
    </div>

    {#if reverseProviders.length === 0}
      <p class="rounded-xl bg-amber-500/10 p-3 text-xs text-amber-600 dark:text-amber-400">
        {t(lang, "reverseNoDb")}
      </p>
    {:else}
      <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
        <select bind:value={sourceId} class="input-base text-xs">
          {#each reverseProviders as p}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>

        <select bind:value={field} class="input-base text-xs">
          <option value="country">Country (ISO / Name)</option>
          <option value="asn">ASN (e.g. AS15169)</option>
          <option value="isp">ISP / Organization</option>
          <option value="state">State / Region</option>
          <option value="timezone">Timezone</option>
          <option value="city">City</option>
        </select>

        <div class="relative" dir="ltr">
          <input
            type="text"
            bind:value={query}
            dir="ltr"
            placeholder="IR, AS15169, Cloudflare..."
            class="input-base {query ? 'pe-14' : 'pe-9'} font-mono text-xs"
          />
          <div class="absolute top-1/2 end-1.5 flex -translate-y-1/2 items-center gap-0.5">
            {#if query}
              <button
                type="button"
                onclick={() => (query = "")}
                title={t(lang, "clearBtn")}
                aria-label={t(lang, "clearBtn")}
                class="rounded-lg p-1 text-slate-400 transition hover:bg-rose-500/15 hover:text-rose-500"
              >
                <X class="h-3.5 w-3.5" />
              </button>
            {/if}
            <button
              type="button"
              onclick={pasteQuery}
              title={t(lang, "pasteBtn")}
              aria-label={t(lang, "pasteBtn")}
              class="rounded-lg p-1 text-slate-400 transition hover:bg-slate-500/15 hover:text-sky-500"
            >
              <ClipboardPaste class="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <select bind:value={ipVersion} class="input-base text-xs">
          <option value="both">IPv4 + IPv6</option>
          <option value="v4">IPv4 Only</option>
          <option value="v6">IPv6 Only</option>
        </select>

        <button type="submit" disabled={loading} class="btn-primary text-xs">
          <Search class="h-4 w-4" />
          {loading ? "..." : t(lang, "reverseBtn")}
        </button>
      </div>

      <div class="flex flex-wrap items-center gap-4 text-xs text-slate-600 dark:text-slate-300">
        <label class="inline-flex items-center gap-2">
          <input type="checkbox" bind:checked={asCidr} class="rounded accent-sky-600" />
          Summarize as CIDR
        </label>
        <label class="inline-flex items-center gap-2">
          Max entries:
          <input type="number" min="10" max="200000" bind:value={limit} class="input-base w-24 py-1 text-xs" />
        </label>
      </div>
    {/if}
  </form>

  {#if result}
    <div class="glass-card p-5 space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="flex flex-wrap items-center gap-3 text-xs">
          <span class="rounded-full bg-sky-500/15 px-3 py-1 font-medium text-sky-600 dark:text-sky-300">
            IPv4: {result.ipv4_count}
          </span>
          <span class="rounded-full bg-violet-500/15 px-3 py-1 font-medium text-violet-600 dark:text-violet-300">
            IPv6: {result.ipv6_count}
          </span>
          <span class="font-mono text-slate-500">{formatLatency(result.latency_us)}</span>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <select bind:value={exportKind} onchange={refreshExport} class="input-base w-auto py-1.5 text-xs">
            <option value="mikro_tik">MikroTik Address-List</option>
            <option value="plain_list">Plain CIDR / Range List</option>
            <option value="sing_box">Sing-box Rule-Set JSON</option>
            <option value="nginx_allow">Nginx allow</option>
            <option value="nginx_deny">Nginx deny</option>
            <option value="iptables">iptables / ip6tables</option>
            <option value="nftables">nftables set</option>
            <option value="csv">CSV</option>
            <option value="json">JSON</option>
          </select>

          {#if exportKind === "mikro_tik" || exportKind === "nftables"}
            <input
              type="text"
              bind:value={listName}
              oninput={refreshExport}
              dir="ltr"
              class="input-base w-36 py-1.5 font-mono text-xs"
              placeholder="list_name"
            />
          {/if}

          <button type="button" onclick={copyOutput} class="btn-secondary py-1.5 text-xs">
            <Copy class="h-3.5 w-3.5" />
            {t(lang, "copyRules")}
          </button>
          <button type="button" onclick={saveOutput} class="btn-primary py-1.5 text-xs">
            <Download class="h-3.5 w-3.5" />
            {t(lang, "saveFile")}
          </button>
        </div>
      </div>

      <pre
        dir="ltr"
        class="max-h-96 overflow-auto rounded-xl border border-slate-200 bg-slate-950 p-4 font-mono text-xs text-slate-200 dark:border-slate-800"
      >{exportedText}</pre>
    </div>
  {/if}
</div>