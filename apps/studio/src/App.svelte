<script lang="ts">
  import { onMount } from "svelte";
  import {
    Search,
    Layers,
    Shield,
    Database,
    Globe,
    Server,
    Settings,
    Info,
    ArrowUpCircle,
    Palette,
    Languages,
  } from "@lucide/svelte";
  import { api } from "./lib/api";
  import { t, type Lang, type I18nKey } from "./lib/i18n";
  import type { AppUpdateInfo, AppUpdateProgress, DownloadProgress, InstalledDbUpdate, StudioSnapshot, ThemeId } from "./lib/types";
  import BrandLogo from "./components/BrandLogo.svelte";
  import LookupView from "./components/LookupView.svelte";
  import BatchView from "./components/BatchView.svelte";
  import ReverseView from "./components/ReverseView.svelte";
  import DatabasesView from "./components/DatabasesView.svelte";
  import ApisView from "./components/ApisView.svelte";
  import LocalApiView from "./components/LocalApiView.svelte";
  import SettingsView from "./components/SettingsView.svelte";
  import AboutView from "./components/AboutView.svelte";

  type TabId = "lookup" | "batch" | "reverse" | "databases" | "apis" | "local_api" | "settings" | "about";

  let activeTab = $state<TabId>("lookup");
  let snapshot = $state<StudioSnapshot | null>(null);
  let progressMap = $state<Record<string, DownloadProgress>>({});
  let appUpdate = $state<AppUpdateInfo | null>(null);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let updateProgress = $state<AppUpdateProgress | null>(null);
  let pendingDbUpdates = $state<InstalledDbUpdate[]>([]);
  let checkingAllDbs = $state(false);
  let mainScrollEl = $state<HTMLElement | null>(null);
  let touchStartX = 0;
  let touchStartY = 0;
  let touchStartTime = 0;
  let swipeIgnored = false;
  let toast = $state<{ msg: string; isError: boolean } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  const THEME_CYCLE: ThemeId[] = ["midnight", "oled", "nord", "emerald", "light"];

  let lang = $derived<Lang>(snapshot?.settings.language === "fa" ? "fa" : "en");
  let theme = $derived<ThemeId>(
    (() => {
      const raw = snapshot?.settings.theme ?? "midnight";
      if (raw === "dark") return "midnight";
      return THEME_CYCLE.includes(raw as ThemeId) ? (raw as ThemeId) : "midnight";
    })()
  );

  type NavItem = { id: TabId; labelKey: I18nKey; mobileLabelKey: I18nKey; icon: typeof Search; desktopOnly?: boolean };

  const allNavItems: NavItem[] = [
    { id: "lookup", labelKey: "navLookup", mobileLabelKey: "navLookup", icon: Search },
    { id: "batch", labelKey: "navBatch", mobileLabelKey: "navBatch", icon: Layers },
    { id: "reverse", labelKey: "navReverse", mobileLabelKey: "navReverseShort", icon: Shield },
    { id: "databases", labelKey: "navDatabases", mobileLabelKey: "navDatabasesShort", icon: Database },
    { id: "apis", labelKey: "navApis", mobileLabelKey: "navApis", icon: Globe },
    { id: "local_api", labelKey: "navLocalApi", mobileLabelKey: "navLocalApi", icon: Server, desktopOnly: true },
    { id: "settings", labelKey: "navSettings", mobileLabelKey: "navSettingsShort", icon: Settings },
    { id: "about", labelKey: "navAbout", mobileLabelKey: "navAbout", icon: Info },
  ];

  let desktopNavItems = $derived(
    allNavItems.filter((item) => !item.desktopOnly || !snapshot?.is_mobile)
  );
  let mobileNavItems = $derived(allNavItems.filter((item) => !item.desktopOnly));

  $effect(() => {
    const html = document.documentElement;
    html.dataset.theme = theme;
    html.classList.toggle("dark", theme !== "light");
    html.dir = lang === "fa" ? "rtl" : "ltr";
    html.lang = lang;
  });

  function notify(msg: string, isError = false) {
    if (toastTimer) clearTimeout(toastTimer);
    toast = { msg, isError };
    toastTimer = setTimeout(() => {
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

  async function runDbUpdateCheck(force = false) {
    if (checkingAllDbs) return;
    checkingAllDbs = true;
    try {
      const res = await api.checkAllDbUpdates(force);
      if (!res.checked) return;

      pendingDbUpdates = res.updates;
      if (res.updates.length === 0) {
        if (force) notify(t(lang, "allDbsUpToDate"));
        return;
      }

      if (!force && snapshot?.settings.db_update_mode === "auto_update") {
        let updatedCount = 0;
        let failedCount = 0;
        for (const u of res.updates) {
          try {
            await api.downloadCatalogDb(u.entry_id, null, u.modules ?? null);
            pendingDbUpdates = pendingDbUpdates.filter((x) => x.entry_id !== u.entry_id);
            updatedCount++;
          } catch {
            failedCount++;
          }
        }
        await reloadState();
        if (updatedCount > 0) {
          notify(`Updated ${updatedCount} database(s) automatically`);
        } else if (failedCount > 0) {
          notify(`Failed to auto-update ${failedCount} database(s)`, true);
        }
      }
    } catch (err) {
      if (force) notify(String(err), true);
    } finally {
      checkingAllDbs = false;
    }
  }

  function clearDbUpdateBadge(entryId: string) {
    pendingDbUpdates = pendingDbUpdates.filter((u) => u.entry_id !== entryId);
  }

  function onMainTouchStart(e: TouchEvent) {
    if (e.touches.length !== 1 || (!snapshot?.is_mobile && window.innerWidth >= 768)) {
      swipeIgnored = true;
      return;
    }
    const target = e.target as HTMLElement | null;
    if (target) {
      if (target.closest("input, textarea, select, [contenteditable='true']")) {
        swipeIgnored = true;
        return;
      }
      // Walk every ancestor up to mainScrollEl (so <td> inside <table> finds the wrapping overflow div)
      let cur: HTMLElement | null = target;
      while (cur && cur !== mainScrollEl) {
        const ox = getComputedStyle(cur).overflowX;
        if ((ox === "auto" || ox === "scroll") && cur.scrollWidth > cur.clientWidth + 2) {
          swipeIgnored = true;
          return;
        }
        cur = cur.parentElement;
      }
    }
    swipeIgnored = false;
    touchStartX = e.touches[0].clientX;
    touchStartY = e.touches[0].clientY;
    touchStartTime = Date.now();
  }

  function onMainTouchEnd(e: TouchEvent) {
    if (
      swipeIgnored ||
      e.changedTouches.length !== 1 ||
      (!snapshot?.is_mobile && window.innerWidth >= 768)
    ) {
      return;
    }
    const dx = e.changedTouches[0].clientX - touchStartX;
    const dy = e.changedTouches[0].clientY - touchStartY;
    const dt = Date.now() - touchStartTime;

    if (dt > 650 || Math.abs(dx) < 64 || Math.abs(dx) < Math.abs(dy) * 1.6) {
      return;
    }
    if ((window.getSelection()?.toString().length ?? 0) > 0) {
      return;
    }

    const tabs = window.innerWidth < 768 ? mobileNavItems : desktopNavItems;
    const curIdx = tabs.findIndex((item) => item.id === activeTab);
    if (curIdx < 0) return;

    // LTR: swipe left (dx < 0) -> next tab; RTL (Persian): swipe right (dx > 0) -> next tab.
    const step = (dx < 0 ? 1 : -1) * (lang === "fa" ? -1 : 1);
    const nextIdx = curIdx + step;
    if (nextIdx >= 0 && nextIdx < tabs.length) {
      activeTab = tabs[nextIdx].id;
      mainScrollEl?.scrollTo({ top: 0 });
    }
  }

  onMount(() => {
    let unlistenDb: (() => void) | undefined;
    let unlistenApp: (() => void) | undefined;

    reloadState()
      .then(() => {
        if (snapshot?.settings.auto_check_updates) {
          checkForAppUpdates(true);
        }
        if (snapshot?.settings.db_update_mode !== "off") {
          runDbUpdateCheck(false);
        }
      })
      .catch((e) => notify(String(e), true));

    // Periodic check while app stays open (backend skips until configured interval has elapsed)
    const dbTimer = setInterval(() => {
      if (
        snapshot?.settings.db_update_mode &&
        snapshot.settings.db_update_mode !== "off" &&
        (snapshot.settings.db_update_interval_hours ?? 0) > 0
      ) {
        runDbUpdateCheck(false);
      }
    }, 30 * 60 * 1000);

    api.onDownloadProgress((p) => {
      progressMap = { ...progressMap, [p.entry_id]: p };
    }).then((fn) => (unlistenDb = fn));
    api.onAppUpdateProgress((p) => {
      updateProgress = p;
    }).then((fn) => (unlistenApp = fn));

    return () => {
      clearInterval(dbTimer);
      unlistenDb?.();
      unlistenApp?.();
    };
  });
</script>

<div class="app-shell flex overflow-hidden">
  <!-- Desktop Sidebar (always anchored, never scrolls out of view) -->
  <aside class="app-sidebar hidden h-full w-60 shrink-0 flex-col border-e p-4 md:flex">
    <div class="mb-6 flex items-center gap-3 px-1.5">
      <BrandLogo size={38} />
      <div class="min-w-0">
        <div class="truncate text-sm font-bold tracking-tight">{t(lang, "appTitle")}</div>
        <div class="text-[11px] text-slate-500">
          v{snapshot?.app_version ?? "1.3.5"} • {snapshot?.is_portable ? "portable" : (snapshot?.os ?? "studio")}
        </div>
      </div>
    </div>

    <nav class="flex-1 space-y-1 overflow-y-auto">
      {#each desktopNavItems as item}
        {@const Icon = item.icon}
        <button
          type="button"
          onclick={() => (activeTab = item.id)}
          class="flex w-full items-center justify-between gap-2 rounded-xl px-3 py-2.5 text-sm font-medium transition {activeTab === item.id
            ? 'bg-sky-500/15 text-sky-600 dark:text-sky-300'
            : 'text-slate-600 hover:bg-slate-500/10 dark:text-slate-400'}"
        >
          <span class="flex min-w-0 items-center gap-3">
            <Icon class="h-4 w-4 shrink-0" />
            <span class="truncate">{t(lang, item.labelKey)}</span>
          </span>
          {#if item.id === "local_api" && snapshot?.local_api_status.running}
            <span class="h-2 w-2 shrink-0 rounded-full bg-emerald-500"></span>
          {/if}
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

  <!-- Main Area (independent scroll, safe-area aware on Android) -->
  <div class="flex min-w-0 flex-1 flex-col overflow-hidden">
    <header class="app-header safe-top z-20 shrink-0 border-b backdrop-blur-md">
      <div class="flex items-center justify-between gap-2 px-3.5 py-2.5 sm:px-5 sm:py-3">
        <div class="flex min-w-0 items-center gap-2">
          <div class="shrink-0 md:hidden">
            <BrandLogo size={24} />
          </div>
          <span class="truncate text-sm font-semibold">
            {t(lang, allNavItems.find((n) => n.id === activeTab)?.labelKey ?? "navLookup")}
          </span>
        </div>
        <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
          {#if pendingDbUpdates.length > 0}
            <button
              type="button"
              onclick={() => (activeTab = "databases")}
              title={`${pendingDbUpdates.length} ${t(lang, "dbUpdatesAvailable")}`}
              class="inline-flex items-center gap-1 rounded-full border border-amber-500/40 bg-amber-500/15 px-2 py-1 text-xs font-medium text-amber-600 transition hover:bg-amber-500/25 dark:text-amber-300"
            >
              <Database class="h-3.5 w-3.5" />
              <span class="font-mono">{pendingDbUpdates.length}</span>
            </button>
          {/if}
          {#if appUpdate?.update_available}
            <button
              type="button"
              onclick={() => (activeTab = "about")}
              title={`${t(lang, "updateAvailable")}: ${appUpdate.latest_version}`}
              class="inline-flex items-center gap-1 rounded-full border border-sky-500/40 bg-sky-500/15 px-2 py-1 text-xs font-medium text-sky-600 transition hover:bg-sky-500/25 dark:text-sky-300"
            >
              <span class="relative flex h-1.5 w-1.5">
                <span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-sky-400 opacity-75"></span>
                <span class="relative inline-flex h-1.5 w-1.5 rounded-full bg-sky-500"></span>
              </span>
              <ArrowUpCircle class="h-3.5 w-3.5" />
              <span class="hidden font-mono sm:inline">{appUpdate.latest_version}</span>
            </button>
          {/if}
          <span class="hidden rounded-full bg-emerald-500/15 px-2.5 py-1 text-xs font-medium text-emerald-600 sm:inline-flex dark:text-emerald-400">
            {snapshot?.providers.length ?? 0} providers
          </span>
          <button type="button" onclick={quickToggleTheme} class="btn-secondary p-1.5 md:hidden" title="Cycle Theme">
            <Palette class="h-3.5 w-3.5" />
          </button>
          <button type="button" onclick={quickToggleLang} class="btn-secondary px-2 py-1 text-[11px] md:hidden">
            {lang === "fa" ? "EN" : "فا"}
          </button>
        </div>
      </div>
    </header>

    <main
      bind:this={mainScrollEl}
      ontouchstart={onMainTouchStart}
      ontouchend={onMainTouchEnd}
      class="flex-1 overflow-y-auto overflow-x-hidden pb-20 md:pb-6"
    >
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
            historyLimit={snapshot.settings.history_limit ?? 100}
            hasProxy={Boolean(snapshot.settings.proxy?.trim())}
            {notify}
          />
        {:else if activeTab === "batch"}
          <BatchView {lang} providers={snapshot.providers} {notify} />
        {:else if activeTab === "reverse"}
          <ReverseView {lang} providers={snapshot.providers} {notify} />
        {:else if activeTab === "databases"}
          <DatabasesView
            {lang}
            isMobile={snapshot.is_mobile}
            offlineDbs={snapshot.offline_dbs}
            providers={snapshot.providers}
            catalog={snapshot.catalog}
            loadErrors={snapshot.load_errors}
            {progressMap}
            {pendingDbUpdates}
            {checkingAllDbs}
            onCheckAllDbUpdates={() => runDbUpdateCheck(true)}
            onClearDbUpdate={clearDbUpdateBadge}
            onReload={reloadState}
            {notify}
          />
        {:else if activeTab === "apis"}
          <ApisView {lang} apiProviders={snapshot.api_providers} onReload={reloadState} {notify} />
        {:else if activeTab === "local_api" && !snapshot.is_mobile}
          <LocalApiView
            {lang}
            config={snapshot.local_api}
            status={snapshot.local_api_status}
            providers={snapshot.providers}
            onReload={reloadState}
            {notify}
          />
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

  <!-- Mobile / Android Bottom Navigation (single-line labels, safe-area aware) -->
  <nav class="app-sidebar safe-bottom fixed inset-x-0 bottom-0 z-30 grid grid-cols-7 border-t px-1 pt-1.5 pb-1.5 backdrop-blur-md md:hidden">
    {#each mobileNavItems as item}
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
      class="fixed inset-x-4 bottom-20 z-50 mx-auto max-w-md rounded-xl px-4 py-2.5 text-center text-xs font-medium text-white shadow-lg md:inset-x-auto md:end-5 md:bottom-5 md:max-w-sm md:text-start {toast.isError
        ? 'bg-rose-600'
        : 'bg-emerald-600'}"
    >
      {toast.msg}
    </div>
  {/if}
</div>