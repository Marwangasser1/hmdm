export interface AppInfo {
  name: string;
  full_name: string;
  version: string;
  pipe_name: string;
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

export interface SegmentView {
  segment_index: number;
  start_byte?: number;
  end_byte?: number | null;
  downloaded_bytes?: number;
  state: 'pending' | 'active' | 'completed' | 'failed';
}

export interface DownloadItem {
  id: number;
  filename: string;
  url: string;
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

export interface UrlProbeResult {
  route: 'rust_http' | 'yt_dlp' | 'm3u8_dl';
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
}

export interface OpenDownloadDialogPayload {
  download_id: number | null;
  url: string;
  page_url: string | null;
  title: string | null;
  filename: string | null;
  source_kind: string | null;
}

export type CategoryFilter =
  | 'all'
  | 'video'
  | 'compressed'
  | 'documents'
  | 'music'
  | 'programs'
  | 'unfinished'
  | 'finished';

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
