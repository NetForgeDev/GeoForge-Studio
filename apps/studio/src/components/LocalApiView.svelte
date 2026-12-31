<script lang="ts">
  import { onMount } from "svelte";
  import {
    Server,
    Play,
    Square,
    Save,
    Copy,
    KeyRound,
    Activity,
    Wifi,
  } from "@lucide/svelte";
  import { api, writeClipboardText } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type { LocalApiConfig, LocalApiStatus, ProviderMeta } from "../lib/types";

  let {
    lang,
    config,
    status,
    providers,
    onReload,
    notify,
  }: {
    lang: Lang;
    config: LocalApiConfig;
    status: LocalApiStatus;
    providers: ProviderMeta[];
    onReload: () => Promise<void>;
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  let draft = $state<LocalApiConfig>({
    bind_host: "127.0.0.1",
    port: 8787,
    default_source_id: "",
    require_token: false,
    token: "",
    cors_enabled: true,
    auto_start: false,
  });
  let liveStatus = $state<LocalApiStatus>({
    running: false,
    bind_host: "127.0.0.1",
    port: 8787,
    base_url: "http://127.0.0.1:8787",
    lan_url: null,
    requests_served: 0,
    uptime_secs: 0,
    active_source: null,
  });
  let busy = $state(false);
  let activeLangTab = $state<"curl" | "js" | "python" | "php">("curl");

  $effect(() => {
    draft = {
      bind_host: config.bind_host || "127.0.0.1",
      port: config.port || 8787,
      default_source_id: config.default_source_id || "",
      require_token: !!config.require_token,
      token: config.token || "",
      cors_enabled: config.cors_enabled ?? true,
      auto_start: !!config.auto_start,
    };
  });

  $effect(() => {
    liveStatus = status;
  });

  onMount(() => {
    const timer = setInterval(async () => {
      if (liveStatus.running) {
        try {
          liveStatus = await api.getLocalApiStatus();
        } catch {}
      }
    }, 3000);
    return () => clearInterval(timer);
  });

  function cleanConfig(): LocalApiConfig {
    const plain = $state.snapshot(draft);
    return {
      ...plain,
      port: Math.max(1024, Math.min(65535, Number(plain.port) || 8787)),
      default_source_id: plain.default_source_id?.trim() || null,
      token: plain.token.trim(),
    };
  }

  function generateRandomToken() {
    const bytes = new Uint8Array(18);
    crypto.getRandomValues(bytes);
    const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    draft.token = `tk_${hex}`;
    draft.require_token = true;
  }

  async function saveOnly() {
    busy = true;
    try {
      liveStatus = await api.saveLocalApiConfig(cleanConfig());
      await onReload();
      notify(t(lang, "savedOk"));
    } catch (err) {
      notify(String(err), true);
    } finally {
      busy = false;
    }
  }

  async function toggleServer() {
    busy = true;
    try {
      if (liveStatus.running) {
        liveStatus = await api.stopLocalApi();
        notify("Local API server stopped");
      } else {
        liveStatus = await api.startLocalApi(cleanConfig());
        notify(`Local API listening on ${liveStatus.base_url}`);
      }
      await onReload();
    } catch (err) {
      notify(String(err), true);
    } finally {
      busy = false;
    }
  }

  async function copyText(value: string) {
    try {
      await writeClipboardText(value);
      notify(t(lang, "copiedOk"));
    } catch (err) {
      notify(String(err), true);
    }
  }

  let sampleBase = $derived(
    (draft.bind_host === "0.0.0.0" && liveStatus.lan_url) ||
      `http://127.0.0.1:${draft.port || 8787}`
  );
  let tokenPrefix = $derived(
    draft.require_token && draft.token.trim() ? `/${draft.token.trim()}` : ""
  );

  let snippet = $derived(
    (() => {
      const base = `${sampleBase}${tokenPrefix}`;
      if (activeLangTab === "js") {
        return `// Single Lookup\nconst res = await fetch("${base}/8.8.8.8");\nconsole.log(await res.json());\n\n// Batch Lookup\nconst batch = await fetch("${base}/batch", {\n  method: "POST",\n  headers: { "Content-Type": "application/json" },\n  body: JSON.stringify({ ips: ["8.8.8.8", "1.1.1.1", "github.com"] })\n});\nconsole.log(await batch.json());`;
      }
      if (activeLangTab === "python") {
        return `import requests\n\n# Single lookup\nprint(requests.get("${base}/8.8.8.8").json())\n\n# Reverse lookup (CIDRs for Iran)\nprint(requests.get("${base}/reverse", params={"field": "country", "query": "IR", "as_cidr": "true"}).json())`;
      }
      if (activeLangTab === "php") {
        return `<?php\n$info = json_decode(file_get_contents("${base}/8.8.8.8"), true);\nprint_r($info);`;
      }
      return `# Single IP or domain lookup\ncurl "${base}/8.8.8.8"\ncurl "${base}/github.com"\n\n# Bulk lookup\ncurl -X POST -H "Content-Type: application/json" \\\n  -d '{"ips":["8.8.8.8","1.1.1.1","2001:4860:4860::8888"]}' \\\n  "${base}/batch"\n\n# Reverse lookup (requires GeoForge V3 or CSV DB)\ncurl "${base}/reverse?field=country&query=IR&ip_version=v4&as_cidr=true"\n\n# Health check\ncurl "${sampleBase}/health"`;
    })()
  );

  function formatUptime(secs: number): string {
    if (secs < 60) return `${secs}s`;
    const m = Math.floor(secs / 60);
    const s = secs % 60;
    if (m < 60) return `${m}m ${s}s`;
    return `${Math.floor(m / 60)}h ${m % 60}m`;
  }
</script>

<div class="space-y-5">
  <!-- Live Status Banner -->
  <section class="glass-card p-5">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div class="flex items-start gap-3.5">
        <div
          class="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl {liveStatus.running
            ? 'bg-emerald-500/15 text-emerald-500'
            : 'bg-slate-500/15 text-slate-400'}"
        >
          <Server class="h-5 w-5" />
        </div>
        <div>
          <div class="flex flex-wrap items-center gap-2">
            <h2 class="text-base font-semibold">{t(lang, "localApiTitle")}</h2>
            <span
              class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-xs font-medium {liveStatus.running
                ? 'bg-emerald-500/15 text-emerald-500'
                : 'bg-slate-500/15 text-slate-400'}"
            >
              <span class="h-1.5 w-1.5 rounded-full {liveStatus.running ? 'bg-emerald-500 animate-pulse' : 'bg-slate-400'}"></span>
              {liveStatus.running ? t(lang, "serverRunning") : t(lang, "serverStopped")}
            </span>
          </div>
          <p class="mt-1 text-xs text-slate-500 dark:text-slate-400">{t(lang, "localApiDesc")}</p>
        </div>
      </div>

      <button
        type="button"
        disabled={busy}
        onclick={toggleServer}
        class={liveStatus.running
          ? "inline-flex items-center justify-center gap-2 rounded-xl bg-rose-600 px-5 py-2 text-sm font-medium text-white shadow-sm transition hover:bg-rose-500"
          : "btn-primary px-5"}
      >
        {#if liveStatus.running}
          <Square class="h-4 w-4" />
          {t(lang, "stopServer")}
        {:else}
          <Play class="h-4 w-4" />
          {t(lang, "startServer")}
        {/if}
      </button>
    </div>

    {#if liveStatus.running}
      <div class="mt-4 grid gap-3 border-t border-slate-200/70 pt-4 sm:grid-cols-3 dark:border-slate-800/80">
        <div class="rounded-xl border border-slate-200/70 px-3.5 py-2.5 text-xs dark:border-slate-800">
          <div class="text-slate-500">Localhost Endpoint</div>
          <div class="mt-1 flex items-center justify-between gap-2 font-mono font-semibold text-sky-500" dir="ltr">
            <span class="truncate">{liveStatus.base_url}{tokenPrefix}</span>
            <button type="button" onclick={() => copyText(`${liveStatus.base_url}${tokenPrefix}`)} class="shrink-0 text-slate-400 hover:text-sky-400">
              <Copy class="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div class="rounded-xl border border-slate-200/70 px-3.5 py-2.5 text-xs dark:border-slate-800">
          <div class="flex items-center gap-1.5 text-slate-500">
            <Wifi class="h-3.5 w-3.5" />
            <span>LAN Network Endpoint</span>
          </div>
          {#if liveStatus.lan_url}
            <div class="mt-1 flex items-center justify-between gap-2 font-mono font-semibold text-emerald-500" dir="ltr">
              <span class="truncate">{liveStatus.lan_url}{tokenPrefix}</span>
              <button type="button" onclick={() => copyText(`${liveStatus.lan_url}${tokenPrefix}`)} class="shrink-0 text-slate-400 hover:text-emerald-400">
                <Copy class="h-3.5 w-3.5" />
              </button>
            </div>
          {:else}
            <div class="mt-1 text-slate-400">Localhost only (switch Bind to 0.0.0.0 for LAN)</div>
          {/if}
        </div>

        <div class="rounded-xl border border-slate-200/70 px-3.5 py-2.5 text-xs dark:border-slate-800">
          <div class="flex items-center gap-1.5 text-slate-500">
            <Activity class="h-3.5 w-3.5" />
            <span>Live Telemetry</span>
          </div>
          <div class="mt-1 font-mono font-semibold">
            {liveStatus.requests_served} reqs • {formatUptime(liveStatus.uptime_secs)}
          </div>
        </div>
      </div>
    {/if}
  </section>

  <!-- Configuration & Snippets -->
  <div class="grid gap-5 lg:grid-cols-12">
    <section class="glass-card min-w-0 p-5 lg:col-span-5 space-y-4">
      <h3 class="text-sm font-semibold">Server Configuration</h3>

      <div class="grid gap-3 sm:grid-cols-2">
        <div>
          <label for="lapi-bind" class="mb-1 block text-xs text-slate-500">Bind Interface</label>
          <select id="lapi-bind" bind:value={draft.bind_host} class="input-base text-xs">
            <option value="127.0.0.1">127.0.0.1 (This PC only)</option>
            <option value="0.0.0.0">0.0.0.0 (All / LAN Network)</option>
          </select>
        </div>

        <div>
          <label for="lapi-port" class="mb-1 block text-xs text-slate-500">Port (1024–65535)</label>
          <input id="lapi-port" type="number" min="1024" max="65535" bind:value={draft.port} dir="ltr" class="input-base font-mono text-xs" />
        </div>
      </div>

      <div>
        <label for="lapi-source" class="mb-1 block text-xs text-slate-500">Default Data Source (can also override via ?source=id)</label>
        <select id="lapi-source" bind:value={draft.default_source_id} class="input-base text-xs">
          <option value="">Auto (prefer active Offline DB)</option>
          {#each providers as p}
            <option value={p.id}>{p.name} ({p.id})</option>
          {/each}
        </select>
      </div>

      <div class="space-y-2.5 rounded-xl border border-slate-200/80 p-3.5 dark:border-slate-800">
        <label class="flex cursor-pointer items-center gap-2 text-xs font-medium">
          <input type="checkbox" bind:checked={draft.require_token} class="h-4 w-4 accent-sky-600" />
          <span>Require API Token (Path / Query / Header / Bearer)</span>
        </label>

        {#if draft.require_token}
          <div class="flex gap-2">
            <input
              aria-label="Local API token"
              type="text"
              bind:value={draft.token}
              dir="ltr"
              placeholder="tk_..."
              class="input-base py-1.5 font-mono text-xs"
            />
            <button type="button" onclick={generateRandomToken} class="btn-secondary shrink-0 py-1.5 text-xs">
              <KeyRound class="h-3.5 w-3.5" />
              {t(lang, "generateToken")}
            </button>
          </div>
        {/if}
      </div>

      <div class="space-y-2 text-xs">
        <label class="flex cursor-pointer items-center gap-2">
          <input type="checkbox" bind:checked={draft.cors_enabled} class="h-4 w-4 accent-sky-600" />
          <span>Enable CORS headers (Access-Control-Allow-Origin: *)</span>
        </label>
        <label class="flex cursor-pointer items-center gap-2">
          <input type="checkbox" bind:checked={draft.auto_start} class="h-4 w-4 accent-sky-600" />
          <span>Auto-start Local API Server when GeoForge Studio launches</span>
        </label>
      </div>

      <button type="button" disabled={busy} onclick={saveOnly} class="btn-primary w-full text-xs">
        <Save class="h-3.5 w-3.5" />
        {t(lang, "saveSettings")}
      </button>
    </section>

    <section class="glass-card min-w-0 p-5 lg:col-span-7 space-y-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h3 class="text-sm font-semibold">{t(lang, "liveExamples")}</h3>
        <div class="flex items-center gap-1.5">
          {#each ["curl", "js", "python", "php"] as tab}
            <button
              type="button"
              onclick={() => (activeLangTab = tab as "curl" | "js" | "python" | "php")}
              class="rounded-lg px-2.5 py-1 text-xs font-medium uppercase transition {activeLangTab === tab
                ? 'bg-sky-500/20 text-sky-500'
                : 'text-slate-500 hover:bg-slate-500/10'}"
            >
              {tab}
            </button>
          {/each}
          <button type="button" onclick={() => copyText(snippet)} class="btn-secondary px-2.5 py-1 text-xs">
            <Copy class="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <pre
        dir="ltr"
        class="max-h-80 overflow-auto rounded-xl border border-slate-200 bg-slate-950 p-4 font-mono text-xs leading-relaxed text-emerald-300 dark:border-slate-800"
      >{snippet}</pre>

      <div class="rounded-xl border border-slate-200/70 p-3 text-[11px] text-slate-500 dark:border-slate-800 dark:text-slate-400">
        Compatible with the official <strong>GeoForge SDKs</strong> (JS, Python, PHP): simply set
        <code class="font-mono text-sky-500" dir="ltr">baseUrl = "{sampleBase}"</code>
        and optional token. Works completely offline using your zero-copy GeoForge V3, MMDB, IP2Location, or CSV databases!
      </div>
    </section>
  </div>
</div>