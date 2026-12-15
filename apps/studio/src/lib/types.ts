export type IpType = "IPv4" | "IPv6";

export interface GeoRecord {
  success: boolean;
  source_id: string;
  ip?: string | null;
  query: string;
  type?: IpType | null;
  continent?: string | null;
  continent_code?: string | null;
  country?: string | null;
  country_code?: string | null;
  flag?: string | null;
  region?: string | null;
  city?: string | null;
  latitude?: number | null;
  longitude?: number | null;
  timezone?: string | null;
  asn?: string | null;
  isp?: string | null;
  is_datacenter?: boolean | null;
  latency_us?: number | null;
  message?: string | null;
}

export interface ProviderCapabilities {
  ipv4: boolean;
  ipv6: boolean;
  country: boolean;
  asn: boolean;
  state: boolean;
  city: boolean;
  reverse: boolean;
  batch: boolean;
}

export type ProviderKind =
  | "geo_forge_v3"
  | "max_mind_mmdb"
  | "ip2_location_bin"
  | "csv"
  | "http_api";

export interface ProviderMeta {
  id: string;
  name: string;
  kind: ProviderKind;
  capabilities: ProviderCapabilities;
  version?: string | null;
  location?: string | null;
}

export interface OfflineDbConfig {
  id: string;
  name: string;
  path: string;
  enabled: boolean;
  version?: string | null;
  catalog_id?: string | null;
  modules?: GeoForgeModuleSelection | null;
}

export interface LookupHistoryItem {
  id: string;
  query: string;
  ip?: string | null;
  country_code?: string | null;
  country?: string | null;
  city?: string | null;
  asn?: string | null;
  isp?: string | null;
  sources_count: number;
  success_count: number;
  fastest_us?: number | null;
  timestamp: number;
  records?: GeoRecord[];
}

export interface LocalApiConfig {
  bind_host: string;
  port: number;
  default_source_id?: string | null;
  require_token: boolean;
  token: string;
  cors_enabled: boolean;
  auto_start: boolean;
}

export interface LocalApiStatus {
  running: boolean;
  bind_host: string;
  port: number;
  base_url: string;
  lan_url?: string | null;
  requests_served: number;
  uptime_secs: number;
  active_source?: string | null;
}

export type ApiAuth =
  | { type: "none" }
  | { type: "path_token"; token: string }
  | { type: "query_param"; key: string; token: string }
  | { type: "header"; name: string; value: string }
  | { type: "bearer"; token: string }
  | { type: "basic"; username: string; password: string };

export interface BatchConfig {
  url_template: string;
  style: "object_field" | "raw_array";
  body_key: string;
  response_items_path?: string | null;
  max_items: number;
}

export interface ResponseMapping {
  success_path?: string | null;
  success_equals?: string | null;
  error_message_path?: string | null;
  ip?: string | null;
  continent?: string | null;
  continent_code?: string | null;
  country?: string | null;
  country_code?: string | null;
  region?: string | null;
  city?: string | null;
  latitude?: string | null;
  longitude?: string | null;
  lat_lon_csv?: string | null;
  timezone?: string | null;
  asn?: string | null;
  isp?: string | null;
  is_datacenter?: string | null;
}

export interface ApiProviderConfig {
  id: string;
  name: string;
  enabled: boolean;
  url_template: string;
  method: "GET" | "POST";
  auth: ApiAuth;
  headers: Record<string, string>;
  body_template?: string | null;
  batch?: BatchConfig | null;
  timeout_ms: number;
  proxy?: string | null;
  mapping: ResponseMapping;
}

export type ReverseField = "country" | "asn" | "isp" | "state" | "timezone" | "city";
export type ReverseIpVersion = "both" | "v4" | "v6";

export interface ReverseQuery {
  field: ReverseField;
  query: string;
  ip_version: ReverseIpVersion;
  as_cidr: boolean;
  limit: number;
}

export interface IpRange {
  start: string;
  end: string;
}

export interface ReverseResult {
  success: boolean;
  source_id: string;
  field: ReverseField;
  query: string;
  ipv4_count: number;
  ipv6_count: number;
  ipv4: IpRange[] | string[];
  ipv6: IpRange[] | string[];
  latency_us: number;
}

export type FirewallExportFormat =
  | { format: "plain_list" }
  | { format: "json" }
  | { format: "csv" }
  | { format: "mikro_tik"; list_name: string }
  | { format: "nginx"; action: string }
  | { format: "iptables"; chain: string; target: string }
  | { format: "nftables"; table: string; set_name: string }
  | { format: "sing_box" };

export type DbSourceKind =
  | { type: "git_hub_release"; repo: string; asset_name: string }
  | { type: "direct_url"; url: string };

export interface DbCatalogEntry {
  id: string;
  name: string;
  description: string;
  source: DbSourceKind;
  format: string;
  target_name: string;
  requires_token: boolean;
  token_hint?: string | null;
  supports_modular_select: boolean;
}

export interface GeoForgeModuleSelection {
  ipv4: boolean;
  ipv6: boolean;
  country: boolean;
  asn: boolean;
  state: boolean;
  city: boolean;
  reverse_indexes: boolean;
}

export interface UpdateCheckResult {
  repo: string;
  local_version?: string | null;
  remote_version: string;
  update_available: boolean;
  published_at?: string | null;
  release_notes?: string | null;
  download_url: string;
  asset_size_bytes: number;
}

export interface DownloadProgress {
  entry_id: string;
  phase: "resolving" | "downloading" | "extracting" | "finalizing" | "completed";
  downloaded_bytes: number;
  total_bytes?: number | null;
  percent?: number | null;
}

export type ThemeId = "midnight" | "oled" | "nord" | "emerald" | "light";
export type DnsProtocol = "system" | "udp" | "tcp" | "dot" | "doh";
export type DnsIpPreference = "v4_first" | "v6_first" | "v4_only" | "v6_only";
export type DbUpdateMode = "off" | "notify" | "auto_update";

export interface InstalledDbUpdate {
  entry_id: string;
  name: string;
  local_version?: string | null;
  remote_version: string;
  update_available: boolean;
  asset_size_bytes: number;
  published_at?: string | null;
  modules?: GeoForgeModuleSelection | null;
}

export interface DbUpdateBatchResult {
  checked: boolean;
  checked_at_epoch: number;
  updates: InstalledDbUpdate[];
}

export interface DnsConfig {
  protocol: DnsProtocol;
  server: string;
  tls_server_name?: string | null;
  use_proxy: boolean;
  ip_preference: DnsIpPreference;
  timeout_ms: number;
}

export interface DnsTestResult {
  host: string;
  ip: string;
  latency_ms: number;
}

export interface DetectedIp {
  ip: string;
  method: string;
}

export interface AppSettings {
  language: "en" | "fa";
  theme: ThemeId | "dark";
  proxy?: string | null;
  proxy_remote_dns: boolean;
  doh_url: string;
  dns: DnsConfig;
  auto_check_updates: boolean;
  history_limit: number;
  custom_my_ip_url?: string | null;
  db_update_mode: DbUpdateMode;
  db_update_interval_hours: number;
  last_db_check_epoch: number;
}

export type InstallStrategy = "auto_restart" | "run_installer" | "open_release";

export interface AppUpdateInfo {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  published_at?: string | null;
  release_notes?: string | null;
  release_url: string;
  asset_name?: string | null;
  asset_url?: string | null;
  asset_size_bytes?: number | null;
  install_strategy: InstallStrategy;
}

export interface AppUpdateProgress {
  phase: "downloading" | "verifying" | "installing" | "restarting";
  downloaded_bytes: number;
  total_bytes?: number | null;
  percent?: number | null;
}

export interface StudioSnapshot {
  providers: ProviderMeta[];
  offline_dbs: OfflineDbConfig[];
  api_providers: ApiProviderConfig[];
  load_errors: Record<string, string>;
  catalog: DbCatalogEntry[];
  settings: AppSettings;
  local_api: LocalApiConfig;
  local_api_status: LocalApiStatus;
  databases_dir: string;
  is_mobile: boolean;
  is_portable: boolean;
  app_version: string;
  os: string;
}