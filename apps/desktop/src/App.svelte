<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { DICTIONARY, type Lang } from './lib/i18n';
  import { getFormatShortLabel, isFormatPresetId, type FormatPresetId } from './lib/formats';
  import {
    applyDensityPreference,
    applyThemePreference,
    isDensityPreference,
    isThemePreference,
    loadInitialDensity,
    loadInitialTheme,
    type DensityPreference,
    type ThemePreference,
  } from './lib/theme';
  import TitleBar from './lib/components/TitleBar.svelte';
  import SegmentProgressBar from './lib/SegmentProgressBar.svelte';
  import BottomInspector from './lib/components/BottomInspector.svelte';
  import DownloadDialog from './lib/components/DownloadDialog.svelte';
  import DownloadDetailsModal from './lib/components/DownloadDetailsModal.svelte';
  import OptionsModal, { type OptionsTab } from './lib/components/OptionsModal.svelte';
  import BatchModal from './lib/components/BatchModal.svelte';
  import SiteGrabberModal from './lib/components/SiteGrabberModal.svelte';
  import SchedulerModal from './lib/components/SchedulerModal.svelte';
  import RefreshLinkModal from './lib/components/RefreshLinkModal.svelte';
  import MediaToolsModal from './lib/components/MediaToolsModal.svelte';
  import {
    formatBytes,
    formatEta,
    formatSpeed,
    type AppInfo,
    type AppUpdateCheckResult,
    type AppUpdateProgressPayload,
    type CategoryFilter,
    type ClipboardCandidateKind,
    type ClipboardDetectedPayload,
    type DownloadCompletedPayload,
    type DownloadItem,
    type DownloadProgressPayload,
    type DriveSpaceInfo,
    type IpcEventPayload,
    type OpenDownloadDialogPayload,
    type OpenPageLinksPayload,
    type PostActionId,
    type QueueRecord,
    type ToolStatus,
    type ToolsBootstrapState,
    type ToolsManifest,
  } from './lib/types';

  const LANG_STORAGE_KEY = 'hmdm.lang';
  const VIRTUALIZE_THRESHOLD = 80;
  const VIRTUAL_OVERSCAN = 8;

  interface AvScanUpdatedPayload {
    download_id: number;
    status: 'pending' | 'clean' | 'threat_detected' | 'skipped' | 'error';
    detail: string | null;
  }

  interface ShutdownCountdownPayload {
    seconds: number;
    reason: string;
  }

  function loadInitialLang(): Lang {
    try {
      const saved = localStorage.getItem(LANG_STORAGE_KEY);
      if (saved === 'ar' || saved === 'en') return saved;
    } catch {
      // Ignore storage access errors in restricted contexts.
    }
    return 'en';
  }

  let lang = $state<Lang>(loadInitialLang());
  let theme = $state<ThemePreference>(loadInitialTheme());
  let density = $state<DensityPreference>(loadInitialDensity());
  let oneClickDownload = $state(true);
  let defaultFormatPreset = $state<FormatPresetId>('mp4_720p');
  let downloadDir = $state('');
  let useCategorySubfolders = $state(false);
  let maxConnections = $state(16);
  let maxConcurrentDownloads = $state(3);
  let speedLimitKbps = $state(0);
  let autoUpdateTools = $state(true);
  let autoCheckAppUpdates = $state(true);
  let appUpdateInfo = $state<AppUpdateCheckResult | null>(null);
  let appUpdateDismissedVersion = $state<string | null>(null);
  let checkingAppUpdate = $state(false);
  let installingAppUpdate = $state(false);
  let appUpdateProgress = $state<AppUpdateProgressPayload | null>(null);
  let appUpdateError = $state<string | null>(null);
  let confirmPauseForUpdate = $state(false);
  let activeDownloadsForUpdate = $state(0);
  let autostartEnabled = $state(false);
  let debridTimeoutSecs = $state(120);
  let preferH264Aac = $state(true);
  let fallback404ToBrowser = $state(true);
  let avScanEnabled = $state(true);
  let torrentStopSeedingDefault = $state(true);
  let miniWindowOpen = $state(false);
  let drives = $state<DriveSpaceInfo[]>([]);
  let queues = $state<QueueRecord[]>([]);

  let selectedCategory = $state<CategoryFilter>('all');
  let selectedQueueFilter = $state<string | null>(null);
  let statusFilter = $state<'all' | 'active' | 'paused' | 'completed' | 'failed'>('all');
  let selectedDownloadId = $state<number | null>(null);
  let searchQuery = $state('');
  let searchInputRef = $state<HTMLInputElement | null>(null);

  let inspectorCollapsed = $state(false);
  let speedHistoryMap = $state<Record<number, number[]>>({});

  let tableScrollEl = $state<HTMLDivElement | null>(null);
  let tableScrollTop = $state(0);
  let tableViewportHeight = $state(360);

  let dialogRequest = $state<{
    mode: 'add' | 'capture';
    downloadId: number | null;
    url: string;
    title: string | null;
    filename: string | null;
  } | null>(null);

  let detailsItemId = $state<number | null>(null);
  let showOptions = $state(false);
  let optionsInitialTab = $state<OptionsTab>('general');
  let showBatch = $state(false);
  let showGrabber = $state(false);
  let pendingPageLinks = $state<OpenPageLinksPayload | null>(null);
  let showScheduler = $state(false);
  let refreshTarget = $state<DownloadItem | null>(null);
  let mediaToolsTarget = $state<DownloadItem | null>(null);
  let contextMenu = $state<{ x: number; y: number; item: DownloadItem } | null>(null);

  let appInfo = $state<AppInfo | null>(null);
  let manifest = $state<ToolsManifest | null>(null);
  let toolStatuses = $state<Record<string, ToolStatus>>({});
  let ipcMessages = $state<IpcEventPayload[]>([]);
  let downloads = $state<DownloadItem[]>([]);
  let errorMsg = $state<string | null>(null);
  let completedBanner = $state<DownloadCompletedPayload | null>(null);
  let clipboardBanner = $state<ClipboardDetectedPayload | null>(null);
  let shutdownCountdown = $state<ShutdownCountdownPayload | null>(null);
  let toolsBootstrap = $state<ToolsBootstrapState>({
    phase: 'idle',
    current_tool: null,
    completed: 0,
    total: 4,
    message: null,
  });

  let t = $derived(DICTIONARY[lang]);
  let primaryCategories = $derived<[CategoryFilter, string][]>([
    ['all', t.catAll],
    ['video', t.catVideo],
    ['images', t.catImages],
    ['compressed', t.catCompressed],
    ['documents', t.catDocuments],
    ['music', t.catMusic],
    ['programs', t.catPrograms],
    ['torrent', t.catTorrent],
  ]);
  let statusCategories = $derived<[CategoryFilter, string][]>([
    ['unfinished', t.catUnfinished],
    ['finished', t.catFinished],
    ['queued', t.catQueued],
    ['needs_refresh', t.catNeedsRefresh],
  ]);

  $effect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
    try {
      localStorage.setItem(LANG_STORAGE_KEY, lang);
    } catch {
      // Ignore storage write errors.
    }
  });

  $effect(() => {
    applyThemePreference(theme);
  });

  $effect(() => {
    applyDensityPreference(density);
  });

  $effect(() => {
    if (!shutdownCountdown) return;
    const timer = setInterval(() => {
      if (!shutdownCountdown) return;
      if (shutdownCountdown.seconds <= 1) {
        shutdownCountdown = null;
      } else {
        shutdownCountdown = {
          ...shutdownCountdown,
          seconds: shutdownCountdown.seconds - 1,
        };
      }
    }, 1000);
    return () => clearInterval(timer);
  });

  function categoryCount(cat: CategoryFilter): number {
    if (cat === 'all') return downloads.length;
    if (cat === 'finished') return downloads.filter((d) => d.status === 'completed').length;
    if (cat === 'unfinished') return downloads.filter((d) => d.status !== 'completed').length;
    if (cat === 'queued') return downloads.filter((d) => d.status === 'queued').length;
    if (cat === 'needs_refresh') {
      return downloads.filter((d) => d.status === 'needs_refresh' || d.status === 'failed').length;
    }
    if (cat === 'torrent') {
      return downloads.filter(
        (d) => d.source_kind === 'torrent' || (d.category_id ?? '').toLowerCase() === 'torrent'
      ).length;
    }
    return downloads.filter((d) => (d.category_id ?? '').toLowerCase() === cat).length;
  }

  function queueCount(queueId: string): number {
    return downloads.filter(
      (d) => (d.queue_id ?? 'main') === queueId && d.status !== 'completed'
    ).length;
  }

  let filteredDownloads = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return downloads.filter((item) => {
      if (selectedQueueFilter) {
        if ((item.queue_id ?? 'main') !== selectedQueueFilter || item.status === 'completed') {
          return false;
        }
      } else {
        const catMatch =
          selectedCategory === 'all'
            ? true
            : selectedCategory === 'finished'
              ? item.status === 'completed'
              : selectedCategory === 'unfinished'
                ? item.status !== 'completed'
                : selectedCategory === 'queued'
                  ? item.status === 'queued'
                  : selectedCategory === 'needs_refresh'
                    ? item.status === 'needs_refresh' || item.status === 'failed'
                    : selectedCategory === 'torrent'
                      ? item.source_kind === 'torrent' ||
                        (item.category_id ?? '').toLowerCase() === 'torrent'
                      : (item.category_id ?? '').toLowerCase() === selectedCategory;
        if (!catMatch) return false;
      }
      if (statusFilter === 'active' && item.status !== 'downloading') return false;
      if (statusFilter === 'paused' && item.status !== 'paused' && item.status !== 'queued') return false;
      if (statusFilter === 'completed' && item.status !== 'completed') return false;
      if (
        statusFilter === 'failed' &&
        item.status !== 'failed' &&
        item.status !== 'needs_refresh'
      ) {
        return false;
      }
      if (!q) return true;
      return (
        item.filename.toLowerCase().includes(q) ||
        item.url.toLowerCase().includes(q) ||
        (item.category_id ?? '').toLowerCase().includes(q)
      );
    });
  });

  let rowHeightPx = $derived(density === 'compact' ? 40 : 54);
  let filteredTotalBytes = $derived(
    filteredDownloads.reduce((sum, item) => sum + (item.total_bytes ?? item.downloaded_bytes ?? 0), 0)
  );
  let activeViewTitle = $derived.by(() => {
    if (selectedQueueFilter) {
      return queues.find((q) => q.id === selectedQueueFilter)?.name ?? selectedQueueFilter;
    }
    const allCats = [...primaryCategories, ...statusCategories];
    return allCats.find(([id]) => id === selectedCategory)?.[1] ?? t.catAll;
  });
  let statusFilterChips = $derived<[typeof statusFilter, string][]>([
    ['all', lang === 'ar' ? 'الكل' : 'All'],
    ['active', t.statusDownloading],
    ['paused', t.statusPaused],
    ['completed', t.statusCompleted],
    ['failed', t.statusFailed],
  ]);
  let virtualWindow = $derived.by(() => {
    const total = filteredDownloads.length;
    if (total <= VIRTUALIZE_THRESHOLD) {
      return {
        items: filteredDownloads,
        topPad: 0,
        bottomPad: 0,
      };
    }
    const startIdx = Math.max(0, Math.floor(tableScrollTop / rowHeightPx) - VIRTUAL_OVERSCAN);
    const visibleCount = Math.ceil(tableViewportHeight / rowHeightPx) + VIRTUAL_OVERSCAN * 2;
    const endIdx = Math.min(total, startIdx + visibleCount);
    return {
      items: filteredDownloads.slice(startIdx, endIdx),
      topPad: startIdx * rowHeightPx,
      bottomPad: Math.max(0, (total - endIdx) * rowHeightPx),
    };
  });

  let selectedDownload = $derived(
    filteredDownloads.find((d) => d.id === selectedDownloadId) ??
      downloads.find((d) => d.id === selectedDownloadId) ??
      null
  );

  let selectedSpeedHistory = $derived(
    selectedDownload ? (speedHistoryMap[selectedDownload.id] ?? []) : []
  );

  let detailsItem = $derived(
    detailsItemId !== null ? downloads.find((d) => d.id === detailsItemId) ?? null : null
  );

  let activeDownloads = $derived(downloads.filter((d) => d.status === 'downloading'));
  let totalActiveSpeed = $derived(
    activeDownloads.reduce((sum, d) => sum + (d.speed_bytes_per_sec ?? 0), 0)
  );
  let selectedNeedsRefresh = $derived(
    Boolean(
      selectedDownload &&
        (selectedDownload.status === 'needs_refresh' || selectedDownload.status === 'failed')
    )
  );

  function mergeIpcEvents(incoming: IpcEventPayload[]) {
    const byId = new Map<number, IpcEventPayload>();
    for (const item of [...incoming, ...ipcMessages]) {
      byId.set(item.id, item);
    }
    ipcMessages = Array.from(byId.values())
      .sort((a, b) => b.id - a.id)
      .slice(0, 12);
  }

  function appendSpeedSample(downloadId: number, speed: number) {
    const prev = speedHistoryMap[downloadId] ?? [];
    const next = [...prev, Math.max(0, speed)].slice(-60);
    speedHistoryMap = { ...speedHistoryMap, [downloadId]: next };
  }

  function calcPercent(item: DownloadItem): number {
    if (item.status === 'completed') return 100;
    if (!item.total_bytes || item.total_bytes <= 0) return 0;
    return Math.min(100, (item.downloaded_bytes / item.total_bytes) * 100);
  }

  function extractHost(url: string): string {
    try {
      return new URL(url).hostname.replace(/^www\./, '');
    } catch {
      return '';
    }
  }

  function fileBadgeInfo(item: DownloadItem): { bg: string; color: string; kind: string } {
    if (item.source_kind === 'torrent' || (item.category_id ?? '').toLowerCase() === 'torrent') {
      return { bg: 'var(--hmdm-purple-soft)', color: 'var(--hmdm-purple)', kind: 'torrent' };
    }
    switch ((item.category_id ?? '').toLowerCase()) {
      case 'video':
        return { bg: 'rgba(91, 110, 245, 0.14)', color: 'var(--hmdm-accent)', kind: 'video' };
      case 'images':
        return { bg: 'rgba(236, 72, 153, 0.14)', color: '#ec4899', kind: 'images' };
      case 'music':
        return { bg: 'var(--hmdm-cyan-soft)', color: 'var(--hmdm-cyan)', kind: 'music' };
      case 'compressed':
        return { bg: 'var(--hmdm-warning-soft)', color: 'var(--hmdm-warning)', kind: 'compressed' };
      case 'documents':
        return { bg: 'var(--hmdm-seg-done-soft)', color: 'var(--hmdm-seg-done)', kind: 'documents' };
      case 'programs':
        return { bg: 'var(--hmdm-danger-soft)', color: 'var(--hmdm-danger)', kind: 'programs' };
      default:
        return { bg: 'var(--hmdm-surface-subtle)', color: 'var(--hmdm-text-muted)', kind: 'file' };
    }
  }

  function statusDotColor(item: DownloadItem): string {
    if (item.status === 'completed') return 'var(--hmdm-seg-done)';
    if (item.status === 'downloading') return 'var(--hmdm-seg-active)';
    if (item.status === 'failed' || item.status === 'needs_refresh') return 'var(--hmdm-danger)';
    if (item.status === 'paused') return 'var(--hmdm-warning)';
    return 'var(--hmdm-text-muted)';
  }

  function categoryIconColor(id: CategoryFilter): string {
    switch (id) {
      case 'all':
        return 'var(--hmdm-accent)';
      case 'video':
        return '#5b6ef5';
      case 'images':
        return '#ec4899';
      case 'compressed':
        return '#f59e0b';
      case 'documents':
        return '#10b981';
      case 'music':
        return '#06b6d4';
      case 'programs':
        return '#f43f5e';
      case 'torrent':
        return '#a855f7';
      case 'finished':
        return 'var(--hmdm-seg-done)';
      case 'unfinished':
        return 'var(--hmdm-seg-active)';
      case 'queued':
        return 'var(--hmdm-text-muted)';
      case 'needs_refresh':
        return 'var(--hmdm-danger)';
      default:
        return 'var(--hmdm-text-muted)';
    }
  }

  function formatStatusLabel(item: DownloadItem): string {
    if (item.status === 'downloading' && item.phase === 'muxing') return t.statusMuxing;
    if (item.status === 'downloading' && item.phase === 'probing') return t.statusProbing;
    switch (item.status) {
      case 'downloading':
        return t.statusDownloading;
      case 'paused':
        return t.statusPaused;
      case 'completed':
        return t.statusCompleted;
      case 'needs_refresh':
        return t.statusNeedsRefresh;
      case 'failed':
        return t.statusFailed;
      default:
        return t.statusQueued;
    }
  }

  async function persistSetting(key: string, value: unknown) {
    try {
      await invoke('set_setting', { key, value });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  function selectTheme(next: ThemePreference) {
    theme = next;
    void persistSetting('theme', next);
  }

  function cycleTheme() {
    const next: ThemePreference =
      theme === 'auto' ? 'graphite' : theme === 'graphite' ? 'daylight' : 'auto';
    selectTheme(next);
  }

  function selectLang(next: Lang) {
    lang = next;
    void persistSetting('lang', next);
  }

  function toggleLang() {
    selectLang(lang === 'ar' ? 'en' : 'ar');
  }

  function selectDensity(next: DensityPreference) {
    density = next;
    void persistSetting('density', next);
  }

  function toggleDensity() {
    selectDensity(density === 'comfortable' ? 'compact' : 'comfortable');
  }

  function toggleOneClick(checked: boolean) {
    oneClickDownload = checked;
    void persistSetting('one_click_download', checked);
  }

  function selectDefaultFormat(next: string) {
    if (!isFormatPresetId(next)) return;
    defaultFormatPreset = next;
    void persistSetting('default_format_preset', next);
  }

  function changeDownloadDir(next: string) {
    const clean = next.trim();
    if (!clean) return;
    downloadDir = clean;
    void persistSetting('download_dir', clean);
  }

  function toggleSubfolders(checked: boolean) {
    useCategorySubfolders = checked;
    void persistSetting('use_category_subfolders', checked);
  }

  function changeMaxConnections(count: number) {
    maxConnections = count;
    void persistSetting('max_connections', count);
  }

  function changeMaxConcurrent(count: number) {
    maxConcurrentDownloads = count;
    void persistSetting('max_concurrent_downloads', count);
  }

  function changeSpeedLimitKbps(kbps: number) {
    const safe = Math.max(0, Math.round(kbps));
    speedLimitKbps = safe;
    void persistSetting('speed_limit_bps', safe * 1024);
  }

  function toggleAutoUpdateTools(checked: boolean) {
    autoUpdateTools = checked;
    void persistSetting('auto_update_tools', checked);
  }

  function toggleAutoCheckAppUpdates(checked: boolean) {
    autoCheckAppUpdates = checked;
    void persistSetting('auto_check_app_updates', checked);
  }

  async function handleCheckAppUpdate() {
    if (checkingAppUpdate) return;
    checkingAppUpdate = true;
    appUpdateError = null;
    confirmPauseForUpdate = false;
    try {
      const res = await invoke<AppUpdateCheckResult>('check_app_update');
      appUpdateInfo = res;
      if (res.status === 'available' && res.latest_version !== appUpdateDismissedVersion) {
        appUpdateDismissedVersion = null;
      }
      if (res.status === 'error' && res.message) {
        appUpdateError = res.message;
      }
    } catch (err) {
      appUpdateError = String(err);
    } finally {
      checkingAppUpdate = false;
    }
  }

  async function handleInstallOrOpenAppUpdate(forcePause = false) {
    if (!appUpdateInfo || appUpdateInfo.status !== 'available' || installingAppUpdate) return;
    appUpdateError = null;
    if (appUpdateInfo.is_portable || appUpdateInfo.action === 'open_release_page') {
      try {
        await invoke('open_external_url', { url: appUpdateInfo.release_url });
      } catch (err) {
        appUpdateError = String(err);
      }
      return;
    }

    if (!forcePause) {
      const liveBackendCount = await invoke<number>('get_active_download_count').catch(() => 0);
      const uiDownloadingCount = downloads.filter((d) => d.status === 'downloading').length;
      const activeCount = Math.max(liveBackendCount, uiDownloadingCount);
      if (activeCount > 0) {
        activeDownloadsForUpdate = activeCount;
        confirmPauseForUpdate = true;
        return;
      }
    }

    confirmPauseForUpdate = false;
    installingAppUpdate = true;
    appUpdateProgress = {
      phase: 'downloading',
      downloaded_bytes: 0,
      total_bytes: null,
      message: null,
    };
    try {
      await invoke('install_app_update');
    } catch (err) {
      appUpdateError = String(err);
      installingAppUpdate = false;
      appUpdateProgress = null;
    }
  }

  function openOptionsTab(tab: OptionsTab) {
    optionsInitialTab = tab;
    showOptions = true;
  }

  function changeDebridTimeoutSecs(secs: number) {
    const safe = Math.max(15, Math.min(300, Math.round(secs)));
    debridTimeoutSecs = safe;
    void persistSetting('debrid_slow_timeout_secs', safe);
  }

  function togglePreferH264Aac(checked: boolean) {
    preferH264Aac = checked;
    void persistSetting('compat_h264_aac', checked);
  }

  function toggleFallback404(checked: boolean) {
    fallback404ToBrowser = checked;
    void persistSetting('browser_fallback_on_404_410', checked);
  }

  function toggleAvScan(checked: boolean) {
    avScanEnabled = checked;
    void persistSetting('av_scan_enabled', checked);
  }

  function toggleTorrentStopSeeding(checked: boolean) {
    torrentStopSeedingDefault = checked;
    void persistSetting('torrent_stop_seeding_default', checked);
  }

  async function toggleAutostart(checked: boolean) {
    autostartEnabled = checked;
    try {
      await invoke('set_autostart_enabled', { enabled: checked });
    } catch (err) {
      autostartEnabled = !checked;
      errorMsg = String(err);
    }
  }

  async function handleToggleMiniWindow() {
    errorMsg = null;
    try {
      miniWindowOpen = await invoke<boolean>('toggle_mini_window');
    } catch (err) {
      errorMsg = String(err);
    }
  }

  function clipboardKindLabel(kind: ClipboardCandidateKind): string {
    if (kind === 'MediaStream') return t.clipboardKindMedia;
    if (kind === 'Magnet') return t.clipboardKindMagnet;
    if (typeof kind === 'object' && 'DirectFile' in kind && kind.DirectFile.ext) {
      return `${t.clipboardKindFile} (.${kind.DirectFile.ext})`;
    }
    return t.clipboardKindFile;
  }

  async function copyUrlToClipboard(url: string) {
    try {
      void invoke('mark_internal_clipboard_copy', { url }).catch(() => {});
      await navigator.clipboard.writeText(url);
    } catch {
      // Ignore clipboard write failures in restricted contexts.
    }
  }

  function openAddUrlDialog(initialUrl = '') {
    dialogRequest = {
      mode: 'add',
      downloadId: null,
      url: initialUrl,
      title: null,
      filename: null,
    };
  }

  async function openTorrentPickerOrDialog() {
    errorMsg = null;
    try {
      const picked = await invoke<string | null>('pick_torrent_file');
      openAddUrlDialog(picked ?? '');
    } catch {
      openAddUrlDialog('');
    }
  }

  function openCaptureDialog(payload: OpenDownloadDialogPayload) {
    dialogRequest = {
      mode: 'capture',
      downloadId: payload.download_id,
      url: payload.url,
      title: payload.title,
      filename: payload.filename,
    };
  }

  let lastUsedConnections = $state<number | null>(null);
  let clearingStaleQueued = $state(false);
  let pendingProgressMap = new Map<number, DownloadProgressPayload>();
  let progressFlushTimer: ReturnType<typeof setTimeout> | null = null;
  let deferredRefreshTimer: ReturnType<typeof setTimeout> | null = null;

  const staleQueuedCount = $derived(
    downloads.filter((d) => d.status === 'queued' && (d.downloaded_bytes ?? 0) === 0).length
  );

  function flushProgressBatch() {
    progressFlushTimer = null;
    if (pendingProgressMap.size === 0) return;
    const batch = pendingProgressMap;
    pendingProgressMap = new Map();
    let missingId = false;
    let changed = false;
    const next = downloads.map((item) => {
      const p = batch.get(item.id);
      if (!p) return item;
      batch.delete(item.id);
      changed = true;
      return {
        ...item,
        status: p.status,
        downloaded_bytes: p.downloaded_bytes,
        total_bytes: p.total_bytes ?? item.total_bytes,
        speed_bytes_per_sec: p.speed_bytes_per_sec,
        eta_seconds: p.eta_seconds,
        segments: p.segments,
        segment_speeds: p.segment_speeds ?? [],
        phase: p.phase ?? null,
        error_code: p.error_code,
        error_message: p.error_message,
        peers_live: p.peers_live ?? item.peers_live,
        upload_speed_bps: p.upload_speed_bps ?? item.upload_speed_bps,
      };
    });
    if (batch.size > 0) missingId = true;
    if (changed) downloads = next;
    if (missingId) void refreshDownloadsList();
  }

  function upsertDownloadRow(row: DownloadItem) {
    const idx = downloads.findIndex((d) => d.id === row.id);
    if (idx === -1) {
      downloads = [row, ...downloads];
    } else {
      const copy = downloads.slice();
      copy[idx] = { ...copy[idx], ...row };
      downloads = copy;
    }
  }

  async function handleClearStaleQueued() {
    if (clearingStaleQueued) return;
    clearingStaleQueued = true;
    try {
      await invoke<number>('clear_stale_queued_downloads');
      await refreshDownloadsList();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      clearingStaleQueued = false;
    }
  }

  async function refreshDownloadsList() {
    try {
      downloads = await invoke<DownloadItem[]>('list_downloads');
    } catch {
      // Ignore transient refresh failures.
    }
  }

  function applySettingsSnapshot(settings: Record<string, unknown>) {
    if (isThemePreference(settings.theme)) theme = settings.theme;
    if (isDensityPreference(settings.density)) density = settings.density;
    if (settings.lang === 'en' || settings.lang === 'ar') lang = settings.lang;
    if (typeof settings.one_click_download === 'boolean') {
      oneClickDownload = settings.one_click_download;
    }
    if (isFormatPresetId(settings.default_format_preset)) {
      defaultFormatPreset = settings.default_format_preset;
    }
    if (typeof settings.use_category_subfolders === 'boolean') {
      useCategorySubfolders = settings.use_category_subfolders;
    }
    if (typeof settings.max_connections === 'number') {
      maxConnections = settings.max_connections;
    }
    if (typeof settings.last_used_connections === 'number') {
      lastUsedConnections = settings.last_used_connections;
    }
    if (typeof settings.max_concurrent_downloads === 'number') {
      maxConcurrentDownloads = settings.max_concurrent_downloads;
    }
    if (typeof settings.speed_limit_bps === 'number') {
      speedLimitKbps = Math.round(settings.speed_limit_bps / 1024);
    }
    if (typeof settings.auto_update_tools === 'boolean') {
      autoUpdateTools = settings.auto_update_tools;
    }
    if (typeof settings.auto_check_app_updates === 'boolean') {
      autoCheckAppUpdates = settings.auto_check_app_updates;
    }
    if (typeof settings.debrid_slow_timeout_secs === 'number') {
      debridTimeoutSecs = settings.debrid_slow_timeout_secs;
    }
    if (typeof settings.compat_h264_aac === 'boolean') {
      preferH264Aac = settings.compat_h264_aac;
    }
    if (typeof settings.browser_fallback_on_404_410 === 'boolean') {
      fallback404ToBrowser = settings.browser_fallback_on_404_410;
    }
    if (typeof settings.av_scan_enabled === 'boolean') {
      avScanEnabled = settings.av_scan_enabled;
    }
    if (typeof settings.torrent_stop_seeding_default === 'boolean') {
      torrentStopSeedingDefault = settings.torrent_stop_seeding_default;
    }
  }

  async function refreshDeferredBackendInfo() {
    try {
      const [
        toolsManifest,
        statuses,
        recentEvents,
        bootstrapState,
        effectiveDir,
        driveList,
        autoStart,
        queueList,
      ] = await Promise.all([
        invoke<ToolsManifest>('get_tools_manifest'),
        invoke<Record<string, ToolStatus>>('get_tools_status'),
        invoke<IpcEventPayload[]>('get_recent_ipc_events'),
        invoke<ToolsBootstrapState>('get_tools_bootstrap_state'),
        invoke<string>('get_default_download_dir'),
        invoke<DriveSpaceInfo[]>('get_drive_spaces'),
        invoke<boolean>('get_autostart_enabled'),
        invoke<QueueRecord[]>('list_queues').catch(() => [] as QueueRecord[]),
      ]);
      manifest = toolsManifest;
      toolStatuses = statuses;
      toolsBootstrap = bootstrapState;
      mergeIpcEvents(recentEvents);
      downloadDir = effectiveDir;
      drives = driveList;
      autostartEnabled = autoStart;
      queues = queueList;
    } catch {
      // Non-blocking background metadata refresh.
    }
  }

  async function refreshBackendInfo() {
    errorMsg = null;
    try {
      // Critical path first: paint shell + downloads + settings immediately.
      const [info, settings, dbDownloads, pendingDlg, pendingLinks] = await Promise.all([
        invoke<AppInfo>('get_app_info'),
        invoke<Record<string, unknown>>('get_settings'),
        invoke<DownloadItem[]>('list_downloads'),
        invoke<OpenDownloadDialogPayload | null>('take_pending_dialog'),
        invoke<OpenPageLinksPayload | null>('take_pending_page_links').catch(() => null),
      ]);

      appInfo = info;
      downloads = dbDownloads;
      applySettingsSnapshot(settings);

      if (pendingDlg) {
        openCaptureDialog(pendingDlg);
      }
      if (pendingLinks && pendingLinks.links.length > 0) {
        pendingPageLinks = pendingLinks;
        showGrabber = true;
      }

      if (deferredRefreshTimer) clearTimeout(deferredRefreshTimer);
      deferredRefreshTimer = setTimeout(() => {
        deferredRefreshTimer = null;
        void refreshDeferredBackendInfo();
      }, 350);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleResumeId(id: number) {
    errorMsg = null;
    try {
      await invoke('start_or_resume_download', { id });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handlePauseId(id: number) {
    errorMsg = null;
    try {
      await invoke('pause_download', { id });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleStopAll() {
    errorMsg = null;
    try {
      await invoke<number>('stop_all_downloads');
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleDeleteId(id: number, deleteFile = false) {
    errorMsg = null;
    try {
      await invoke<boolean>('delete_download_entry', { id, deleteFile });
      downloads = downloads.filter((d) => d.id !== id);
      if (selectedDownloadId === id) selectedDownloadId = null;
      if (detailsItemId === id) detailsItemId = null;
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleOpenFile(id: number) {
    errorMsg = null;
    try {
      await invoke('open_download_file', { id });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleOpenFolder(id: number) {
    errorMsg = null;
    try {
      await invoke('open_download_folder', { id });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleOpenDefaultDir() {
    errorMsg = null;
    try {
      await invoke('open_default_download_folder');
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleSyncTools() {
    errorMsg = null;
    try {
      await invoke('trigger_tools_sync');
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleStartQueue(queueId: string) {
    errorMsg = null;
    try {
      await invoke('start_queue', { queueId });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleStopQueue(queueId: string) {
    errorMsg = null;
    try {
      await invoke('stop_queue', { queueId });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleChangePostAction(id: number, action: PostActionId) {
    errorMsg = null;
    const raw = action === 'none' ? null : action;
    try {
      await invoke('set_download_post_action', { id, action: raw });
      downloads = downloads.map((d) => (d.id === id ? { ...d, post_action: raw } : d));
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleAbortShutdown() {
    try {
      await invoke('abort_scheduled_shutdown');
    } catch (err) {
      errorMsg = String(err);
    } finally {
      shutdownCountdown = null;
    }
  }

  function handleDialogClosed(cancelledDownloadId?: number | null) {
    dialogRequest = null;
    if (cancelledDownloadId !== null && cancelledDownloadId !== undefined) {
      void handleDeleteId(cancelledDownloadId, false);
    }
  }

  function handleDialogConfirmed(item: DownloadItem, _started: boolean) {
    dialogRequest = null;
    const exists = downloads.some((d) => d.id === item.id);
    downloads = exists
      ? downloads.map((d) => (d.id === item.id ? item : d))
      : [item, ...downloads];
    selectedDownloadId = item.id;
  }

  function openRowContextMenu(e: MouseEvent, item: DownloadItem) {
    e.preventDefault();
    selectedDownloadId = item.id;
    const x = Math.min(e.clientX, window.innerWidth - 220);
    const y = Math.min(e.clientY, window.innerHeight - 310);
    contextMenu = { x: Math.max(8, x), y: Math.max(8, y), item };
  }

  function handleRowDoubleClick(item: DownloadItem) {
    if (item.status === 'completed') {
      void handleOpenFile(item.id);
    } else {
      selectedDownloadId = item.id;
      inspectorCollapsed = false;
    }
  }

  function handleTableScroll() {
    if (!tableScrollEl) return;
    tableScrollTop = tableScrollEl.scrollTop;
    tableViewportHeight = tableScrollEl.clientHeight || 360;
  }

  function handleWindowClick() {
    if (contextMenu) contextMenu = null;
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      searchInputRef?.focus();
      return;
    }
    if (event.key === 'Escape') {
      if (contextMenu) {
        contextMenu = null;
        return;
      }
      if (refreshTarget) {
        refreshTarget = null;
        return;
      }
      if (mediaToolsTarget) {
        mediaToolsTarget = null;
        return;
      }
      if (showBatch) {
        showBatch = false;
        return;
      }
      if (showGrabber) {
        showGrabber = false;
        pendingPageLinks = null;
        return;
      }
      if (showScheduler) {
        showScheduler = false;
        return;
      }
      if (dialogRequest) {
        handleDialogClosed(dialogRequest.mode === 'capture' ? dialogRequest.downloadId : null);
        return;
      }
      if (detailsItemId !== null) {
        detailsItemId = null;
        return;
      }
      if (showOptions) {
        showOptions = false;
      }
    }
  }

  onMount(() => {
    void refreshBackendInfo();
    const unlisteners = [
      listen<IpcEventPayload>('hmdm://ipc-message', (event) => {
        mergeIpcEvents([event.payload]);
      }),
      listen<OpenDownloadDialogPayload>('hmdm://open-download-dialog', (event) => {
        openCaptureDialog(event.payload);
      }),
      listen<OpenPageLinksPayload>('hmdm://open-page-links', (event) => {
        pendingPageLinks = event.payload;
        showGrabber = true;
      }),
      listen<DownloadItem>('hmdm://download-upserted', (event) => {
        upsertDownloadRow(event.payload);
      }),
      listen<number>('hmdm://downloads-changed', () => {
        void refreshDownloadsList();
      }),
      listen<DownloadProgressPayload>('hmdm://download-progress', (event) => {
        const p = event.payload;
        if (typeof p.speed_bytes_per_sec === 'number' && p.status === 'downloading') {
          appendSpeedSample(p.download_id, p.speed_bytes_per_sec);
        }
        pendingProgressMap.set(p.download_id, p);
        if (progressFlushTimer === null) {
          progressFlushTimer = setTimeout(flushProgressBatch, 250);
        }
      }),
      listen<AvScanUpdatedPayload>('hmdm://av-scan-updated', (event) => {
        const p = event.payload;
        downloads = downloads.map((item) =>
          item.id === p.download_id
            ? { ...item, av_scan_status: p.status, av_scan_detail: p.detail }
            : item
        );
      }),
      listen<ShutdownCountdownPayload>('hmdm://shutdown-countdown', (event) => {
        shutdownCountdown = event.payload;
      }),
      listen<DownloadCompletedPayload>('hmdm://download-completed', (event) => {
        completedBanner = event.payload;
        void refreshDownloadsList();
      }),
      listen<ClipboardDetectedPayload>('hmdm://clipboard-url-detected', (event) => {
        if (event.payload && event.payload.url) {
          clipboardBanner = event.payload;
        }
      }),
      listen<ToolsBootstrapState>('hmdm://tools-bootstrap', (event) => {
        toolsBootstrap = event.payload;
      }),
      listen<Record<string, ToolStatus>>('hmdm://tools-status', (event) => {
        toolStatuses = event.payload;
      }),
      listen<boolean>('hmdm://mini-window-changed', (event) => {
        miniWindowOpen = Boolean(event.payload);
      }),
      listen<AppUpdateCheckResult>('hmdm://app-update-available', (event) => {
        const res = event.payload;
        if (res.status === 'available') {
          if (appUpdateInfo?.latest_version !== res.latest_version) {
            appUpdateDismissedVersion = null;
          }
          appUpdateInfo = res;
        }
      }),
      listen<AppUpdateProgressPayload>('hmdm://app-update-progress', (event) => {
        appUpdateProgress = event.payload;
      }),
    ];
    return () => {
      if (progressFlushTimer !== null) clearTimeout(progressFlushTimer);
      if (deferredRefreshTimer !== null) clearTimeout(deferredRefreshTimer);
      for (const p of unlisteners) {
        void p.then((fn) => fn());
      }
    };
  });
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleWindowKeydown} />

<main
  class="flex h-screen flex-col overflow-hidden border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] text-[var(--hmdm-text)]"
>
  <TitleBar
    appName={appInfo?.name ?? 'HMDM'}
    version={appInfo?.version ?? '0.3.0'}
    minimizeLabel={t.winMinimize}
    maximizeLabel={t.winMaximize}
    restoreLabel={t.winRestore}
    closeLabel={t.winClose}
    {density}
    onToggleDensity={toggleDensity}
    {miniWindowOpen}
    onToggleMiniWindow={() => void handleToggleMiniWindow()}
    {oneClickDownload}
    onToggleOneClick={() => toggleOneClick(!oneClickDownload)}
    formatPresetLabel={getFormatShortLabel(defaultFormatPreset)}
    {theme}
    onCycleTheme={cycleTheme}
    {lang}
    onToggleLang={toggleLang}
    densityLabel={t.tbDensityToggle}
    miniWindowLabel={t.tbMiniWindow}
    oneClickLabel={t.tbOneClickToggle}
    themeLabel={t.tbThemeCycle}
    langLabel={t.tbLangToggle}
  />

  <!-- Single-Row Prism-Inspired Action Bar -->
  <nav
    class="flex h-12 shrink-0 flex-nowrap items-center gap-1.5 overflow-x-hidden border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-3"
    aria-label="Toolbar"
  >
    <button
      type="button"
      class="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[var(--hmdm-radius)] bg-[var(--hmdm-accent)] px-3 text-xs font-semibold text-[var(--hmdm-accent-text)] shadow-xs transition hover:bg-[var(--hmdm-accent-hover)]"
      onclick={() => openAddUrlDialog()}
    >
      <svg class="h-3.5 w-3.5 shrink-0" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path d="M8 3v10M3 8h10" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
      </svg>
      <span>{t.tbAddUrl}</span>
    </button>

    <button
      type="button"
      title={t.tbBatch}
      class="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[var(--hmdm-radius-sm)] px-2 text-xs font-medium text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
      onclick={() => (showBatch = true)}
    >
      <svg class="h-4 w-4 shrink-0" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <rect x="4" y="5" width="16" height="4" rx="1.2" stroke="#6366f1" stroke-width="1.8" />
        <rect x="4" y="11" width="16" height="4" rx="1.2" stroke="#6366f1" stroke-width="1.8" />
        <path d="M7 19h10" stroke="#6366f1" stroke-width="1.8" stroke-linecap="round" />
      </svg>
      <span>{t.tbBatch}</span>
    </button>

    <button
      type="button"
      title={t.tbGrabber}
      class="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[var(--hmdm-radius-sm)] px-2 text-xs font-medium text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
      onclick={() => {
        pendingPageLinks = null;
        showGrabber = true;
      }}
    >
      <svg class="h-4 w-4 shrink-0" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <circle cx="12" cy="12" r="8.5" stroke="#14b8a6" stroke-width="1.7" />
        <path d="M3.8 12h16.4M12 3.5c2.6 2.5 4 5.3 4 8.5s-1.4 6-4 8.5c-2.6-2.5-4-5.3-4-8.5s1.4-6 4-8.5z" stroke="#14b8a6" stroke-width="1.4" />
      </svg>
      <span>{t.tbGrabber}</span>
    </button>

    <button
      type="button"
      title={t.catTorrent}
      class="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[var(--hmdm-radius-sm)] px-2 text-xs font-medium text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
      onclick={() => void openTorrentPickerOrDialog()}
    >
      <svg class="h-4 w-4 shrink-0" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <path d="M7 4v8a5 5 0 0 0 10 0V4M7 7h3M14 7h3" stroke="var(--hmdm-purple)" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
      <span>{t.catTorrent}</span>
    </button>

    <div class="mx-0.5 h-5 w-px shrink-0 bg-[var(--hmdm-border)]"></div>

    <button
      type="button"
      title={t.tbResume}
      aria-label={t.tbResume}
      disabled={!selectedDownload ||
        selectedDownload.status === 'completed' ||
        selectedDownload.status === 'downloading'}
      class="flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--hmdm-radius-sm)] text-[var(--hmdm-seg-done)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-35"
      onclick={() => selectedDownload && void handleResumeId(selectedDownload.id)}
    >
      <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <polygon points="7,5 19,12 7,19" fill="currentColor" opacity="0.22" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" />
      </svg>
    </button>

    <button
      type="button"
      title={t.tbStop}
      aria-label={t.tbStop}
      disabled={!selectedDownload || selectedDownload.status !== 'downloading'}
      class="flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--hmdm-radius-sm)] text-[var(--hmdm-warning)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-35"
      onclick={() => selectedDownload && void handlePauseId(selectedDownload.id)}
    >
      <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <rect x="6" y="5" width="4.5" height="14" rx="1.2" stroke="currentColor" stroke-width="1.8" />
        <rect x="13.5" y="5" width="4.5" height="14" rx="1.2" stroke="currentColor" stroke-width="1.8" />
      </svg>
    </button>

    <button
      type="button"
      title={t.tbStopAll}
      aria-label={t.tbStopAll}
      disabled={activeDownloads.length === 0}
      class="flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--hmdm-radius-sm)] text-[var(--hmdm-danger)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-35"
      onclick={() => void handleStopAll()}
    >
      <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <rect x="5" y="7" width="10" height="10" rx="1.8" stroke="currentColor" stroke-width="1.8" />
        <path d="M9 5h9a1 1 0 0 1 1 1v9" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
      </svg>
    </button>

    <button
      type="button"
      title={t.tbRefreshLink}
      aria-label={t.tbRefreshLink}
      disabled={!selectedDownload || selectedDownload.status === 'completed' || selectedDownload.source_kind === 'torrent'}
      class="flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--hmdm-radius-sm)] transition disabled:pointer-events-none disabled:opacity-35 {selectedNeedsRefresh
        ? 'bg-[var(--hmdm-cyan-soft)] text-[var(--hmdm-cyan)] ring-1 ring-[var(--hmdm-cyan)]/40'
        : 'text-[var(--hmdm-cyan)] hover:bg-[var(--hmdm-surface-hover)]'}"
      onclick={() => selectedDownload && (refreshTarget = selectedDownload)}
    >
      <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <path d="M20 12a8 8 0 1 1-2.3-5.6L20 8.5M20 4v4.5h-4.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>

    <button
      type="button"
      title={t.tbDelete}
      aria-label={t.tbDelete}
      disabled={!selectedDownload}
      class="flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--hmdm-radius-sm)] text-[var(--hmdm-danger)] transition hover:bg-[var(--hmdm-danger-soft)] disabled:pointer-events-none disabled:opacity-35"
      onclick={() => selectedDownload && void handleDeleteId(selectedDownload.id, false)}
    >
      <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <path d="M5 7h14M9 7V5h6v2M8 7l1 12h6l1-12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>

    <div class="mx-0.5 h-5 w-px shrink-0 bg-[var(--hmdm-border)]"></div>

    <button
      type="button"
      title={t.tbScheduler}
      aria-label={t.tbScheduler}
      class="flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--hmdm-radius-sm)] text-[var(--hmdm-purple)] transition hover:bg-[var(--hmdm-surface-hover)]"
      onclick={() => (showScheduler = true)}
    >
      <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.8" />
        <path d="M12 7.5V12l3 2" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>

    <button
      type="button"
      title={t.tbOptions}
      class="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[var(--hmdm-radius-sm)] px-2 text-xs font-medium text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
      onclick={() => (showOptions = true)}
    >
      <svg class="h-4 w-4 shrink-0 text-[var(--hmdm-accent)]" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <path d="M4 7h10M18 7h2M4 17h4M12 17h8M14 5v4M8 15v4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
        <circle cx="16" cy="7" r="2" stroke="currentColor" stroke-width="1.7" />
        <circle cx="10" cy="17" r="2" stroke="currentColor" stroke-width="1.7" />
      </svg>
      <span>{t.tbOptions}</span>
    </button>

    <div class="ms-auto flex min-w-[140px] w-48 shrink items-center relative">
      <svg
        class="pointer-events-none absolute start-2.5 h-3.5 w-3.5 text-[var(--hmdm-text-muted)]"
        viewBox="0 0 16 16"
        fill="none"
        aria-hidden="true"
      >
        <circle cx="7" cy="7" r="4.5" stroke="currentColor" stroke-width="1.4" />
        <path d="M10.5 10.5L13.5 13.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
      <input
        bind:this={searchInputRef}
        type="search"
        bind:value={searchQuery}
        placeholder={t.searchPlaceholder}
        class="h-8 w-full rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] ps-8 pe-2.5 text-xs text-[var(--hmdm-text)] placeholder:text-[var(--hmdm-text-muted)]/75 focus:border-[var(--hmdm-accent)] focus:outline-none"
      />
    </div>
  </nav>

  {#if shutdownCountdown}
    <div
      class="mx-3 mt-2 flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-1.5 text-xs font-semibold text-[var(--hmdm-danger)]"
    >
      <span>
        {lang === 'ar'
          ? `سيتم إيقاف تشغيل الجهاز خلال ${shutdownCountdown.seconds} ثانية (${shutdownCountdown.reason})`
          : `PC will shut down in ${shutdownCountdown.seconds}s (${shutdownCountdown.reason})`}
      </span>
      <button
        type="button"
        class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-danger)] px-2.5 py-0.5 text-[11px] font-bold text-white hover:opacity-90"
        onclick={() => void handleAbortShutdown()}
      >
        {t.cancelBtn}
      </button>
    </div>
  {/if}

  {#if errorMsg}
    <div
      class="mx-3 mt-2 flex items-center justify-between gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-1.5 text-xs text-[var(--hmdm-danger)]"
    >
      <span class="truncate">{errorMsg}</span>
      <button type="button" class="text-[11px] font-bold" onclick={() => (errorMsg = null)}>×</button>
    </div>
  {/if}

  {#if appUpdateInfo?.status === 'available' && appUpdateInfo.latest_version !== appUpdateDismissedVersion}
    {@const pct =
      appUpdateProgress && appUpdateProgress.total_bytes && appUpdateProgress.total_bytes > 0
        ? Math.min(100, Math.round((appUpdateProgress.downloaded_bytes / appUpdateProgress.total_bytes) * 100))
        : null}
    <div
      class="mx-3 mt-2 flex flex-col gap-1.5 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] px-3 py-2 text-xs"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-2 font-semibold text-[var(--hmdm-text)]">
          <span class="rounded-[4px] bg-[var(--hmdm-accent)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--hmdm-accent-text)]">
            <bdi dir="ltr">v{appUpdateInfo.latest_version}</bdi>
          </span>
          <span>{t.appUpdateAvailablePrefix} <bdi dir="ltr">v{appUpdateInfo.latest_version}</bdi></span>
          {#if appUpdateInfo.is_portable || appUpdateInfo.action === 'open_release_page'}
            <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-1.5 py-0.5 text-[10px] text-[var(--hmdm-text-muted)]">
              {t.appUpdatePortableBadge}
            </span>
          {/if}
        </div>
        <div class="flex items-center gap-1.5">
          {#if !installingAppUpdate}
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-2.5 py-1 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
              onclick={() => void handleInstallOrOpenAppUpdate(false)}
            >
              {appUpdateInfo.is_portable || appUpdateInfo.action === 'open_release_page'
                ? t.appUpdateDownloadPortableBtn
                : t.appUpdateInstallBtn}
            </button>
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1 text-[11px] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
              onclick={() => openOptionsTab('tools')}
            >
              {t.appUpdateDetailsBtn}
            </button>
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1 text-[11px] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]"
              onclick={() => {
                confirmPauseForUpdate = false;
                appUpdateDismissedVersion = appUpdateInfo?.latest_version ?? null;
              }}
            >
              {t.appUpdateLaterBtn}
            </button>
          {/if}
        </div>
      </div>

      {#if confirmPauseForUpdate && !installingAppUpdate}
        <div class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-warning-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px]">
          <span class="font-medium text-[var(--hmdm-warning)]">
            {t.appUpdateActiveWarnTitle} <bdi dir="ltr">({activeDownloadsForUpdate})</bdi>
          </span>
          <div class="flex items-center gap-1.5">
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-warning)] px-2.5 py-0.5 font-bold text-black hover:opacity-90"
              onclick={() => void handleInstallOrOpenAppUpdate(true)}
            >
              {t.appUpdateConfirmPauseBtn}
            </button>
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] px-2 py-0.5 text-[var(--hmdm-text-muted)]"
              onclick={() => (confirmPauseForUpdate = false)}
            >
              {t.cancelBtn}
            </button>
          </div>
        </div>
      {/if}

      {#if installingAppUpdate && appUpdateProgress}
        <div class="space-y-1">
          <div class="flex items-center justify-between text-[11px] text-[var(--hmdm-text-muted)]">
            <span>
              {appUpdateProgress.phase === 'pausing_downloads'
                ? t.appUpdatePausing
                : appUpdateProgress.phase === 'installing'
                  ? t.appUpdateInstalling
                  : t.appUpdateDownloading}
            </span>
            {#if pct !== null}
              <span><bdi dir="ltr">{pct}%</bdi></span>
            {/if}
          </div>
          <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--hmdm-surface)]">
            <div
              class="h-full bg-[var(--hmdm-accent)] transition-all"
              style:width={pct !== null ? `${pct}%` : '45%'}
            ></div>
          </div>
        </div>
      {/if}

      {#if appUpdateError}
        <div class="text-[11px] font-medium text-[var(--hmdm-danger)]">{appUpdateError}</div>
      {/if}
    </div>
  {/if}

  {#if clipboardBanner}
    <div
      class="mx-3 mt-2 flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] px-3 py-1.5 text-xs"
    >
      <div class="flex min-w-0 flex-1 items-center gap-2">
        <span class="shrink-0 rounded-[4px] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-surface)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--hmdm-accent)]">
          {clipboardKindLabel(clipboardBanner.kind)}
        </span>
        <span class="shrink-0 font-semibold text-[var(--hmdm-text)]">{t.clipboardDetectedPrefix}</span>
        <span class="min-w-0 truncate text-[11px] text-[var(--hmdm-text-muted)]" title={clipboardBanner.url}>
          <bdi dir="ltr">{clipboardBanner.url}</bdi>
        </span>
      </div>
      <div class="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
          onclick={() => {
            if (!clipboardBanner) return;
            const url = clipboardBanner.url;
            clipboardBanner = null;
            openAddUrlDialog(url);
          }}
        >
          {t.clipboardAddBtn}
        </button>
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[11px] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => (clipboardBanner = null)}
        >
          {t.dismissBtn}
        </button>
      </div>
    </div>
  {/if}

  {#if completedBanner}
    <div
      class="mx-3 mt-2 flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-3 py-1.5 text-xs"
    >
      <div class="flex items-center gap-2 font-semibold text-[var(--hmdm-seg-done)]">
        <span>{t.completedBannerPrefix}</span>
        <span><bdi dir="ltr">{completedBanner.filename}</bdi></span>
      </div>
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-seg-done)] px-2.5 py-0.5 text-[11px] font-semibold text-white hover:opacity-90"
          onclick={() => completedBanner && void handleOpenFile(completedBanner.download_id)}
        >
          {t.openVideoBtn}
        </button>
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[11px] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => completedBanner && void handleOpenFolder(completedBanner.download_id)}
        >
          {t.openFolderBtn}
        </button>
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[11px] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => (completedBanner = null)}
        >
          {t.dismissBtn}
        </button>
      </div>
    </div>
  {/if}

  <!-- Edge-to-Edge Split Workspace -->
  <div class="flex min-h-0 flex-1 flex-col overflow-hidden bg-[var(--hmdm-surface)] md:flex-row">
    <!-- Categories & Queues Sidebar -->
    <aside
      class="w-full shrink-0 overflow-y-auto border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2.5 md:w-52 md:border-b-0 md:border-e"
    >
      <div class="mb-1.5 px-2 text-[10px] font-bold uppercase tracking-wider text-[var(--hmdm-text-muted)]">
        {t.categoriesHeading}
      </div>
      <ul class="space-y-0.5 text-xs">
        {#each primaryCategories as [id, label]}
          {@const count = categoryCount(id)}
          {@const iconColor = categoryIconColor(id)}
          <li>
            <button
              type="button"
              class="flex w-full items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] px-2.5 py-1.5 text-start font-medium transition {!selectedQueueFilter && selectedCategory === id
                ? 'bg-[var(--hmdm-accent-soft)] font-semibold text-[var(--hmdm-accent)]'
                : 'text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
              onclick={() => {
                selectedQueueFilter = null;
                selectedCategory = id;
              }}
            >
              <span class="flex min-w-0 items-center gap-2">
                <svg class="h-3.5 w-3.5 shrink-0" viewBox="0 0 16 16" fill="none" aria-hidden="true" style:color={iconColor}>
                  {#if id === 'video'}
                    <rect x="1.5" y="3" width="10" height="10" rx="1.8" stroke="currentColor" stroke-width="1.4" />
                    <path d="M11.5 6.5l3-2v7l-3-2V6.5z" fill="currentColor" />
                  {:else if id === 'images'}
                    <rect x="2" y="2.5" width="12" height="11" rx="1.6" stroke="currentColor" stroke-width="1.4" />
                    <circle cx="5.5" cy="6" r="1.15" fill="currentColor" />
                    <path d="M2.5 11.5l3.2-3.2 2.4 2.4 2.3-2.5 3.1 3.3" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" />
                  {:else if id === 'music'}
                    <path d="M6 12V4l7-1.5v8M6 12a1.8 1.8 0 1 1-3.6 0 1.8 1.8 0 0 1 3.6 0zm7-1.5a1.8 1.8 0 1 1-3.6 0 1.8 1.8 0 0 1 3.6 0z" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" />
                  {:else if id === 'compressed'}
                    <rect x="2.5" y="2" width="11" height="12" rx="1.6" stroke="currentColor" stroke-width="1.4" />
                    <path d="M8 2v9M6.5 4h3M6.5 6.5h3M6.5 9h3" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" />
                  {:else if id === 'documents'}
                    <path d="M4 2h5.5L13 5.5V14H4V2z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
                    <path d="M6 8.5h4.5M6 11h3.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
                  {:else if id === 'programs'}
                    <rect x="2" y="2.5" width="12" height="11" rx="1.6" stroke="currentColor" stroke-width="1.4" />
                    <path d="M2 6h12M5 9.5l1.5 1.5L9.5 8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" />
                  {:else if id === 'torrent'}
                    <path d="M4.5 2.5v5.5a3.5 3.5 0 0 0 7 0V2.5M4.5 5h2M9.5 5h2" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                  {:else}
                    <path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                  {/if}
                </svg>
                <span class="truncate">{label}</span>
              </span>
              {#if count > 0}
                <span class="rounded-full bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.2 text-[10px] font-semibold text-[var(--hmdm-text-muted)]"><bdi dir="ltr">{count}</bdi></span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>

      <div class="my-2.5 border-t border-[var(--hmdm-border-subtle)]"></div>
      <ul class="space-y-0.5 text-xs">
        {#each statusCategories as [id, label]}
          {@const count = categoryCount(id)}
          {@const iconColor = categoryIconColor(id)}
          <li>
            <button
              type="button"
              class="flex w-full items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] px-2.5 py-1.5 text-start font-medium transition {!selectedQueueFilter && selectedCategory === id
                ? 'bg-[var(--hmdm-accent-soft)] font-semibold text-[var(--hmdm-accent)]'
                : 'text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
              onclick={() => {
                selectedQueueFilter = null;
                selectedCategory = id;
              }}
            >
              <span class="flex min-w-0 items-center gap-2">
                <span class="h-2 w-2 shrink-0 rounded-full" style:background-color={iconColor}></span>
                <span class="truncate">{label}</span>
              </span>
              {#if count > 0}
                <span class="rounded-full bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.2 text-[10px] font-semibold text-[var(--hmdm-text-muted)]"><bdi dir="ltr">{count}</bdi></span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>

      {#if queues.length > 0}
        <div class="my-2 border-t border-[var(--hmdm-border)]"></div>
        <div class="mb-1 flex items-center justify-between px-2">
          <span class="text-[10.5px] font-bold uppercase tracking-wide text-[var(--hmdm-text-muted)]">
            {t.tbScheduler}
          </span>
          <button
            type="button"
            class="text-[10px] font-semibold text-[var(--hmdm-accent)] hover:underline"
            onclick={() => (showScheduler = true)}
          >
            +
          </button>
        </div>
        <ul class="space-y-0.5 text-xs">
          {#each queues as q (q.id)}
            {@const qCount = queueCount(q.id)}
            <li class="flex items-center gap-0.5">
              <button
                type="button"
                class="flex min-w-0 flex-1 items-center justify-between rounded-[var(--hmdm-radius-sm)] px-2 py-1 text-start font-medium transition {selectedQueueFilter === q.id
                  ? 'bg-[var(--hmdm-accent-soft)] font-bold text-[var(--hmdm-accent)]'
                  : 'text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => (selectedQueueFilter = selectedQueueFilter === q.id ? null : q.id)}
              >
                <span class="truncate">{q.name}</span>
                {#if qCount > 0}
                  <span class="text-[10px] opacity-75"><bdi dir="ltr">{qCount}</bdi></span>
                {/if}
              </button>
              <button
                type="button"
                title={t.ctxResume}
                class="rounded-[var(--hmdm-radius-sm)] px-1 py-0.5 text-[10px] text-[var(--hmdm-seg-done)] hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => void handleStartQueue(q.id)}
              >
                ▶
              </button>
              <button
                type="button"
                title={t.tbStop}
                class="rounded-[var(--hmdm-radius-sm)] px-1 py-0.5 text-[10px] text-[var(--hmdm-warning)] hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => void handleStopQueue(q.id)}
              >
                ■
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </aside>

    <!-- Downloads Table + Collapsible Bottom Inspector -->
    <div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <!-- Prism View Header + Status Filter Chips -->
      <div class="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-3.5 py-2">
        <div class="flex min-w-0 items-baseline gap-2.5">
          <h1 class="truncate text-sm font-bold text-[var(--hmdm-text)]">{activeViewTitle}</h1>
          <span class="shrink-0 text-[11px] text-[var(--hmdm-text-muted)]">
            <bdi dir="ltr">{filteredDownloads.length}</bdi> {lang === 'ar' ? 'ملف' : 'items'}
            {#if filteredTotalBytes > 0}
              · <bdi dir="ltr">{formatBytes(filteredTotalBytes)}</bdi>
            {/if}
          </span>
        </div>

        <div class="flex shrink-0 items-center gap-2">
          {#if staleQueuedCount > 0}
            <button
              type="button"
              disabled={clearingStaleQueued}
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-danger-soft)] hover:text-[var(--hmdm-danger)] disabled:opacity-50"
              onclick={() => void handleClearStaleQueued()}
            >
              {lang === 'ar'
                ? `مسح المعلّقة (${staleQueuedCount})`
                : `Clear queued (${staleQueuedCount})`}
            </button>
          {/if}
          <div class="flex shrink-0 items-center gap-1 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-frame)] p-0.5 text-[11px]">
            {#each statusFilterChips as [chipId, chipLabel]}
              <button
                type="button"
                class="rounded-[5px] px-2 py-0.5 font-medium transition {statusFilter === chipId
                  ? 'bg-[var(--hmdm-surface)] font-semibold text-[var(--hmdm-accent)] shadow-xs'
                  : 'text-[var(--hmdm-text-muted)] hover:text-[var(--hmdm-text)]'}"
                onclick={() => (statusFilter = chipId)}
              >
                {chipLabel}
              </button>
            {/each}
          </div>
        </div>
      </div>

      <div
        bind:this={tableScrollEl}
        onscroll={handleTableScroll}
        class="min-h-0 flex-1 overflow-x-hidden overflow-y-auto"
      >
        <table class="w-full table-fixed border-collapse text-xs">
          <colgroup>
            <col class="w-[40%]" />
            <col class="w-[11%]" />
            <col class="w-[27%]" />
            <col class="w-[12%]" />
            <col class="w-[10%]" />
          </colgroup>
          <thead class="sticky top-0 z-10">
            <tr class="border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] text-[var(--hmdm-text-muted)]">
              <th class="px-3 py-2 text-start font-semibold">{t.colFileName}</th>
              <th class="px-2 py-2 text-start font-semibold">{t.colSize}</th>
              <th class="px-2 py-2 text-start font-semibold">{t.colProgress}</th>
              <th class="px-2 py-2 text-start font-semibold">{t.colSpeed}</th>
              <th class="px-2 py-2 text-start font-semibold">{t.colTimeLeft}</th>
            </tr>
          </thead>
          <tbody>
            {#if virtualWindow.topPad > 0}
              <tr aria-hidden="true">
                <td colspan="5" style={`height: ${virtualWindow.topPad}px; padding: 0; border: 0;`}></td>
              </tr>
            {/if}

            {#each virtualWindow.items as item (item.id)}
              {@const pct = calcPercent(item)}
              {@const badge = fileBadgeInfo(item)}
              {@const host = extractHost(item.url)}
              <tr
                style={`height: var(--hmdm-row-h, 54px);`}
                class="cursor-pointer border-b border-[var(--hmdm-border-subtle)] transition {selectedDownloadId === item.id
                  ? 'bg-[var(--hmdm-accent-soft)]'
                  : 'hover:bg-[var(--hmdm-surface-subtle)]/70'}"
                onclick={() => (selectedDownloadId = item.id)}
                ondblclick={() => handleRowDoubleClick(item)}
                oncontextmenu={(e) => openRowContextMenu(e, item)}
              >
                <td class="px-3 font-semibold" style="padding-top: var(--hmdm-cell-py, 6px); padding-bottom: var(--hmdm-cell-py, 6px);">
                  <div class="flex min-w-0 items-center gap-2.5">
                    <div
                      class="flex h-7 w-7 shrink-0 items-center justify-center rounded-[7px]"
                      style:background-color={badge.bg}
                      style:color={badge.color}
                      aria-hidden="true"
                    >
                      <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none">
                        {#if badge.kind === 'video'}
                          <polygon points="5.5,3.5 13,8 5.5,12.5" fill="currentColor" />
                        {:else if badge.kind === 'images'}
                          <rect x="2.2" y="2.8" width="11.6" height="10.4" rx="1.5" stroke="currentColor" stroke-width="1.35" />
                          <circle cx="5.7" cy="6.1" r="1.1" fill="currentColor" />
                          <path d="M2.7 11.3l3.1-3.1 2.3 2.3 2.2-2.4 3 3.2" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" />
                        {:else if badge.kind === 'music'}
                          <path d="M6 12V4l6-1.2V11" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                          <circle cx="4.5" cy="12" r="1.5" fill="currentColor" />
                          <circle cx="10.5" cy="11" r="1.5" fill="currentColor" />
                        {:else if badge.kind === 'compressed'}
                          <rect x="3" y="2.5" width="10" height="11" rx="1.4" stroke="currentColor" stroke-width="1.4" />
                          <path d="M8 2.5v8M6.5 5h3M6.5 8h3" stroke="currentColor" stroke-width="1.2" />
                        {:else if badge.kind === 'torrent'}
                          <path d="M4.5 2.5v5.5a3.5 3.5 0 0 0 7 0V2.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
                        {:else if badge.kind === 'programs'}
                          <rect x="2.5" y="3" width="11" height="10" rx="1.4" stroke="currentColor" stroke-width="1.4" />
                          <path d="M2.5 6h11" stroke="currentColor" stroke-width="1.3" />
                        {:else}
                          <path d="M4 2h5.5L13 5.5V14H4V2z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
                        {/if}
                      </svg>
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="flex min-w-0 items-center gap-1.5">
                        <span class="min-w-0 truncate text-[12px] font-semibold text-[var(--hmdm-text)]" title={item.filename}>
                          <bdi dir="ltr">{item.filename}</bdi>
                        </span>
                        {#if item.av_scan_status === 'clean'}
                          <span title={t.inspectorAvClean} class="shrink-0 text-[10px] font-bold text-[var(--hmdm-seg-done)]">✓</span>
                        {:else if item.av_scan_status === 'pending'}
                          <span title={t.inspectorAvPending} class="shrink-0 text-[10px] text-[var(--hmdm-accent)]">…</span>
                        {:else if item.av_scan_status === 'threat_detected'}
                          <span title={item.av_scan_detail || t.inspectorAvThreat} class="shrink-0 rounded-[4px] bg-[var(--hmdm-danger)] px-1 text-[9.5px] font-bold text-white">!</span>
                        {/if}
                      </div>
                      {#if density !== 'compact'}
                        <div class="mt-0.5 flex min-w-0 items-center gap-1.5 text-[10.5px] font-normal text-[var(--hmdm-text-muted)]">
                          {#if host}
                            <span class="truncate"><bdi dir="ltr">{host}</bdi></span>
                            <span>·</span>
                          {/if}
                          <span class="shrink-0">
                            <bdi dir="ltr">{item.source_kind === 'torrent' ? 'BitTorrent' : getFormatShortLabel(item.format_preset)}</bdi>
                          </span>
                        </div>
                      {/if}
                    </div>
                  </div>
                </td>
                <td class="truncate whitespace-nowrap px-2 text-[var(--hmdm-text-muted)]" style="padding-top: var(--hmdm-cell-py, 6px); padding-bottom: var(--hmdm-cell-py, 6px);">
                  <bdi dir="ltr">{formatBytes(item.total_bytes)}</bdi>
                </td>
                <td class="px-2" style="padding-top: var(--hmdm-cell-py, 6px); padding-bottom: var(--hmdm-cell-py, 6px);">
                  <div class="flex flex-col gap-1">
                    <SegmentProgressBar
                      segments={item.segments}
                      percent={pct}
                      status={item.status}
                      phase={item.phase}
                    />
                    <div class="flex items-center justify-between gap-1.5">
                      <span class="inline-flex min-w-0 items-center gap-1.5 truncate text-[10.5px] font-medium text-[var(--hmdm-text-muted)]">
                        <span class="h-1.5 w-1.5 shrink-0 rounded-full" style:background-color={statusDotColor(item)}></span>
                        <span class="truncate">{formatStatusLabel(item)} (<bdi dir="ltr">{pct.toFixed(0)}%</bdi>)</span>
                      </span>
                      {#if item.status === 'completed'}
                        <div class="flex shrink-0 items-center gap-1">
                          <button
                            type="button"
                            class="rounded-[4px] bg-[var(--hmdm-seg-done)] px-1.5 py-0.2 text-[10px] font-semibold text-white hover:opacity-90"
                            onclick={(e) => {
                              e.stopPropagation();
                              void handleOpenFile(item.id);
                            }}
                          >
                            {t.openVideoBtn}
                          </button>
                          <button
                            type="button"
                            class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.2 text-[10px] font-semibold text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
                            onclick={(e) => {
                              e.stopPropagation();
                              void handleOpenFolder(item.id);
                            }}
                          >
                            {t.openFolderBtn}
                          </button>
                        </div>
                      {:else if item.status === 'needs_refresh' || item.status === 'failed'}
                        <button
                          type="button"
                          class="shrink-0 rounded-[4px] border border-[var(--hmdm-cyan)]/50 bg-[var(--hmdm-accent-soft)] px-1.5 py-0.2 text-[10px] font-semibold text-[var(--hmdm-cyan)] hover:opacity-90"
                          onclick={(e) => {
                            e.stopPropagation();
                            refreshTarget = item;
                          }}
                        >
                          {t.tbRefreshLink}
                        </button>
                      {/if}
                    </div>
                    {#if (item.status === 'failed' || item.status === 'needs_refresh') && (item.error_message || item.error_code)}
                      <span class="truncate text-[9.5px] text-[var(--hmdm-danger)]" title={item.error_message || item.error_code || ''}>
                        {item.error_message || item.error_code}
                      </span>
                    {/if}
                  </div>
                </td>
                <td class="truncate whitespace-nowrap px-2 text-[var(--hmdm-text-muted)]" style="padding-top: var(--hmdm-cell-py, 6px); padding-bottom: var(--hmdm-cell-py, 6px);">
                  <bdi dir="ltr">{formatSpeed(item.speed_bytes_per_sec)}</bdi>
                </td>
                <td class="truncate whitespace-nowrap px-2 text-[var(--hmdm-text-muted)]" style="padding-top: var(--hmdm-cell-py, 6px); padding-bottom: var(--hmdm-cell-py, 6px);">
                  <bdi dir="ltr">{formatEta(item.eta_seconds)}</bdi>
                </td>
              </tr>
            {/each}

            {#if virtualWindow.bottomPad > 0}
              <tr aria-hidden="true">
                <td colspan="5" style={`height: ${virtualWindow.bottomPad}px; padding: 0; border: 0;`}></td>
              </tr>
            {/if}
          </tbody>
        </table>

        {#if filteredDownloads.length === 0}
          <div class="flex flex-1 flex-col items-center justify-center p-8 text-center">
            <img
              src="/hmdm-logo.png"
              alt="HMDM"
              class="mb-3 h-28 w-28 object-contain drop-shadow-[0_4px_14px_rgba(0,0,0,0.38)]"
            />
            <p class="text-sm font-bold text-[var(--hmdm-text)]">{t.emptyTitle}</p>
            <p class="mt-1 max-w-md text-xs text-[var(--hmdm-text-muted)]">{t.emptyDesc}</p>

            <div
              class="mt-5 w-full max-w-md rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3 text-start"
            >
              <div class="mb-2 text-[11px] font-bold text-[var(--hmdm-text-muted)]">
                {t.legendHeading}
              </div>
              <SegmentProgressBar
                segments={[
                  { segment_index: 0, start_byte: 0, end_byte: 99, downloaded_bytes: 100, state: 'completed' },
                  { segment_index: 1, start_byte: 100, end_byte: 199, downloaded_bytes: 75, state: 'active' },
                  { segment_index: 2, start_byte: 200, end_byte: 299, downloaded_bytes: 40, state: 'active' },
                  { segment_index: 3, start_byte: 300, end_byte: 399, downloaded_bytes: 0, state: 'pending' },
                ]}
                percent={54}
                status="downloading"
              />
              <div class="mt-2.5 flex flex-wrap items-center gap-4 text-[11px] text-[var(--hmdm-text-muted)]">
                <span class="inline-flex items-center gap-1.5">
                  <span class="h-2.5 w-2.5 rounded-[2px]" style="background-color: var(--hmdm-seg-done)"></span>
                  {t.legendDone}
                </span>
                <span class="inline-flex items-center gap-1.5">
                  <span class="h-2.5 w-2.5 rounded-[2px]" style="background-color: var(--hmdm-seg-active)"></span>
                  {t.legendActive}
                </span>
                <span class="inline-flex items-center gap-1.5">
                  <span class="h-2.5 w-2.5 rounded-[2px]" style="background-color: var(--hmdm-seg-track)"></span>
                  {t.legendPending}
                </span>
              </div>
            </div>
          </div>
        {/if}
      </div>

      <!-- Collapsible Bottom Details Inspector -->
      <BottomInspector
        item={selectedDownload}
        speedHistory={selectedSpeedHistory}
        collapsed={inspectorCollapsed}
        {t}
        onToggleCollapse={() => (inspectorCollapsed = !inspectorCollapsed)}
        onOpenFolder={(id) => void handleOpenFolder(id)}
        onRefreshLink={(item) => (refreshTarget = item)}
        onOpenMediaTools={(item) => (mediaToolsTarget = item)}
        onChangePostAction={(id, action) => void handleChangePostAction(id, action)}
      />
    </div>
  </div>

  <!-- Sleek Status Bar -->
  <footer
    class="flex h-7 shrink-0 items-center justify-between gap-3 border-t border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-3 text-[11px] text-[var(--hmdm-text-muted)]"
  >
    <div class="flex min-w-0 items-center gap-3">
      <span>
        {t.statusActiveCount}: <strong class="text-[var(--hmdm-text)]"><bdi dir="ltr">{activeDownloads.length}</bdi></strong>
      </span>
      {#if totalActiveSpeed > 0}
        <span>
          {t.statusTotalSpeed}: <strong class="text-[var(--hmdm-accent)]"><bdi dir="ltr">{formatSpeed(totalActiveSpeed)}</bdi></strong>
        </span>
      {/if}
      {#if downloadDir}
        <button
          type="button"
          class="hidden truncate hover:text-[var(--hmdm-text)] sm:inline"
          title={downloadDir}
          onclick={() => void handleOpenDefaultDir()}
        >
          {t.statusSaveDir}: <bdi dir="ltr">{downloadDir}</bdi>
        </button>
      {/if}
    </div>

    {#if toolsBootstrap.phase === 'preparing'}
      <div class="flex shrink-0 items-center gap-1.5 text-[var(--hmdm-accent)]">
        <span class="inline-block h-2.5 w-2.5 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
        <span>{t.toolsPreparingMsg}</span>
      </div>
    {/if}
  </footer>

  <!-- Context Menu -->
  {#if contextMenu}
    {@const ctxItem = contextMenu.item}
    <div
      class="fixed z-50 w-52 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] py-1 text-xs shadow-xl"
      style={`left: ${contextMenu.x}px; top: ${contextMenu.y}px;`}
      role="menu"
    >
      {#if ctxItem.status === 'completed'}
        <button
          type="button"
          class="block w-full px-3 py-1.5 text-start hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => void handleOpenFile(ctxItem.id)}
        >
          {t.ctxOpenFile}
        </button>
      {/if}
      <button
        type="button"
        class="block w-full px-3 py-1.5 text-start hover:bg-[var(--hmdm-surface-hover)]"
        onclick={() => void handleOpenFolder(ctxItem.id)}
      >
        {t.ctxOpenFolder}
      </button>
      {#if ctxItem.status !== 'completed' && ctxItem.status !== 'downloading'}
        <button
          type="button"
          class="block w-full px-3 py-1.5 text-start hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => void handleResumeId(ctxItem.id)}
        >
          {t.ctxResume}
        </button>
      {/if}
      {#if ctxItem.status === 'downloading'}
        <button
          type="button"
          class="block w-full px-3 py-1.5 text-start hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => void handlePauseId(ctxItem.id)}
        >
          {t.ctxPause}
        </button>
      {/if}
      {#if ctxItem.status !== 'completed' && ctxItem.source_kind !== 'torrent'}
        <button
          type="button"
          class="block w-full px-3 py-1.5 text-start text-[var(--hmdm-cyan)] hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => (refreshTarget = ctxItem)}
        >
          {t.ctxRefreshLink}
        </button>
      {/if}
      {#if ctxItem.status === 'completed'}
        <button
          type="button"
          class="block w-full px-3 py-1.5 text-start hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => (mediaToolsTarget = ctxItem)}
        >
          {t.ctxMediaTools}
        </button>
      {/if}
      <button
        type="button"
        class="block w-full px-3 py-1.5 text-start hover:bg-[var(--hmdm-surface-hover)]"
        onclick={() => (detailsItemId = ctxItem.id)}
      >
        {t.ctxDetails}
      </button>
      <button
        type="button"
        class="block w-full px-3 py-1.5 text-start hover:bg-[var(--hmdm-surface-hover)]"
        onclick={() => void copyUrlToClipboard(ctxItem.url)}
      >
        {t.ctxCopyUrl}
      </button>
      <div class="my-1 border-t border-[var(--hmdm-border)]"></div>
      <button
        type="button"
        class="block w-full px-3 py-1.5 text-start text-[var(--hmdm-danger)] hover:bg-[var(--hmdm-danger-soft)]"
        onclick={() => void handleDeleteId(ctxItem.id, false)}
      >
        {t.ctxDeleteEntry}
      </button>
      <button
        type="button"
        class="block w-full px-3 py-1.5 text-start text-[var(--hmdm-danger)] hover:bg-[var(--hmdm-danger-soft)]"
        onclick={() => void handleDeleteId(ctxItem.id, true)}
      >
        {t.ctxDeleteWithFile}
      </button>
    </div>
  {/if}

  {#if dialogRequest}
    <DownloadDialog
      mode={dialogRequest.mode}
      initialDownloadId={dialogRequest.downloadId}
      initialUrl={dialogRequest.url}
      initialTitle={dialogRequest.title}
      initialFilename={dialogRequest.filename}
      defaultSaveDir={downloadDir}
      {defaultFormatPreset}
      {drives}
      {lang}
      {t}
      {queues}
      defaultMaxConnections={maxConnections}
      defaultStopSeeding={torrentStopSeedingDefault}
      onClose={handleDialogClosed}
      onConfirmed={handleDialogConfirmed}
    />
  {/if}

  {#if detailsItem}
    <DownloadDetailsModal
      item={detailsItem}
      {t}
      onClose={() => (detailsItemId = null)}
      onOpenFolder={(id) => void handleOpenFolder(id)}
    />
  {/if}

  {#if showBatch}
    <BatchModal
      defaultSaveDir={downloadDir}
      {queues}
      {t}
      onClose={() => (showBatch = false)}
      onEnqueued={() => void refreshDownloadsList()}
    />
  {/if}

  {#if showGrabber}
    <SiteGrabberModal
      defaultSaveDir={downloadDir}
      {queues}
      initialLinks={pendingPageLinks}
      {t}
      onClose={() => {
        showGrabber = false;
        pendingPageLinks = null;
      }}
      onEnqueued={() => void refreshDownloadsList()}
    />
  {/if}

  {#if showScheduler}
    <SchedulerModal
      {t}
      onClose={() => (showScheduler = false)}
      onQueuesChanged={(nextQueues) => (queues = nextQueues)}
    />
  {/if}

  {#if refreshTarget}
    <RefreshLinkModal
      item={refreshTarget}
      {t}
      onClose={() => (refreshTarget = null)}
      onRefreshed={() => void refreshDownloadsList()}
    />
  {/if}

  {#if mediaToolsTarget}
    <MediaToolsModal
      item={mediaToolsTarget}
      {t}
      onClose={() => (mediaToolsTarget = null)}
    />
  {/if}

  {#if showOptions}
    <OptionsModal
      initialTab={optionsInitialTab}
      {lang}
      {theme}
      {density}
      {oneClickDownload}
      {defaultFormatPreset}
      {downloadDir}
      {useCategorySubfolders}
      {maxConnections}
      {lastUsedConnections}
      {maxConcurrentDownloads}
      {speedLimitKbps}
      {autoUpdateTools}
      {autoCheckAppUpdates}
      {appUpdateInfo}
      {checkingAppUpdate}
      {installingAppUpdate}
      {appUpdateProgress}
      {appUpdateError}
      {confirmPauseForUpdate}
      {activeDownloadsForUpdate}
      {autostartEnabled}
      {debridTimeoutSecs}
      {preferH264Aac}
      {fallback404ToBrowser}
      {avScanEnabled}
      {torrentStopSeedingDefault}
      {drives}
      {appInfo}
      {ipcMessages}
      {manifest}
      {toolStatuses}
      {toolsBootstrap}
      {t}
      onClose={() => {
        showOptions = false;
        optionsInitialTab = 'general';
      }}
      onToggleAutoCheckAppUpdates={toggleAutoCheckAppUpdates}
      onCheckAppUpdate={() => void handleCheckAppUpdate()}
      onInstallOrOpenAppUpdate={(force) => void handleInstallOrOpenAppUpdate(force)}
      onCancelPauseForUpdate={() => (confirmPauseForUpdate = false)}
      onSelectLang={selectLang}
      onSelectTheme={selectTheme}
      onSelectDensity={selectDensity}
      onToggleOneClick={toggleOneClick}
      onSelectDefaultFormat={selectDefaultFormat}
      onChangeDownloadDir={changeDownloadDir}
      onToggleSubfolders={toggleSubfolders}
      onChangeMaxConnections={changeMaxConnections}
      onChangeMaxConcurrent={changeMaxConcurrent}
      onChangeSpeedLimitKbps={changeSpeedLimitKbps}
      onToggleAutoUpdateTools={toggleAutoUpdateTools}
      onToggleAutostart={(checked) => void toggleAutostart(checked)}
      onChangeDebridTimeoutSecs={changeDebridTimeoutSecs}
      onTogglePreferH264Aac={togglePreferH264Aac}
      onToggleFallback404ToBrowser={toggleFallback404}
      onToggleAvScan={toggleAvScan}
      onToggleTorrentStopSeedingDefault={toggleTorrentStopSeeding}
      onSyncTools={() => void handleSyncTools()}
      onRefreshBackend={() => void refreshBackendInfo()}
    />
  {/if}
</main>
