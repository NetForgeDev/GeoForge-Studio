<script lang="ts">
  import {
    FolderOpen,
    FilePlus,
    RefreshCw,
    Download,
    Trash2,
    CheckCircle2,
    SlidersHorizontal,
  } from "@lucide/svelte";
  import { api, formatBytes, pickLocalPath } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type {
    DbCatalogEntry,
    DownloadProgress,
    GeoForgeModuleSelection,
    OfflineDbConfig,
    ProviderMeta,
    UpdateCheckResult,
  } from "../lib/types";

  let {
    lang,
    offlineDbs,
    providers,
    catalog,
    loadErrors,
    progressMap,
    onReload,
    notify,
  }: {
    lang: Lang;
    offlineDbs: OfflineDbConfig[];
    providers: ProviderMeta[];
    catalog: DbCatalogEntry[];
    loadErrors: Record<string, string>;
    progressMap: Record<string, DownloadProgress>;
    onReload: () => Promise<void>;
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  let updateChecks = $state<Record<string, UpdateCheckResult>>({});
  let busyIds = $state<Record<string, boolean>>({});
  let tokenInputs = $state<Record<string, string>>({});
  let showModulesFor = $state<string | null>(null);
  let modules = $state<GeoForgeModuleSelection>({
    ipv4: true,
    ipv6: true,
    country: true,
    asn: true,
    state: true,
    city: false,
    reverse_indexes: true,
  });

  function metaFor(id: string): ProviderMeta | undefined {
    return providers.find((p) => p.id === id);
  }

  async function addLocal(isDir: boolean) {
    const path = await pickLocalPath(isDir);
    if (!path) return;
    const baseName = path.split(/[\\/]/).filter(Boolean).pop() || "Custom DB";
    try {
      await api.addOfflineDb(baseName, path);
      await onReload();
      notify(`Loaded ${baseName}`);
    } catch (err) {
      notify(String(err), true);
    }
  }

  async function toggleDb(db: OfflineDbConfig) {
    await api.toggleOfflineDb(db.id, !db.enabled);
    await onReload();
  }

  async function removeDb(id: string) {
    await api.removeOfflineDb(id, false);
    await onReload();
    notify("Database removed from workspace");
  }

  async function checkUpdate(entry: DbCatalogEntry) {
    busyIds = { ...busyIds, [entry.id]: true };
    try {
      const res = await api.checkCatalogUpdate(entry.id);
      updateChecks = { ...updateChecks, [entry.id]: res };
    } catch (err) {
      notify(String(err), true);
    } finally {
      busyIds = { ...busyIds, [entry.id]: false };
    }
  }

  async function downloadDb(entry: DbCatalogEntry) {
    busyIds = { ...busyIds, [entry.id]: true };
    try {
      await api.downloadCatalogDb(
        entry.id,
        tokenInputs[entry.id] || null,
        entry.supports_modular_select ? modules : null
      );
      if (updateChecks[entry.id]) {
        updateChecks = {
          ...updateChecks,
          [entry.id]: { ...updateChecks[entry.id], update_available: false },
        };
      }
      await onReload();
      notify(`${entry.name} installed & loaded`);
    } catch (err) {
      notify(String(err), true);
    } finally {
      busyIds = { ...busyIds, [entry.id]: false };
    }
  }
</script>

<div class="space-y-6">
  <section class="glass-card p-5 space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <h2 class="text-base font-semibold">{t(lang, "installedDbs")}</h2>
      <div class="flex flex-wrap gap-2">
        <button type="button" onclick={() => addLocal(true)} class="btn-secondary text-xs">
          <FolderOpen class="h-4 w-4 text-sky-500" />
          {t(lang, "addFolderBtn")}
        </button>
        <button type="button" onclick={() => addLocal(false)} class="btn-secondary text-xs">
          <FilePlus class="h-4 w-4 text-emerald-500" />
          {t(lang, "addFileBtn")}
        </button>
      </div>
    </div>

    {#if offlineDbs.length === 0}
      <p class="text-xs text-slate-500">No offline databases registered yet. Download one below or add a local folder/file.</p>
    {:else}
      <div class="grid gap-3 md:grid-cols-2">
        {#each offlineDbs as db}
          {@const meta = metaFor(db.id)}
          {@const err = loadErrors[db.id]}
          <div class="rounded-xl border border-slate-200 p-4 dark:border-slate-800 space-y-2.5">
            <div class="flex items-start justify-between gap-2">
              <div>
                <div class="font-medium">{db.name}</div>
                <div class="font-mono text-[11px] text-slate-500 break-all" dir="ltr">{db.path}</div>
              </div>
              <div class="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={db.enabled}
                  onchange={() => toggleDb(db)}
                  class="h-4 w-4 accent-sky-600"
                />
                <button type="button" onclick={() => removeDb(db.id)} class="btn-danger px-2 py-1">
                  <Trash2 class="h-3.5 w-3.5" />
                </button>
              </div>
            </div>

            {#if err}
              <div class="text-xs text-rose-500">{err}</div>
            {:else if meta}
              <div class="flex flex-wrap gap-1.5 text-[11px]">
                <span class="rounded-md bg-sky-500/15 px-2 py-0.5 font-mono text-sky-600 dark:text-sky-300">
                  {meta.kind}
                </span>
                {#if db.version || meta.version}
                  <span class="rounded-md bg-slate-100 px-2 py-0.5 font-mono dark:bg-slate-800">
                    {db.version || meta.version}
                  </span>
                {/if}
                {#if meta.capabilities.ipv4}<span class="rounded-md bg-emerald-500/10 px-2 py-0.5 text-emerald-600 dark:text-emerald-400">IPv4</span>{/if}
                {#if meta.capabilities.ipv6}<span class="rounded-md bg-emerald-500/10 px-2 py-0.5 text-emerald-600 dark:text-emerald-400">IPv6</span>{/if}
                {#if meta.capabilities.asn}<span class="rounded-md bg-violet-500/10 px-2 py-0.5 text-violet-600 dark:text-violet-400">ASN</span>{/if}
                {#if meta.capabilities.city}<span class="rounded-md bg-amber-500/10 px-2 py-0.5 text-amber-600 dark:text-amber-400">City</span>{/if}
                {#if meta.capabilities.reverse}<span class="rounded-md bg-sky-500/10 px-2 py-0.5 text-sky-600 dark:text-sky-300">Reverse</span>{/if}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="glass-card p-5 space-y-4">
    <h2 class="text-base font-semibold">{t(lang, "dbHubTitle")}</h2>

    <div class="grid gap-4 lg:grid-cols-2">
      {#each catalog as entry}
        {@const check = updateChecks[entry.id]}
        {@const prog = progressMap[entry.id]}
        {@const busy = !!busyIds[entry.id]}
        {@const isInstalled = offlineDbs.some((d) => d.id === entry.id)}
        <div class="rounded-xl border border-slate-200 p-4 dark:border-slate-800 space-y-3">
          <div class="flex items-start justify-between gap-2">
            <div>
              <div class="flex items-center gap-2 font-semibold text-sm">
                {entry.name}
                {#if isInstalled}
                  <CheckCircle2 class="h-4 w-4 text-emerald-500" />
                {/if}
              </div>
              <p class="mt-1 text-xs text-slate-500 dark:text-slate-400">{entry.description}</p>
            </div>
          </div>

          {#if entry.requires_token}
            <input
              type="password"
              bind:value={tokenInputs[entry.id]}
              placeholder={entry.token_hint || "Download token"}
              class="input-base py-1.5 text-xs"
            />
          {/if}

          {#if entry.supports_modular_select && showModulesFor === entry.id}
            <div class="grid grid-cols-2 gap-2 rounded-xl bg-slate-100 p-3 text-xs sm:grid-cols-4 dark:bg-slate-950/70">
              <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={modules.ipv4} class="accent-sky-600" /> IPv4</label>
              <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={modules.ipv6} class="accent-sky-600" /> IPv6</label>
              <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={modules.country} class="accent-sky-600" /> Country</label>
              <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={modules.asn} class="accent-sky-600" /> ASN/ISP</label>
              <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={modules.state} class="accent-sky-600" /> State/TZ</label>
              <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={modules.city} class="accent-sky-600" /> City (~130MB)</label>
              <label class="col-span-2 flex items-center gap-1.5"><input type="checkbox" bind:checked={modules.reverse_indexes} class="accent-sky-600" /> Reverse CSR (*.idx.bin)</label>
            </div>
          {/if}

          {#if check}
            <div class="rounded-lg bg-sky-500/10 px-3 py-2 text-xs text-sky-700 dark:text-sky-300">
              Latest: <strong>{check.remote_version}</strong> ({formatBytes(check.asset_size_bytes)}) •
              {check.update_available ? "Update available" : "Up to date"}
            </div>
          {/if}

          {#if prog && prog.phase !== "completed"}
            <div class="space-y-1">
              <div class="flex justify-between text-[11px] text-slate-500">
                <span class="capitalize">{prog.phase}...</span>
                <span class="font-mono">
                  {formatBytes(prog.downloaded_bytes)}{prog.total_bytes ? ` / ${formatBytes(prog.total_bytes)}` : ""}
                </span>
              </div>
              <div class="h-1.5 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-slate-800">
                <div
                  class="h-full bg-sky-500 transition-all"
                  style={`width: ${prog.percent ?? 15}%`}
                ></div>
              </div>
            </div>
          {/if}

          <div class="flex flex-wrap gap-2">
            {#if entry.source.type === "git_hub_release"}
              <button type="button" disabled={busy} onclick={() => checkUpdate(entry)} class="btn-secondary py-1.5 text-xs">
                <RefreshCw class="h-3.5 w-3.5" />
                {t(lang, "checkUpdate")}
              </button>
            {/if}
            {#if entry.supports_modular_select}
              <button
                type="button"
                onclick={() => (showModulesFor = showModulesFor === entry.id ? null : entry.id)}
                class="btn-secondary py-1.5 text-xs"
              >
                <SlidersHorizontal class="h-3.5 w-3.5" />
                {t(lang, "modularOpts")}
              </button>
            {/if}
            <button type="button" disabled={busy} onclick={() => downloadDb(entry)} class="btn-primary py-1.5 text-xs">
              <Download class="h-3.5 w-3.5" />
              {busy ? "..." : t(lang, "downloadInstall")}
            </button>
          </div>
        </div>
      {/each}
    </div>
  </section>
</div>