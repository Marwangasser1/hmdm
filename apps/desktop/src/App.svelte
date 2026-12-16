<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { DICTIONARY, type Lang } from './lib/i18n';
  import {
    FORMAT_GROUPS,
    getFormatShortLabel,
    isFormatPresetId,
    type FormatPresetId,
  } from './lib/formats';
  import {
    applyThemePreference,
    isThemePreference,
    loadInitialTheme,
    type ThemePreference,
  } from './lib/theme';
  import SegmentProgressBar, { type SegmentVisualState } from './lib/SegmentProgressBar.svelte';

  interface AppInfo {
    name: string;
    full_name: string;
    version: string;
    pipe_name: string;
  }

  interface ToolEntry {
    version: string;
    archive_type: string;
    url: string;
    sha256: string;
    entrypoint: string;
  }

  interface ToolsManifest {
    schema_version: number;
    tools: Record<string, ToolEntry>;
  }

  interface IpcEventPayload {
    id: number;
    source: string;
    tab_url: string | null;
    timestamp_ms: number;
  }

  type ToolStatus =
    | { state: 'missing' }
    | { state: 'installed'; version: string; entrypoint_path: string }
    | { state: 'corrupted'; version: string; reason: string };

  interface SegmentView {
    segment_index: number;
    state: 'pending' | 'active' | 'completed' | 'failed';
  }

  interface DownloadItem {
    id: number;
    filename: string;
    url: string;
    save_path: string;
    category_id: string | null;
    format_preset: string;
    status: 'queued' | 'downloading' | 'paused' | 'completed' | 'failed' | 'needs_refresh';
    total_bytes: number | null;
    downloaded_bytes: number;
    speed_bytes_per_sec?: number | null;
    eta_seconds?: number | null;
    error_code?: string | null;
    error_message?: string | null;
    segments: SegmentView[];
  }

  interface DownloadProgressPayload {
    download_id: number;
    status: DownloadItem['status'];
    downloaded_bytes: number;
    total_bytes: number | null;
    speed_bytes_per_sec: number | null;
    eta_seconds: number | null;
    segments: SegmentView[];
    error_code: string | null;
    error_message: string | null;
  }

  interface DownloadCompletedPayload {
    download_id: number;
    filename: string;
    save_path: string;
  }

  interface ToolsBootstrapState {
    phase: string;
    current_tool: string | null;
    completed: number;
    total: number;
    message: string | null;
  }

  type CategoryFilter =
    | 'all'
    | 'video'
    | 'compressed'
    | 'documents'
    | 'music'
    | 'programs'
    | 'unfinished'
    | 'finished';

  const LANG_STORAGE_KEY = 'hmdm.lang';
  const THEME_MODES: ThemePreference[] = ['auto', 'daylight', 'graphite'];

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
  let selectedAddFormat = $state<FormatPresetId>('mp4_720p');

  let selectedCategory = $state<CategoryFilter>('all');
  let selectedDownloadId = $state<number | null>(null);
  let showQuickSettings = $state(false);
  let quickSettingsRef = $state<HTMLDivElement | null>(null);
  let showAddUrl = $state(false);
  let newUrlInput = $state('');
  let showOptions = $state(false);
  let showDiagnostics = $state(false);

  let appInfo = $state<AppInfo | null>(null);
  let manifest = $state<ToolsManifest | null>(null);
  let toolStatuses = $state<Record<string, ToolStatus>>({});
  let ipcMessages = $state<IpcEventPayload[]>([]);
  let downloads = $state<DownloadItem[]>([]);
  let errorMsg = $state<string | null>(null);
  let completedBanner = $state<DownloadCompletedPayload | null>(null);
  let diagCopied = $state(false);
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

  let filteredDownloads = $derived.by(() => {
    return downloads.filter((item) => {
      if (selectedCategory === 'all') return true;
      if (selectedCategory === 'finished') return item.status === 'completed';
      if (selectedCategory === 'unfinished') return item.status !== 'completed';
      return (item.category_id ?? '').toLowerCase() === selectedCategory;
    });
  });

  let selectedDownload = $derived(
    filteredDownloads.find((d) => d.id === selectedDownloadId) ?? null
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

  function formatBytes(bytes: number | null): string {
    if (bytes === null || bytes <= 0) return '—';
    const units = ['B', 'KB', 'MB', 'GB'];
    let val = bytes;
    let idx = 0;
    while (val >= 1024 && idx < units.length - 1) {
      val /= 1024;
      idx++;
    }
    return `${val >= 10 || idx === 0 ? val.toFixed(0) : val.toFixed(1)} ${units[idx]}`;
  }

  function calcPercent(item: DownloadItem): number {
    if (item.status === 'completed') return 100;
    if (!item.total_bytes || item.total_bytes <= 0) return 0;
    return Math.min(100, (item.downloaded_bytes / item.total_bytes) * 100);
  }

  function mapSegments(item: DownloadItem): SegmentVisualState[] | undefined {
    if (!item.segments || item.segments.length === 0) return undefined;
    return item.segments.map((seg) => {
      if (seg.state === 'completed') return 'done';
      if (seg.state === 'active') return 'active';
      return 'pending';
    });
  }

  function formatSpeed(speed: number | null | undefined): string {
    if (!speed || speed <= 0) return '—';
    if (speed >= 1024 * 1024) return `${(speed / (1024 * 1024)).toFixed(1)} MB/s`;
    if (speed >= 1024) return `${(speed / 1024).toFixed(0)} KB/s`;
    return `${speed.toFixed(0)} B/s`;
  }

  function formatEta(seconds: number | null | undefined): string {
    if (seconds === null || seconds === undefined || seconds <= 0) return '—';
    const hrs = Math.floor(seconds / 3600);
    const mins = Math.floor((seconds % 3600) / 60);
    const secs = Math.floor(seconds % 60);
    if (hrs > 0) {
      return `${hrs}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
    }
    return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
  }

  function formatStatusLabel(status: DownloadItem['status']): string {
    switch (status) {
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
    selectedAddFormat = next;
    void persistSetting('default_format_preset', next);
  }

  function toggleAddUrlBar() {
    showAddUrl = !showAddUrl;
    if (showAddUrl) {
      selectedAddFormat = defaultFormatPreset;
    }
  }

  async function refreshBackendInfo() {
    errorMsg = null;
    try {
      const [info, toolsManifest, statuses, recentEvents, settings, dbDownloads, bootstrapState] =
        await Promise.all([
          invoke<AppInfo>('get_app_info'),
          invoke<ToolsManifest>('get_tools_manifest'),
          invoke<Record<string, ToolStatus>>('get_tools_status'),
          invoke<IpcEventPayload[]>('get_recent_ipc_events'),
          invoke<Record<string, unknown>>('get_settings'),
          invoke<DownloadItem[]>('list_downloads'),
          invoke<ToolsBootstrapState>('get_tools_bootstrap_state'),
        ]);
      appInfo = info;
      manifest = toolsManifest;
      toolStatuses = statuses;
      toolsBootstrap = bootstrapState;
      mergeIpcEvents(recentEvents);
      downloads = dbDownloads;

      if (isThemePreference(settings.theme)) {
        theme = settings.theme;
      }
      if (settings.lang === 'en' || settings.lang === 'ar') {
        lang = settings.lang;
      }
      if (typeof settings.one_click_download === 'boolean') {
        oneClickDownload = settings.one_click_download;
      }
      if (isFormatPresetId(settings.default_format_preset)) {
        defaultFormatPreset = settings.default_format_preset;
        selectedAddFormat = settings.default_format_preset;
      }
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleAddUrlSubmit(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = newUrlInput.trim();
    if (!trimmed) return;
    errorMsg = null;
    try {
      const added = await invoke<DownloadItem>('add_download_url', {
        rawUrl: trimmed,
        formatPreset: selectedAddFormat,
      });
      downloads = [added, ...downloads];
      selectedDownloadId = added.id;
      newUrlInput = '';
      showAddUrl = false;
      if (oneClickDownload) {
        await invoke('start_or_resume_download', { id: added.id });
      }
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleResumeSelected() {
    if (selectedDownloadId === null) return;
    errorMsg = null;
    try {
      await invoke('start_or_resume_download', { id: selectedDownloadId });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handlePauseSelected() {
    if (selectedDownloadId === null) return;
    errorMsg = null;
    try {
      await invoke('pause_download', { id: selectedDownloadId });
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

  async function handleCopyDiagnostics() {
    errorMsg = null;
    try {
      const report = await invoke<string>('get_diagnostic_report');
      await navigator.clipboard.writeText(report);
      diagCopied = true;
      setTimeout(() => {
        diagCopied = false;
      }, 2500);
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

  async function handleDeleteSelected() {
    if (selectedDownloadId === null) return;
    const idToDelete = selectedDownloadId;
    errorMsg = null;
    try {
      await invoke<boolean>('delete_download_entry', { id: idToDelete });
      downloads = downloads.filter((d) => d.id !== idToDelete);
      selectedDownloadId = null;
    } catch (err) {
      errorMsg = String(err);
    }
  }

  function handleWindowClick(event: MouseEvent) {
    if (
      showQuickSettings &&
      quickSettingsRef &&
      event.target instanceof Node &&
      !quickSettingsRef.contains(event.target)
    ) {
      showQuickSettings = false;
    }
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && showQuickSettings) {
      showQuickSettings = false;
    }
  }

  onMount(() => {
    void refreshBackendInfo();
    const unlisteners = [
      listen<IpcEventPayload>('hmdm://ipc-message', (event) => {
        mergeIpcEvents([event.payload]);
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
            segments: p.segments.length > 0 ? p.segments : item.segments,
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

<main class="flex min-h-screen flex-col bg-[var(--hmdm-frame)] text-[var(--hmdm-text)]">
  <!-- Header -->
  <header class="relative border-b border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-4 py-2.5">
    <div class="flex items-center justify-between gap-3">
      <div class="flex items-center gap-2.5">
        <div
          class="flex h-8 w-8 items-center justify-center rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] text-sm font-bold text-[var(--hmdm-accent-text)]"
        >
          <bdi dir="ltr">H</bdi>
        </div>
        <div>
          <div class="flex items-center gap-2">
            <h1 class="text-base font-bold leading-tight">
              <bdi dir="ltr">{appInfo ? appInfo.name : 'HMDM'}</bdi>
            </h1>
            {#if appInfo}
              <span
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--hmdm-text-muted)]"
              >
                <bdi dir="ltr">v{appInfo.version}</bdi>
              </span>
            {/if}
          </div>
          <p class="text-[11px] text-[var(--hmdm-text-muted)]">{t.subtitle}</p>
        </div>
      </div>

      <!-- Single Compact Gear Button for Quick Language & Theme -->
      <div class="relative" bind:this={quickSettingsRef}>
        <button
          type="button"
          title={t.quickSettingsTitle}
          aria-label={t.quickSettingsTitle}
          aria-expanded={showQuickSettings}
          class="flex h-8 w-8 items-center justify-center rounded-[var(--hmdm-radius-sm)] border transition {showQuickSettings
            ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-surface-hover)] text-[var(--hmdm-text)]'
            : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]'}"
          onclick={() => (showQuickSettings = !showQuickSettings)}
        >
          <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M12 15.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4Z"
              stroke="currentColor"
              stroke-width="1.8"
            />
            <path
              d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"
              stroke="currentColor"
              stroke-width="1.6"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>

        {#if showQuickSettings}
          <div
            class="absolute end-0 top-10 z-40 w-64 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3 shadow-md"
          >
            <div class="mb-2.5 flex items-center justify-between gap-2">
              <span class="text-[11px] font-semibold text-[var(--hmdm-text-muted)]">
                {t.optLangLabel}
              </span>
              <div
                class="inline-flex overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)]"
                role="group"
              >
                <button
                  type="button"
                  class="px-2.5 py-1 text-[11px] font-semibold transition {lang === 'en'
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]'}"
                  onclick={() => selectLang('en')}
                >
                  <bdi dir="ltr">EN</bdi>
                </button>
                <button
                  type="button"
                  class="px-2.5 py-1 text-[11px] font-semibold transition {lang === 'ar'
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]'}"
                  onclick={() => selectLang('ar')}
                >
                  العربية
                </button>
              </div>
            </div>

            <div class="flex items-center justify-between gap-2">
              <span class="text-[11px] font-semibold text-[var(--hmdm-text-muted)]">
                {t.optThemeLabel}
              </span>
              <div
                class="inline-flex overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)]"
                role="group"
              >
                {#each THEME_MODES as mode}
                  <button
                    type="button"
                    class="px-2 py-1 text-[11px] font-semibold transition {theme === mode
                      ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                      : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]'}"
                    onclick={() => selectTheme(mode)}
                  >
                    {mode === 'auto'
                      ? t.themeAuto
                      : mode === 'daylight'
                        ? t.themeDaylight
                        : t.themeGraphite}
                  </button>
                {/each}
              </div>
            </div>
          </div>
        {/if}
      </div>
    </div>
  </header>

  <!-- IDM Classic Toolbar -->
  <nav
    class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 py-2"
    aria-label="Toolbar"
  >
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        class="flex min-w-[70px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
        onclick={toggleAddUrlBar}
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
          <path
            d="M12 8v8M8 12h8"
            stroke="var(--hmdm-accent)"
            stroke-width="1.8"
            stroke-linecap="round"
          />
        </svg>
        <span>{t.tbAddUrl}</span>
      </button>

      <button
        type="button"
        disabled={!selectedDownload || selectedDownload.status === 'completed' || selectedDownload.status === 'downloading'}
        class="flex min-w-[70px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-45"
        onclick={handleResumeSelected}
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
        class="flex min-w-[70px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-45"
        onclick={handlePauseSelected}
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
        disabled={!selectedDownload}
        class="flex min-w-[70px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:pointer-events-none disabled:opacity-45"
        onclick={handleDeleteSelected}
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
        class="flex min-w-[70px] flex-col items-center gap-1 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
        onclick={() => (showOptions = !showOptions)}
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

    <!-- Compact Format + 1-Click Instant Status Pill -->
    <button
      type="button"
      class="inline-flex items-center gap-2 rounded-[var(--hmdm-radius)] border px-3 py-1.5 text-xs font-semibold transition {oneClickDownload
        ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
        : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text-muted)]'}"
      onclick={() => (showOptions = true)}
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
  </nav>

  {#if toolsBootstrap.phase === 'preparing'}
    <div
      class="mx-4 mt-3 flex items-center justify-between gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-accent-soft)] px-3 py-2 text-xs text-[var(--hmdm-text)]"
    >
      <span>
        {t.toolsPreparingMsg}
        {#if toolsBootstrap.current_tool}
          (<bdi dir="ltr">{toolsBootstrap.current_tool}</bdi> {toolsBootstrap.completed}/{toolsBootstrap.total})
        {/if}
      </span>
    </div>
  {:else if toolsBootstrap.phase === 'error' && toolsBootstrap.message}
    <div
      class="mx-4 mt-3 flex items-center justify-between gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-xs text-[var(--hmdm-danger)]"
    >
      <span class="truncate">{toolsBootstrap.message}</span>
      <button
        type="button"
        class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-current/30 bg-[var(--hmdm-surface)] px-2 py-0.5 text-[11px] font-semibold"
        onclick={handleSyncTools}
      >
        {t.toolsUpdateBtn}
      </button>
    </div>
  {/if}

  {#if errorMsg}
    <div
      class="mx-4 mt-3 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-xs text-[var(--hmdm-danger)]"
    >
      {errorMsg}
    </div>
  {/if}

  {#if completedBanner}
    <div
      class="mx-4 mt-3 flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-3 py-2 text-xs"
    >
      <div class="flex items-center gap-2 font-semibold text-[var(--hmdm-seg-done)]">
        <span>{t.completedBannerPrefix}</span>
        <span><bdi dir="ltr">{completedBanner.filename}</bdi></span>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-seg-done)] px-2.5 py-1 text-xs font-semibold text-white hover:opacity-90"
          onclick={() => completedBanner && handleOpenFile(completedBanner.download_id)}
        >
          {t.openVideoBtn}
        </button>
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1 text-xs text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
          onclick={() => (completedBanner = null)}
        >
          {t.dismissBtn}
        </button>
      </div>
    </div>
  {/if}

  {#if showAddUrl}
    <form
      class="mx-4 mt-3 flex flex-wrap items-center gap-2 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3"
      onsubmit={handleAddUrlSubmit}
    >
      <label class="text-xs font-bold" for="addUrlField">{t.addUrlTitle}</label>
      <input
        id="addUrlField"
        type="url"
        dir="ltr"
        bind:value={newUrlInput}
        placeholder={t.addUrlPlaceholder}
        class="min-w-[220px] flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
      />
      <label class="text-xs font-semibold text-[var(--hmdm-text-muted)]" for="addFormatSelect">
        {t.addUrlFormatLabel}
      </label>
      <select
        id="addFormatSelect"
        bind:value={selectedAddFormat}
        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
      >
        {#each FORMAT_GROUPS as group}
          <optgroup label={lang === 'ar' ? group.arLabel : group.enLabel}>
            {#each group.options as opt}
              <option value={opt.id}>{lang === 'ar' ? opt.ar : opt.en}</option>
            {/each}
          </optgroup>
        {/each}
      </select>
      <button
        type="submit"
        class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-xs font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
      >
        {t.addUrlSubmit}
      </button>
      <button
        type="button"
        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-1.5 text-xs font-semibold text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
        onclick={() => (showAddUrl = false)}
      >
        {t.cancelBtn}
      </button>
    </form>
  {/if}

  <!-- Main IDM Split Workspace -->
  <div
    class="mx-4 mt-3 flex flex-1 flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] md:flex-row"
  >
    <!-- Categories Sidebar -->
    <aside
      class="w-full shrink-0 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5 md:w-48 md:border-b-0 md:border-e"
    >
      <div class="mb-2 px-2 text-[11px] font-bold uppercase tracking-wide text-[var(--hmdm-text-muted)]">
        {t.categoriesHeading}
      </div>
      <ul class="space-y-0.5 text-xs">
        {#each primaryCategories as [id, label]}
          <li>
            <button
              type="button"
              class="w-full rounded-[var(--hmdm-radius-sm)] px-2.5 py-1.5 text-start font-medium transition {selectedCategory === id
                ? 'bg-[var(--hmdm-accent-soft)] font-bold text-[var(--hmdm-accent)]'
                : 'text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
              onclick={() => (selectedCategory = id)}
            >
              {label}
            </button>
          </li>
        {/each}
      </ul>
      <div class="my-2 border-t border-[var(--hmdm-border)]"></div>
      <ul class="space-y-0.5 text-xs">
        {#each statusCategories as [id, label]}
          <li>
            <button
              type="button"
              class="w-full rounded-[var(--hmdm-radius-sm)] px-2.5 py-1.5 text-start font-medium transition {selectedCategory === id
                ? 'bg-[var(--hmdm-accent-soft)] font-bold text-[var(--hmdm-accent)]'
                : 'text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
              onclick={() => (selectedCategory = id)}
            >
              {label}
            </button>
          </li>
        {/each}
      </ul>
    </aside>

    <!-- Downloads Table Area -->
    <div class="flex min-w-0 flex-1 flex-col">
      <div class="overflow-x-auto">
        <table class="w-full border-collapse text-xs">
          <thead>
            <tr class="border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] text-[var(--hmdm-text-muted)]">
              <th class="px-3 py-2 text-start font-semibold">{t.colFileName}</th>
              <th class="px-3 py-2 text-start font-semibold">{t.colSize}</th>
              <th class="min-w-[170px] px-3 py-2 text-start font-semibold">{t.colProgress}</th>
              <th class="px-3 py-2 text-start font-semibold">{t.colSpeed}</th>
              <th class="px-3 py-2 text-start font-semibold">{t.colTimeLeft}</th>
            </tr>
          </thead>
          <tbody>
            {#each filteredDownloads as item}
              {@const pct = calcPercent(item)}
              <tr
                class="cursor-pointer border-b border-[var(--hmdm-border-subtle)] transition {selectedDownloadId === item.id
                  ? 'bg-[var(--hmdm-accent-soft)]'
                  : 'hover:bg-[var(--hmdm-surface-subtle)]'}"
                onclick={() => (selectedDownloadId = item.id)}
              >
                <td class="max-w-[280px] px-3 py-2 font-semibold">
                  <div class="flex items-center gap-2">
                    <span class="truncate"><bdi dir="ltr">{item.filename}</bdi></span>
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
                    <SegmentProgressBar segments={mapSegments(item)} percent={pct} />
                    <div class="flex flex-wrap items-center justify-between gap-2">
                      <span class="text-[11px] font-medium text-[var(--hmdm-text-muted)]">
                        {formatStatusLabel(item.status)} (<bdi dir="ltr">{pct.toFixed(0)}%</bdi>)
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
      </div>

      {#if filteredDownloads.length === 0}
        <div class="flex flex-1 flex-col items-center justify-center p-6 text-center">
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
                'done',
                'done',
                'done',
                'done',
                'active',
                'active',
                'pending',
                'pending',
                'pending',
                'pending',
              ]}
              percent={60}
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

  <!-- Collapsible Bottom Diagnostics & Managed Tools Strip -->
  <footer class="mx-4 my-3 rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
    <button
      type="button"
      class="flex w-full items-center justify-between px-4 py-2 text-xs font-bold text-[var(--hmdm-text-muted)] hover:text-[var(--hmdm-text)]"
      onclick={() => (showDiagnostics = !showDiagnostics)}
    >
      <span>{t.diagToggle}</span>
      <span dir="ltr">{showDiagnostics ? '▲' : '▼'}</span>
    </button>

    {#if showDiagnostics}
      <div class="grid gap-4 border-t border-[var(--hmdm-border)] p-4 md:grid-cols-2">
        <div>
          <div class="mb-2 flex items-center justify-between gap-2">
            <h2 class="text-xs font-bold">{t.ipcHeading}</h2>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-accent-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--hmdm-accent)] hover:bg-[var(--hmdm-surface-hover)]"
                onclick={handleCopyDiagnostics}
              >
                {diagCopied ? t.copyDiagDone : t.copyDiagBtn}
              </button>
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={refreshBackendInfo}
              >
                {t.refreshBtn}
              </button>
            </div>
          </div>
          {#if appInfo}
            <p class="mb-2 text-[11px] text-[var(--hmdm-text-muted)]">
              {t.pipeLabel}:
              <code class="rounded bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[var(--hmdm-accent)]">
                <bdi dir="ltr">{appInfo.pipe_name}</bdi>
              </code>
            </p>
          {/if}
          {#if ipcMessages.length === 0}
            <p
              class="rounded-[var(--hmdm-radius-sm)] border border-dashed border-[var(--hmdm-border)] p-3 text-center text-[11px] text-[var(--hmdm-text-muted)]"
            >
              {t.waitingIpc}
            </p>
          {:else}
            <ul class="space-y-1.5">
              {#each ipcMessages as msg}
                <li
                  class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1.5 text-[11px]"
                >
                  <div class="font-semibold text-[var(--hmdm-seg-done)]">
                    {t.messageFrom}: <bdi dir="ltr">{msg.source}</bdi>
                  </div>
                  {#if msg.tab_url}
                    <div class="truncate text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{msg.tab_url}</bdi>
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </div>

        <div>
          <div class="mb-2 flex items-center justify-between gap-2">
            <h2 class="text-xs font-bold">{t.toolsHeading}</h2>
            <button
              type="button"
              disabled={toolsBootstrap.phase === 'preparing'}
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-55"
              onclick={handleSyncTools}
            >
              {toolsBootstrap.phase === 'preparing' ? t.toolsUpdatingBtn : t.toolsUpdateBtn}
            </button>
          </div>
          {#if manifest}
            <ul class="space-y-1.5 text-[11px]">
              {#each Object.entries(manifest.tools) as [name, tool]}
                {@const st = toolStatuses[name]}
                <li
                  class="flex items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5"
                >
                  <div>
                    <span class="font-bold"><bdi dir="ltr">{name}</bdi></span>
                    <span class="mx-1 text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{st?.state === 'installed' ? st.version : tool.version}</bdi>
                    </span>
                  </div>
                  <div class="flex items-center gap-2">
                    {#if st?.state === 'installed'}
                      <span
                        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 font-semibold text-[var(--hmdm-seg-done)]"
                      >
                        {t.toolInstalled}
                      </span>
                    {:else if st?.state === 'corrupted'}
                      <span
                        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-1.5 py-0.5 font-semibold text-[var(--hmdm-danger)]"
                        title={st.reason}
                      >
                        {t.toolCorrupted}
                      </span>
                    {:else}
                      <span
                        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-1.5 py-0.5 text-[var(--hmdm-text-muted)]"
                      >
                        {t.toolMissing}
                      </span>
                    {/if}
                  </div>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="text-[11px] text-[var(--hmdm-text-muted)]">{t.loadingTools}</p>
          {/if}
        </div>
      </div>
    {/if}
  </footer>

  <!-- Options Modal -->
  {#if showOptions}
    <div
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="optionsModalTitle"
    >
      <div
        class="w-full max-w-md rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-4 shadow-lg"
      >
        <div class="mb-3 flex items-center justify-between border-b border-[var(--hmdm-border)] pb-2">
          <h2 id="optionsModalTitle" class="text-sm font-bold">{t.optionsTitle}</h2>
          <button
            type="button"
            class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] px-2 py-0.5 text-xs hover:bg-[var(--hmdm-surface-hover)]"
            onclick={() => (showOptions = false)}
          >
            {t.closeBtn}
          </button>
        </div>

        <div class="space-y-3 text-xs">
          <div
            class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3"
          >
            <label class="block font-bold" for="optDefaultFormatSelect">
              {t.optDefaultFormatLabel}
            </label>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optDefaultFormatDesc}</p>
            <select
              id="optDefaultFormatSelect"
              value={defaultFormatPreset}
              onchange={(e) => selectDefaultFormat((e.currentTarget as HTMLSelectElement).value)}
              class="mt-2 w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
            >
              {#each FORMAT_GROUPS as group}
                <optgroup label={lang === 'ar' ? group.arLabel : group.enLabel}>
                  {#each group.options as opt}
                    <option value={opt.id}>{lang === 'ar' ? opt.ar : opt.en}</option>
                  {/each}
                </optgroup>
              {/each}
            </select>
          </div>

          <label
            class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3"
          >
            <input
              type="checkbox"
              class="mt-0.5 accent-[var(--hmdm-accent)]"
              checked={oneClickDownload}
              onchange={(e) => toggleOneClick((e.currentTarget as HTMLInputElement).checked)}
            />
            <div>
              <div class="font-bold">{t.optOneClickTitle}</div>
              <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optOneClickDesc}</div>
            </div>
          </label>

          <div class="grid grid-cols-2 gap-2.5">
            <div
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5"
            >
              <div class="mb-1.5 text-[11px] font-bold">{t.optThemeLabel}</div>
              <div
                class="inline-flex w-full overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]"
              >
                {#each THEME_MODES as mode}
                  <button
                    type="button"
                    class="flex-1 px-1.5 py-1 text-[11px] font-semibold transition {theme === mode
                      ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                      : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                    onclick={() => selectTheme(mode)}
                  >
                    {mode === 'auto'
                      ? t.themeAuto
                      : mode === 'daylight'
                        ? t.themeDaylight
                        : t.themeGraphite}
                  </button>
                {/each}
              </div>
            </div>

            <div
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5"
            >
              <div class="mb-1.5 text-[11px] font-bold">{t.optLangLabel}</div>
              <div
                class="inline-flex w-full overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]"
              >
                <button
                  type="button"
                  class="flex-1 px-2 py-1 text-[11px] font-semibold transition {lang === 'en'
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => selectLang('en')}
                >
                  <bdi dir="ltr">EN</bdi>
                </button>
                <button
                  type="button"
                  class="flex-1 px-2 py-1 text-[11px] font-semibold transition {lang === 'ar'
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => selectLang('ar')}
                >
                  العربية
                </button>
              </div>
            </div>
          </div>

          <div
            class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-frame)] px-3 py-2 text-[11px]"
          >
            <span class="font-bold">{t.optSummaryLabel}:</span>
            <span class="text-[var(--hmdm-text-muted)]">
              {oneClickDownload ? t.optSummaryEnabled : t.optSummaryDisabled}
            </span>
          </div>
        </div>
      </div>
    </div>
  {/if}
</main>
