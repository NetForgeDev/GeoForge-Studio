<script lang="ts">
  import { Save, Palette, Network, Radio, Play } from "@lucide/svelte";
  import { api } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type { AppSettings, DnsConfig, DnsProtocol, DnsTestResult, ThemeId } from "../lib/types";

  let {
    lang,
    settings,
    databasesDir,
    isPortable,
    onSaved,
    notify,
  }: {
    lang: Lang;
    settings: AppSettings;
    databasesDir: string;
    isPortable: boolean;
    onSaved: () => Promise<void>;
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  const themeOptions: { id: ThemeId; name: string; desc: string; swatches: [string, string, string] }[] = [
    { id: "midnight", name: "Midnight", desc: "Slate Dark Glass", swatches: ["#020617", "#0f172a", "#0284c7"] },
    { id: "oled", name: "True OLED", desc: "Pure #000000 Black", swatches: ["#000000", "#09090b", "#38bdf8"] },
    { id: "nord", name: "Nordic", desc: "Arctic Blue-Grey", swatches: ["#242933", "#2e3440", "#81a1c1"] },
    { id: "emerald", name: "Emerald", desc: "Obsidian Forest", swatches: ["#020a08", "#071813", "#10b981"] },
    { id: "light", name: "Daylight", desc: "Clean Light Mode", swatches: ["#f8fafc", "#ffffff", "#0284c7"] },
  ];


  const dnsPresets: { label: string; protocol: DnsProtocol; server: string; sni?: string }[] = [
    { label: "Cloudflare DoH (HTTPS)", protocol: "doh", server: "https://cloudflare-dns.com/dns-query" },
    { label: "Google DoH (HTTPS)", protocol: "doh", server: "https://dns.google/dns-query" },
    { label: "Quad9 DoH (HTTPS)", protocol: "doh", server: "https://dns.quad9.net/dns-query" },
    { label: "AdGuard DoH (HTTPS)", protocol: "doh", server: "https://dns.adguard-dns.com/dns-query" },
    { label: "Cloudflare DoT (TLS 853)", protocol: "dot", server: "1.1.1.1:853", sni: "cloudflare-dns.com" },
    { label: "Google DoT (TLS 853)", protocol: "dot", server: "8.8.8.8:853", sni: "dns.google" },
    { label: "Quad9 DoT (TLS 853)", protocol: "dot", server: "9.9.9.9:853", sni: "dns.quad9.net" },
    { label: "Cloudflare Plain UDP (1.1.1.1)", protocol: "udp", server: "1.1.1.1:53" },
    { label: "Google Plain UDP (8.8.8.8)", protocol: "udp", server: "8.8.8.8:53" },
    { label: "System Direct OS DNS", protocol: "system", server: "" },
  ];

  const defaultDns: DnsConfig = {
    protocol: "doh",
    server: "https://cloudflare-dns.com/dns-query",
    tls_server_name: "",
    use_proxy: true,
    ip_preference: "v4_first",
    timeout_ms: 5000,
  };

  function normalizeTheme(v: string): ThemeId {
    if (v === "dark") return "midnight";
    if (v === "oled" || v === "nord" || v === "emerald" || v === "light") return v;
    return "midnight";
  }

  let draft = $state<AppSettings>({
    language: "en",
    theme: "midnight",
    proxy: "",
    proxy_remote_dns: true,
    doh_url: "https://cloudflare-dns.com/dns-query",
    dns: { ...defaultDns },
    auto_check_updates: true,
    history_limit: 100,
    custom_my_ip_url: "",
    db_update_mode: "notify",
    db_update_interval_hours: 168,
    last_db_check_epoch: 0,
  });
  let dnsTestHost = $state("github.com");
  let testingDns = $state(false);
  let dnsTestResult = $state<DnsTestResult | null>(null);

  $effect(() => {
    const incomingDns = settings.dns ?? defaultDns;
    draft = {
      language: settings.language,
      theme: normalizeTheme(settings.theme),
      proxy: settings.proxy || "",
      proxy_remote_dns: settings.proxy_remote_dns ?? true,
      doh_url: settings.doh_url,
      dns: {
        protocol: incomingDns.protocol ?? "doh",
        server: incomingDns.server ?? settings.doh_url ?? defaultDns.server,
        tls_server_name: incomingDns.tls_server_name || "",
        use_proxy: incomingDns.use_proxy ?? true,
        ip_preference: incomingDns.ip_preference ?? "v4_first",
        timeout_ms: incomingDns.timeout_ms ?? 5000,
      },
      auto_check_updates: settings.auto_check_updates ?? true,
      history_limit: settings.history_limit ?? 100,
      custom_my_ip_url: settings.custom_my_ip_url || "",
      db_update_mode: settings.db_update_mode ?? "notify",
      db_update_interval_hours: settings.db_update_interval_hours ?? 168,
      last_db_check_epoch: settings.last_db_check_epoch ?? 0,
    };
  });

  function clampHistoryLimit(value: number): number {
    const n = Math.round(Number(value));
    if (!Number.isFinite(n)) return 100;
    return Math.max(10, Math.min(2000, n));
  }

  async function persistPartial(patch: Partial<AppSettings>, silent = true) {
    try {
      const base = $state.snapshot(settings);
      await api.saveSettings({
        ...base,
        ...patch,
      });
      await onSaved();
      if (!silent) notify(t(lang, "savedOk"));
    } catch (err) {
      notify(String(err), true);
    }
  }

  async function persist(silent = false) {
    try {
      const plain = $state.snapshot(draft);
      const historyLimit = clampHistoryLimit(plain.history_limit);
      draft.history_limit = historyLimit;
      await api.saveSettings({
        ...plain,
        history_limit: historyLimit,
        proxy: plain.proxy?.trim() || null,
        custom_my_ip_url: plain.custom_my_ip_url?.trim() || null,
        doh_url: plain.dns.protocol === "doh" && plain.dns.server ? plain.dns.server.trim() : plain.doh_url,
        dns: {
          ...plain.dns,
          server: plain.dns.server.trim(),
          tls_server_name: plain.dns.tls_server_name?.trim() || null,
        },
      });
      await onSaved();
      if (!silent) notify(t(lang, "savedOk"));
    } catch (err) {
      notify(String(err), true);
    }
  }

  function applyDnsPreset(idxStr: string) {
    if (!idxStr.trim()) return;
    const idx = Number(idxStr);
    const p = dnsPresets[idx];
    if (!p) return;
    draft.dns.protocol = p.protocol;
    draft.dns.server = p.server;
    draft.dns.tls_server_name = p.sni ?? "";
    dnsTestResult = null;
  }

  async function runDnsTest() {
    testingDns = true;
    dnsTestResult = null;
    try {
      const plain = $state.snapshot(draft);
      dnsTestResult = await api.testDns(
        {
          ...plain.dns,
          server: plain.dns.server.trim(),
          tls_server_name: plain.dns.tls_server_name?.trim() || null,
        },
        plain.proxy?.trim() || null,
        dnsTestHost,
        plain.proxy_remote_dns
      );
    } catch (err) {
      notify(String(err), true);
    } finally {
      testingDns = false;
    }
  }

  async function selectTheme(id: ThemeId) {
    draft.theme = id;
    await persistPartial({ theme: id }, true);
  }
</script>

<div class="grid gap-5 lg:grid-cols-12">
  <!-- Appearance & Theme Picker -->
  <section class="glass-card p-6 lg:col-span-6 space-y-5">
    <div class="flex items-center gap-2">
      <Palette class="h-4 w-4 text-sky-500" />
      <h2 class="text-base font-semibold">{t(lang, "appearanceTitle")}</h2>
    </div>

    <div>
      <div class="mb-2 block text-xs font-medium text-slate-500">Color Theme</div>
      <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
        {#each themeOptions as opt}
          {@const selected = draft.theme === opt.id}
          <button
            type="button"
            onclick={() => selectTheme(opt.id)}
            class="flex flex-col gap-2 rounded-xl border p-3 text-start transition {selected
              ? 'border-sky-500 bg-sky-500/10 ring-1 ring-sky-500/30'
              : 'border-slate-200 hover:border-slate-400 dark:border-slate-800 dark:hover:border-slate-600'}"
          >
            <div class="flex items-center gap-1.5">
              {#each opt.swatches as hex}
                <span
                  class="h-4 w-4 rounded-full border border-white/20 shadow-xs"
                  style={`background-color: ${hex}`}
                ></span>
              {/each}
            </div>
            <div>
              <div class="text-xs font-semibold">{opt.name}</div>
              <div class="text-[10px] text-slate-500">{opt.desc}</div>
            </div>
          </button>
        {/each}
      </div>
    </div>

    <div class="grid gap-3.5 sm:grid-cols-2">
      <div>
        <label for="settings-lang" class="mb-1.5 block text-xs font-medium text-slate-500">Language / زبان</label>
        <select id="settings-lang" bind:value={draft.language} onchange={() => persistPartial({ language: draft.language }, true)} class="input-base text-xs">
          <option value="en">English (LTR)</option>
          <option value="fa">فارسی (RTL)</option>
        </select>
      </div>
      <div>
        <label for="settings-history-limit" class="mb-1.5 block text-xs font-medium text-slate-500">
          {t(lang, "historyLimitLabel")}
        </label>
        <input
          id="settings-history-limit"
          type="number"
          min="10"
          max="2000"
          bind:value={draft.history_limit}
          onchange={() => {
            draft.history_limit = clampHistoryLimit(draft.history_limit);
            persistPartial({ history_limit: draft.history_limit }, true);
          }}
          dir="ltr"
          class="input-base font-mono text-xs"
        />
      </div>
    </div>
  </section>

  <!-- Network, Updates & Storage -->
  <section class="glass-card p-6 lg:col-span-6 space-y-4">
    <div class="flex items-center gap-2">
      <Network class="h-4 w-4 text-emerald-500" />
      <h2 class="text-base font-semibold">{t(lang, "networkTitle")}</h2>
    </div>

    <div>
      <label for="settings-proxy" class="mb-1 block text-xs text-slate-500">Global Proxy (HTTP / SOCKS5, optional)</label>
      <input
        id="settings-proxy"
        type="text"
        bind:value={draft.proxy}
        dir="ltr"
        placeholder="socks5h://127.0.0.1:10808 or http://127.0.0.1:8080"
        class="input-base font-mono text-xs"
      />
      <label class="mt-2 flex cursor-pointer items-center gap-2 text-[11px] text-slate-500 dark:text-slate-400">
        <input type="checkbox" bind:checked={draft.proxy_remote_dns} class="h-3.5 w-3.5 accent-sky-600" />
        <span>{t(lang, "proxyRemoteDnsLabel")}</span>
      </label>
    </div>


    <div>
      <label for="settings-myip-url" class="mb-1 block text-xs text-slate-500">{t(lang, "customMyIpLabel")}</label>
      <input
        id="settings-myip-url"
        type="text"
        bind:value={draft.custom_my_ip_url}
        dir="ltr"
        placeholder="https://my-domestic-server.ir/ip"
        class="input-base font-mono text-xs"
      />
    </div>

    <label class="flex cursor-pointer items-center gap-2.5 rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs font-medium dark:border-slate-800">
      <input type="checkbox" bind:checked={draft.auto_check_updates} class="h-4 w-4 accent-sky-600" />
      <span>{t(lang, "autoCheckUpdates")}</span>
    </label>

    <div class="grid gap-3 sm:grid-cols-2">
      <div>
        <label for="settings-db-update-mode" class="mb-1 block text-xs text-slate-500">
          {t(lang, "dbAutoUpdateLabel")}
        </label>
        <select
          id="settings-db-update-mode"
          bind:value={draft.db_update_mode}
          onchange={() => persistPartial({ db_update_mode: draft.db_update_mode }, true)}
          class="input-base text-xs"
        >
          <option value="notify">Notify Only (Minimal Badge)</option>
          <option value="auto_update">Auto-Download &amp; Update</option>
          <option value="off">Off (Manual Only)</option>
        </select>
      </div>
      <div>
        <label for="settings-db-interval" class="mb-1 block text-xs text-slate-500">
          {t(lang, "dbUpdateIntervalLabel")}
        </label>
        <select
          id="settings-db-interval"
          bind:value={draft.db_update_interval_hours}
          disabled={draft.db_update_mode === "off"}
          onchange={() => persistPartial({ db_update_interval_hours: Number(draft.db_update_interval_hours) }, true)}
          class="input-base text-xs disabled:opacity-50"
        >
          <option value={0}>Every App Startup</option>
          <option value={6}>Every 6 Hours</option>
          <option value={24}>Daily (24 Hours)</option>
          <option value={72}>Every 3 Days</option>
          <option value={168}>Weekly (7 Days — GeoForge schedule)</option>
        </select>
      </div>
    </div>

    <div>
      <div class="mb-1 flex items-center justify-between text-xs text-slate-500">
        <span>Managed Databases Directory</span>
        <span class="rounded-full bg-sky-500/15 px-2.5 py-0.5 text-[11px] font-medium text-sky-600 dark:text-sky-300">
          {isPortable ? t(lang, "portableMode") : t(lang, "installedMode")}
        </span>
      </div>
      <div class="rounded-xl border border-slate-200/80 px-3 py-2 font-mono text-xs text-slate-500 break-all dark:border-slate-800 dark:text-slate-400" dir="ltr">
        {databasesDir}
      </div>
    </div>

    <div class="pt-1">
      <button type="button" onclick={() => persist(false)} class="btn-primary w-full sm:w-auto">
        <Save class="h-4 w-4" />
        {t(lang, "saveSettings")}
      </button>
    </div>
  </section>

  <!-- Advanced Multi-Protocol DNS Engine -->
  <section class="glass-card p-6 lg:col-span-12 space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-2">
        <Radio class="h-4 w-4 text-violet-500" />
        <h2 class="text-base font-semibold">{t(lang, "dnsSectionTitle")}</h2>
      </div>
      <div class="flex items-center gap-2">
        <label for="dns-preset" class="text-xs text-slate-500">{t(lang, "dnsPresetLabel")}:</label>
        <select
          id="dns-preset"
          onchange={(e) => applyDnsPreset(e.currentTarget.value)}
          class="input-base w-auto py-1.5 text-xs"
        >
          <option value="">— Select Preset —</option>
          {#each dnsPresets as p, i}
            <option value={i}>{p.label}</option>
          {/each}
        </select>
      </div>
    </div>

    <div class="grid gap-3.5 sm:grid-cols-2 lg:grid-cols-4">
      <div>
        <label for="dns-protocol" class="mb-1 block text-xs text-slate-500">{t(lang, "dnsProtocolLabel")}</label>
        <select id="dns-protocol" bind:value={draft.dns.protocol} class="input-base text-xs">
          <option value="doh">DoH — DNS-over-HTTPS</option>
          <option value="dot">DoT — DNS-over-TLS (853)</option>
          <option value="udp">Plain UDP DNS (53)</option>
          <option value="tcp">Plain TCP DNS (53)</option>
          <option value="system">System Direct (OS DNS)</option>
        </select>
      </div>

      <div>
        <label for="dns-ip-pref" class="mb-1 block text-xs text-slate-500">{t(lang, "dnsIpPrefLabel")}</label>
        <select id="dns-ip-pref" bind:value={draft.dns.ip_preference} class="input-base text-xs">
          <option value="v4_first">IPv4 First (fallback IPv6)</option>
          <option value="v6_first">IPv6 First (fallback IPv4)</option>
          <option value="v4_only">IPv4 Only (A)</option>
          <option value="v6_only">IPv6 Only (AAAA)</option>
        </select>
      </div>

      {#if draft.dns.protocol !== "system"}
        <div class={draft.dns.protocol === "dot" ? "" : "sm:col-span-2"}>
          <label for="dns-server" class="mb-1 block text-xs text-slate-500">{t(lang, "dnsServerLabel")}</label>
          <input
            id="dns-server"
            type="text"
            bind:value={draft.dns.server}
            dir="ltr"
            placeholder={draft.dns.protocol === "doh"
              ? "https://cloudflare-dns.com/dns-query"
              : draft.dns.protocol === "dot"
                ? "1.1.1.1:853"
                : "1.1.1.1:53"}
            class="input-base font-mono text-xs"
          />
        </div>
      {/if}

      {#if draft.dns.protocol === "dot"}
        <div>
          <label for="dns-sni" class="mb-1 block text-xs text-slate-500">{t(lang, "dnsSniLabel")}</label>
          <input
            id="dns-sni"
            type="text"
            bind:value={draft.dns.tls_server_name}
            dir="ltr"
            placeholder="cloudflare-dns.com"
            class="input-base font-mono text-xs"
          />
        </div>
      {/if}
    </div>

    <div class="flex flex-wrap items-center justify-between gap-3 border-t border-slate-200/70 pt-3 dark:border-slate-800/80">
      <div class="space-y-1">
        {#if draft.dns.protocol === "doh"}
          <label class="inline-flex cursor-pointer items-center gap-2 text-xs font-medium">
            <input type="checkbox" bind:checked={draft.dns.use_proxy} class="h-4 w-4 accent-sky-600" />
            <span>{t(lang, "dnsUseProxy")}</span>
          </label>
        {/if}
        <p class="text-[11px] text-slate-500 dark:text-slate-400">{t(lang, "dnsDirectHint")}</p>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <input
          aria-label="Test domain"
          type="text"
          bind:value={dnsTestHost}
          dir="ltr"
          class="input-base w-40 py-1.5 font-mono text-xs"
          placeholder="github.com"
        />
        <button type="button" onclick={runDnsTest} disabled={testingDns} class="btn-secondary py-1.5 text-xs">
          <Play class="h-3.5 w-3.5 text-emerald-500" />
          {testingDns ? "..." : t(lang, "testDnsBtn")}
        </button>
        <button type="button" onclick={() => persist(false)} class="btn-primary py-1.5 text-xs">
          <Save class="h-3.5 w-3.5" />
          {t(lang, "saveSettings")}
        </button>
      </div>
    </div>

    {#if dnsTestResult}
      <div class="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2 text-xs text-emerald-600 dark:text-emerald-300" dir="ltr">
        Resolved <strong>{dnsTestResult.host}</strong> → <span class="font-mono font-bold">{dnsTestResult.ip}</span> ({dnsTestResult.latency_ms} ms)
      </div>
    {/if}
  </section>
</div>