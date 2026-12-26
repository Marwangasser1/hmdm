export interface AppInfo {
  name: string;
  full_name: string;
  version: string;
  pipe_name: string;
  is_portable?: boolean;
}

export interface AppUpdateCheckResult {
  status: 'up_to_date' | 'available' | 'no_release_yet' | 'error';
  current_version: string;
  latest_version: string | null;
  notes: string | null;
  pub_date: string | null;
  is_portable: boolean;
  action: 'in_app_install' | 'open_release_page' | 'none';
  release_url: string;
  message: string | null;
}

export interface AppUpdateProgressPayload {
  phase: 'downloading' | 'pausing_downloads' | 'installing' | string;
  downloaded_bytes: number;
  total_bytes: number | null;
  message: string | null;
}

export interface ToolEntry {
  version: string;
  archive_type: string;
  url: string;
  sha256: string;
  entrypoint: string;
}

export interface ToolsManifest {
  schema_version: number;
  tools: Record<string, ToolEntry>;
}

export interface IpcEventPayload {
  id: number;
  source: string;
  tab_url: string | null;
  timestamp_ms: number;
}

export type ToolStatus =
  | { state: 'missing' }
  | { state: 'installed'; version: string; entrypoint_path: string }
  | { state: 'corrupted'; version: string; reason: string };

export interface VisualNsfwStatus {
  runtime_installed: boolean;
  model_installed: boolean;
  ready: boolean;
  runtime_path: string;
  model_path: string;
  total_size_mb_hint: number;
}

export interface SegmentView {
  segment_index: number;
  start_byte?: number;
  end_byte?: number | null;
  downloaded_bytes?: number;
  state: 'pending' | 'active' | 'completed' | 'failed';
}

export type PostActionId =
  | 'none'
  | 'open_file'
  | 'open_folder'
  | 'lock'
  | 'sleep'
  | 'hibernate'
  | 'shutdown';

export interface DownloadItem {
  id: number;
  filename: string;
  url: string;
  page_url?: string | null;
  save_path: string;
  category_id: string | null;
  format_preset: string;
  format_selector?: string | null;
  status: 'queued' | 'downloading' | 'paused' | 'completed' | 'failed' | 'needs_refresh';
  total_bytes: number | null;
  downloaded_bytes: number;
  speed_bytes_per_sec?: number | null;
  eta_seconds?: number | null;
  error_code?: string | null;
  error_message?: string | null;
  segments: SegmentView[];
  segment_speeds?: number[];
  phase?: string | null;
  // v0.3 extended fields
  queue_id?: string | null;
  max_connections_override?: number | null;
  post_action?: string | null;
  av_scan_status?: 'pending' | 'clean' | 'threat_detected' | 'skipped' | 'error' | null;
  av_scan_detail?: string | null;
  source_kind?: 'direct' | 'hls' | 'dash' | 'platform' | 'torrent';
  torrent_info_hash?: string | null;
  torrent_stop_seeding?: boolean;
  peers_live?: number | null;
  upload_speed_bps?: number | null;
  supports_range?: boolean;
}

export interface DownloadProgressPayload {
  download_id: number;
  status: DownloadItem['status'];
  downloaded_bytes: number;
  total_bytes: number | null;
  speed_bytes_per_sec: number | null;
  eta_seconds: number | null;
  segments: SegmentView[];
  segment_speeds?: number[];
  phase?: string | null;
  error_code: string | null;
  error_message: string | null;
  peers_live?: number | null;
  upload_speed_bps?: number | null;
}

export interface DownloadCompletedPayload {
  download_id: number;
  filename: string;
  save_path: string;
}

export interface ToolsBootstrapState {
  phase: string;
  current_tool: string | null;
  completed: number;
  total: number;
  message: string | null;
}

export interface DriveSpaceInfo {
  letter: string;
  root: string;
  free_bytes: number;
  total_bytes: number;
  filesystem?: string | null;
}

export interface ProbedVideoFormat {
  id: string;
  label: string;
  container: string;
  height: number | null;
  fps: number | null;
  vcodec: string | null;
  acodec: string | null;
  filesize_bytes: number | null;
  is_audio_only: boolean;
  yt_dlp_selector: string;
  video_stream_url: string | null;
  audio_stream_url: string | null;
  stream_headers: Record<string, string>;
  is_fast_direct_eligible: boolean;
}

export interface TorrentFileItem {
  index: number;
  path: string;
  length: number;
}

export interface TorrentProbeInfo {
  name: string;
  info_hash: string;
  total_bytes: number;
  files: TorrentFileItem[];
}

export interface UrlProbeResult {
  route: 'rust_http' | 'yt_dlp' | 'm3u8_dl' | 'torrent';
  suggested_filename: string;
  category_id: string | null;
  title: string | null;
  duration_secs: number | null;
  total_bytes: number | null;
  supports_range: boolean;
  content_type: string | null;
  is_drm: boolean;
  formats: ProbedVideoFormat[];
  probe_error: string | null;
  torrent_info?: TorrentProbeInfo | null;
}

export interface OpenDownloadDialogPayload {
  download_id: number | null;
  url: string;
  page_url: string | null;
  title: string | null;
  filename: string | null;
  source_kind: string | null;
}

export interface QueueRecord {
  id: string;
  name: string;
  max_concurrent: number;
  schedule_enabled: boolean;
  start_time: string | null;
  stop_time: string | null;
  post_action: string | null;
  days_mask: number;
  retry_count: number;
  move_failed_to_end: boolean;
}

export interface SiteConnectionRecord {
  host: string;
  max_connections: number;
  consecutive_ok: number;
  updated_at: number;
}

export type ProxyMode = 'system' | 'direct' | 'manual';
export type ProxyScheme = 'http' | 'https' | 'socks5';

export interface ProxySettingsDto {
  mode: ProxyMode;
  scheme: ProxyScheme;
  host: string;
  port: number;
  username: string | null;
  has_password: boolean;
  no_proxy: string[];
  enable_http2: boolean;
  safe_display_url: string | null;
}

export interface SaveProxySettingsInput {
  mode: ProxyMode;
  scheme: ProxyScheme;
  host: string;
  port: number;
  username: string | null;
  password: string | null;
  clear_password: boolean;
  no_proxy: string[];
  enable_http2: boolean;
}

export interface ProxyTestResult {
  ok: boolean;
  latency_ms: number;
  message: string;
}

export type ClipboardCandidateKind =
  | { DirectFile: { ext: string } }
  | 'MediaStream'
  | 'Magnet';

export interface ClipboardMonitorConfig {
  enabled: boolean;
  capture_direct_files: boolean;
  capture_media_urls: boolean;
  capture_magnets: boolean;
  ignored_domains: string[];
  dedupe_ttl_secs: number;
}

export interface ClipboardDetectedPayload {
  url: string;
  kind: ClipboardCandidateKind;
}

export interface SiteRuleDto {
  id: number;
  host_pattern: string;
  enabled: boolean;
  max_connections: number | null;
  speed_limit_bps: number | null;
  save_dir: string | null;
  has_custom_headers: boolean;
  custom_header_keys: string[];
  disable_floating_button: boolean;
  bypass_interception: boolean;
  notes: string | null;
}

export interface UpsertSiteRuleInput {
  id: number | null;
  host_pattern: string;
  enabled: boolean;
  max_connections: number | null;
  speed_limit_bps: number | null;
  save_dir: string | null;
  custom_headers_json: string | null;
  clear_custom_headers: boolean;
  disable_floating_button: boolean;
  bypass_interception: boolean;
  notes: string | null;
}

export interface BrowserDiagnostic {
  id: string;
  name: string;
  family: string;
  installed: boolean;
  nmh_registered: boolean;
  manifest_exists: boolean;
  nmh_binary_valid: boolean;
  extension_folder_path: string | null;
  extension_page_url: string;
  store_tier: string;
  status: string;
  message: string;
}

export interface DetectedBatchSequence {
  prefix: string;
  suffix: string;
  start: number;
  pad_width: number;
  sample_pattern: string;
}

export interface SmartProbeResult {
  matched_pattern: string;
  pad_width: number;
  sample_url: string;
  status_code: number;
}

export interface GrabbedLink {
  url: string;
  filename: string;
  extension: string;
  link_text: string;
  category: string;
  source_tag: string;
  size_bytes: number | null;
}

export interface OpenPageLinksPayload {
  page_url: string;
  page_title: string | null;
  links: GrabbedLink[];
}

export interface MediaToolProgressPayload {
  job_id: string;
  percent: number;
  status: 'running' | 'completed' | 'failed';
  output_path?: string | null;
  error?: string | null;
}

export interface ZipPreviewEntry {
  index: number;
  raw_name: string;
  safe_relative_path: string;
  compressed_size: number;
  uncompressed_size: number;
  compression_method: number;
  crc32: number;
  local_header_offset: number;
  is_dir: boolean;
  is_encrypted: boolean;
}

export interface ZipPreviewResult {
  url: string;
  total_archive_bytes: number;
  entry_count: number;
  bytes_fetched_for_preview: number;
  entries: ZipPreviewEntry[];
}

export interface ZipSelectiveExtractReport {
  extracted_count: number;
  failed_count: number;
  saved_paths: string[];
  errors: string[];
}

export type CategoryFilter =
  | 'all'
  | 'video'
  | 'images'
  | 'compressed'
  | 'documents'
  | 'music'
  | 'programs'
  | 'torrent'
  | 'queued'
  | 'unfinished'
  | 'finished'
  | 'needs_refresh';

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || bytes <= 0) return '—';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val >= 10 || idx === 0 ? val.toFixed(0) : val.toFixed(1)} ${units[idx]}`;
}

export function formatSpeed(speed: number | null | undefined): string {
  if (!speed || speed <= 0) return '—';
  if (speed >= 1024 * 1024) return `${(speed / (1024 * 1024)).toFixed(1)} MB/s`;
  if (speed >= 1024) return `${(speed / 1024).toFixed(0)} KB/s`;
  return `${speed.toFixed(0)} B/s`;
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || seconds <= 0) return '—';
  const hrs = Math.floor(seconds / 3600);
  const mins = Math.floor((seconds % 3600) / 60);
  const secs = Math.floor(seconds % 60);
  if (hrs > 0) {
    return `${hrs}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
  }
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
}

export function formatDuration(seconds: number | null | undefined): string {
  if (!seconds || seconds <= 0) return '';
  return formatEta(Math.round(seconds));
}
