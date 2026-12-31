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
    InstalledDbUpdate,
    OfflineDbConfig,
    ProviderMeta,
    UpdateCheckResult,
  } from "../lib/types";
  import ConfirmModal from "./ConfirmModal.svelte";

  let {
    lang,
    isMobile,
    offlineDbs,
    providers,
    catalog,
    loadErrors,
    progressMap,
    pendingDbUpdates,
    checkingAllDbs,
    onCheckAllDbUpdates,
    onClearDbUpdate,
    onReload,
    notify,
  }: {
    lang: Lang;
    isMobile: boolean;
    offlineDbs: OfflineDbConfig[];
    providers: ProviderMeta[];
    catalog: DbCatalogEntry[];
    loadErrors: Record<string, string>;
    progressMap: Record<string, DownloadProgress>;
    pendingDbUpdates: InstalledDbUpdate[];
    checkingAllDbs: boolean;
    onCheckAllDbUpdates: () => Promise<void>;
    onClearDbUpdate: (entryId: string) => void;
    onReload: () => Promise<void>;
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  const DEFAULT_MODULES: GeoForgeModuleSelection = {
    ipv4: true,
    ipv6: true,
    country: true,
    asn: true,
    state: true,
    city: false,
    reverse_indexes: true,
  };

  let updateChecks = $state<Record<string, UpdateCheckResult>>({});
  let busyIds = $state<Record<string, boolean>>({});
  let tokenInputs = $state<Record<string, string>>({});
  let showModulesFor = $state<string | null>(null);
  let modulesByEntry = $state<Record<string, GeoForgeModuleSelection>>({});
  let pendingDeleteDb = $state<OfflineDbConfig | null>(null);
  let deleteFilesToo = $state(false);

  function metaFor(id: string): ProviderMeta | undefined {
    return providers.find((p) => p.id === id);
  }

  function formatKind(kind: ProviderMeta["kind"]): string {
    switch (kind) {
      case "geo_forge_v3":
        return "GeoForge DB";
      case "max_mind_mmdb":
        return "MaxMind MMDB";
      case "ip2_location_bin":
        return "IP2Location BIN";
      case "csv":
        return "CSV / CIDR";
      default:
        return kind;
    }
  }

  function defaultModulesFor(entryId: string): GeoForgeModuleSelection {
    return {
      ...DEFAULT_MODULES,
      city: entryId === "geoforge-iran-v3",
    };
  }

  function installedModulesFor(entryId: string): GeoForgeModuleSelection | null {
    const db = offlineDbs.find((d) => d.id === entryId);
    if (!db) return null;
    if (db.modules) return { ...db.modules };
    const meta = metaFor(entryId);
    if (meta) {
      return {
        ipv4: meta.capabilities.ipv4,
        ipv6: meta.capabilities.ipv6,
        country: meta.capabilities.country,
        asn: meta.capabilities.asn,
        state: meta.capabilities.state,
        city: meta.capabilities.city,
        reverse_indexes: meta.capabilities.reverse,
      };
    }
    return null;
  }

  $effect(() => {
    let changed = false;
    const next = { ...modulesByEntry };
    for (const entry of catalog) {
      if (entry.supports_modular_select && !next[entry.id]) {
        next[entry.id] = installedModulesFor(entry.id) ?? defaultModulesFor(entry.id);
        changed = true;
      }
    }
    if (changed) {
      modulesByEntry = next;
    }
  });

  function getModules(entryId: string): GeoForgeModuleSelection {
    return modulesByEntry[entryId] ?? installedModulesFor(entryId) ?? defaultModulesFor(entryId);
  }

  function toggleModule(entryId: string, key: keyof GeoForgeModuleSelection, value: boolean) {
    const cur = getModules(entryId);
    modulesByEntry = {
      ...modulesByEntry,
      [entryId]: { ...cur, [key]: value },
    };
  }

  function isModuleSelectionValid(m: GeoForgeModuleSelection): boolean {
    return (m.ipv4 || m.ipv6) && (m.country || m.asn || m.state || m.city);
  }

  function hasPendingModuleDiff(entryId: string): boolean {
    const installed = installedModulesFor(entryId);
    if (!installed) return false;
    const cur = getModules(entryId);
    return (
      cur.ipv4 !== installed.ipv4 ||
      cur.ipv6 !== installed.ipv6 ||
      cur.country !== installed.country ||
      cur.asn !== installed.asn ||
      cur.state !== installed.state ||
      cur.city !== installed.city ||
      cur.reverse_indexes !== installed.reverse_indexes
    );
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

  function askRemoveDb(db: OfflineDbConfig) {
    pendingDeleteDb = db;
    deleteFilesToo = false;
  }

  async function confirmRemoveDb() {
    if (!pendingDeleteDb) return;
    const target = pendingDeleteDb;
    const wipe = deleteFilesToo;
    pendingDeleteDb = null;
    try {
      await api.removeOfflineDb(target.id, wipe);
      await onReload();
      notify(wipe ? "Database & files deleted" : "Database removed from workspace");
    } catch (err) {
      notify(String(err), true);
    }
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
    const selectedMods = entry.supports_modular_select ? $state.snapshot(getModules(entry.id)) : null;
    if (selectedMods && !isModuleSelectionValid(selectedMods)) {
      notify(t(lang, "modulesInvalidHint"), true);
      return;
    }
    busyIds = { ...busyIds, [entry.id]: true };
    try {
      await api.downloadCatalogDb(
        entry.id,
        tokenInputs[entry.id] || null,
        selectedMods
      );
      if (updateChecks[entry.id]) {
        updateChecks = {
          ...updateChecks,
          [entry.id]: { ...updateChecks[entry.id], update_available: false },
        };
      }
      onClearDbUpdate(entry.id);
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
        {#if offlineDbs.length > 0}
          <button
            type="button"
            disabled={checkingAllDbs}
            onclick={onCheckAllDbUpdates}
            class="btn-secondary text-xs"
          >
            <RefreshCw class="h-3.5 w-3.5 {checkingAllDbs ? 'animate-spin' : ''}" />
            {checkingAllDbs ? "..." : t(lang, "checkInstalledDbsBtn")}
          </button>
        {/if}
        {#if !isMobile}
          <button type="button" onclick={() => addLocal(true)} class="btn-secondary text-xs">
            <FolderOpen class="h-4 w-4 text-sky-500" />
            {t(lang, "addFolderBtn")}
          </button>
          <button type="button" onclick={() => addLocal(false)} class="btn-secondary text-xs">
            <FilePlus class="h-4 w-4 text-emerald-500" />
            {t(lang, "addFileBtnZip")}
          </button>
        {/if}
      </div>
    </div>
    {#if isMobile}
      <p class="rounded-xl border border-sky-500/25 bg-sky-500/10 px-3 py-2 text-xs text-sky-600 dark:text-sky-300">
        {t(lang, "androidDbHint")}
      </p>
    {/if}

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
                <button type="button" aria-label="Remove database" onclick={() => askRemoveDb(db)} class="btn-danger px-2 py-1">
                  <Trash2 class="h-3.5 w-3.5" />
                </button>
              </div>
            </div>

            {#if err}
              <div class="text-xs text-rose-500">{err}</div>
            {:else if meta}
              <div class="flex flex-wrap gap-1.5 text-[11px]">
                <span class="rounded-md bg-sky-500/15 px-2 py-0.5 font-mono text-sky-600 dark:text-sky-300">
                  {formatKind(meta.kind)}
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
        {@const bgUpdate = pendingDbUpdates.find((u) => u.entry_id === entry.id)}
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
            {@const m = getModules(entry.id)}
            <div class="space-y-2.5 rounded-xl bg-slate-100 p-3 text-xs dark:bg-slate-950/70">
              <div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
                <label class="flex cursor-pointer items-center gap-1.5">
                  <input type="checkbox" checked={m.ipv4} onchange={(e) => toggleModule(entry.id, "ipv4", e.currentTarget.checked)} class="accent-sky-600" />
                  IPv4
                </label>
                <label class="flex cursor-pointer items-center gap-1.5">
                  <input type="checkbox" checked={m.ipv6} onchange={(e) => toggleModule(entry.id, "ipv6", e.currentTarget.checked)} class="accent-sky-600" />
                  IPv6
                </label>
                <label class="flex cursor-pointer items-center gap-1.5">
                  <input type="checkbox" checked={m.country} onchange={(e) => toggleModule(entry.id, "country", e.currentTarget.checked)} class="accent-sky-600" />
                  Country
                </label>
                <label class="flex cursor-pointer items-center gap-1.5">
                  <input type="checkbox" checked={m.asn} onchange={(e) => toggleModule(entry.id, "asn", e.currentTarget.checked)} class="accent-sky-600" />
                  ASN/ISP
                </label>
                <label class="flex cursor-pointer items-center gap-1.5">
                  <input type="checkbox" checked={m.state} onchange={(e) => toggleModule(entry.id, "state", e.currentTarget.checked)} class="accent-sky-600" />
                  State/TZ
                </label>
                <label class="flex cursor-pointer items-center gap-1.5">
                  <input type="checkbox" checked={m.city} onchange={(e) => toggleModule(entry.id, "city", e.currentTarget.checked)} class="accent-sky-600" />
                  City
                </label>
                <label class="col-span-2 flex cursor-pointer items-center gap-1.5">
                  <input type="checkbox" checked={m.reverse_indexes} onchange={(e) => toggleModule(entry.id, "reverse_indexes", e.currentTarget.checked)} class="accent-sky-600" />
                  Reverse CSR (*.idx.bin)
                </label>
              </div>
              <p class="text-[11px] leading-relaxed text-slate-500 dark:text-slate-400">
                {t(lang, "modulesAppliedHint")}
              </p>
              {#if !isModuleSelectionValid(m)}
                <p class="text-[11px] font-medium text-rose-500">{t(lang, "modulesInvalidHint")}</p>
              {:else if hasPendingModuleDiff(entry.id)}
                <p class="text-[11px] font-medium text-amber-500">{t(lang, "modulesPendingHint")}</p>
              {/if}
            </div>
          {/if}

          {#if check}
            <div class="rounded-lg bg-sky-500/10 px-3 py-2 text-xs text-sky-700 dark:text-sky-300">
              Latest: <strong>{check.remote_version}</strong> ({formatBytes(check.asset_size_bytes)}) •
              {check.update_available ? "Update available" : "Up to date"}
            </div>
          {:else if bgUpdate}
            <div class="rounded-lg border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-xs text-amber-600 dark:text-amber-300">
              New release: <strong>{bgUpdate.remote_version}</strong> ({formatBytes(bgUpdate.asset_size_bytes)}) • Update available
            </div>
          {/if}

          {#if busy && prog && prog.phase !== "completed"}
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
            {#if isInstalled && entry.source.type === "git_hub_release"}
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
              {busy ? "..." : isInstalled ? t(lang, "updateInstall") : t(lang, "downloadInstall")}
            </button>
          </div>
        </div>
      {/each}
    </div>
  </section>
</div>

<ConfirmModal
  open={!!pendingDeleteDb}
  title={t(lang, "confirmDeleteDbTitle")}
  message={`${t(lang, "confirmDeleteDbMsg")} (${pendingDeleteDb?.name ?? ""})`}
  confirmLabel={t(lang, "deleteBtn")}
  cancelLabel={t(lang, "cancelBtn")}
  checkboxLabel={t(lang, "deleteFilesFromDisk")}
  bind:checkboxChecked={deleteFilesToo}
  onConfirm={confirmRemoveDb}
  onCancel={() => (pendingDeleteDb = null)}
/>