<script lang="ts">
  import { Search, Zap, Server, MapPin, ExternalLink, Clock, AlertCircle } from "@lucide/svelte";
  import { api, formatLatency } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type { GeoRecord, ProviderMeta } from "../lib/types";
  import CountryFlag from "./CountryFlag.svelte";

  let {
    lang,
    providers,
    defaultEnabledIds,
    notify,
  }: {
    lang: Lang;
    providers: ProviderMeta[];
    defaultEnabledIds: string[];
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  let query = $state("8.8.8.8");
  let selectedIds = $state<string[]>([]);
  let loading = $state(false);
  let results = $state<GeoRecord[]>([]);

  const samples = ["8.8.8.8", "1.1.1.1", "2001:4860:4860::8888", "github.com"];

  function toggleSource(id: string) {
    if (selectedIds.includes(id)) {
      selectedIds = selectedIds.filter((x) => x !== id);
    } else {
      selectedIds = [...selectedIds, id];
    }
  }

  function providerName(id: string): string {
    return providers.find((p) => p.id === id)?.name ?? id;
  }

  async function runLookup(e?: Event) {
    e?.preventDefault();
    if (!query.trim()) return;
    loading = true;
    try {
      results = await api.lookupMulti(query.trim(), selectedIds);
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
      <div class="relative flex-1">
        <Search class="pointer-events-none absolute top-1/2 start-3.5 h-4 w-4 -translate-y-1/2 text-slate-400" />
        <input
          type="text"
          bind:value={query}
          placeholder={t(lang, "lookupPlaceholder")}
          dir="ltr"
          class="input-base ps-10 font-mono"
        />
      </div>
      <button type="submit" disabled={loading} class="btn-primary sm:px-6">
        <Zap class="h-4 w-4" />
        {loading ? "..." : t(lang, "lookupBtn")}
      </button>
    </div>

    <div class="flex flex-wrap items-center gap-2 text-xs">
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
      <div class="mb-2 text-xs font-medium text-slate-500 dark:text-slate-400">
        {t(lang, "sourcesLabel")}
      </div>
      {#if providers.length === 0}
        <p class="text-xs text-amber-600 dark:text-amber-400">{t(lang, "noSourcesHint")}</p>
      {:else}
        <div class="flex flex-wrap gap-2">
          {#each providers as p}
            {@const pinned = selectedIds.includes(p.id)}
            {@const autoActive = selectedIds.length === 0 && defaultEnabledIds.includes(p.id)}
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
        <div class="glass-card p-5 space-y-4">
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
              <span class="inline-flex items-center gap-1 rounded-full bg-slate-100 px-2.5 py-0.5 font-mono text-xs text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                <Clock class="h-3 w-3" />
                {formatLatency(r.latency_us)}
              </span>
            </div>
          </div>

          {#if !r.success}
            <div class="flex items-center gap-2 rounded-xl bg-rose-500/10 p-3 text-sm text-rose-600 dark:text-rose-400">
              <AlertCircle class="h-4 w-4 shrink-0" />
              <span>{r.message || "Lookup failed"}</span>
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
                <a
                  href={`https://www.openstreetmap.org/?mlat=${r.latitude}&mlon=${r.longitude}#map=10/${r.latitude}/${r.longitude}`}
                  target="_blank"
                  rel="noreferrer"
                  class="inline-flex items-center gap-1 font-medium text-sky-600 hover:underline dark:text-sky-400"
                >
                  OpenStreetMap <ExternalLink class="h-3 w-3" />
                </a>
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
</div>