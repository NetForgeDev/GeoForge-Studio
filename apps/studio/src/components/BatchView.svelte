<script lang="ts">
  import { Play, Download, Sparkles } from "@lucide/svelte";
  import { api, formatLatency, saveTextWithDialog } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type { GeoRecord, ProviderMeta } from "../lib/types";
  import CountryFlag from "./CountryFlag.svelte";

  let {
    lang,
    providers,
    notify,
  }: {
    lang: Lang;
    providers: ProviderMeta[];
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  let inputText = $state("8.8.8.8\n1.1.1.1\n2001:4860:4860::8888\ngithub.com");
  let selectedSource = $state("");
  let running = $state(false);
  let records = $state<GeoRecord[]>([]);

  $effect(() => {
    if (!selectedSource && providers.length > 0) {
      selectedSource = providers[0].id;
    }
  });

  function extractFromLogs() {
    const matches = inputText.match(
      /(?:\b(?:\d{1,3}\.){3}\d{1,3}\b|(?:[0-9a-fA-F]{0,4}:){2,7}[0-9a-fA-F]{0,4}|\b(?:[a-zA-Z0-9-]+\.)+[a-zA-Z]{2,}\b)/g
    );
    if (!matches || matches.length === 0) {
      notify("No IPs or domains detected", true);
      return;
    }
    const unique = Array.from(new Set(matches));
    inputText = unique.join("\n");
    notify(`Extracted ${unique.length} unique targets`);
  }

  async function runBatch() {
    if (!selectedSource) {
      notify(t(lang, "noSourcesHint"), true);
      return;
    }
    const lines = inputText
      .split(/[\r\n,;\s]+/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (lines.length === 0) return;

    running = true;
    try {
      records = await api.lookupBatch(lines, selectedSource);
    } catch (err) {
      notify(String(err), true);
    } finally {
      running = false;
    }
  }

  async function doExportCsv() {
    const csv = await api.exportRecordsCsv(records);
    if (await saveTextWithDialog("geoforge-batch.csv", csv)) {
      notify(t(lang, "savedOk"));
    }
  }

  async function doExportJson() {
    if (await saveTextWithDialog("geoforge-batch.json", JSON.stringify(records, null, 2))) {
      notify(t(lang, "savedOk"));
    }
  }
</script>

<div class="space-y-5">
  <div class="glass-card p-5 space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <h2 class="text-base font-semibold">{t(lang, "batchTitle")}</h2>
      <div class="flex flex-wrap items-center gap-2">
        <select bind:value={selectedSource} class="input-base w-auto py-1.5 text-xs">
          {#each providers as p}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>
        <button type="button" onclick={extractFromLogs} class="btn-secondary py-1.5 text-xs">
          <Sparkles class="h-3.5 w-3.5" />
          {t(lang, "extractBtn")}
        </button>
        <button type="button" onclick={runBatch} disabled={running} class="btn-primary py-1.5 text-xs">
          <Play class="h-3.5 w-3.5" />
          {running ? "..." : t(lang, "runBatchBtn")}
        </button>
      </div>
    </div>

    <textarea
      bind:value={inputText}
      rows="6"
      dir="ltr"
      placeholder={t(lang, "batchPlaceholder")}
      class="input-base font-mono text-xs"
    ></textarea>
  </div>

  {#if records.length > 0}
    <div class="glass-card p-5 space-y-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="text-xs text-slate-500">
          Total: <strong>{records.length}</strong> • Success:
          <strong class="text-emerald-500">{records.filter((r) => r.success).length}</strong>
        </div>
        <div class="flex gap-2">
          <button type="button" onclick={doExportCsv} class="btn-secondary py-1.5 text-xs">
            <Download class="h-3.5 w-3.5" />
            {t(lang, "exportCsv")}
          </button>
          <button type="button" onclick={doExportJson} class="btn-secondary py-1.5 text-xs">
            <Download class="h-3.5 w-3.5" />
            {t(lang, "exportJson")}
          </button>
        </div>
      </div>

      <div class="max-h-[420px] overflow-auto">
        <table class="w-full text-start text-xs">
          <thead class="sticky top-0 bg-white dark:bg-slate-900">
            <tr class="border-b border-slate-200 text-slate-500 dark:border-slate-800">
              <th class="py-2 pe-3 text-start">Query</th>
              <th class="py-2 pe-3 text-start">IP</th>
              <th class="py-2 pe-3 text-start">Country</th>
              <th class="py-2 pe-3 text-start">City / Region</th>
              <th class="py-2 pe-3 text-start">ASN / ISP</th>
              <th class="py-2 text-start">Time</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-slate-200/60 dark:divide-slate-800/60">
            {#each records as r}
              <tr>
                <td class="py-2 pe-3 font-mono">{r.query}</td>
                <td class="py-2 pe-3 font-mono text-slate-500">{r.ip || "—"}</td>
                <td class="py-2 pe-3">
                  {#if r.success}
                    <span class="inline-flex items-center gap-1.5">
                      <CountryFlag code={r.country_code} size="sm" />
                      <span>{r.country_code || "—"} {r.country ? `(${r.country})` : ""}</span>
                    </span>
                  {:else}
                    <span class="text-rose-500">{r.message || "Error"}</span>
                  {/if}
                </td>
                <td class="py-2 pe-3">{[r.region, r.city].filter(Boolean).join(", ") || "—"}</td>
                <td class="py-2 pe-3">{[r.asn, r.isp].filter(Boolean).join(" ") || "—"}</td>
                <td class="py-2 font-mono">{formatLatency(r.latency_us)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </div>
  {/if}
</div>