<script lang="ts">
  import { Plus, Save, Play, Trash2, ClipboardPaste, X } from "@lucide/svelte";
  import { api, formatLatency, readClipboardText } from "../lib/api";
  import { t, type Lang } from "../lib/i18n";
  import type { ApiAuth, ApiProviderConfig, GeoRecord } from "../lib/types";
  import ConfirmModal from "./ConfirmModal.svelte";

  let {
    lang,
    apiProviders,
    onReload,
    notify,
  }: {
    lang: Lang;
    apiProviders: ApiProviderConfig[];
    onReload: () => Promise<void>;
    notify: (msg: string, isError?: boolean) => void;
  } = $props();

  let draft = $state<ApiProviderConfig | null>(null);
  let testIp = $state("8.8.8.8");
  let testResult = $state<GeoRecord | null>(null);
  let testing = $state(false);
  let confirmDeleteOpen = $state(false);

  function cloneProvider(cfg: ApiProviderConfig): ApiProviderConfig {
    return structuredClone($state.snapshot(cfg));
  }

  $effect(() => {
    if (!draft && apiProviders.length > 0) {
      draft = cloneProvider(apiProviders[0]);
    }
  });

  function selectProfile(cfg: ApiProviderConfig) {
    draft = cloneProvider(cfg);
    testResult = null;
  }

  function createNew() {
    draft = {
      id: "",
      name: "Custom GeoIP API",
      enabled: true,
      url_template: "https://api.example.com/geo/{ip}",
      method: "GET",
      auth: { type: "none" },
      headers: {},
      body_template: null,
      batch: null,
      timeout_ms: 8000,
      proxy: null,
      mapping: {
        ip: "ip",
        country: "country",
        country_code: "country_code",
        region: "region",
        city: "city",
        timezone: "timezone",
        asn: "asn",
        isp: "isp",
      },
    };
    testResult = null;
  }

  function createGeoForgeWorker() {
    draft = {
      id: "geoforge-worker",
      name: "GeoForge Worker API",
      enabled: true,
      url_template: "https://geoforge.your-subdomain.workers.dev/{token}/{ip}",
      method: "GET",
      auth: { type: "path_token", token: "" },
      headers: {},
      body_template: null,
      batch: {
        url_template: "https://geoforge.your-subdomain.workers.dev/{token}/batch",
        style: "object_field",
        body_key: "ips",
        response_items_path: "results",
        max_items: 500,
      },
      timeout_ms: 8000,
      proxy: null,
      mapping: {
        success_path: "success",
        success_equals: "true",
        error_message_path: "message",
        ip: "ip",
        continent: "continent",
        continent_code: "continent_code",
        country: "country",
        country_code: "country_code",
        region: "region",
        city: "city",
        latitude: "latitude",
        longitude: "longitude",
        timezone: "timezone",
        asn: "asn",
        isp: "isp",
        is_datacenter: "is_datacenter",
      },
    };
    testResult = null;
  }

  async function pasteTestIp() {
    const res = await readClipboardText();
    const clip = res.text.trim();
    if (!clip) {
      notify(res.error ? `${t(lang, "clipboardEmpty")}: ${res.error}` : t(lang, "clipboardEmpty"), true);
      return;
    }
    testIp = clip;
  }

  function switchAuthType(kind: ApiAuth["type"]) {
    if (!draft) return;
    switch (kind) {
      case "none":
        draft.auth = { type: "none" };
        break;
      case "path_token":
        draft.auth = { type: "path_token", token: "" };
        break;
      case "query_param":
        draft.auth = { type: "query_param", key: "token", token: "" };
        break;
      case "header":
        draft.auth = { type: "header", name: "X-API-Key", value: "" };
        break;
      case "bearer":
        draft.auth = { type: "bearer", token: "" };
        break;
      case "basic":
        draft.auth = { type: "basic", username: "", password: "" };
        break;
    }
  }

  function sanitizeDraft(cfg: ApiProviderConfig): ApiProviderConfig {
    const plain = structuredClone($state.snapshot(cfg));
    const cleanMapping = { ...plain.mapping } as Record<string, string | null | undefined>;
    for (const key of Object.keys(cleanMapping)) {
      const val = cleanMapping[key];
      cleanMapping[key] = typeof val === "string" && val.trim() ? val.trim() : null;
    }
    return {
      ...plain,
      name: plain.name.trim(),
      url_template: plain.url_template.trim(),
      proxy: plain.proxy?.trim() || null,
      mapping: cleanMapping as ApiProviderConfig["mapping"],
    };
  }

  async function saveDraft() {
    if (!draft) return;
    try {
      const savedMeta = await api.saveApiProvider(sanitizeDraft(draft));
      draft.id = savedMeta.id;
      await onReload();
      notify(t(lang, "savedOk"));
    } catch (err) {
      notify(String(err), true);
    }
  }

  async function removeDraft() {
    confirmDeleteOpen = false;
    if (!draft?.id) return;
    try {
      await api.deleteApiProvider(draft.id);
      draft = null;
      await onReload();
      notify("API profile deleted");
    } catch (err) {
      notify(String(err), true);
    }
  }

  async function runTest() {
    if (!draft) return;
    testing = true;
    try {
      testResult = await api.testApiProvider(sanitizeDraft(draft), testIp);
    } catch (err) {
      notify(String(err), true);
    } finally {
      testing = false;
    }
  }

  function toggleBatchConfig(enabled: boolean) {
    if (!draft) return;
    draft.batch = enabled
      ? {
          url_template: draft.url_template.replace("{ip}", "batch"),
          style: "object_field",
          body_key: "ips",
          response_items_path: "results",
          max_items: 500,
        }
      : null;
  }
</script>

<div class="grid min-w-0 gap-5 lg:grid-cols-12">
  <div class="glass-card min-w-0 p-4 lg:col-span-4 space-y-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h2 class="text-sm font-semibold">{t(lang, "apisTitle")}</h2>
      <div class="flex flex-wrap gap-1.5">
        <button type="button" onclick={createGeoForgeWorker} class="btn-secondary shrink-0 whitespace-nowrap px-2.5 py-1.5 text-[11px]">
          {t(lang, "addGeoForgeWorker")}
        </button>
        <button type="button" onclick={createNew} class="btn-primary shrink-0 whitespace-nowrap px-3 py-1.5 text-xs">
          <Plus class="h-3.5 w-3.5" />
          {t(lang, "newApi")}
        </button>
      </div>
    </div>

    <div class="space-y-2">
      {#each apiProviders as p}
        <button
          type="button"
          onclick={() => selectProfile(p)}
          class="flex w-full items-center justify-between gap-2 rounded-xl border px-3 py-2.5 text-start text-xs transition {draft?.id === p.id
            ? 'border-sky-500 bg-sky-500/10'
            : 'border-slate-200 hover:bg-slate-50 dark:border-slate-800 dark:hover:bg-slate-800/60'}"
        >
          <div class="min-w-0 flex-1">
            <div class="truncate font-medium text-slate-900 dark:text-slate-100">{p.name}</div>
            <div class="truncate font-mono text-[11px] text-slate-500" dir="ltr">
              {p.url_template}
            </div>
          </div>
          <span class="h-2 w-2 shrink-0 rounded-full {p.enabled ? 'bg-emerald-500' : 'bg-slate-400'}"></span>
        </button>
      {/each}
    </div>
  </div>

  {#if draft}
    <div class="glass-card min-w-0 overflow-hidden p-5 lg:col-span-8 space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <label class="inline-flex items-center gap-2 text-xs font-medium">
          <input type="checkbox" bind:checked={draft.enabled} class="h-4 w-4 accent-sky-600" />
          {t(lang, "enabledInLookup")}
        </label>
        <div class="flex gap-2">
          {#if draft.id}
            <button type="button" onclick={() => (confirmDeleteOpen = true)} class="btn-danger">
              <Trash2 class="h-3.5 w-3.5" />
              {t(lang, "deleteBtn")}
            </button>
          {/if}
          <button type="button" onclick={saveDraft} class="btn-primary py-1.5 text-xs">
            <Save class="h-3.5 w-3.5" />
            {t(lang, "saveApi")}
          </button>
        </div>
      </div>

      <div class="grid gap-3 sm:grid-cols-2">
        <div>
          <label for="api-profile-name" class="mb-1 block text-xs text-slate-500">{t(lang, "profileNameLabel")}</label>
          <input id="api-profile-name" type="text" bind:value={draft.name} class="input-base text-xs" />
        </div>
        <div>
          <div class="mb-1 block text-xs text-slate-500">{t(lang, "httpMethodTimeoutLabel")}</div>
          <div class="flex gap-2">
            <select aria-label="HTTP Method" bind:value={draft.method} class="input-base w-28 text-xs">
              <option value="GET">GET</option>
              <option value="POST">POST</option>
            </select>
            <input aria-label="Timeout in milliseconds" type="number" bind:value={draft.timeout_ms} class="input-base text-xs" />
          </div>
        </div>
        <div class="sm:col-span-2">
          <label for="api-url-template" class="mb-1 block text-xs text-slate-500">{t(lang, "urlTemplateLabel")}</label>
          <input id="api-url-template" type="text" bind:value={draft.url_template} dir="ltr" class="input-base font-mono text-xs" />
        </div>
      </div>

      <div class="rounded-xl border border-slate-200 p-3.5 dark:border-slate-800 space-y-3">
        <div class="flex flex-wrap items-center gap-3">
          <span class="text-xs font-medium">{t(lang, "authModeLabel")}</span>
          <select
            aria-label="Auth Mode"
            value={draft.auth.type}
            onchange={(e) => switchAuthType(e.currentTarget.value as ApiAuth["type"])}
            class="input-base w-auto py-1 text-xs"
          >
            <option value="none">None</option>
            <option value="path_token">Path Token ({"{token}"})</option>
            <option value="query_param">Query Parameter</option>
            <option value="header">Custom Header</option>
            <option value="bearer">Bearer Token</option>
            <option value="basic">Basic Auth</option>
          </select>
        </div>

        {#if draft.auth.type === "path_token" || draft.auth.type === "bearer"}
          <input type="password" bind:value={draft.auth.token} placeholder="API Token" class="input-base text-xs" />
        {:else if draft.auth.type === "query_param"}
          <div class="grid gap-2 sm:grid-cols-2">
            <input type="text" bind:value={draft.auth.key} placeholder="Param name (e.g. token)" class="input-base text-xs" />
            <input type="password" bind:value={draft.auth.token} placeholder="Token value" class="input-base text-xs" />
          </div>
        {:else if draft.auth.type === "header"}
          <div class="grid gap-2 sm:grid-cols-2">
            <input type="text" bind:value={draft.auth.name} placeholder="Header (e.g. X-API-Key)" class="input-base text-xs" />
            <input type="password" bind:value={draft.auth.value} placeholder="Header value" class="input-base text-xs" />
          </div>
        {:else if draft.auth.type === "basic"}
          <div class="grid gap-2 sm:grid-cols-2">
            <input type="text" bind:value={draft.auth.username} placeholder="Account ID / Username" class="input-base text-xs" />
            <input type="password" bind:value={draft.auth.password} placeholder="License Key / Password" class="input-base text-xs" />
          </div>
        {/if}
      </div>

      <details class="rounded-xl border border-slate-200 p-3.5 dark:border-slate-800">
        <summary class="cursor-pointer text-xs font-semibold">{t(lang, "jsonMappingSummary")}</summary>
        <div class="mt-3 grid gap-2.5 sm:grid-cols-3 text-xs" dir="ltr">
          <label>Country Code <input bind:value={draft.mapping.country_code} class="input-base mt-1 py-1 font-mono text-xs" /></label>
          <label>Country Name <input bind:value={draft.mapping.country} class="input-base mt-1 py-1 font-mono text-xs" /></label>
          <label>Region <input bind:value={draft.mapping.region} class="input-base mt-1 py-1 font-mono text-xs" /></label>
          <label>City <input bind:value={draft.mapping.city} class="input-base mt-1 py-1 font-mono text-xs" /></label>
          <label>ASN <input bind:value={draft.mapping.asn} class="input-base mt-1 py-1 font-mono text-xs" /></label>
          <label>ISP / Org <input bind:value={draft.mapping.isp} class="input-base mt-1 py-1 font-mono text-xs" /></label>
          <label>Timezone <input bind:value={draft.mapping.timezone} class="input-base mt-1 py-1 font-mono text-xs" /></label>
          <label>Latitude <input bind:value={draft.mapping.latitude} class="input-base mt-1 py-1 font-mono text-xs" /></label>
          <label>Longitude <input bind:value={draft.mapping.longitude} class="input-base mt-1 py-1 font-mono text-xs" /></label>
        </div>
      </details>

      <details class="rounded-xl border border-slate-200 p-3.5 dark:border-slate-800">
        <summary class="cursor-pointer text-xs font-semibold">{t(lang, "batchProxySummary")}</summary>
        <div class="mt-3 space-y-3 text-xs">
          <label class="inline-flex items-center gap-2">
            <input
              type="checkbox"
              checked={!!draft.batch}
              onchange={(e) => toggleBatchConfig(e.currentTarget.checked)}
              class="accent-sky-600"
            />
            {t(lang, "enableBatchLabel")}
          </label>

          {#if draft.batch}
            <div class="grid gap-2.5 sm:grid-cols-2" dir="ltr">
              <label class="sm:col-span-2">
                Batch URL Template
                <input bind:value={draft.batch.url_template} class="input-base mt-1 py-1 font-mono text-xs" />
              </label>
              <label>
                Request Body Style
                <select bind:value={draft.batch.style} class="input-base mt-1 py-1 text-xs">
                  <option value="object_field">JSON Object (&#123;"ips": [...]&#125;)</option>
                  <option value="raw_array">Raw JSON Array ([...])</option>
                </select>
              </label>
              <label>
                Max Items / Request
                <input type="number" bind:value={draft.batch.max_items} class="input-base mt-1 py-1 font-mono text-xs" />
              </label>
              <label>
                Body Field Key
                <input bind:value={draft.batch.body_key} class="input-base mt-1 py-1 font-mono text-xs" />
              </label>
              <label>
                Response Items Path
                <input bind:value={draft.batch.response_items_path} placeholder="results" class="input-base mt-1 py-1 font-mono text-xs" />
              </label>
            </div>
          {/if}

          <div dir="ltr">
            <label>
              Per-API Proxy Override (optional)
              <input bind:value={draft.proxy} placeholder="socks5h://127.0.0.1:10808" class="input-base mt-1 py-1 font-mono text-xs" />
            </label>
          </div>
        </div>
      </details>

      <div class="border-t border-slate-200 pt-3 dark:border-slate-800 space-y-3">
        <div class="flex flex-wrap gap-2">
          <div class="relative min-w-0 flex-1 sm:max-w-56" dir="ltr">
            <input
              aria-label="Test IP"
              type="text"
              bind:value={testIp}
              dir="ltr"
              class="input-base {testIp ? 'pe-14' : 'pe-9'} py-1.5 font-mono text-xs"
            />
            <div class="absolute top-1/2 end-1.5 flex -translate-y-1/2 items-center gap-0.5">
              {#if testIp}
                <button
                  type="button"
                  onclick={() => (testIp = "")}
                  title={t(lang, "clearBtn")}
                  aria-label={t(lang, "clearBtn")}
                  class="rounded-lg p-1 text-slate-400 transition hover:bg-rose-500/15 hover:text-rose-500"
                >
                  <X class="h-3.5 w-3.5" />
                </button>
              {/if}
              <button
                type="button"
                onclick={pasteTestIp}
                title={t(lang, "pasteBtn")}
                aria-label={t(lang, "pasteBtn")}
                class="rounded-lg p-1 text-slate-400 transition hover:bg-slate-500/15 hover:text-sky-500"
              >
                <ClipboardPaste class="h-3.5 w-3.5" />
              </button>
            </div>
          </div>
          <button type="button" onclick={runTest} disabled={testing} class="btn-secondary py-1.5 text-xs">
            <Play class="h-3.5 w-3.5 text-emerald-500" />
            {testing ? "..." : t(lang, "testApi")}
          </button>
        </div>
        {#if testResult}
          <pre dir="ltr" class="max-h-48 max-w-full overflow-auto rounded-xl bg-slate-950 p-3 font-mono text-[11px] text-emerald-300">
{JSON.stringify({ ...testResult, latency: formatLatency(testResult.latency_us) }, null, 2)}</pre>
        {/if}
      </div>
    </div>
  {/if}
</div>

<ConfirmModal
  open={confirmDeleteOpen}
  title={t(lang, "confirmDeleteApiTitle")}
  message={`${t(lang, "confirmDeleteApiMsg")} (${draft?.name ?? ""})`}
  confirmLabel={t(lang, "deleteBtn")}
  cancelLabel={t(lang, "cancelBtn")}
  onConfirm={removeDraft}
  onCancel={() => (confirmDeleteOpen = false)}
/>