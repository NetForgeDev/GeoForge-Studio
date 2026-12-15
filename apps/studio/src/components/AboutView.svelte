<script lang="ts">
  import {
    RefreshCw,
    ExternalLink,
    CheckCircle2,
    ArrowUpCircle,
    Download,
    Cpu,
    ShieldCheck,
    HardDrive,
  } from "@lucide/svelte";
  import { formatBytes, openExternalUrl } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type { AppUpdateInfo, AppUpdateProgress } from "../lib/types";
  import BrandLogo from "./BrandLogo.svelte";

  let {
    lang,
    appVersion,
    os,
    isPortable,
    appUpdate,
    checkingUpdate,
    installingUpdate,
    updateProgress,
    onCheckUpdate,
    onInstallUpdate,
  }: {
    lang: Lang;
    appVersion: string;
    os: string;
    isPortable: boolean;
    appUpdate: AppUpdateInfo | null;
    checkingUpdate: boolean;
    installingUpdate: boolean;
    updateProgress: AppUpdateProgress | null;
    onCheckUpdate: () => Promise<void>;
    onInstallUpdate: () => Promise<void>;
  } = $props();

  let confirming = $state(false);

  async function confirmAndInstall() {
    confirming = false;
    await onInstallUpdate();
  }
</script>

<div class="w-full space-y-5">
  <section class="glass-card p-6">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div class="flex items-center gap-4">
        <BrandLogo size={56} />
        <div>
          <h2 class="text-lg font-bold tracking-tight">GeoForge Studio</h2>
          <p class="text-xs text-slate-500 dark:text-slate-400">
            Cross-Platform Zero-Copy GeoIP Studio • Created by <strong class="text-slate-700 dark:text-slate-200">NetForgeDev</strong>
          </p>
          <div class="mt-2 flex flex-wrap gap-2 text-[11px]">
            <span class="rounded-full bg-sky-500/15 px-2.5 py-0.5 font-mono font-medium text-sky-600 dark:text-sky-300">
              v{appVersion}
            </span>
            <span class="rounded-full bg-slate-100 px-2.5 py-0.5 font-mono capitalize text-slate-600 dark:bg-slate-800 dark:text-slate-300">
              {os}
            </span>
            <span class="rounded-full bg-emerald-500/15 px-2.5 py-0.5 font-medium text-emerald-600 dark:text-emerald-300">
              {isPortable ? t(lang, "portableMode") : t(lang, "installedMode")}
            </span>
          </div>
        </div>
      </div>

      <button type="button" onclick={onCheckUpdate} disabled={checkingUpdate} class="btn-secondary text-xs">
        <RefreshCw class="h-3.5 w-3.5 {checkingUpdate ? 'animate-spin' : ''}" />
        {checkingUpdate ? "..." : t(lang, "checkAppUpdate")}
      </button>
    </div>

    {#if appUpdate}
      <div
        class="mt-5 rounded-xl border p-4 text-xs {appUpdate.update_available
          ? 'border-sky-500/40 bg-sky-500/10'
          : 'border-emerald-500/30 bg-emerald-500/10'}"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2 font-semibold">
            {#if appUpdate.update_available}
              <ArrowUpCircle class="h-4 w-4 text-sky-500" />
              <span>{t(lang, "updateAvailable")}: <span class="font-mono">{appUpdate.latest_version}</span></span>
            {:else}
              <CheckCircle2 class="h-4 w-4 text-emerald-500" />
              <span>{t(lang, "upToDate")} (<span class="font-mono">{appUpdate.latest_version}</span>)</span>
            {/if}
          </div>

          {#if appUpdate.update_available}
            <div class="flex flex-wrap items-center gap-2">
              {#if appUpdate.asset_url && appUpdate.install_strategy !== "open_release"}
                <button
                  type="button"
                  disabled={installingUpdate}
                  onclick={() => (confirming = true)}
                  class="btn-primary py-1.5 text-xs"
                >
                  <Download class="h-3.5 w-3.5" />
                  {appUpdate.install_strategy === "auto_restart"
                    ? t(lang, "updateInstallRestart")
                    : t(lang, "downloadRunInstaller")}
                </button>
              {/if}
              <button
                type="button"
                onclick={() =>
                  openExternalUrl(
                    appUpdate.asset_url && appUpdate.install_strategy === "open_release"
                      ? appUpdate.asset_url
                      : appUpdate.release_url
                  )}
                class="btn-secondary py-1.5 text-xs"
              >
                {t(lang, "downloadRelease")}
                <ExternalLink class="h-3.5 w-3.5" />
              </button>
            </div>
          {/if}
        </div>

        {#if appUpdate.update_available && appUpdate.asset_name}
          <div class="mt-2 font-mono text-[11px] text-slate-500 dark:text-slate-400" dir="ltr">
            Package: {appUpdate.asset_name}
            {#if appUpdate.asset_size_bytes} ({formatBytes(appUpdate.asset_size_bytes)}){/if}
            • SHA-256 verified
          </div>
        {/if}

        {#if confirming}
          <div class="mt-3 rounded-xl border border-sky-500/40 bg-slate-950/50 p-3.5 space-y-2.5">
            <div class="font-semibold text-sky-400">{t(lang, "confirmUpdateTitle")}</div>
            <p class="text-[11px] text-slate-300">{t(lang, "confirmUpdateDesc")}</p>
            <div class="flex flex-wrap gap-2">
              <button type="button" onclick={confirmAndInstall} class="btn-primary py-1.5 text-xs">
                {t(lang, "confirmBtn")}
              </button>
              <button type="button" onclick={() => (confirming = false)} class="btn-secondary py-1.5 text-xs">
                {t(lang, "cancelBtn")}
              </button>
            </div>
          </div>
        {/if}

        {#if installingUpdate && updateProgress}
          <div class="mt-3 space-y-1.5">
            <div class="flex justify-between text-[11px] text-slate-400">
              <span class="capitalize">{updateProgress.phase}...</span>
              <span class="font-mono">
                {formatBytes(updateProgress.downloaded_bytes)}{updateProgress.total_bytes
                  ? ` / ${formatBytes(updateProgress.total_bytes)}`
                  : ""}
              </span>
            </div>
            <div class="h-1.5 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-slate-800">
              <div
                class="h-full bg-sky-500 transition-all"
                style={`width: ${updateProgress.percent ?? 20}%`}
              ></div>
            </div>
          </div>
        {/if}

        {#if appUpdate.release_notes}
          <pre
            dir="ltr"
            class="mt-3 max-h-40 overflow-auto whitespace-pre-wrap rounded-lg bg-slate-950/70 p-3 font-mono text-[11px] text-slate-300"
          >{appUpdate.release_notes}</pre>
        {/if}
      </div>
    {/if}
  </section>

  <section class="grid gap-4 sm:grid-cols-3">
    <div class="glass-card p-4 space-y-1.5">
      <Cpu class="h-5 w-5 text-sky-500" />
      <div class="text-xs font-semibold">Zero-Copy Rust Core</div>
      <p class="text-[11px] text-slate-500 dark:text-slate-400">
        Memory-mapped binary search (memmap2) for GeoForge V3, MaxMind MMDB, IP2Location BIN, and CSV.
      </p>
    </div>
    <div class="glass-card p-4 space-y-1.5">
      <ShieldCheck class="h-5 w-5 text-emerald-500" />
      <div class="text-xs font-semibold">Reverse & Firewall Rules</div>
      <p class="text-[11px] text-slate-500 dark:text-slate-400">
        Instant CSR index lookup generating CIDR lists for MikroTik, Nginx, iptables, nftables, and Sing-box.
      </p>
    </div>
    <div class="glass-card p-4 space-y-1.5">
      <HardDrive class="h-5 w-5 text-violet-500" />
      <div class="text-xs font-semibold">Portable & Cross-Platform</div>
      <p class="text-[11px] text-slate-500 dark:text-slate-400">
        Place an empty <code class="font-mono">portable.flag</code> beside the app binary on desktop to keep all data self-contained.
      </p>
    </div>
  </section>

  <section class="glass-card p-5 space-y-3 text-xs">
    <h3 class="font-semibold text-sm">Links & Attribution</h3>
    <div class="flex flex-wrap gap-2.5">
      <button
        type="button"
        onclick={() => openExternalUrl("https://github.com/NetForgeDev/GeoForge-Studio")}
        class="btn-secondary py-1.5 text-xs"
      >
        GeoForge-Studio GitHub <ExternalLink class="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        onclick={() => openExternalUrl("https://github.com/NetForgeDev/GeoForge")}
        class="btn-secondary py-1.5 text-xs"
      >
        GeoForge Weekly DBs <ExternalLink class="h-3.5 w-3.5" />
      </button>
    </div>
    <p class="text-[11px] text-slate-500 dark:text-slate-400">
      Built with Rust, Tauri v2, Svelte 5, and Tailwind CSS v4. Licensed under the NetForgeDev Source-Available License (personal &amp; internal use; redistribution, rebranding, or app store publishing prohibited without written permission).
      Bundled fonts (Inter &amp; Vazirmatn — SIL OFL-1.1) and country flags (flag-icons — MIT) are open-source.
    </p>
  </section>
</div>