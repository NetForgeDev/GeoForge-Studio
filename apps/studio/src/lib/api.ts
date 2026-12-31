import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  readText as pluginReadClipboard,
  writeText as pluginWriteClipboard,
} from "@tauri-apps/plugin-clipboard-manager";
import type {
  ApiProviderConfig,
  AppSettings,
  AppUpdateInfo,
  AppUpdateProgress,
  DbUpdateBatchResult,
  DetectedIp,
  DnsConfig,
  DnsTestResult,
  DownloadProgress,
  FirewallExportFormat,
  GeoForgeModuleSelection,
  GeoRecord,
  LocalApiConfig,
  LocalApiStatus,
  ProviderMeta,
  ReverseQuery,
  ReverseResult,
  StudioSnapshot,
  UpdateCheckResult,
} from "./types";

export const api = {
  getStudioState: () => invoke<StudioSnapshot>("get_studio_state"),
  checkAppUpdate: () => invoke<AppUpdateInfo>("check_app_update"),
  detectMyIp: (viaProxy = false) => invoke<DetectedIp>("detect_my_ip", { viaProxy }),
  installAppUpdate: () => invoke<string>("install_app_update"),
  lookupMulti: (query: string, sourceIds: string[]) =>
    invoke<GeoRecord[]>("lookup_multi", { query, sourceIds }),
  lookupBatch: (queries: string[], sourceId: string) =>
    invoke<GeoRecord[]>("lookup_batch", { queries, sourceId }),
  extractTargets: (text: string) => invoke<string[]>("extract_targets", { text }),
  reverseLookup: (sourceId: string, query: ReverseQuery) =>
    invoke<ReverseResult>("reverse_lookup", { sourceId, query }),
  exportReverseRules: (result: ReverseResult, format: FirewallExportFormat) =>
    invoke<string>("export_reverse_rules", { result, format }),
  exportRecordsCsv: (records: GeoRecord[]) =>
    invoke<string>("export_records_to_csv", { records }),
  addOfflineDb: (name: string, path: string) =>
    invoke<ProviderMeta>("add_offline_db", { name, path }),
  toggleOfflineDb: (id: string, enabled: boolean) =>
    invoke<void>("toggle_offline_db", { id, enabled }),
  removeOfflineDb: (id: string, deleteFiles: boolean) =>
    invoke<void>("remove_offline_db", { id, deleteFiles }),
  saveApiProvider: (config: ApiProviderConfig) =>
    invoke<ProviderMeta>("save_api_provider", { config }),
  deleteApiProvider: (id: string) => invoke<void>("delete_api_provider", { id }),
  testApiProvider: (config: ApiProviderConfig, testIp: string) =>
    invoke<GeoRecord>("test_api_provider", { config, testIp }),
  checkCatalogUpdate: (entryId: string) =>
    invoke<UpdateCheckResult>("check_catalog_update", { entryId }),
  checkAllDbUpdates: (force = false) =>
    invoke<DbUpdateBatchResult>("check_all_db_updates", { force }),
  downloadCatalogDb: (
    entryId: string,
    token?: string | null,
    modules?: GeoForgeModuleSelection | null
  ) =>
    invoke("download_catalog_db", {
      entryId,
      token: token || null,
      modules: modules || null,
    }),
  saveSettings: (settings: AppSettings) => invoke<void>("save_settings", { settings }),
  testDns: (dns: DnsConfig, proxy: string | null, host: string, proxyRemoteDns?: boolean) =>
    invoke<DnsTestResult>("test_dns", {
      dns,
      proxy,
      host,
      proxyRemoteDns: proxyRemoteDns ?? null,
    }),
  getLocalApiStatus: () => invoke<LocalApiStatus>("get_local_api_status"),
  saveLocalApiConfig: (config: LocalApiConfig) =>
    invoke<LocalApiStatus>("save_local_api_config", { config }),
  startLocalApi: (config?: LocalApiConfig | null) =>
    invoke<LocalApiStatus>("start_local_api", { config: config ?? null }),
  stopLocalApi: () => invoke<LocalApiStatus>("stop_local_api"),
  writeTextFile: (path: string, content: string) =>
    invoke<void>("write_text_file", { path, content }),
  onDownloadProgress: (cb: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
    listen<DownloadProgress>("db-download-progress", (e) => cb(e.payload)),
  onAppUpdateProgress: (cb: (p: AppUpdateProgress) => void): Promise<UnlistenFn> =>
    listen<AppUpdateProgress>("app-update-progress", (e) => cb(e.payload)),
};

export async function pickLocalPath(directory: boolean): Promise<string | null> {
  const picked = await open({
    directory,
    multiple: false,
    filters: directory
      ? undefined
      : [{ name: "GeoIP Databases", extensions: ["zip", "mmdb", "bin", "csv", "tsv", "txt"] }],
  });
  return typeof picked === "string" ? picked : null;
}

export async function saveTextWithDialog(defaultName: string, content: string): Promise<boolean> {
  const path = await save({ defaultPath: defaultName });
  if (!path) return false;
  await api.writeTextFile(path, content);
  return true;
}

export async function openExternalUrl(url: string): Promise<void> {
  try {
    await invoke<void>("open_external_url", { url });
    return;
  } catch {}
  try {
    await openUrl(url);
  } catch {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export interface ClipboardReadResult {
  text: string;
  error?: string;
}

export async function readClipboardText(): Promise<ClipboardReadResult> {
  const errors: string[] = [];

  try {
    const val = await invoke<string>("read_clipboard_text");
    return { text: val ?? "" };
  } catch (e) {
    errors.push(String(e));
  }

  try {
    const val = await pluginReadClipboard();
    if (val) return { text: val };
  } catch (e) {
    errors.push(String(e));
  }

  try {
    const val = await navigator.clipboard.readText();
    if (val) return { text: val };
  } catch (e) {
    errors.push(String(e));
  }

  const realError = errors.find(
    (msg) =>
      !msg.toLowerCase().includes("empty") &&
      !msg.toLowerCase().includes("not available in the requested format")
  );
  return { text: "", error: realError };
}

export async function writeClipboardText(text: string): Promise<void> {
  try {
    await pluginWriteClipboard(text);
    return;
  } catch {}
  try {
    await invoke<void>("write_clipboard_text", { text });
    return;
  } catch {}
  await navigator.clipboard.writeText(text);
}

export function formatLatency(us?: number | null): string {
  if (us === undefined || us === null) return "—";
  if (us < 1000) return `${us} µs`;
  return `${(us / 1000).toFixed(1)} ms`;
}

export function formatBytes(bytes?: number | null): string {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val.toFixed(idx === 0 ? 0 : 1)} ${units[idx]}`;
}