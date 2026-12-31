<script lang="ts">
  import {
    Search,
    Zap,
    Server,
    MapPin,
    ExternalLink,
    Clock,
    AlertCircle,
    History,
    Trash2,
    X,
    RefreshCw,
    ClipboardPaste,
    ChevronDown,
    ChevronUp,
    LocateFixed,
    ShieldCheck,
  } from "@lucide/svelte";
  import { api, formatLatency, openExternalUrl, readClipboardText } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type { GeoRecord, LookupHistoryItem, ProviderMeta } from "../lib/types";
  import ConfirmModal from "./ConfirmModal.svelte";
  import CountryFlag from "./CountryFlag.svelte";

  let {
    lang,
    providers,
    defaultEnabledIds,
    historyLimit,
    hasProxy,
    notify,
  }: {
    lang: Lang;
    providers: ProviderMeta[];
    defaultEnabledIds: string[];
    historyLimit: number;
    hasProxy: boolean;
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  const SELECTED_STORAGE_KEY = "geoforge:lookup:selected_ids";
  const HISTORY_STORAGE_KEY = "geoforge:lookup:history";

  function loadStoredIds(): string[] {
    try {
      const raw = localStorage.getItem(SELECTED_STORAGE_KEY);
      const parsed = raw ? JSON.parse(raw) : [];
      return Array.isArray(parsed) ? parsed.filter((x) => typeof x === "string") : [];
    } catch {
      return [];
    }
  }

  function loadHistory(): LookupHistoryItem[] {
    try {
      const raw = localStorage.getItem(HISTORY_STORAGE_KEY);
      const parsed = raw ? JSON.parse(raw) : [];
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }

  let query = $state("8.8.8.8");
  let selectedIds = $state<string[]>(loadStoredIds());
  let history = $state<LookupHistoryItem[]>(loadHistory());
  let confirmClearOpen = $state(false);
  let loading = $state(false);
  let results = $state<GeoRecord[]>([]);
  let fromCache = $state(false);
  let showAllSources = $state(false);
  let detectingMode = $state<"direct" | "proxy" | null>(null);

  const samples = ["8.8.8.8", "1.1.1.1", "2001:4860:4860::8888", "github.com"];

  // Drop stale IDs if a database or API was deleted
  let activeSelectedIds = $derived(
    selectedIds.filter((id) => providers.some((p) => p.id === id))
  );

  let activeProviders = $derived(
    activeSelectedIds.length > 0
      ? providers.filter((p) => activeSelectedIds.includes(p.id))
      : providers.filter((p) => defaultEnabledIds.includes(p.id))
  );

  let visibleProviders = $derived(
    showAllSources || activeProviders.length === 0 ? providers : activeProviders
  );

  async function pasteToSearch() {
    const res = await readClipboardText();
    const clip = res.text.trim();
    if (!clip) {
      notify(res.error ? `${t(lang, "clipboardEmpty")}: ${res.error}` : t(lang, "clipboardEmpty"), true);
      return;
    }
    query = clip;
  }

  async function detectAndLookupMyIp(viaProxy: boolean) {
    detectingMode = viaProxy ? "proxy" : "direct";
    try {
      const detected = await api.detectMyIp(viaProxy);
      query = detected.ip;
      notify(`${detected.ip} (${detected.method})`);
      await runLookup();
    } catch (err) {
      notify(String(err), true);
    } finally {
      detectingMode = null;
    }
  }

  function saveSelectedIds(ids: string[]) {
    selectedIds = ids;
    try {
      localStorage.setItem(SELECTED_STORAGE_KEY, JSON.stringify(ids));
    } catch {}
  }

  function saveHistory(items: LookupHistoryItem[]) {
    history = items;
    try {
      localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(items));
      return;
    } catch {}

    // Fallback on storage quota pressure: strip cached records from older items first
    const compact = items.map((item, idx) =>
      idx < 50 ? item : { ...item, records: undefined }
    );
    try {
      localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(compact));
      return;
    } catch {}

    let slim = items.map((item) => ({ ...item, records: undefined }));
    while (slim.length > 0) {
      try {
        localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(slim));
        return;
      } catch {
        slim = slim.slice(0, Math.floor(slim.length * 0.75));
      }
    }
  }

  function toggleSource(id: string) {
    const next = activeSelectedIds.includes(id)
      ? activeSelectedIds.filter((x) => x !== id)
      : [...activeSelectedIds, id];
    saveSelectedIds(next);
  }

  function providerName(id: string): string {
    return providers.find((p) => p.id === id)?.name ?? id;
  }

  function recordHistory(q: string, recs: GeoRecord[]) {
    const maxItems = Math.max(10, Math.min(2000, historyLimit || 100));
    const best = recs.find((r) => r.success) ?? recs[0];
    const latencies = recs
      .map((r) => r.latency_us)
      .filter((v): v is number => typeof v === "number");
    const entry: LookupHistoryItem = {
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      query: q,
      ip: best?.ip ?? null,
      country_code: best?.country_code ?? null,
      country: best?.country ?? null,
      city: best?.city ?? null,
      asn: best?.asn ?? null,
      isp: best?.isp ?? null,
      sources_count: recs.length,
      success_count: recs.filter((r) => r.success).length,
      fastest_us: latencies.length > 0 ? Math.min(...latencies) : null,
      timestamp: Date.now(),
      records: recs,
    };
    const filtered = history.filter((h) => h.query.toLowerCase() !== q.toLowerCase());
    saveHistory([entry, ...filtered].slice(0, maxItems));
  }

  function openCachedHistory(item: LookupHistoryItem) {
    query = item.query;
    if (item.records && item.records.length > 0) {
      results = structuredClone($state.snapshot(item.records));
      fromCache = true;
    } else {
      runLookup();
    }
  }

  function removeHistoryItem(id: string) {
    saveHistory(history.filter((h) => h.id !== id));
  }

  function confirmClearHistory() {
    confirmClearOpen = false;
    saveHistory([]);
  }

  function formatTime(ts: number): string {
    return new Date(ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  }

  async function runLookup(e?: Event) {
    e?.preventDefault();
    const target = query.trim();
    if (!target) return;
    loading = true;
    fromCache = false;
    try {
      results = await api.lookupMulti(target, activeSelectedIds);
      if (results.length > 0) {
        recordHistory(target, results);
      }
    } catch (err) {
      notify(String(err), true);
    } finally {
      loading = false;
    }
  }
</script>

<div class="space-y-5">
  <form onsubmit={runLookup} class="glass-card p-5 space-y-4">
    <div class="flex flex-col gap-3 sm:flex-row">
      <div class="relative flex-1" dir="ltr">
        <Search class="pointer-events-none absolute top-1/2 start-3.5 h-4 w-4 -translate-y-1/2 text-slate-400" />
        <input
          type="text"
          bind:value={query}
          placeholder={t(lang, "lookupPlaceholder")}
          dir={lang === "fa" && !query ? "rtl" : "ltr"}
          class="input-base ps-10 {query ? 'pe-18' : 'pe-10'} font-mono"
        />
        <div class="absolute top-1/2 end-2 flex -translate-y-1/2 items-center gap-0.5">
          {#if query}
            <button
              type="button"
              onclick={() => (query = "")}
              title={t(lang, "clearBtn")}
              aria-label={t(lang, "clearBtn")}
              class="rounded-lg p-1.5 text-slate-400 transition hover:bg-rose-500/15 hover:text-rose-500"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          {/if}
          <button
            type="button"
            onclick={pasteToSearch}
            title={t(lang, "pasteBtn")}
            aria-label={t(lang, "pasteBtn")}
            class="rounded-lg p-1.5 text-slate-400 transition hover:bg-slate-500/15 hover:text-sky-500"
          >
            <ClipboardPaste class="h-4 w-4" />
          </button>
        </div>
      </div>
      <button type="submit" disabled={loading} class="btn-primary sm:px-6">
        <Zap class="h-4 w-4" />
        {loading ? "..." : t(lang, "lookupBtn")}
      </button>
    </div>

    <div class="flex flex-wrap items-center gap-2 text-xs">
      <button
        type="button"
        disabled={detectingMode !== null}
        onclick={() => detectAndLookupMyIp(false)}
        class="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/40 bg-sky-500/15 px-2.5 py-1 font-medium text-sky-600 transition hover:bg-sky-500/25 disabled:opacity-50 dark:text-sky-300"
      >
        <LocateFixed class="h-3.5 w-3.5 {detectingMode === 'direct' ? 'animate-spin' : ''}" />
        {detectingMode === "direct" ? "..." : t(lang, "myIpBtn")}
      </button>
      {#if hasProxy}
        <button
          type="button"
          disabled={detectingMode !== null}
          onclick={() => detectAndLookupMyIp(true)}
          class="inline-flex items-center gap-1.5 rounded-lg border border-violet-500/40 bg-violet-500/15 px-2.5 py-1 font-medium text-violet-600 transition hover:bg-violet-500/25 disabled:opacity-50 dark:text-violet-300"
        >
          <ShieldCheck class="h-3.5 w-3.5 {detectingMode === 'proxy' ? 'animate-spin' : ''}" />
          {detectingMode === "proxy" ? "..." : t(lang, "proxyIpBtn")}
        </button>
      {/if}
      {#each samples as s}
        <button
          type="button"
          onclick={() => {
            query = s;
            runLookup();
          }}
          class="rounded-lg border border-slate-200 bg-slate-100 px-2.5 py-1 font-mono text-slate-600 transition hover:border-sky-400 hover:text-sky-600 dark:border-slate-800 dark:bg-slate-800/70 dark:text-slate-300"
        >
          {s}
        </button>
      {/each}
    </div>

    <div class="border-t border-slate-200/70 pt-3 dark:border-slate-800/80">
      <div class="mb-2 flex flex-wrap items-center justify-between gap-2 text-xs font-medium text-slate-500 dark:text-slate-400">
        <span>{t(lang, "sourcesLabel")}</span>
        <div class="flex items-center gap-3">
          {#if activeSelectedIds.length > 0}
            <button
              type="button"
              onclick={() => saveSelectedIds([])}
              class="text-[11px] font-medium text-sky-500 hover:underline"
            >
              {t(lang, "resetSelection")}
            </button>
          {/if}
          {#if providers.length > activeProviders.length}
            <button
              type="button"
              onclick={() => (showAllSources = !showAllSources)}
              class="inline-flex items-center gap-1 rounded-lg border border-slate-300/70 px-2 py-0.5 text-[11px] font-medium text-slate-600 transition hover:border-sky-500/50 hover:text-sky-500 dark:border-slate-700 dark:text-slate-300"
            >
              {#if showAllSources}
                <span>{t(lang, "hideAllSources")}</span>
                <ChevronUp class="h-3.5 w-3.5" />
              {:else}
                <span>{t(lang, "showAllSources")} ({providers.length})</span>
                <ChevronDown class="h-3.5 w-3.5" />
              {/if}
            </button>
          {/if}
        </div>
      </div>
      {#if providers.length === 0}
        <p class="text-xs text-amber-600 dark:text-amber-400">{t(lang, "noSourcesHint")}</p>
      {:else}
        <div class="flex flex-wrap gap-2">
          {#each visibleProviders as p (p.id)}
            {@const pinned = activeSelectedIds.includes(p.id)}
            {@const autoActive = activeSelectedIds.length === 0 && defaultEnabledIds.includes(p.id)}
            <button
              type="button"
              onclick={() => toggleSource(p.id)}
              class="inline-flex items-center gap-1.5 rounded-xl border px-3 py-1.5 text-xs font-medium transition {pinned
                ? 'border-sky-500 bg-sky-500/15 text-sky-600 dark:text-sky-300'
                : autoActive
                  ? 'border-emerald-500/50 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300'
                  : 'border-slate-200 bg-slate-50 text-slate-600 hover:border-slate-300 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400'}"
            >
              <span class="h-1.5 w-1.5 rounded-full {p.kind === 'http_api' ? 'bg-violet-400' : 'bg-emerald-400'}"></span>
              {p.name}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </form>

  {#if results.length > 0}
    <div class="grid gap-4 {results.length > 1 ? 'lg:grid-cols-2' : ''}">
      {#each results as r}
        <div class="glass-card min-w-0 p-5 space-y-4">
          <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200/70 pb-3 dark:border-slate-800/80">
            <div class="flex items-center gap-3">
              <CountryFlag code={r.country_code} size="lg" />
              <div>
                <div class="font-semibold text-slate-900 dark:text-white">
                  {providerName(r.source_id)}
                </div>
                <div class="font-mono text-xs text-slate-500 dark:text-slate-400" dir="ltr">
                  {r.ip || r.query} {r.type ? `• ${r.type}` : ""}
                </div>
              </div>
            </div>
            <div class="flex items-center gap-2">
              {#if r.is_datacenter !== null && r.is_datacenter !== undefined}
                <span
                  class="inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-medium {r.is_datacenter
                    ? 'bg-amber-500/15 text-amber-600 dark:text-amber-300'
                    : 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-300'}"
                >
                  <Server class="h-3 w-3" />
                  {r.is_datacenter ? t(lang, "datacenter") : t(lang, "residential")}
                </span>
              {/if}
              {#if fromCache}
                <span class="rounded-full bg-sky-500/15 px-2 py-0.5 text-[11px] font-medium text-sky-500">
                  {t(lang, "cachedBadge")}
                </span>
              {/if}
              <span class="inline-flex items-center gap-1 rounded-full bg-slate-100 px-2.5 py-0.5 font-mono text-xs text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                <Clock class="h-3 w-3" />
                {formatLatency(r.latency_us)}
              </span>
            </div>
          </div>

          {#if !r.success}
            <div class="flex items-start gap-2 rounded-xl bg-rose-500/10 p-3 text-xs leading-relaxed text-rose-600 dark:text-rose-400">
              <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
              <span class="min-w-0 flex-1 break-words [overflow-wrap:anywhere]" dir="ltr">
                {r.message || "Lookup failed"}
              </span>
            </div>
          {:else}
            <div class="grid grid-cols-2 gap-3 text-sm sm:grid-cols-3">
              <div>
                <div class="text-xs text-slate-500">Country</div>
                <div class="font-medium">{r.country || "—"} {r.country_code ? `(${r.country_code})` : ""}</div>
              </div>
              <div>
                <div class="text-xs text-slate-500">Region / City</div>
                <div class="font-medium">{[r.region, r.city].filter(Boolean).join(" / ") || "—"}</div>
              </div>
              <div>
                <div class="text-xs text-slate-500">Timezone</div>
                <div class="font-mono text-xs font-medium">{r.timezone || "—"}</div>
              </div>
              <div>
                <div class="text-xs text-slate-500">ASN</div>
                <div class="font-mono text-xs font-medium">{r.asn || "—"}</div>
              </div>
              <div class="col-span-2">
                <div class="text-xs text-slate-500">ISP / Organization</div>
                <div class="font-medium">{r.isp || "—"}</div>
              </div>
            </div>

            {#if r.latitude != null && r.longitude != null}
              <div class="flex items-center justify-between rounded-xl bg-slate-100/80 px-3.5 py-2 text-xs dark:bg-slate-950/60">
                <span class="inline-flex items-center gap-1.5 font-mono text-slate-600 dark:text-slate-300" dir="ltr">
                  <MapPin class="h-3.5 w-3.5 text-sky-500" />
                  {r.latitude.toFixed(4)}, {r.longitude.toFixed(4)}
                </span>
                <button
                  type="button"
                  onclick={() =>
                    openExternalUrl(
                      `https://www.openstreetmap.org/?mlat=${r.latitude}&mlon=${r.longitude}#map=10/${r.latitude}/${r.longitude}`
                    )}
                  class="inline-flex items-center gap-1 font-medium text-sky-600 hover:underline dark:text-sky-400"
                >
                  OpenStreetMap <ExternalLink class="h-3 w-3" />
                </button>
              </div>
            {/if}
          {/if}
        </div>
      {/each}
    </div>

    {#if results.length > 1}
      <div class="glass-card overflow-x-auto p-5">
        <h3 class="mb-3 text-sm font-semibold">{t(lang, "compareTitle")}</h3>
        <table class="w-full text-start text-xs">
          <thead>
            <tr class="border-b border-slate-200 text-slate-500 dark:border-slate-800">
              <th class="py-2 pe-4 text-start">Source</th>
              <th class="py-2 pe-4 text-start">Country</th>
              <th class="py-2 pe-4 text-start">Region / City</th>
              <th class="py-2 pe-4 text-start">ASN</th>
              <th class="py-2 pe-4 text-start">ISP</th>
              <th class="py-2 text-start">Latency</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-slate-200/60 dark:divide-slate-800/60">
            {#each results as r}
              <tr>
                <td class="py-2 pe-4 font-medium">{providerName(r.source_id)}</td>
                <td class="py-2 pe-4">
                  <span class="inline-flex items-center gap-1.5">
                    <CountryFlag code={r.country_code} size="sm" />
                    <span>{r.country_code || "—"}</span>
                  </span>
                </td>
                <td class="py-2 pe-4">{[r.region, r.city].filter(Boolean).join(", ") || "—"}</td>
                <td class="py-2 pe-4 font-mono">{r.asn || "—"}</td>
                <td class="py-2 pe-4">{r.isp || "—"}</td>
                <td class="py-2 font-mono">{formatLatency(r.latency_us)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}

  {#if history.length > 0}
    <section class="glass-card p-5 space-y-3">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2 text-sm font-semibold">
          <History class="h-4 w-4 text-sky-500" />
          <span>{t(lang, "historyTitle")}</span>
          <span class="rounded-full bg-slate-500/15 px-2 py-0.5 font-mono text-[11px] text-slate-400">
            {history.length}
          </span>
        </div>
        <button
          type="button"
          onclick={() => (confirmClearOpen = true)}
          class="btn-danger py-1 text-[11px]"
        >
          <Trash2 class="h-3 w-3" />
          {t(lang, "clearHistory")}
        </button>
      </div>

      <div class="max-h-64 space-y-1.5 overflow-y-auto">
        {#each history as item (item.id)}
          <div class="flex items-center justify-between gap-2 rounded-xl border border-slate-200/70 px-3 py-2 text-xs transition hover:border-sky-500/40 dark:border-slate-800/80">
            <button
              type="button"
              onclick={() => openCachedHistory(item)}
              class="flex min-w-0 flex-1 items-center gap-2.5 text-start"
            >
              <CountryFlag code={item.country_code} size="sm" />
              <span class="truncate font-mono font-medium" dir="ltr">{item.query}</span>
              <span class="hidden truncate text-slate-500 sm:inline">
                {[item.country, item.city, item.asn].filter(Boolean).join(" • ") || "—"}
              </span>
            </button>

            <div class="flex shrink-0 items-center gap-2.5 text-[11px] text-slate-500">
              <span class="font-mono {item.success_count > 0 ? 'text-emerald-500' : 'text-rose-500'}">
                {item.success_count}/{item.sources_count}
              </span>
              {#if item.fastest_us != null}
                <span class="hidden font-mono sm:inline">{formatLatency(item.fastest_us)}</span>
              {/if}
              <span class="font-mono">{formatTime(item.timestamp)}</span>
              <button
                type="button"
                aria-label="Re-run live lookup"
                title="Re-run live lookup"
                onclick={() => {
                  query = item.query;
                  runLookup();
                }}
                class="rounded-md p-1 text-slate-400 transition hover:bg-sky-500/15 hover:text-sky-500"
              >
                <RefreshCw class="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                aria-label="Remove entry"
                onclick={() => removeHistoryItem(item.id)}
                class="rounded-md p-1 text-slate-400 transition hover:bg-rose-500/15 hover:text-rose-500"
              >
                <X class="h-3.5 w-3.5" />
              </button>
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <ConfirmModal
    open={confirmClearOpen}
    title={t(lang, "clearHistory")}
    message={t(lang, "confirmClearHistory")}
    confirmLabel={t(lang, "clearHistory")}
    cancelLabel={t(lang, "cancelBtn")}
    onConfirm={confirmClearHistory}
    onCancel={() => (confirmClearOpen = false)}
  />
</div>