<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { FORMAT_GROUPS, type FormatPresetId } from '../formats';
  import type { Lang, UiDictionary } from '../i18n';
  import {
    applyDensityPreference,
    loadInitialDensity,
    type DensityPreference,
    type ThemePreference,
  } from '../theme';
  import {
    formatBytes,
    type AppInfo,
    type BrowserDiagnostic,
    type DriveSpaceInfo,
    type IpcEventPayload,
    type SiteConnectionRecord,
    type ToolStatus,
    type ToolsBootstrapState,
    type ToolsManifest,
  } from '../types';

  export type OptionsTab = 'general' | 'connection' | 'security' | 'browser' | 'tools' | 'about';

  interface Props {
    lang: Lang;
    theme: ThemePreference;
    oneClickDownload: boolean;
    defaultFormatPreset: FormatPresetId;
    downloadDir: string;
    useCategorySubfolders: boolean;
    maxConnections: number;
    maxConcurrentDownloads: number;
    speedLimitKbps: number;
    autoUpdateTools: boolean;
    autostartEnabled: boolean;
    drives: DriveSpaceInfo[];
    appInfo: AppInfo | null;
    ipcMessages: IpcEventPayload[];
    manifest: ToolsManifest | null;
    toolStatuses: Record<string, ToolStatus>;
    toolsBootstrap: ToolsBootstrapState;
    t: UiDictionary;
    onClose: () => void;
    onSelectLang: (next: Lang) => void;
    onSelectTheme: (next: ThemePreference) => void;
    onToggleOneClick: (checked: boolean) => void;
    onSelectDefaultFormat: (next: string) => void;
    onChangeDownloadDir: (next: string) => void;
    onToggleSubfolders: (checked: boolean) => void;
    onChangeMaxConnections: (n: number) => void;
    onChangeMaxConcurrent: (n: number) => void;
    onChangeSpeedLimitKbps: (kbps: number) => void;
    onToggleAutoUpdateTools: (checked: boolean) => void;
    onToggleAutostart: (checked: boolean) => void;
    onSyncTools: () => void;
    onRefreshBackend: () => void;
    // v0.3 optional props (backward compatible with existing App.svelte)
    initialTab?: OptionsTab;
    density?: DensityPreference;
    onSelectDensity?: (next: DensityPreference) => void;
    debridTimeoutSecs?: number;
    onChangeDebridTimeoutSecs?: (secs: number) => void;
    preferH264Aac?: boolean;
    onTogglePreferH264Aac?: (checked: boolean) => void;
    fallback404ToBrowser?: boolean;
    onToggleFallback404ToBrowser?: (checked: boolean) => void;
    avScanEnabled?: boolean;
    onToggleAvScan?: (checked: boolean) => void;
    torrentStopSeedingDefault?: boolean;
    onToggleTorrentStopSeedingDefault?: (checked: boolean) => void;
  }

  let {
    lang,
    theme,
    oneClickDownload,
    defaultFormatPreset,
    downloadDir,
    useCategorySubfolders,
    maxConnections,
    maxConcurrentDownloads,
    speedLimitKbps,
    autoUpdateTools,
    autostartEnabled,
    drives,
    appInfo,
    ipcMessages,
    manifest,
    toolStatuses,
    toolsBootstrap,
    t,
    onClose,
    onSelectLang,
    onSelectTheme,
    onToggleOneClick,
    onSelectDefaultFormat,
    onChangeDownloadDir,
    onToggleSubfolders,
    onChangeMaxConnections,
    onChangeMaxConcurrent,
    onChangeSpeedLimitKbps,
    onToggleAutoUpdateTools,
    onToggleAutostart,
    onSyncTools,
    onRefreshBackend,
    initialTab = 'general',
    density,
    onSelectDensity,
    debridTimeoutSecs,
    onChangeDebridTimeoutSecs,
    preferH264Aac,
    onTogglePreferH264Aac,
    fallback404ToBrowser,
    onToggleFallback404ToBrowser,
    avScanEnabled,
    onToggleAvScan,
    torrentStopSeedingDefault,
    onToggleTorrentStopSeedingDefault,
  }: Props = $props();

  const USDT_BEP20_ADDRESS = '0x8ae68fa5c840e90503f6b8c1f81ad4a45db91cfc';
  const INSTAPAY_ADDRESS = 'marwangassermohamed@instapay';
  const PROTECTED_SOCIAL_SITES = [
    'instagram.com',
    'instagr.am',
    'cdninstagram.com',
    'facebook.com',
    'fb.watch',
    'fb.com',
    'fbcdn.net',
    'messenger.com',
    'm.me',
    'linkedin.com',
    'lnkd.in',
    'licdn.com',
    'threads.net',
    'threads.com',
  ];
  const FREE_STORES = [
    { name: 'Microsoft Edge Add-ons', tag: 'Edge', color: 'var(--hmdm-accent)' },
    { name: 'Firefox Add-ons (AMO)', tag: 'Firefox', color: 'var(--hmdm-warning)' },
    { name: 'Opera Add-ons', tag: 'Opera', color: 'var(--hmdm-danger)' },
  ];

  const THEME_MODES: ThemePreference[] = ['auto', 'daylight', 'graphite'];
  const CONNECTION_PRESETS = [4, 8, 16, 32];
  const CONCURRENT_PRESETS = [1, 2, 3, 4, 5];
  const LOW_SPACE_BYTES = 30 * 1024 * 1024 * 1024;

  let activeTab = $state<OptionsTab>('general');
  let localDensity = $state<DensityPreference>(loadInitialDensity());
  let localDebridTimeout = $state<number>(120);
  let localPreferH264 = $state<boolean>(true);
  let localFallback404 = $state<boolean>(true);
  let localAvScan = $state<boolean>(true);
  let localStopSeeding = $state<boolean>(true);

  let siteConnections = $state<SiteConnectionRecord[]>([]);
  let loadingSites = $state(false);
  let browserDiagnostics = $state<BrowserDiagnostic[]>([]);
  let loadingBrowsers = $state(false);
  let repairingId = $state<string | null>(null);
  let repairingAll = $state(false);
  let repairNotice = $state<string | null>(null);

  let diagCopied = $state(false);
  let copiedKey = $state<'usdt' | 'instapay' | null>(null);
  let errorMsg = $state<string | null>(null);

  let effectiveDensity = $derived(density ?? localDensity);
  let effectiveDebridTimeout = $derived(debridTimeoutSecs ?? localDebridTimeout);
  let effectivePreferH264 = $derived(preferH264Aac ?? localPreferH264);
  let effectiveFallback404 = $derived(fallback404ToBrowser ?? localFallback404);
  let effectiveAvScan = $derived(avScanEnabled ?? localAvScan);
  let effectiveStopSeeding = $derived(torrentStopSeedingDefault ?? localStopSeeding);

  let currentDrive = $derived.by(() => {
    const clean = downloadDir.trim();
    if (clean.length < 2) return null;
    const letter = clean[0].toUpperCase();
    return drives.find((d) => d.letter.toUpperCase() === letter) ?? null;
  });

  let currentDriveUsedPct = $derived.by(() => {
    if (!currentDrive || currentDrive.total_bytes <= 0) return 0;
    const used = Math.max(0, currentDrive.total_bytes - currentDrive.free_bytes);
    return Math.min(100, Math.round((used / currentDrive.total_bytes) * 100));
  });

  async function persistFallbackSetting(key: string, value: unknown) {
    try {
      await invoke('set_setting', { key, value });
    } catch {
      // Ignore if invoked outside Tauri runtime.
    }
  }

  function handleDensitySelect(next: DensityPreference) {
    localDensity = next;
    if (onSelectDensity) {
      onSelectDensity(next);
    } else {
      applyDensityPreference(next);
      void persistFallbackSetting('density', next);
    }
  }

  function handleDebridTimeoutChange(raw: number) {
    const clamped = Math.max(15, Math.min(600, Math.round(Number.isFinite(raw) ? raw : 120)));
    localDebridTimeout = clamped;
    if (onChangeDebridTimeoutSecs) {
      onChangeDebridTimeoutSecs(clamped);
    } else {
      void persistFallbackSetting('debrid_slow_timeout_secs', clamped);
    }
  }

  function handlePreferH264Change(checked: boolean) {
    localPreferH264 = checked;
    if (onTogglePreferH264Aac) {
      onTogglePreferH264Aac(checked);
    } else {
      void persistFallbackSetting('compat_h264_aac', checked);
    }
  }

  function handleFallback404Change(checked: boolean) {
    localFallback404 = checked;
    if (onToggleFallback404ToBrowser) {
      onToggleFallback404ToBrowser(checked);
    } else {
      void persistFallbackSetting('browser_fallback_on_404_410', checked);
    }
  }

  function handleAvScanChange(checked: boolean) {
    localAvScan = checked;
    if (onToggleAvScan) {
      onToggleAvScan(checked);
    } else {
      void persistFallbackSetting('av_scan_enabled', checked);
    }
  }

  function handleStopSeedingChange(checked: boolean) {
    localStopSeeding = checked;
    if (onToggleTorrentStopSeedingDefault) {
      onToggleTorrentStopSeedingDefault(checked);
    } else {
      void persistFallbackSetting('torrent_stop_seeding_default', checked);
    }
  }

  async function loadSiteConnections() {
    loadingSites = true;
    try {
      siteConnections = await invoke<SiteConnectionRecord[]>('list_site_connections');
    } catch {
      siteConnections = [];
    } finally {
      loadingSites = false;
    }
  }

  async function handleClearSiteConnection(host: string) {
    errorMsg = null;
    try {
      await invoke('clear_site_connection', { host });
      siteConnections = siteConnections.filter((s) => s.host !== host);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function loadBrowserDiagnostics() {
    loadingBrowsers = true;
    try {
      browserDiagnostics = await invoke<BrowserDiagnostic[]>('diagnose_browsers');
    } catch {
      browserDiagnostics = [];
    } finally {
      loadingBrowsers = false;
    }
  }

  async function handleRepairBrowser(browserId: string) {
    repairingId = browserId;
    repairNotice = null;
    errorMsg = null;
    try {
      await invoke('repair_browser_integration', { browserId });
      repairNotice = `${t.optBrowserRepaired}: ${browserId}`;
      await loadBrowserDiagnostics();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      repairingId = null;
    }
  }

  async function handleRepairAllBrowsers() {
    repairingAll = true;
    repairNotice = null;
    errorMsg = null;
    try {
      await invoke('repair_all_browsers');
      repairNotice = t.optBrowserRepaired;
      await loadBrowserDiagnostics();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      repairingAll = false;
    }
  }

  async function handleOpenExtensionFolder() {
    errorMsg = null;
    try {
      await invoke('open_extension_folder');
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleBrowseFolder() {
    errorMsg = null;
    try {
      const picked = await invoke<string | null>('pick_download_folder', {
        initialDir: downloadDir,
      });
      if (picked) {
        onChangeDownloadDir(picked);
      }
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
      }, 2400);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleCopyDonation(kind: 'usdt' | 'instapay', value: string) {
    try {
      await navigator.clipboard.writeText(value);
      copiedKey = kind;
      setTimeout(() => {
        if (copiedKey === kind) copiedKey = null;
      }, 2400);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  function browserStatusBadge(b: BrowserDiagnostic): { label: string; cls: string } {
    if (!b.installed) {
      return {
        label: t.optBrowserStatusNotInstalled,
        cls: 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)]',
      };
    }
    if (b.status === 'ok' || (b.nmh_registered && b.manifest_exists && b.nmh_binary_valid)) {
      return {
        label: t.optBrowserStatusOk,
        cls: 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]',
      };
    }
    return {
      label: t.optBrowserStatusNeedsRepair,
      cls: 'border-[var(--hmdm-warning-border)] bg-[var(--hmdm-warning-soft)] text-[var(--hmdm-warning)]',
    };
  }

  onMount(() => {
    activeTab = initialTab;
    void loadSiteConnections();
    void loadBrowserDiagnostics();
    // Sync optional v0.3 settings from DB if parent didn't pass explicit values
    if (
      debridTimeoutSecs === undefined ||
      preferH264Aac === undefined ||
      fallback404ToBrowser === undefined ||
      avScanEnabled === undefined ||
      torrentStopSeedingDefault === undefined
    ) {
      void invoke<Record<string, unknown>>('get_settings')
        .then((s) => {
          if (typeof s.debrid_slow_timeout_secs === 'number') localDebridTimeout = s.debrid_slow_timeout_secs;
          if (typeof s.compat_h264_aac === 'boolean') localPreferH264 = s.compat_h264_aac;
          if (typeof s.browser_fallback_on_404_410 === 'boolean') localFallback404 = s.browser_fallback_on_404_410;
          if (typeof s.av_scan_enabled === 'boolean') localAvScan = s.av_scan_enabled;
          if (typeof s.torrent_stop_seeding_default === 'boolean') {
            localStopSeeding = s.torrent_stop_seeding_default;
          }
        })
        .catch(() => {});
    }
  });
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[1px]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="optionsModalTitle"
>
  <div
    class="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <h2 id="optionsModalTitle" class="text-sm font-bold">{t.optionsTitle}</h2>
      <button
        type="button"
        title={t.closeIconLabel}
        aria-label={t.closeIconLabel}
        class="flex h-7 w-7 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
        onclick={onClose}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
    </div>

    <!-- 6 Organized Tabs -->
    <div class="flex flex-wrap gap-1 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 pt-2 text-xs">
      {#each [
        ['general', t.tabGeneral],
        ['connection', t.tabConnection],
        ['security', t.tabSecurity],
        ['browser', t.tabBrowser],
        ['tools', t.tabTools],
        ['about', t.tabAbout],
      ] as [tabId, tabLabel]}
        <button
          type="button"
          class="-mb-px rounded-t-[var(--hmdm-radius-sm)] border px-3 py-1.5 font-semibold transition {activeTab === tabId
            ? 'border-[var(--hmdm-border)] border-b-[var(--hmdm-surface)] bg-[var(--hmdm-surface)] text-[var(--hmdm-accent)]'
            : 'border-transparent text-[var(--hmdm-text-muted)] hover:text-[var(--hmdm-text)]'}"
          onclick={() => (activeTab = tabId as OptionsTab)}
        >
          {tabLabel}
        </button>
      {/each}
    </div>

    <div class="space-y-3 overflow-y-auto p-4 text-xs">
      {#if errorMsg}
        <div
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-danger)]"
        >
          {errorMsg}
        </div>
      {/if}

      <!-- TAB 1: GENERAL -->
      {#if activeTab === 'general'}
        <!-- Appearance: Theme / Language / Density -->
        <div class="grid gap-2.5 sm:grid-cols-3">
          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
            <div class="mb-1.5 text-[11px] font-bold">{t.optThemeLabel}</div>
            <div class="inline-flex w-full overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
              {#each THEME_MODES as mode}
                <button
                  type="button"
                  class="flex-1 px-1.5 py-1 text-[11px] font-semibold transition {theme === mode
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => onSelectTheme(mode)}
                >
                  {mode === 'auto' ? t.themeAuto : mode === 'daylight' ? t.themeDaylight : t.themeGraphite}
                </button>
              {/each}
            </div>
          </div>

          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
            <div class="mb-1.5 text-[11px] font-bold">{t.optLangLabel}</div>
            <div class="inline-flex w-full overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
              <button
                type="button"
                class="flex-1 px-2 py-1 text-[11px] font-semibold transition {lang === 'en'
                  ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                  : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => onSelectLang('en')}
              >
                <bdi dir="ltr">EN</bdi>
              </button>
              <button
                type="button"
                class="flex-1 px-2 py-1 text-[11px] font-semibold transition {lang === 'ar'
                  ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                  : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => onSelectLang('ar')}
              >
                العربية
              </button>
            </div>
          </div>

          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
            <div class="mb-1.5 text-[11px] font-bold">{t.optDensityLabel}</div>
            <div class="inline-flex w-full overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
              <button
                type="button"
                class="flex-1 px-1.5 py-1 text-[11px] font-semibold transition {effectiveDensity === 'comfortable'
                  ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                  : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => handleDensitySelect('comfortable')}
              >
                {t.densityComfortable}
              </button>
              <button
                type="button"
                class="flex-1 px-1.5 py-1 text-[11px] font-semibold transition {effectiveDensity === 'compact'
                  ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                  : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => handleDensitySelect('compact')}
              >
                {t.densityCompact}
              </button>
            </div>
          </div>
        </div>

        <!-- Default Save Folder + Visual Drive Space Bar -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div>
              <div class="font-bold">{t.optDownloadDirLabel}</div>
              <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optDownloadDirDesc}</p>
            </div>
            {#if currentDrive}
              <span class="text-[11px] font-semibold text-[var(--hmdm-text-muted)]">
                <bdi dir="ltr">{currentDrive.letter}: {formatBytes(currentDrive.free_bytes)} / {formatBytes(currentDrive.total_bytes)}</bdi> {t.dlgFreeSpace}
              </span>
            {/if}
          </div>
          <div class="mt-2 flex gap-2">
            <input
              type="text"
              readonly
              dir="ltr"
              value={downloadDir}
              class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            />
            <button
              type="button"
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
              onclick={() => void handleBrowseFolder()}
            >
              {t.dlgBrowseBtn}
            </button>
          </div>

          {#if currentDrive}
            <div class="mt-2 h-2 w-full overflow-hidden rounded-full bg-[var(--hmdm-seg-track)]">
              <div
                class="h-full rounded-full transition-[width] duration-200"
                style:width={`${currentDriveUsedPct}%`}
                style:background-color={currentDrive.free_bytes < LOW_SPACE_BYTES
                  ? 'var(--hmdm-warning)'
                  : 'var(--hmdm-seg-done)'}
              ></div>
            </div>
          {/if}

          {#if drives.length > 0}
            <div class="mt-2.5 flex flex-wrap items-center gap-1.5 text-[11px]">
              {#each drives as d (d.letter)}
                {@const suggestedPath = `${d.letter}:\\Downloads\\HMDM`}
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] border px-2 py-1 font-medium transition {downloadDir
                    .toUpperCase()
                    .startsWith(`${d.letter}:`)
                    ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
                    : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => onChangeDownloadDir(suggestedPath)}
                >
                  <bdi dir="ltr">{t.optUseDrive} {d.letter}:\ ({formatBytes(d.free_bytes)} {t.dlgFreeSpace})</bdi>
                </button>
              {/each}
            </div>
          {/if}

          {#if currentDrive && currentDrive.free_bytes < LOW_SPACE_BYTES}
            <p class="mt-2 text-[11px] font-semibold text-[var(--hmdm-warning)]">
              ⚠ {t.optLowDiskWarning} (<bdi dir="ltr">{currentDrive.letter}: {formatBytes(currentDrive.free_bytes)}</bdi>)
            </p>
          {/if}
        </div>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={useCategorySubfolders}
            onchange={(e) => onToggleSubfolders((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optSubfoldersLabel}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSubfoldersDesc}</div>
          </div>
        </label>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={autostartEnabled}
            onchange={(e) => onToggleAutostart((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optAutostartTitle}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optAutostartDesc}</div>
          </div>
        </label>

        <div class="space-y-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <label class="flex cursor-pointer items-start gap-2.5">
            <input
              type="checkbox"
              class="mt-0.5 accent-[var(--hmdm-accent)]"
              checked={oneClickDownload}
              onchange={(e) => onToggleOneClick((e.currentTarget as HTMLInputElement).checked)}
            />
            <div>
              <div class="font-bold">{t.optOneClickTitle}</div>
              <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optOneClickDesc}</div>
            </div>
          </label>

          <div class="border-t border-[var(--hmdm-border-subtle)] pt-2.5">
            <label class="block font-bold" for="optDefaultFormatSelect">{t.optDefaultFormatLabel}</label>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optDefaultFormatDesc}</p>
            <select
              id="optDefaultFormatSelect"
              value={defaultFormatPreset}
              onchange={(e) => onSelectDefaultFormat((e.currentTarget as HTMLSelectElement).value)}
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
        </div>

      <!-- TAB 2: SPEED & ENGINE -->
      {:else if activeTab === 'connection'}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="flex items-center justify-between gap-2">
            <div class="font-bold">{t.optConnectionsLabel}</div>
            <span class="rounded bg-[var(--hmdm-accent-soft)] px-2 py-0.5 text-[11px] font-bold text-[var(--hmdm-accent)]">
              <bdi dir="ltr">{maxConnections}</bdi>
            </span>
          </div>
          <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optConnectionsDesc}</p>
          <div class="mt-2.5 flex flex-wrap items-center gap-3">
            <div class="inline-flex overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
              {#each CONNECTION_PRESETS as count}
                <button
                  type="button"
                  class="px-3.5 py-1.5 text-xs font-bold transition {maxConnections === count
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => onChangeMaxConnections(count)}
                >
                  <bdi dir="ltr">{count}</bdi>
                </button>
              {/each}
            </div>
            <input
              type="range"
              min="1"
              max="32"
              step="1"
              value={maxConnections}
              oninput={(e) => onChangeMaxConnections(parseInt((e.currentTarget as HTMLInputElement).value, 10))}
              class="min-w-[140px] flex-1 accent-[var(--hmdm-accent)]"
            />
          </div>
        </div>

        <div class="grid gap-3 sm:grid-cols-2">
          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
            <div class="font-bold">{t.optMaxConcurrentLabel}</div>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optMaxConcurrentDesc}</p>
            <div class="mt-2.5 inline-flex overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
              {#each CONCURRENT_PRESETS as count}
                <button
                  type="button"
                  class="px-3.5 py-1.5 text-xs font-bold transition {maxConcurrentDownloads === count
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => onChangeMaxConcurrent(count)}
                >
                  <bdi dir="ltr">{count}</bdi>
                </button>
              {/each}
            </div>
          </div>

          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
            <label class="block font-bold" for="optDebridTimeout">{t.optDebridTimeoutLabel}</label>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optDebridTimeoutDesc}</p>
            <div class="mt-2 flex items-center gap-2">
              <input
                id="optDebridTimeout"
                type="number"
                min="15"
                max="600"
                step="15"
                dir="ltr"
                value={effectiveDebridTimeout}
                onchange={(e) => handleDebridTimeoutChange(parseInt((e.currentTarget as HTMLInputElement).value || '120', 10))}
                class="w-24 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
              />
              <span class="text-[11px] text-[var(--hmdm-text-muted)]">{t.optSecondsUnit}</span>
            </div>
          </div>
        </div>

        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <label class="block font-bold" for="optSpeedLimitInput">{t.optSpeedLimitLabel}</label>
          <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSpeedLimitDesc}</p>
          <div class="mt-2 flex flex-wrap items-center gap-2">
            <input
              id="optSpeedLimitInput"
              type="number"
              min="0"
              step="128"
              dir="ltr"
              value={speedLimitKbps}
              onchange={(e) => {
                const raw = parseInt((e.currentTarget as HTMLInputElement).value || '0', 10);
                onChangeSpeedLimitKbps(Number.isFinite(raw) && raw > 0 ? raw : 0);
              }}
              class="w-36 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            />
            <span class="text-[11px] text-[var(--hmdm-text-muted)]">{t.optSpeedUnitKbps}</span>
            {#if speedLimitKbps > 0}
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => onChangeSpeedLimitKbps(0)}
              >
                {t.optSpeedUnlimited}
              </button>
            {/if}
          </div>
        </div>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={effectivePreferH264}
            onchange={(e) => handlePreferH264Change((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optH264CompatTitle}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optH264CompatDesc}</div>
          </div>
        </label>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={effectiveFallback404}
            onchange={(e) => handleFallback404Change((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optFallback404Title}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optFallback404Desc}</div>
          </div>
        </label>

        <!-- Learned Per-Site Limits Table -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="mb-2 flex items-center justify-between gap-2">
            <div>
              <div class="font-bold">{t.optSiteLimitsHeading}</div>
              <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSiteLimitsDesc}</p>
            </div>
            <button
              type="button"
              disabled={loadingSites}
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
              onclick={() => void loadSiteConnections()}
            >
              {t.refreshBtn}
            </button>
          </div>
          {#if siteConnections.length === 0}
            <p class="rounded-[var(--hmdm-radius-sm)] border border-dashed border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3 text-center text-[11px] text-[var(--hmdm-text-muted)]">
              {t.optSiteLimitsEmpty}
            </p>
          {:else}
            <div class="max-h-44 overflow-y-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
              <table class="w-full border-collapse text-[11px]">
                <thead>
                  <tr class="border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] text-[var(--hmdm-text-muted)]">
                    <th class="px-2.5 py-1.5 text-start font-semibold">{t.optSiteColHost}</th>
                    <th class="px-2.5 py-1.5 text-start font-semibold">{t.optSiteColMaxConn}</th>
                    <th class="px-2.5 py-1.5 text-start font-semibold">{t.optSiteColOkCount}</th>
                    <th class="px-2.5 py-1.5 text-end font-semibold"></th>
                  </tr>
                </thead>
                <tbody>
                  {#each siteConnections as rec (rec.host)}
                    <tr class="border-b border-[var(--hmdm-border-subtle)] last:border-b-0">
                      <td class="px-2.5 py-1.5 font-semibold"><bdi dir="ltr">{rec.host}</bdi></td>
                      <td class="px-2.5 py-1.5 text-[var(--hmdm-accent)] font-bold"><bdi dir="ltr">{rec.max_connections}</bdi></td>
                      <td class="px-2.5 py-1.5 text-[var(--hmdm-text-muted)]"><bdi dir="ltr">{rec.consecutive_ok}</bdi></td>
                      <td class="px-2.5 py-1.5 text-end">
                        <button
                          type="button"
                          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 text-[10px] font-semibold text-[var(--hmdm-danger)] hover:bg-[var(--hmdm-danger-soft)]"
                          onclick={() => void handleClearSiteConnection(rec.host)}
                        >
                          {t.optSiteClearBtn}
                        </button>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        </div>

      <!-- TAB 3: SECURITY & TORRENT -->
      {:else if activeTab === 'security'}
        <!-- Social Account Protection Card -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] p-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="font-bold text-[var(--hmdm-seg-done)]">🛡 {t.optSocialProtectTitle}</div>
            <span class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10px] font-bold text-[var(--hmdm-seg-done)]">
              {t.optSocialProtectBadge}
            </span>
          </div>
          <p class="mt-1 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSocialProtectDesc}</p>
          <div class="mt-2 flex flex-wrap gap-1.5">
            {#each PROTECTED_SOCIAL_SITES as site}
              <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10px] font-semibold text-[var(--hmdm-text)]">
                <bdi dir="ltr">{site}</bdi>
              </span>
            {/each}
          </div>
        </div>

        <!-- Windows Defender Automatic Scan Toggle -->
        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={effectiveAvScan}
            onchange={(e) => handleAvScanChange((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optDefenderTitle}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optDefenderDesc}</div>
          </div>
        </label>

        <!-- Mandatory MOTW Indicator -->
        <div class="flex flex-wrap items-start justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="min-w-0 flex-1">
            <div class="font-bold">{t.optMotwTitle}</div>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optMotwDesc}</p>
          </div>
          <span class="shrink-0 rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2 py-0.5 text-[10px] font-bold text-[var(--hmdm-seg-done)]">
            ✓ {t.optMotwActiveBadge}
          </span>
        </div>

        <!-- BitTorrent Stop Seeding Default -->
        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-purple)]"
            checked={effectiveStopSeeding}
            onchange={(e) => handleStopSeedingChange((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold text-[var(--hmdm-purple)]">{t.optTorrentSeedingTitle}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optTorrentSeedingDesc}</div>
          </div>
        </label>

      <!-- TAB 4: BROWSER INTEGRATION -->
      {:else if activeTab === 'browser'}
        <!-- Per-Browser Live Diagnostics + Repair -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
            <div>
              <div class="font-bold">{t.optBrowserDiagHeading}</div>
              <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optBrowserDiagDesc}</p>
            </div>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                disabled={loadingBrowsers}
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
                onclick={() => void loadBrowserDiagnostics()}
              >
                {t.refreshBtn}
              </button>
              <button
                type="button"
                disabled={repairingAll}
                class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-2.5 py-1 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
                onclick={() => void handleRepairAllBrowsers()}
              >
                {repairingAll ? t.optBrowserRepairing : t.optBrowserRepairAllBtn}
              </button>
            </div>
          </div>

          {#if repairNotice}
            <div class="mb-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-seg-done)]">
              ✓ {repairNotice}
            </div>
          {/if}

          {#if browserDiagnostics.length > 0}
            <ul class="space-y-1.5">
              {#each browserDiagnostics as b (b.id)}
                {@const badge = browserStatusBadge(b)}
                <li class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-2.5 py-2">
                  <div class="min-w-0 flex-1">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <span class="font-bold"><bdi dir="ltr">{b.name}</bdi></span>
                      <span class="rounded-[4px] border px-1.5 py-0.5 text-[10px] font-semibold {badge.cls}">
                        {badge.label}
                      </span>
                    </div>
                    <div class="mt-1 flex flex-wrap items-center gap-2 text-[10px] text-[var(--hmdm-text-muted)]">
                      <span>{b.nmh_registered ? '✓' : '✕'} {t.optBrowserNmh}</span>
                      <span>{b.manifest_exists ? '✓' : '✕'} {t.optBrowserManifest}</span>
                      <span>{b.nmh_binary_valid ? '✓' : '✕'} {t.optBrowserBinary}</span>
                      {#if b.message}
                        <span class="truncate">— {b.message}</span>
                      {/if}
                    </div>
                  </div>
                  {#if b.installed}
                    <button
                      type="button"
                      disabled={repairingId === b.id}
                      class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
                      onclick={() => void handleRepairBrowser(b.id)}
                    >
                      {repairingId === b.id ? t.optBrowserRepairing : t.optBrowserRepairBtn}
                    </button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </div>

        <!-- Free Chrome / Brave / Vivaldi 2-Step Setup Card -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] p-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="font-bold text-[var(--hmdm-accent)]">{t.optChromeGuideTitle}</div>
            <span class="rounded-[4px] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10px] font-bold text-[var(--hmdm-accent)]">
              {t.optChromeGuideBadge}
            </span>
          </div>
          <p class="mt-1 text-[11px] text-[var(--hmdm-text-muted)]">{t.optChromeGuideDesc}</p>
          <ol class="mt-2 space-y-1 text-[11px] font-medium text-[var(--hmdm-text)]">
            <li>{t.optChromeStep1}</li>
            <li>{t.optChromeStep2}</li>
          </ol>
          <div class="mt-2.5 flex flex-wrap items-center justify-between gap-2">
            <code class="rounded bg-[var(--hmdm-surface)] px-2 py-1 text-[10px] text-[var(--hmdm-text-muted)]">
              <bdi dir="ltr">%LOCALAPPDATA%\Programs\HMDM\extension\</bdi>
            </code>
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
              onclick={() => void handleOpenExtensionFolder()}
            >
              {t.optChromeOpenFolderBtn}
            </button>
          </div>
        </div>

        <!-- Free Official Stores Badges (Edge / Firefox / Opera) -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="font-bold">{t.optFreeStoresHeading}</div>
          <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optFreeStoresDesc}</p>
          <div class="mt-2 grid gap-2 sm:grid-cols-3">
            {#each FREE_STORES as store}
              <div class="flex items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-2.5 py-2">
                <span class="truncate text-[11px] font-bold" style:color={store.color}>
                  <bdi dir="ltr">{store.name}</bdi>
                </span>
                <span class="shrink-0 rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--hmdm-seg-done)]">
                  {t.optStoreFreeBadge}
                </span>
              </div>
            {/each}
          </div>
        </div>

        <!-- Live IPC Log -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="mb-1.5 flex items-center justify-between gap-2">
            <div>
              <div class="font-bold">{t.ipcHeading}</div>
              <div class="text-[11px] text-[var(--hmdm-text-muted)]">{t.ipcDesc}</div>
            </div>
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
              onclick={onRefreshBackend}
            >
              {t.refreshBtn}
            </button>
          </div>
          {#if appInfo}
            <p class="mb-2 text-[11px] text-[var(--hmdm-text-muted)]">
              {t.pipeLabel}:
              <code class="rounded bg-[var(--hmdm-surface)] px-1.5 py-0.5 text-[var(--hmdm-accent)]">
                <bdi dir="ltr">{appInfo.pipe_name}</bdi>
              </code>
            </p>
          {/if}
          {#if ipcMessages.length === 0}
            <p class="rounded-[var(--hmdm-radius-sm)] border border-dashed border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3 text-center text-[11px] text-[var(--hmdm-text-muted)]">
              {t.waitingIpc}
            </p>
          {:else}
            <ul class="max-h-36 space-y-1.5 overflow-y-auto">
              {#each ipcMessages as msg}
                <li class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1.5 text-[11px]">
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

      <!-- TAB 5: TOOLS & UPDATES -->
      {:else if activeTab === 'tools'}
        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={autoUpdateTools}
            onchange={(e) => onToggleAutoUpdateTools((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optAutoUpdateToolsTitle}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optAutoUpdateToolsDesc}</div>
          </div>
        </label>

        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
            <div class="font-bold">{t.toolsHeading}</div>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => void handleCopyDiagnostics()}
              >
                {diagCopied ? t.copyDiagDone : t.copyDiagBtn}
              </button>
              <button
                type="button"
                disabled={toolsBootstrap.phase === 'preparing'}
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-55"
                onclick={onSyncTools}
              >
                {toolsBootstrap.phase === 'preparing' ? t.toolsUpdatingBtn : t.toolsUpdateBtn}
              </button>
            </div>
          </div>

          {#if manifest}
            <ul class="space-y-1.5 text-[11px]">
              {#each Object.entries(manifest.tools) as [name, tool]}
                {@const st = toolStatuses[name]}
                <li class="flex items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-2.5 py-1.5">
                  <div>
                    <span class="font-bold"><bdi dir="ltr">{name}</bdi></span>
                    <span class="mx-1 text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{st?.state === 'installed' ? st.version : tool.version}</bdi>
                    </span>
                  </div>
                  <div>
                    {#if st?.state === 'installed'}
                      <span class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 font-semibold text-[var(--hmdm-seg-done)]">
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
                      <span class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[var(--hmdm-text-muted)]">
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

      <!-- TAB 6: ABOUT & SUPPORT -->
      {:else if activeTab === 'about'}
        <!-- App Identity Card -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2.5">
              <img
                src="/hmdm-logo.png"
                alt="HMDM"
                class="h-12 w-12 shrink-0 object-contain"
              />
              <div>
                <div class="text-sm font-bold">
                  <bdi dir="ltr">HMDM — {appInfo?.full_name ?? 'Hany Mansi Download Manager'}</bdi>
                </div>
                <div class="text-[11px] text-[var(--hmdm-text-muted)]">{t.aboutTagline}</div>
              </div>
            </div>
            <div class="flex items-center gap-1.5 text-[11px]">
              <span class="rounded-[4px] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] px-2 py-0.5 font-bold text-[var(--hmdm-accent)]">
                <bdi dir="ltr">v{appInfo?.version ?? '0.3.0'}</bdi>
              </span>
              <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 font-semibold text-[var(--hmdm-text-muted)]">
                {t.aboutLicenseValue}
              </span>
            </div>
          </div>

          <div class="mt-3 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] p-2.5">
            <div class="text-[11px] font-bold text-[var(--hmdm-text)]">{t.aboutPrivacyTitle}</div>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.aboutPrivacyDesc}</p>
          </div>
        </div>

        <!-- Support / Donate Section -->
        <div class="space-y-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div>
            <div class="text-sm font-bold text-[var(--hmdm-text)]">♥ {t.supportHeading}</div>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.supportDesc}</p>
          </div>

          <!-- International USDT (BSC / BEP20 ONLY) -->
          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-warning-border)] bg-[var(--hmdm-surface)] p-3">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="font-bold text-[var(--hmdm-text)]">{t.supportUsdtTitle}</div>
              <span class="rounded-[4px] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-2 py-0.5 text-[10px] font-bold text-[var(--hmdm-danger)]">
                ⚠ {t.supportUsdtNetworkBadge}
              </span>
            </div>
            <p class="mt-1 text-[11px] text-[var(--hmdm-warning)] font-medium">{t.supportUsdtWarning}</p>
            <div class="mt-2 flex items-center gap-2">
              <code
                dir="ltr"
                class="min-w-0 flex-1 select-all truncate rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--hmdm-text)]"
              >
                {USDT_BEP20_ADDRESS}
              </code>
              <button
                type="button"
                class="shrink-0 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
                onclick={() => void handleCopyDonation('usdt', USDT_BEP20_ADDRESS)}
              >
                {copiedKey === 'usdt' ? t.copiedBtn : t.copyAddressBtn}
              </button>
            </div>
          </div>

          <!-- Egypt InstaPay -->
          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3">
            <div class="font-bold text-[var(--hmdm-purple)]">{t.supportInstapayTitle}</div>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.supportInstapayDesc}</p>
            <div class="mt-2 flex items-center gap-2">
              <code
                dir="ltr"
                class="min-w-0 flex-1 select-all truncate rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--hmdm-text)]"
              >
                {INSTAPAY_ADDRESS}
              </code>
              <button
                type="button"
                class="shrink-0 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-purple)] px-3 py-1.5 text-[11px] font-semibold text-white hover:opacity-90"
                onclick={() => void handleCopyDonation('instapay', INSTAPAY_ADDRESS)}
              >
                {copiedKey === 'instapay' ? t.copiedBtn : t.copyAddressBtn}
              </button>
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>
