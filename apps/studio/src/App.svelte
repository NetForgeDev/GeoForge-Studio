<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import {
    Search,
    Layers,
    Shield,
    Database,
    Globe,
    Settings,
    Info,
    ArrowUpCircle,
    Palette,
    Languages,
  } from "@lucide/svelte";
  import { api } from "./lib/api";
  import { t, type Lang, type I18nKey } from "./lib/i18n";
  import type { AppUpdateInfo, AppUpdateProgress, DownloadProgress, StudioSnapshot, ThemeId } from "./lib/types";
  import BrandLogo from "./components/BrandLogo.svelte";
  import LookupView from "./components/LookupView.svelte";
  import BatchView from "./components/BatchView.svelte";
  import ReverseView from "./components/ReverseView.svelte";
  import DatabasesView from "./components/DatabasesView.svelte";
  import ApisView from "./components/ApisView.svelte";
  import SettingsView from "./components/SettingsView.svelte";
  import AboutView from "./components/AboutView.svelte";

  type TabId = "lookup" | "batch" | "reverse" | "databases" | "apis" | "settings" | "about";

  let activeTab = $state<TabId>("lookup");
  let snapshot = $state<StudioSnapshot | null>(null);
  let progressMap = $state<Record<string, DownloadProgress>>({});
  let appUpdate = $state<AppUpdateInfo | null>(null);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let updateProgress = $state<AppUpdateProgress | null>(null);
  let toast = $state<{ msg: string; isError: boolean } | null>(null);

  const THEME_CYCLE: ThemeId[] = ["midnight", "oled", "nord", "emerald", "light"];

  let lang = $derived<Lang>(snapshot?.settings.language === "fa" ? "fa" : "en");
  let theme = $derived<ThemeId>(
    (() => {
      const raw = snapshot?.settings.theme ?? "midnight";
      if (raw === "dark") return "midnight";
      return THEME_CYCLE.includes(raw as ThemeId) ? (raw as ThemeId) : "midnight";
    })()
  );

  const navItems: { id: TabId; labelKey: I18nKey; mobileLabelKey: I18nKey; icon: typeof Search }[] = [
    { id: "lookup", labelKey: "navLookup", mobileLabelKey: "navLookup", icon: Search },
    { id: "batch", labelKey: "navBatch", mobileLabelKey: "navBatch", icon: Layers },
    { id: "reverse", labelKey: "navReverse", mobileLabelKey: "navReverseShort", icon: Shield },
    { id: "databases", labelKey: "navDatabases", mobileLabelKey: "navDatabasesShort", icon: Database },
    { id: "apis", labelKey: "navApis", mobileLabelKey: "navApis", icon: Globe },
    { id: "settings", labelKey: "navSettings", mobileLabelKey: "navSettingsShort", icon: Settings },
    { id: "about", labelKey: "navAbout", mobileLabelKey: "navAbout", icon: Info },
  ];

  $effect(() => {
    const html = document.documentElement;
    html.dataset.theme = theme;
    html.classList.toggle("dark", theme !== "light");
    html.dir = lang === "fa" ? "rtl" : "ltr";
    html.lang = lang;
  });

  function notify(msg: string, isError = false) {
    toast = { msg, isError };
    setTimeout(() => {
      if (toast?.msg === msg) toast = null;
    }, 3500);
  }

  async function reloadState() {
    snapshot = await api.getStudioState();
  }

  async function quickToggleTheme() {
    if (!snapshot) return;
    const next = THEME_CYCLE[(THEME_CYCLE.indexOf(theme) + 1) % THEME_CYCLE.length];
    await api.saveSettings({
      ...$state.snapshot(snapshot.settings),
      theme: next,
    });
    await reloadState();
  }

  async function quickToggleLang() {
    if (!snapshot) return;
    await api.saveSettings({
      ...$state.snapshot(snapshot.settings),
      language: lang === "fa" ? "en" : "fa",
    });
    await reloadState();
  }

  async function checkForAppUpdates(silent = false) {
    checkingUpdate = true;
    try {
      appUpdate = await api.checkAppUpdate();
      if (!silent && !appUpdate.update_available) {
        notify(t(lang, "upToDate"));
      }
    } catch (err) {
      if (!silent) notify(String(err), true);
    } finally {
      checkingUpdate = false;
    }
  }

  async function installUpdateNow() {
    installingUpdate = true;
    updateProgress = null;
    try {
      await api.installAppUpdate();
      notify("Update package launched");
    } catch (err) {
      notify(String(err), true);
    } finally {
      installingUpdate = false;
    }
  }

  onMount(() => {
    let unlistenDb: (() => void) | undefined;
    let unlistenApp: (() => void) | undefined;
    const revealWindow = () => {
      requestAnimationFrame(() => {
        getCurrentWindow().show().catch(() => {});
      });
    };
    const fallbackReveal = setTimeout(revealWindow, 500);

    reloadState()
      .then(() => {
        if (snapshot?.settings.auto_check_updates) {
          checkForAppUpdates(true);
        }
      })
      .catch((e) => notify(String(e), true))
      .finally(() => {
        clearTimeout(fallbackReveal);
        revealWindow();
      });

    api.onDownloadProgress((p) => {
      progressMap = { ...progressMap, [p.entry_id]: p };
    }).then((fn) => (unlistenDb = fn));
    api.onAppUpdateProgress((p) => {
      updateProgress = p;
    }).then((fn) => (unlistenApp = fn));

    return () => {
      unlistenDb?.();
      unlistenApp?.();
    };
  });
</script>

<div class="app-shell flex h-dvh overflow-hidden">
  <!-- Desktop Sidebar (always anchored, never scrolls out of view) -->
  <aside class="app-sidebar hidden h-full w-60 shrink-0 flex-col border-e p-4 md:flex">
    <div class="mb-6 flex items-center gap-3 px-1.5">
      <BrandLogo size={38} />
      <div class="min-w-0">
        <div class="truncate text-sm font-bold tracking-tight">{t(lang, "appTitle")}</div>
        <div class="text-[11px] text-slate-500">
          v{snapshot?.app_version ?? "1.0.0"} • {snapshot?.is_portable ? "portable" : (snapshot?.os ?? "studio")}
        </div>
      </div>
    </div>

    <nav class="flex-1 space-y-1 overflow-y-auto">
      {#each navItems as item}
        {@const Icon = item.icon}
        <button
          type="button"
          onclick={() => (activeTab = item.id)}
          class="flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition {activeTab === item.id
            ? 'bg-sky-500/15 text-sky-600 dark:text-sky-300'
            : 'text-slate-600 hover:bg-slate-500/10 dark:text-slate-400'}"
        >
          <Icon class="h-4 w-4 shrink-0" />
          <span class="truncate">{t(lang, item.labelKey)}</span>
        </button>
      {/each}
    </nav>

    <div class="mt-3 flex shrink-0 items-center justify-between gap-2 border-t border-slate-200/70 pt-3 dark:border-slate-800/80">
      <button
        type="button"
        onclick={quickToggleTheme}
        class="btn-secondary flex-1 justify-center px-2.5 py-1.5 text-xs capitalize"
        title="Cycle Theme"
      >
        <Palette class="h-3.5 w-3.5" />
        <span>{theme}</span>
      </button>
      <button type="button" onclick={quickToggleLang} class="btn-secondary px-2.5 py-1.5 text-xs">
        <Languages class="h-3.5 w-3.5" />
        {lang === "fa" ? "EN" : "فا"}
      </button>
    </div>
  </aside>

  <!-- Main Area (independent scroll) -->
  <div class="flex min-w-0 flex-1 flex-col overflow-hidden">
    <header class="app-header z-20 flex shrink-0 items-center justify-between border-b px-5 py-3 backdrop-blur-md">
      <div class="flex items-center gap-2.5">
        <div class="md:hidden">
          <BrandLogo size={26} />
        </div>
        <span class="font-semibold md:hidden">{t(lang, "appTitle")}</span>
        <span class="hidden text-sm font-semibold md:inline">
          {t(lang, navItems.find((n) => n.id === activeTab)?.labelKey ?? "navLookup")}
        </span>
      </div>
      <div class="flex items-center gap-2">
        {#if appUpdate?.update_available}
          <button
            type="button"
            onclick={() => (activeTab = "about")}
            title={`${t(lang, "updateAvailable")}: ${appUpdate.latest_version}`}
            class="inline-flex items-center gap-1.5 rounded-full border border-sky-500/40 bg-sky-500/15 px-2.5 py-1 text-xs font-medium text-sky-600 transition hover:bg-sky-500/25 dark:text-sky-300"
          >
            <span class="relative flex h-2 w-2">
              <span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-sky-400 opacity-75"></span>
              <span class="relative inline-flex h-2 w-2 rounded-full bg-sky-500"></span>
            </span>
            <ArrowUpCircle class="h-3.5 w-3.5" />
            <span class="hidden font-mono sm:inline">{appUpdate.latest_version}</span>
          </button>
        {/if}
        <span class="rounded-full bg-emerald-500/15 px-2.5 py-1 text-xs font-medium text-emerald-600 dark:text-emerald-400">
          {snapshot?.providers.length ?? 0} providers
        </span>
        <button type="button" onclick={quickToggleTheme} class="btn-secondary p-1.5 md:hidden" title="Cycle Theme">
          <Palette class="h-4 w-4" />
        </button>
        <button type="button" onclick={quickToggleLang} class="btn-secondary px-2 py-1 text-xs md:hidden">
          <Languages class="h-3.5 w-3.5" />
          {lang === "fa" ? "EN" : "فا"}
        </button>
      </div>
    </header>

    <main class="flex-1 overflow-y-auto overflow-x-hidden pb-20 md:pb-6">
      <div class="mx-auto w-full max-w-6xl p-4 sm:p-6">
      {#if snapshot}
        {#if activeTab === "lookup"}
          <LookupView
            {lang}
            providers={snapshot.providers}
            defaultEnabledIds={[
              ...snapshot.offline_dbs.filter((d) => d.enabled).map((d) => d.id),
              ...snapshot.api_providers.filter((a) => a.enabled).map((a) => a.id),
            ]}
            {notify}
          />
        {:else if activeTab === "batch"}
          <BatchView {lang} providers={snapshot.providers} {notify} />
        {:else if activeTab === "reverse"}
          <ReverseView {lang} providers={snapshot.providers} {notify} />
        {:else if activeTab === "databases"}
          <DatabasesView
            {lang}
            offlineDbs={snapshot.offline_dbs}
            providers={snapshot.providers}
            catalog={snapshot.catalog}
            loadErrors={snapshot.load_errors}
            {progressMap}
            onReload={reloadState}
            {notify}
          />
        {:else if activeTab === "apis"}
          <ApisView {lang} apiProviders={snapshot.api_providers} onReload={reloadState} {notify} />
        {:else if activeTab === "settings"}
          <SettingsView
            {lang}
            settings={snapshot.settings}
            databasesDir={snapshot.databases_dir}
            isPortable={snapshot.is_portable}
            onSaved={reloadState}
            {notify}
          />
        {:else if activeTab === "about"}
          <AboutView
            {lang}
            appVersion={snapshot.app_version}
            os={snapshot.os}
            isPortable={snapshot.is_portable}
            {appUpdate}
            {checkingUpdate}
            {installingUpdate}
            {updateProgress}
            onCheckUpdate={() => checkForAppUpdates(false)}
            onInstallUpdate={installUpdateNow}
          />
        {/if}
      {/if}
      </div>
    </main>
  </div>

  <!-- Mobile / Android Bottom Navigation (single-line labels, evenly aligned) -->
  <nav class="app-sidebar fixed inset-x-0 bottom-0 z-30 grid grid-cols-7 border-t px-1 py-1.5 backdrop-blur-md md:hidden">
    {#each navItems as item}
      {@const Icon = item.icon}
      <button
        type="button"
        onclick={() => (activeTab = item.id)}
        class="flex min-w-0 flex-col items-center justify-center gap-0.5 rounded-lg px-0.5 py-1 text-[10px] leading-tight font-medium {activeTab === item.id
          ? 'text-sky-600 dark:text-sky-400'
          : 'text-slate-500'}"
      >
        <Icon class="h-4 w-4 shrink-0" />
        <span class="max-w-full truncate whitespace-nowrap">{t(lang, item.mobileLabelKey)}</span>
      </button>
    {/each}
  </nav>

  {#if toast}
    <div
      class="fixed bottom-20 end-4 z-50 rounded-xl px-4 py-2.5 text-xs font-medium text-white shadow-lg md:bottom-5 {toast.isError
        ? 'bg-rose-600'
        : 'bg-emerald-600'}"
    >
      {toast.msg}
    </div>
  {/if}
</div>