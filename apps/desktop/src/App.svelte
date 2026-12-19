<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { DICTIONARY, type Lang } from './lib/i18n';
  import { getFormatShortLabel, isFormatPresetId, type FormatPresetId } from './lib/formats';
  import {
    applyThemePreference,
    isThemePreference,
    loadInitialTheme,
    type ThemePreference,
  } from './lib/theme';
  import TitleBar from './lib/components/TitleBar.svelte';
  import SegmentProgressBar from './lib/SegmentProgressBar.svelte';
  import DownloadDialog from './lib/components/DownloadDialog.svelte';
  import DownloadDetailsModal from './lib/components/DownloadDetailsModal.svelte';
  import OptionsModal from './lib/components/OptionsModal.svelte';
  import {
    formatBytes,
    formatEta,
    formatSpeed,
    type AppInfo,
    type CategoryFilter,
    type DownloadCompletedPayload,
    type DownloadItem,
    type DownloadProgressPayload,
    type DriveSpaceInfo,
    type IpcEventPayload,
    type OpenDownloadDialogPayload,
    type ToolStatus,
    type ToolsBootstrapState,
    type ToolsManifest,
  } from './lib/types';

  const LANG_STORAGE_KEY = 'hmdm.lang';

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
  let oneClickDownload = $state(true);
  let defaultFormatPreset = $state<FormatPresetId>('mp4_720p');
  let downloadDir = $state('');
  let useCategorySubfolders = $state(false);
  let maxConnections = $state(16);
  let maxConcurrentDownloads = $state(3);
  let speedLimitKbps = $state(0);
  let autoUpdateTools = $state(true);
  let autostartEnabled = $state(false);
  let drives = $state<DriveSpaceInfo[]>([]);

  let selectedCategory = $state<CategoryFilter>('all');
  let selectedDownloadId = $state<number | null>(null);
  let searchQuery = $state('');
  let searchInputRef = $state<HTMLInputElement | null>(null);

  let dialogRequest = $state<{
    mode: 'add' | 'capture';
    downloadId: number | null;
    url: string;
    title: string | null;
    filename: string | null;
  } | null>(null);

  let detailsItemId = $state<number | null>(null);
  let showOptions = $state(false);
  let contextMenu = $state<{ x: number; y: number; item: DownloadItem } | null>(null);

  let appInfo = $state<AppInfo | null>(null);
  let manifest = $state<ToolsManifest | null>(null);
  let toolStatuses = $state<Record<string, ToolStatus>>({});
  let ipcMessages = $state<IpcEventPayload[]>([]);
  let downloads = $state<DownloadItem[]>([]);
  let errorMsg = $state<string | null>(null);
  let completedBanner = $state<DownloadCompletedPayload | null>(null);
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
    ['compressed', t.catCompressed],
    ['documents', t.catDocuments],
    ['music', t.catMusic],
    ['programs', t.catPrograms],
  ]);
  let statusCategories = $derived<[CategoryFilter, string][]>([
    ['unfinished', t.catUnfinished],
    ['finished', t.catFinished],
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

  function categoryCount(cat: CategoryFilter): number {
    if (cat === 'all') return downloads.length;
    if (cat === 'finished') return downloads.filter((d) => d.status === 'completed').length;
    if (cat === 'unfinished') return downloads.filter((d) => d.status !== 'completed').length;
    return downloads.filter((d) => (d.category_id ?? '').toLowerCase() === cat).length;
  }

  let filteredDownloads = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return downloads.filter((item) => {
      const catMatch =
        selectedCategory === 'all'
          ? true
          : selectedCategory === 'finished'
            ? item.status === 'completed'
            : selectedCategory === 'unfinished'
              ? item.status !== 'completed'
              : (item.category_id ?? '').toLowerCase() === selectedCategory;
      if (!catMatch) return false;
      if (!q) return true;
      return (
        item.filename.toLowerCase().includes(q) ||
        item.url.toLowerCase().includes(q) ||
        (item.category_id ?? '').toLowerCase().includes(q)
      );
    });
  });

  let selectedDownload = $derived(
    filteredDownloads.find((d) => d.id === selectedDownloadId) ?? null
  );

  let detailsItem = $derived(
    detailsItemId !== null ? downloads.find((d) => d.id === detailsItemId) ?? null : null
  );

  let activeDownloads = $derived(downloads.filter((d) => d.status === 'downloading'));
  let totalActiveSpeed = $derived(
    activeDownloads.reduce((sum, d) => sum + (d.speed_bytes_per_sec ?? 0), 0)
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

  function calcPercent(item: DownloadItem): number {
    if (item.status === 'completed') return 100;
    if (!item.total_bytes || item.total_bytes <= 0) return 0;
    return Math.min(100, (item.downloaded_bytes / item.total_bytes) * 100);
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

  function selectLang(next: Lang) {
    lang = next;
    void persistSetting('lang', next);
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

  async function toggleAutostart(checked: boolean) {
    autostartEnabled = checked;
    try {
      await invoke('set_autostart_enabled', { enabled: checked });
    } catch (err) {
      autostartEnabled = !checked;
      errorMsg = String(err);
    }
  }

  function openAddUrlDialog() {
    dialogRequest = {
      mode: 'add',
      downloadId: null,
      url: '',
      title: null,
      filename: null,
    };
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

  async function refreshBackendInfo() {
    errorMsg = null;
    try {
      const [
        info,
        toolsManifest,
        statuses,
        recentEvents,
        settings,
        dbDownloads,
        bootstrapState,
        effectiveDir,
        driveList,
        autoStart,
        pendingDlg,
      ] = await Promise.all([
        invoke<AppInfo>('get_app_info'),
        invoke<ToolsManifest>('get_tools_manifest'),
        invoke<Record<string, ToolStatus>>('get_tools_status'),
        invoke<IpcEventPayload[]>('get_recent_ipc_events'),
        invoke<Record<string, unknown>>('get_settings'),
        invoke<DownloadItem[]>('list_downloads'),
        invoke<ToolsBootstrapState>('get_tools_bootstrap_state'),
        invoke<string>('get_default_download_dir'),
        invoke<DriveSpaceInfo[]>('get_drive_spaces'),
        invoke<boolean>('get_autostart_enabled'),
        invoke<OpenDownloadDialogPayload | null>('take_pending_dialog'),
      ]);

      appInfo = info;
      manifest = toolsManifest;
      toolStatuses = statuses;
      toolsBootstrap = bootstrapState;
      mergeIpcEvents(recentEvents);
      downloads = dbDownloads;
      downloadDir = effectiveDir;
      drives = driveList;
      autostartEnabled = autoStart;

      if (isThemePreference(settings.theme)) theme = settings.theme;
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
      if (typeof settings.max_concurrent_downloads === 'number') {
        maxConcurrentDownloads = settings.max_concurrent_downloads;
      }
      if (typeof settings.speed_limit_bps === 'number') {
        speedLimitKbps = Math.round(settings.speed_limit_bps / 1024);
      }
      if (typeof settings.auto_update_tools === 'boolean') {
        autoUpdateTools = settings.auto_update_tools;
      }

      if (pendingDlg) {
        openCaptureDialog(pendingDlg);
      }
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
    const x = Math.min(e.clientX, window.innerWidth - 210);
    const y = Math.min(e.clientY, window.innerHeight - 260);
    contextMenu = { x: Math.max(8, x), y: Math.max(8, y), item };
  }

  function handleRowDoubleClick(item: DownloadItem) {
    if (item.status === 'completed') {
      void handleOpenFile(item.id);
    } else {
      detailsItemId = item.id;
    }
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
      listen<number>('hmdm://downloads-changed', () => {
        void invoke<DownloadItem[]>('list_downloads')
          .then((list) => {
            downloads = list;
          })
          .catch(() => {});
      }),
      listen<DownloadProgressPayload>('hmdm://download-progress', (event) => {
        const p = event.payload;
        let found = false;
        downloads = downloads.map((item) => {
          if (item.id !== p.download_id) return item;
          found = true;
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
          };
        });
        if (!found) {
          void invoke<DownloadItem[]>('list_downloads')
            .then((list) => {
              downloads = list;
            })
            .catch(() => {});
        }
      }),
      listen<DownloadCompletedPayload>('hmdm://download-completed', (event) => {
        completedBanner = event.payload;
        void invoke<DownloadItem[]>('list_downloads')
          .then((list) => {
            downloads = list;
          })
          .catch(() => {});
      }),
      listen<ToolsBootstrapState>('hmdm://tools-bootstrap', (event) => {
        toolsBootstrap = event.payload;
      }),
      listen<Record<string, ToolStatus>>('hmdm://tools-status', (event) => {
        toolStatuses = event.payload;
      }),
    ];
    return () => {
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
    version={appInfo?.version ?? '0.2.0'}
    minimizeLabel={t.winMinimize}
    maximizeLabel={t.winMaximize}
    restoreLabel={t.winRestore}
    closeLabel={t.winClose}
  />

  <!-- IDM Classic Toolbar -->
  <nav
    class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-3 py-2"
    aria-label="Toolbar"
  >
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        class="flex min-w-[66px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
        onclick={openAddUrlDialog}
      >
        <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <circle
            cx="12"
            cy="12"
            r="9"
            fill="var(--hmdm-accent-soft)"
            stroke="var(--hmdm-accent)"
            stroke-width="1.6"
          />
          <path d="M12 8v8M8 12h8" stroke="var(--hmdm-accent)" stroke-width="1.8" stroke-linecap="round" />
        </svg>
        <span>{t.tbAddUrl}</span>
      </button>

      <button
        type="button"
        disabled={!selectedDownload ||
          selectedDownload.status === 'completed' ||
          selectedDownload.status === 'downloading'}
        class="flex min-w-[66px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-45"
        onclick={() => selectedDownload && void handleResumeId(selectedDownload.id)}
      >
        <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <polygon
            points="7,5 19,12 7,19"
            fill="var(--hmdm-seg-done-soft)"
            stroke="var(--hmdm-seg-done)"
            stroke-width="1.6"
            stroke-linejoin="round"
          />
        </svg>
        <span>{t.tbResume}</span>
      </button>

      <button
        type="button"
        disabled={!selectedDownload || selectedDownload.status !== 'downloading'}
        class="flex min-w-[66px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-45"
        onclick={() => selectedDownload && void handlePauseId(selectedDownload.id)}
      >
        <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect
            x="6"
            y="6"
            width="12"
            height="12"
            rx="2"
            fill="var(--hmdm-surface-subtle)"
            stroke="var(--hmdm-warning)"
            stroke-width="1.6"
          />
        </svg>
        <span>{t.tbStop}</span>
      </button>

      <button
        type="button"
        disabled={activeDownloads.length === 0}
        class="flex min-w-[66px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-45"
        onclick={() => void handleStopAll()}
      >
        <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect x="5" y="7" width="10" height="10" rx="1.8" stroke="var(--hmdm-warning)" stroke-width="1.6" />
          <path d="M9 5h9a1 1 0 0 1 1 1v9" stroke="var(--hmdm-warning)" stroke-width="1.6" stroke-linecap="round" />
        </svg>
        <span>{t.tbStopAll}</span>
      </button>

      <button
        type="button"
        disabled={!selectedDownload}
        class="flex min-w-[66px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-45"
        onclick={() => selectedDownload && void handleDeleteId(selectedDownload.id, false)}
      >
        <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M5 7h14M9 7V5h6v2M8 7l1 12h6l1-12"
            fill="var(--hmdm-danger-soft)"
            stroke="var(--hmdm-danger)"
            stroke-width="1.6"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        <span>{t.tbDelete}</span>
      </button>

      <button
        type="button"
        class="flex min-w-[66px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
        onclick={() => (showOptions = true)}
      >
        <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <circle
            cx="12"
            cy="12"
            r="3"
            fill="var(--hmdm-accent-soft)"
            stroke="var(--hmdm-accent)"
            stroke-width="1.6"
          />
          <path
            d="M12 4v2.2M12 17.8V20M4 12h2.2M17.8 12H20M6.3 6.3l1.6 1.6M16.1 16.1l1.6 1.6M17.7 6.3l-1.6 1.6M7.9 16.1l-1.6 1.6"
            stroke="var(--hmdm-text-muted)"
            stroke-width="1.6"
            stroke-linecap="round"
          />
        </svg>
        <span>{t.tbOptions}</span>
      </button>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <input
        bind:this={searchInputRef}
        type="search"
        bind:value={searchQuery}
        placeholder={t.searchPlaceholder}
        class="w-44 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
      />

      <!-- Direct 1-Click Instant Toggle Pill -->
      <button
        type="button"
        title={t.instantPillTip}
        class="inline-flex items-center gap-2 rounded-[var(--hmdm-radius)] border px-3 py-1.5 text-xs font-semibold transition {oneClickDownload
          ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
          : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
        onclick={() => toggleOneClick(!oneClickDownload)}
      >
        <span
          class="h-2 w-2 rounded-full"
          style:background-color={oneClickDownload ? 'var(--hmdm-seg-done)' : 'var(--hmdm-text-muted)'}
        ></span>
        <span>{oneClickDownload ? t.instantPillOn : t.instantPillOff}</span>
        <span class="rounded-[var(--hmdm-radius-sm)] border border-current/25 px-1.5 py-0.5 text-[10px]">
          <bdi dir="ltr">{getFormatShortLabel(defaultFormatPreset)}</bdi>
        </span>
      </button>
    </div>
  </nav>

  {#if errorMsg}
    <div
      class="mx-3 mt-2 flex items-center justify-between gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-1.5 text-xs text-[var(--hmdm-danger)]"
    >
      <span class="truncate">{errorMsg}</span>
      <button type="button" class="text-[11px] font-bold" onclick={() => (errorMsg = null)}>×</button>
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

  <!-- Main IDM Split Workspace -->
  <div
    class="mx-3 mt-2.5 flex min-h-0 flex-1 flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] md:flex-row"
  >
    <!-- Categories Sidebar -->
    <aside
      class="w-full shrink-0 overflow-y-auto border-b border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5 md:w-48 md:border-b-0 md:border-e"
    >
      <div class="mb-2 px-2 text-[11px] font-bold uppercase tracking-wide text-[var(--hmdm-text-muted)]">
        {t.categoriesHeading}
      </div>
      <ul class="space-y-0.5 text-xs">
        {#each primaryCategories as [id, label]}
          {@const count = categoryCount(id)}
          <li>
            <button
              type="button"
              class="flex w-full items-center justify-between rounded-[var(--hmdm-radius-sm)] px-2.5 py-1.5 text-start font-medium transition {selectedCategory === id
                ? 'bg-[var(--hmdm-accent-soft)] font-bold text-[var(--hmdm-accent)]'
                : 'text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
              onclick={() => (selectedCategory = id)}
            >
              <span>{label}</span>
              {#if count > 0}
                <span class="text-[10px] opacity-75"><bdi dir="ltr">{count}</bdi></span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
      <div class="my-2 border-t border-[var(--hmdm-border)]"></div>
      <ul class="space-y-0.5 text-xs">
        {#each statusCategories as [id, label]}
          {@const count = categoryCount(id)}
          <li>
            <button
              type="button"
              class="flex w-full items-center justify-between rounded-[var(--hmdm-radius-sm)] px-2.5 py-1.5 text-start font-medium transition {selectedCategory === id
                ? 'bg-[var(--hmdm-accent-soft)] font-bold text-[var(--hmdm-accent)]'
                : 'text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
              onclick={() => (selectedCategory = id)}
            >
              <span>{label}</span>
              {#if count > 0}
                <span class="text-[10px] opacity-75"><bdi dir="ltr">{count}</bdi></span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    </aside>

    <!-- Downloads Table Area -->
    <div class="flex min-h-0 min-w-0 flex-1 flex-col">
      <div class="flex-1 overflow-auto">
        <table class="w-full border-collapse text-xs">
          <thead class="sticky top-0 z-10">
            <tr class="border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] text-[var(--hmdm-text-muted)]">
              <th class="px-3 py-2 text-start font-semibold">{t.colFileName}</th>
              <th class="px-3 py-2 text-start font-semibold">{t.colSize}</th>
              <th class="min-w-[190px] px-3 py-2 text-start font-semibold">{t.colProgress}</th>
              <th class="px-3 py-2 text-start font-semibold">{t.colSpeed}</th>
              <th class="px-3 py-2 text-start font-semibold">{t.colTimeLeft}</th>
            </tr>
          </thead>
          <tbody>
            {#each filteredDownloads as item (item.id)}
              {@const pct = calcPercent(item)}
              <tr
                class="cursor-pointer border-b border-[var(--hmdm-border-subtle)] transition {selectedDownloadId === item.id
                  ? 'bg-[var(--hmdm-accent-soft)]'
                  : 'hover:bg-[var(--hmdm-surface-subtle)]'}"
                onclick={() => (selectedDownloadId = item.id)}
                ondblclick={() => handleRowDoubleClick(item)}
                oncontextmenu={(e) => openRowContextMenu(e, item)}
              >
                <td class="max-w-[290px] px-3 py-2 font-semibold">
                  <div class="flex items-center gap-2">
                    <span class="truncate" title={item.filename}><bdi dir="ltr">{item.filename}</bdi></span>
                    <span
                      class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-text-muted)]"
                    >
                      <bdi dir="ltr">{getFormatShortLabel(item.format_preset)}</bdi>
                    </span>
                  </div>
                </td>
                <td class="whitespace-nowrap px-3 py-2 text-[var(--hmdm-text-muted)]">
                  <bdi dir="ltr">{formatBytes(item.total_bytes)}</bdi>
                </td>
                <td class="px-3 py-2">
                  <div class="flex flex-col gap-1">
                    <SegmentProgressBar
                      segments={item.segments}
                      percent={pct}
                      status={item.status}
                      phase={item.phase}
                    />
                    <div class="flex flex-wrap items-center justify-between gap-2">
                      <span class="text-[11px] font-medium text-[var(--hmdm-text-muted)]">
                        {formatStatusLabel(item)} (<bdi dir="ltr">{pct.toFixed(0)}%</bdi>)
                      </span>
                      {#if item.status === 'completed'}
                        <div class="flex items-center gap-1">
                          <button
                            type="button"
                            class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-seg-done)] px-2 py-0.5 text-[10px] font-semibold text-white hover:opacity-90"
                            onclick={(e) => {
                              e.stopPropagation();
                              void handleOpenFile(item.id);
                            }}
                          >
                            {t.openVideoBtn}
                          </button>
                          <button
                            type="button"
                            class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 text-[10px] font-semibold text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
                            onclick={(e) => {
                              e.stopPropagation();
                              void handleOpenFolder(item.id);
                            }}
                          >
                            {t.openFolderBtn}
                          </button>
                        </div>
                      {:else if item.status === 'downloading' || item.status === 'paused'}
                        <button
                          type="button"
                          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
                          onclick={(e) => {
                            e.stopPropagation();
                            detailsItemId = item.id;
                          }}
                        >
                          {t.ctxDetails}
                        </button>
                      {/if}
                    </div>
                    {#if (item.status === 'failed' || item.status === 'needs_refresh') && (item.error_message || item.error_code)}
                      <span class="truncate text-[10px] text-[var(--hmdm-danger)]">
                        {item.error_message || item.error_code}
                      </span>
                    {/if}
                  </div>
                </td>
                <td class="whitespace-nowrap px-3 py-2 text-[var(--hmdm-text-muted)]">
                  <bdi dir="ltr">{formatSpeed(item.speed_bytes_per_sec)}</bdi>
                </td>
                <td class="whitespace-nowrap px-3 py-2 text-[var(--hmdm-text-muted)]">
                  <bdi dir="ltr">{formatEta(item.eta_seconds)}</bdi>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>

        {#if filteredDownloads.length === 0}
          <div class="flex flex-1 flex-col items-center justify-center p-8 text-center">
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
    </div>
  </div>

  <!-- Sleek 28px Status Bar -->
  <footer
    class="mt-2 flex h-7 shrink-0 items-center justify-between gap-3 border-t border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 text-[11px] text-[var(--hmdm-text-muted)]"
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
      class="fixed z-50 w-48 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] py-1 text-xs shadow-lg"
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
        onclick={() => void navigator.clipboard.writeText(ctxItem.url)}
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

  {#if showOptions}
    <OptionsModal
      {lang}
      {theme}
      {oneClickDownload}
      {defaultFormatPreset}
      {downloadDir}
      {useCategorySubfolders}
      {maxConnections}
      {maxConcurrentDownloads}
      {speedLimitKbps}
      {autoUpdateTools}
      {autostartEnabled}
      {drives}
      {appInfo}
      {ipcMessages}
      {manifest}
      {toolStatuses}
      {toolsBootstrap}
      {t}
      onClose={() => (showOptions = false)}
      onSelectLang={selectLang}
      onSelectTheme={selectTheme}
      onToggleOneClick={toggleOneClick}
      onSelectDefaultFormat={selectDefaultFormat}
      onChangeDownloadDir={changeDownloadDir}
      onToggleSubfolders={toggleSubfolders}
      onChangeMaxConnections={changeMaxConnections}
      onChangeMaxConcurrent={changeMaxConcurrent}
      onChangeSpeedLimitKbps={changeSpeedLimitKbps}
      onToggleAutoUpdateTools={toggleAutoUpdateTools}
      onToggleAutostart={(checked) => void toggleAutostart(checked)}
      onSyncTools={() => void handleSyncTools()}
      onRefreshBackend={() => void refreshBackendInfo()}
    />
  {/if}
</main>
