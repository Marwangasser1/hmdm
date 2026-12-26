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
    type AppUpdateCheckResult,
    type AppUpdateProgressPayload,
    type BrowserDiagnostic,
    type ClipboardMonitorConfig,
    type DriveSpaceInfo,
    type IpcEventPayload,
    type ProxyMode,
    type ProxyScheme,
    type ProxySettingsDto,
    type ProxyTestResult,
    type SaveProxySettingsInput,
    type SiteConnectionRecord,
    type SiteRuleDto,
    type ToolStatus,
    type ToolsBootstrapState,
    type ToolsManifest,
    type UpsertSiteRuleInput,
    type VisualNsfwStatus,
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
    visualNsfwFilterEnabled?: boolean;
    onToggleVisualNsfwFilter?: (checked: boolean) => void;
    torrentStopSeedingDefault?: boolean;
    onToggleTorrentStopSeedingDefault?: (checked: boolean) => void;
    lastUsedConnections?: number | null;
    autoCheckAppUpdates?: boolean;
    appUpdateInfo?: AppUpdateCheckResult | null;
    checkingAppUpdate?: boolean;
    installingAppUpdate?: boolean;
    appUpdateProgress?: AppUpdateProgressPayload | null;
    appUpdateError?: string | null;
    confirmPauseForUpdate?: boolean;
    activeDownloadsForUpdate?: number;
    onToggleAutoCheckAppUpdates?: (checked: boolean) => void;
    onCheckAppUpdate?: () => void;
    onInstallOrOpenAppUpdate?: (forcePause?: boolean) => void;
    onCancelPauseForUpdate?: () => void;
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
    visualNsfwFilterEnabled,
    onToggleVisualNsfwFilter,
    torrentStopSeedingDefault,
    onToggleTorrentStopSeedingDefault,
    lastUsedConnections = null,
    autoCheckAppUpdates = true,
    appUpdateInfo = null,
    checkingAppUpdate = false,
    installingAppUpdate = false,
    appUpdateProgress = null,
    appUpdateError = null,
    confirmPauseForUpdate = false,
    activeDownloadsForUpdate = 0,
    onToggleAutoCheckAppUpdates,
    onCheckAppUpdate,
    onInstallOrOpenAppUpdate,
    onCancelPauseForUpdate,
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
  const EDGE_STORE_EXT_ID = 'pcbbdckhbnfgaafjppoladnldnlbfebd';

  const THEME_MODES: ThemePreference[] = ['auto', 'daylight', 'graphite'];
  const PROXY_MODES: ProxyMode[] = ['system', 'direct', 'manual'];
  const PROXY_SCHEMES: ProxyScheme[] = ['http', 'https', 'socks5'];
  const CONNECTION_PRESETS = [4, 8, 16, 32];
  const CONCURRENT_PRESETS = [1, 2, 3, 4, 5];
  const LOW_SPACE_BYTES = 30 * 1024 * 1024 * 1024;

  let activeTab = $state<OptionsTab>('general');
  let localDensity = $state<DensityPreference>(loadInitialDensity());
  let localDebridTimeout = $state<number>(120);
  let localPreferH264 = $state<boolean>(true);
  let localFallback404 = $state<boolean>(true);
  let localAvScan = $state<boolean>(true);
  let localVisualNsfwEnabled = $state<boolean>(true);
  let localStopSeeding = $state<boolean>(true);

  let visualNsfwStatus = $state<VisualNsfwStatus | null>(null);
  let loadingVisualNsfwStatus = $state(false);
  let installingVisualNsfw = $state(false);
  let visualNsfwError = $state<string | null>(null);

  let siteConnections = $state<SiteConnectionRecord[]>([]);
  let loadingSites = $state(false);
  let browserDiagnostics = $state<BrowserDiagnostic[]>([]);
  let loadingBrowsers = $state(false);
  let repairingId = $state<string | null>(null);
  let repairingAll = $state(false);
  let repairNotice = $state<string | null>(null);
  let customExtId = $state('');
  let linkingCustomId = $state(false);

  let diagCopied = $state(false);
  let copiedKey = $state<'usdt' | 'instapay' | null>(null);
  let errorMsg = $state<string | null>(null);

  // Proxy & HTTP/2 state
  let proxyMode = $state<ProxyMode>('system');
  let proxyScheme = $state<ProxyScheme>('http');
  let proxyHost = $state<string>('');
  let proxyPort = $state<string>('8080');
  let proxyUsername = $state<string>('');
  let proxyPassword = $state<string>('');
  let proxyHasPassword = $state<boolean>(false);
  let proxyClearPassword = $state<boolean>(false);
  let proxyNoProxyText = $state<string>('localhost, 127.0.0.1, *.local');
  let proxySafeDisplayUrl = $state<string | null>(null);
  let enableHttp2 = $state<boolean>(false);
  let savingProxy = $state<boolean>(false);
  let testingProxy = $state<boolean>(false);
  let proxyFeedback = $state<{ ok: boolean; text: string } | null>(null);

  // Smart Clipboard Monitor state (strictly opt-in, default OFF)
  let clipboardEnabled = $state<boolean>(false);
  let clipboardCaptureDirectFiles = $state<boolean>(true);
  let clipboardCaptureMediaUrls = $state<boolean>(true);
  let clipboardCaptureMagnets = $state<boolean>(true);
  let clipboardIgnoredDomainsText = $state<string>('');
  let clipboardDedupeTtlSecs = $state<number>(60);
  let savingClipboard = $state<boolean>(false);
  let clipboardFeedback = $state<{ ok: boolean; text: string } | null>(null);

  // Per-Site Custom Rules state
  let siteRules = $state<SiteRuleDto[]>([]);
  let loadingSiteRules = $state<boolean>(false);
  let savingSiteRule = $state<boolean>(false);
  let siteRuleFeedback = $state<{ ok: boolean; text: string } | null>(null);
  let editingSiteRuleId = $state<number | null>(null);
  let editingHasSavedHeaders = $state<boolean>(false);
  let editingSavedHeaderKeys = $state<string[]>([]);
  let ruleHostPattern = $state<string>('');
  let ruleEnabled = $state<boolean>(true);
  let ruleMaxConnections = $state<string>('');
  let ruleSpeedLimitKbps = $state<string>('');
  let ruleSaveDir = $state<string>('');
  let ruleCustomHeadersJson = $state<string>('');
  let ruleClearCustomHeaders = $state<boolean>(false);
  let ruleDisableFloatingButton = $state<boolean>(false);
  let ruleBypassInterception = $state<boolean>(false);
  let ruleNotes = $state<string>('');

  let effectiveDensity = $derived(density ?? localDensity);
  let effectiveDebridTimeout = $derived(debridTimeoutSecs ?? localDebridTimeout);
  let effectivePreferH264 = $derived(preferH264Aac ?? localPreferH264);
  let effectiveFallback404 = $derived(fallback404ToBrowser ?? localFallback404);
  let effectiveAvScan = $derived(avScanEnabled ?? localAvScan);
  let effectiveVisualNsfwEnabled = $derived(visualNsfwFilterEnabled ?? localVisualNsfwEnabled);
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

  function handleVisualNsfwToggle(checked: boolean) {
    localVisualNsfwEnabled = checked;
    if (onToggleVisualNsfwFilter) {
      onToggleVisualNsfwFilter(checked);
    } else {
      void persistFallbackSetting('visual_nsfw_filter_enabled', checked);
    }
  }

  async function loadVisualNsfwStatus() {
    loadingVisualNsfwStatus = true;
    try {
      visualNsfwStatus = await invoke<VisualNsfwStatus>('get_visual_nsfw_status');
    } catch {
      visualNsfwStatus = null;
    } finally {
      loadingVisualNsfwStatus = false;
    }
  }

  async function handleInstallVisualNsfwModel() {
    installingVisualNsfw = true;
    visualNsfwError = null;
    try {
      visualNsfwStatus = await invoke<VisualNsfwStatus>('install_visual_nsfw_model');
    } catch (err) {
      visualNsfwError = String(err);
    } finally {
      installingVisualNsfw = false;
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

  function buildProxyPayload(): SaveProxySettingsInput {
    const parsedPort = parseInt(proxyPort.trim(), 10);
    const port = Number.isFinite(parsedPort) && parsedPort > 0 && parsedPort <= 65535 ? parsedPort : 0;
    const noProxyList = proxyNoProxyText
      .split(/[\n,]/)
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    const trimmedUser = proxyUsername.trim();
    const rawPass = proxyPassword;
    return {
      mode: proxyMode,
      scheme: proxyScheme,
      host: proxyHost.trim(),
      port,
      username: trimmedUser.length > 0 ? trimmedUser : null,
      password: rawPass.length > 0 ? rawPass : null,
      clear_password: proxyClearPassword,
      no_proxy: noProxyList,
      enable_http2: enableHttp2,
    };
  }

  async function loadProxySettings() {
    try {
      const dto = await invoke<ProxySettingsDto>('get_proxy_settings');
      proxyMode = dto.mode;
      proxyScheme = dto.scheme;
      proxyHost = dto.host;
      proxyPort = dto.port > 0 ? String(dto.port) : '8080';
      proxyUsername = dto.username ?? '';
      proxyPassword = '';
      proxyHasPassword = dto.has_password;
      proxyClearPassword = false;
      proxyNoProxyText =
        dto.no_proxy.length > 0 ? dto.no_proxy.join(', ') : 'localhost, 127.0.0.1, *.local';
      proxySafeDisplayUrl = dto.safe_display_url;
      enableHttp2 = dto.enable_http2;
    } catch {
      // Ignore if invoked outside Tauri runtime.
    }
  }

  async function handleSaveProxySettings() {
    savingProxy = true;
    proxyFeedback = null;
    errorMsg = null;
    try {
      const saved = await invoke<ProxySettingsDto>('save_proxy_settings', {
        input: buildProxyPayload(),
      });
      proxyMode = saved.mode;
      proxyScheme = saved.scheme;
      proxyHost = saved.host;
      proxyPort = saved.port > 0 ? String(saved.port) : proxyPort;
      proxyUsername = saved.username ?? '';
      proxyPassword = '';
      proxyHasPassword = saved.has_password;
      proxyClearPassword = false;
      proxyNoProxyText = saved.no_proxy.join(', ');
      proxySafeDisplayUrl = saved.safe_display_url;
      enableHttp2 = saved.enable_http2;
      proxyFeedback = {
        ok: true,
        text: saved.safe_display_url
          ? `${t.optProxySavedNotice} (${saved.safe_display_url})`
          : t.optProxySavedNotice,
      };
    } catch (err) {
      proxyFeedback = { ok: false, text: String(err) };
    } finally {
      savingProxy = false;
    }
  }

  async function handleTestProxyConnection() {
    testingProxy = true;
    proxyFeedback = null;
    errorMsg = null;
    try {
      const res = await invoke<ProxyTestResult>('test_proxy_connection', {
        input: buildProxyPayload(),
      });
      proxyFeedback = {
        ok: res.ok,
        text: res.ok
          ? `${res.message} (${res.latency_ms} ${t.optProxyLatencySuffix})`
          : res.message,
      };
    } catch (err) {
      proxyFeedback = { ok: false, text: String(err) };
    } finally {
      testingProxy = false;
    }
  }

  function handleToggleEnableHttp2(checked: boolean) {
    enableHttp2 = checked;
    void persistFallbackSetting('enable_http2', checked);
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

  async function loadClipboardConfig() {
    try {
      const cfg = await invoke<ClipboardMonitorConfig>('get_clipboard_monitor_config');
      clipboardEnabled = Boolean(cfg.enabled);
      clipboardCaptureDirectFiles = Boolean(cfg.capture_direct_files);
      clipboardCaptureMediaUrls = Boolean(cfg.capture_media_urls);
      clipboardCaptureMagnets = Boolean(cfg.capture_magnets);
      clipboardIgnoredDomainsText = Array.isArray(cfg.ignored_domains)
        ? cfg.ignored_domains.join(', ')
        : '';
      clipboardDedupeTtlSecs =
        typeof cfg.dedupe_ttl_secs === 'number' && Number.isFinite(cfg.dedupe_ttl_secs)
          ? cfg.dedupe_ttl_secs
          : 60;
    } catch {
      // Ignore if invoked outside Tauri runtime.
    }
  }

  async function handleSaveClipboardConfig() {
    savingClipboard = true;
    clipboardFeedback = null;
    try {
      const ignored = clipboardIgnoredDomainsText
        .split(/[\n,]/)
        .map((s) => s.trim())
        .filter((s) => s.length > 0);
      const ttl = Math.max(
        0,
        Math.min(86400, Math.round(Number.isFinite(clipboardDedupeTtlSecs) ? clipboardDedupeTtlSecs : 60))
      );
      const saved = await invoke<ClipboardMonitorConfig>('save_clipboard_monitor_config', {
        config: {
          enabled: clipboardEnabled,
          capture_direct_files: clipboardCaptureDirectFiles,
          capture_media_urls: clipboardCaptureMediaUrls,
          capture_magnets: clipboardCaptureMagnets,
          ignored_domains: ignored,
          dedupe_ttl_secs: ttl,
        },
      });
      clipboardEnabled = saved.enabled;
      clipboardCaptureDirectFiles = saved.capture_direct_files;
      clipboardCaptureMediaUrls = saved.capture_media_urls;
      clipboardCaptureMagnets = saved.capture_magnets;
      clipboardIgnoredDomainsText = saved.ignored_domains.join(', ');
      clipboardDedupeTtlSecs = saved.dedupe_ttl_secs;
      clipboardFeedback = { ok: true, text: t.optClipboardSavedNotice };
    } catch (err) {
      clipboardFeedback = { ok: false, text: String(err) };
    } finally {
      savingClipboard = false;
    }
  }

  function resetSiteRuleForm() {
    editingSiteRuleId = null;
    editingHasSavedHeaders = false;
    editingSavedHeaderKeys = [];
    ruleHostPattern = '';
    ruleEnabled = true;
    ruleMaxConnections = '';
    ruleSpeedLimitKbps = '';
    ruleSaveDir = '';
    ruleCustomHeadersJson = '';
    ruleClearCustomHeaders = false;
    ruleDisableFloatingButton = false;
    ruleBypassInterception = false;
    ruleNotes = '';
  }

  function startEditSiteRule(rule: SiteRuleDto) {
    editingSiteRuleId = rule.id;
    editingHasSavedHeaders = rule.has_custom_headers;
    editingSavedHeaderKeys = [...rule.custom_header_keys];
    ruleHostPattern = rule.host_pattern;
    ruleEnabled = rule.enabled;
    ruleMaxConnections = rule.max_connections !== null ? String(rule.max_connections) : '';
    ruleSpeedLimitKbps =
      rule.speed_limit_bps !== null && rule.speed_limit_bps > 0
        ? String(Math.round(rule.speed_limit_bps / 1024))
        : '';
    ruleSaveDir = rule.save_dir ?? '';
    ruleCustomHeadersJson = '';
    ruleClearCustomHeaders = false;
    ruleDisableFloatingButton = rule.disable_floating_button;
    ruleBypassInterception = rule.bypass_interception;
    ruleNotes = rule.notes ?? '';
    siteRuleFeedback = null;
  }

  async function loadSiteRules() {
    loadingSiteRules = true;
    try {
      siteRules = await invoke<SiteRuleDto[]>('list_site_rules');
    } catch {
      siteRules = [];
    } finally {
      loadingSiteRules = false;
    }
  }

  async function handleBrowseSiteRuleSaveDir() {
    try {
      const picked = await invoke<string | null>('pick_download_folder', {
        initialDir: ruleSaveDir || downloadDir,
      });
      if (picked) {
        ruleSaveDir = picked;
      }
    } catch (err) {
      siteRuleFeedback = { ok: false, text: String(err) };
    }
  }

  async function handleSaveSiteRule() {
    savingSiteRule = true;
    siteRuleFeedback = null;
    try {
      const parsedConn = ruleMaxConnections.trim() ? parseInt(ruleMaxConnections.trim(), 10) : null;
      const parsedKbps = ruleSpeedLimitKbps.trim() ? parseInt(ruleSpeedLimitKbps.trim(), 10) : null;
      const speedBps =
        parsedKbps !== null && Number.isFinite(parsedKbps) && parsedKbps > 0
          ? parsedKbps * 1024
          : null;
      const rawHeaders = ruleCustomHeadersJson.trim();
      const input: UpsertSiteRuleInput = {
        id: editingSiteRuleId,
        host_pattern: ruleHostPattern.trim(),
        enabled: ruleEnabled,
        max_connections: parsedConn !== null && Number.isFinite(parsedConn) ? parsedConn : null,
        speed_limit_bps: speedBps,
        save_dir: ruleSaveDir.trim() ? ruleSaveDir.trim() : null,
        custom_headers_json:
          !ruleClearCustomHeaders && rawHeaders.length > 0 ? rawHeaders : null,
        clear_custom_headers: ruleClearCustomHeaders,
        disable_floating_button: ruleDisableFloatingButton,
        bypass_interception: ruleBypassInterception,
        notes: ruleNotes.trim() ? ruleNotes.trim() : null,
      };
      await invoke<SiteRuleDto>('upsert_site_rule', { input });
      await loadSiteRules();
      resetSiteRuleForm();
      siteRuleFeedback = { ok: true, text: t.optSiteRulesSavedNotice };
    } catch (err) {
      siteRuleFeedback = { ok: false, text: String(err) };
    } finally {
      savingSiteRule = false;
    }
  }

  async function handleToggleSiteRuleEnabled(rule: SiteRuleDto, nextEnabled: boolean) {
    siteRuleFeedback = null;
    try {
      const input: UpsertSiteRuleInput = {
        id: rule.id,
        host_pattern: rule.host_pattern,
        enabled: nextEnabled,
        max_connections: rule.max_connections,
        speed_limit_bps: rule.speed_limit_bps,
        save_dir: rule.save_dir,
        custom_headers_json: null,
        clear_custom_headers: false,
        disable_floating_button: rule.disable_floating_button,
        bypass_interception: rule.bypass_interception,
        notes: rule.notes,
      };
      const updated = await invoke<SiteRuleDto>('upsert_site_rule', { input });
      siteRules = siteRules.map((r) => (r.id === updated.id ? updated : r));
    } catch (err) {
      siteRuleFeedback = { ok: false, text: String(err) };
    }
  }

  async function handleDeleteSiteRule(id: number) {
    siteRuleFeedback = null;
    try {
      await invoke<boolean>('delete_site_rule', { id });
      siteRules = siteRules.filter((r) => r.id !== id);
      if (editingSiteRuleId === id) {
        resetSiteRuleForm();
      }
      siteRuleFeedback = { ok: true, text: t.optSiteRulesDeletedNotice };
    } catch (err) {
      siteRuleFeedback = { ok: false, text: String(err) };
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

  async function handleLinkCustomExtId() {
    const trimmed = customExtId.trim();
    if (!trimmed) return;
    linkingCustomId = true;
    repairNotice = null;
    errorMsg = null;
    try {
      browserDiagnostics = await invoke<BrowserDiagnostic[]>('add_custom_extension_id', {
        extensionId: trimmed,
      });
      customExtId = '';
      repairNotice = lang === 'ar' ? 'تم ربط معرّف الإضافة بنجاح' : 'Extension ID linked successfully';
    } catch (err) {
      errorMsg = String(err);
    } finally {
      linkingCustomId = false;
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
    if (b.status === 'healthy' || b.status === 'ok') {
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
    void loadProxySettings();
    void loadVisualNsfwStatus();
    void loadClipboardConfig();
    void loadSiteRules();
    // Sync optional v0.3 settings from DB if parent didn't pass explicit values
    if (
      debridTimeoutSecs === undefined ||
      preferH264Aac === undefined ||
      fallback404ToBrowser === undefined ||
      avScanEnabled === undefined ||
      visualNsfwFilterEnabled === undefined ||
      torrentStopSeedingDefault === undefined
    ) {
      void invoke<Record<string, unknown>>('get_settings')
        .then((s) => {
          if (typeof s.debrid_slow_timeout_secs === 'number') localDebridTimeout = s.debrid_slow_timeout_secs;
          if (typeof s.compat_h264_aac === 'boolean') localPreferH264 = s.compat_h264_aac;
          if (typeof s.browser_fallback_on_404_410 === 'boolean') localFallback404 = s.browser_fallback_on_404_410;
          if (typeof s.av_scan_enabled === 'boolean') localAvScan = s.av_scan_enabled;
          if (typeof s.visual_nsfw_filter_enabled === 'boolean') {
            localVisualNsfwEnabled = s.visual_nsfw_filter_enabled;
          }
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
    class="flex h-[min(660px,88vh)] w-full max-w-3xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <div class="flex shrink-0 items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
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
    <div class="flex shrink-0 flex-wrap gap-1 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 pt-2 text-xs">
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

    <div class="min-h-0 flex-1 space-y-3 overflow-y-auto p-4 text-xs">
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

        <!-- Smart Clipboard Monitor (Opt-In, Default OFF) -->
        <div class="space-y-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div>
            <div class="font-bold">{t.optClipboardTitle}</div>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optClipboardDesc}</p>
          </div>

          <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] p-2.5">
            <input
              type="checkbox"
              class="mt-0.5 accent-[var(--hmdm-accent)]"
              bind:checked={clipboardEnabled}
              onchange={() => (clipboardFeedback = null)}
            />
            <div>
              <div class="font-bold">{t.optClipboardEnableLabel}</div>
              <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optClipboardEnableDesc}</div>
            </div>
          </label>

          <div class="grid gap-1.5 sm:grid-cols-3">
            <label class="flex cursor-pointer items-start gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] p-2 text-[11px]">
              <input
                type="checkbox"
                class="mt-0.5 accent-[var(--hmdm-accent)]"
                bind:checked={clipboardCaptureDirectFiles}
              />
              <span>{t.optClipboardDirectFilesLabel}</span>
            </label>
            <label class="flex cursor-pointer items-start gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] p-2 text-[11px]">
              <input
                type="checkbox"
                class="mt-0.5 accent-[var(--hmdm-accent)]"
                bind:checked={clipboardCaptureMediaUrls}
              />
              <span>{t.optClipboardMediaUrlsLabel}</span>
            </label>
            <label class="flex cursor-pointer items-start gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] p-2 text-[11px]">
              <input
                type="checkbox"
                class="mt-0.5 accent-[var(--hmdm-accent)]"
                bind:checked={clipboardCaptureMagnets}
              />
              <span>{t.optClipboardMagnetsLabel}</span>
            </label>
          </div>

          <div class="grid gap-2.5 sm:grid-cols-12">
            <div class="sm:col-span-8">
              <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optClipboardIgnored">
                {t.optClipboardIgnoredDomainsLabel}
              </label>
              <input
                id="optClipboardIgnored"
                type="text"
                dir="ltr"
                placeholder={t.optClipboardIgnoredDomainsPlaceholder}
                bind:value={clipboardIgnoredDomainsText}
                class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
              />
            </div>
            <div class="sm:col-span-4">
              <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optClipboardTtl">
                {t.optClipboardDedupeTtlLabel}
              </label>
              <input
                id="optClipboardTtl"
                type="number"
                min="0"
                max="86400"
                step="5"
                dir="ltr"
                bind:value={clipboardDedupeTtlSecs}
                class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
              />
            </div>
          </div>

          <p class="text-[10.5px] text-[var(--hmdm-seg-done)]">🛡 {t.optClipboardSafetyNote}</p>

          <div class="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={savingClipboard}
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] transition hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
              onclick={() => void handleSaveClipboardConfig()}
            >
              {savingClipboard ? t.optClipboardSavingBtn : t.optClipboardSaveBtn}
            </button>
            {#if clipboardFeedback}
              <span
                class="rounded-[var(--hmdm-radius-sm)] border px-2.5 py-1 text-[11px] font-semibold {clipboardFeedback.ok
                  ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
                  : 'border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] text-[var(--hmdm-danger)]'}"
              >
                {clipboardFeedback.ok ? '✓' : '✕'} {clipboardFeedback.text}
              </span>
            {/if}
          </div>
        </div>

      <!-- TAB 2: SPEED & ENGINE -->
      {:else if activeTab === 'connection'}
        <!-- Smart Dynamic Connections (Auto) -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-accent)]/35 bg-[var(--hmdm-accent-soft)] p-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="font-bold text-[var(--hmdm-text)]">
              {lang === 'ar' ? 'التقسيم الذكي التلقائي للسرعة' : 'Smart Dynamic Connections'}
            </div>
            <span class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2 py-0.5 text-[10.5px] font-bold text-[var(--hmdm-seg-done)]">
              {maxConnections === 0
                ? (lang === 'ar' ? 'تلقائي (موصى به • حتى 32)' : 'Auto (Recommended • up to 32)')
                : (lang === 'ar' ? `يدوي • حتى ${maxConnections}` : `Custom • up to ${maxConnections}`)}
            </span>
          </div>
          <p class="mt-1.5 text-[11px] leading-relaxed text-[var(--hmdm-text-muted)]">
            {lang === 'ar'
              ? 'يختار HMDM عدد الاتصالات تلقائيًا لكل ملف: الملفات الصغيرة تستخدم 1–4 اتصالات، والكبيرة تتوسع ديناميكيًا بأجزاء زمنية ذكية حتى 32 اتصالًا فقط عندما يسرّع التحميل فعليًا، ثم تنسحب تدريجيًا قرب النهاية.'
              : 'HMDM decides automatically for every file: small files use 1–4 connections, while larger files scale dynamically with time-bounded leases up to 32 only when it genuinely speeds up the transfer, then taper smoothly at the tail.'}
          </p>
          {#if lastUsedConnections && lastUsedConnections > 0}
            <div class="mt-2 inline-flex items-center gap-1.5 rounded bg-[var(--hmdm-surface)] px-2 py-1 text-[10.5px] font-semibold text-[var(--hmdm-text-muted)]">
              <span class="h-1.5 w-1.5 rounded-full bg-[var(--hmdm-accent)]"></span>
              {lang === 'ar'
                ? `آخر تحميل استخدم ${lastUsedConnections} ${lastUsedConnections === 1 ? 'اتصال' : 'اتصالات'}`
                : `Last download used ${lastUsedConnections} ${lastUsedConnections === 1 ? 'connection' : 'connections'}`}
            </div>
          {/if}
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
            <label class="block font-bold" for="optSpeedLimitInput">{t.optSpeedLimitLabel}</label>
            <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSpeedLimitDesc}</p>
            <div class="mt-2 flex flex-wrap items-center gap-1.5">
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
                class="w-28 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
              />
              <span class="text-[11px] text-[var(--hmdm-text-muted)]">KB/s</span>
              {#if speedLimitKbps > 0}
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1 text-[10.5px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                  onclick={() => onChangeSpeedLimitKbps(0)}
                >
                  {t.optSpeedUnlimited}
                </button>
              {/if}
            </div>
          </div>
        </div>

        <!-- Proxy & Network Card -->
        <div class="space-y-3 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div class="flex flex-wrap items-start justify-between gap-2">
            <div>
              <div class="font-bold text-[var(--hmdm-text)]">{t.optProxyTitle}</div>
              <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optProxyDesc}</p>
            </div>
            {#if proxyMode === 'manual' && proxySafeDisplayUrl}
              <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 font-mono text-[10px] text-[var(--hmdm-text-muted)]">
                <bdi dir="ltr">{proxySafeDisplayUrl}</bdi>
              </span>
            {/if}
          </div>

          <div>
            <div class="mb-1.5 text-[11px] font-semibold text-[var(--hmdm-text-muted)]">{t.optProxyModeLabel}</div>
            <div class="inline-flex w-full overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] sm:w-auto">
              {#each PROXY_MODES as mode}
                <button
                  type="button"
                  class="flex-1 px-3 py-1.5 text-[11px] font-semibold transition sm:flex-none {proxyMode === mode
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => {
                    proxyMode = mode;
                    proxyFeedback = null;
                  }}
                >
                  {mode === 'system'
                    ? t.optProxyModeSystem
                    : mode === 'direct'
                      ? t.optProxyModeDirect
                      : t.optProxyModeManual}
                </button>
              {/each}
            </div>
          </div>

          {#if proxyMode === 'manual'}
            <div class="grid gap-2.5 sm:grid-cols-12">
              <div class="sm:col-span-3">
                <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optProxyScheme">
                  {t.optProxySchemeLabel}
                </label>
                <select
                  id="optProxyScheme"
                  bind:value={proxyScheme}
                  class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
                >
                  {#each PROXY_SCHEMES as sc}
                    <option value={sc}>{sc.toUpperCase()}</option>
                  {/each}
                </select>
              </div>
              <div class="sm:col-span-6">
                <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optProxyHost">
                  {t.optProxyHostLabel}
                </label>
                <input
                  id="optProxyHost"
                  type="text"
                  dir="ltr"
                  placeholder="127.0.0.1"
                  bind:value={proxyHost}
                  class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
                />
              </div>
              <div class="sm:col-span-3">
                <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optProxyPort">
                  {t.optProxyPortLabel}
                </label>
                <input
                  id="optProxyPort"
                  type="number"
                  min="1"
                  max="65535"
                  dir="ltr"
                  placeholder="8080"
                  bind:value={proxyPort}
                  class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
                />
              </div>
            </div>

            <div class="grid gap-2.5 sm:grid-cols-2">
              <div>
                <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optProxyUser">
                  {t.optProxyUsernameLabel}
                </label>
                <input
                  id="optProxyUser"
                  type="text"
                  dir="ltr"
                  autocomplete="off"
                  bind:value={proxyUsername}
                  class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
                />
              </div>
              <div>
                <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optProxyPass">
                  {t.optProxyPasswordLabel}
                </label>
                <input
                  id="optProxyPass"
                  type="password"
                  dir="ltr"
                  autocomplete="new-password"
                  disabled={proxyClearPassword}
                  placeholder={proxyHasPassword && !proxyClearPassword
                    ? t.optProxyPasswordSavedPlaceholder
                    : t.optProxyPasswordPlaceholder}
                  bind:value={proxyPassword}
                  class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none disabled:opacity-55"
                />
                {#if proxyHasPassword}
                  <label class="mt-1.5 inline-flex cursor-pointer items-center gap-1.5 text-[11px] text-[var(--hmdm-text-muted)]">
                    <input
                      type="checkbox"
                      class="accent-[var(--hmdm-danger)]"
                      bind:checked={proxyClearPassword}
                      onchange={() => {
                        if (proxyClearPassword) proxyPassword = '';
                      }}
                    />
                    <span>{t.optProxyClearPasswordLabel}</span>
                  </label>
                {/if}
              </div>
            </div>

            <div>
              <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optProxyNoProxy">
                {t.optProxyNoProxyLabel}
              </label>
              <input
                id="optProxyNoProxy"
                type="text"
                dir="ltr"
                placeholder="localhost, 127.0.0.1, *.local"
                bind:value={proxyNoProxyText}
                class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
              />
              <p class="mt-0.5 text-[10.5px] text-[var(--hmdm-text-muted)]">{t.optProxyNoProxyDesc}</p>
            </div>

            {#if proxyScheme === 'http' || proxyScheme === 'https'}
              <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-warning-border)] bg-[var(--hmdm-warning-soft)] px-2.5 py-2 text-[11px] text-[var(--hmdm-warning)]">
                ℹ {t.optProxyTorrentSocksNote}
              </div>
            {/if}
          {/if}

          <div class="flex flex-wrap items-center gap-2 pt-0.5">
            <button
              type="button"
              disabled={savingProxy || testingProxy}
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] transition hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
              onclick={() => void handleSaveProxySettings()}
            >
              {savingProxy ? t.optProxySavingBtn : t.optProxySaveBtn}
            </button>
            <button
              type="button"
              disabled={testingProxy || savingProxy}
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
              onclick={() => void handleTestProxyConnection()}
            >
              {testingProxy ? t.optProxyTestingBtn : t.optProxyTestBtn}
            </button>

            {#if proxyFeedback}
              <span
                class="rounded-[var(--hmdm-radius-sm)] border px-2.5 py-1 text-[11px] font-semibold {proxyFeedback.ok
                  ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
                  : 'border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] text-[var(--hmdm-danger)]'}"
              >
                {proxyFeedback.ok ? '✓' : '✕'} {proxyFeedback.text}
              </span>
            {/if}
          </div>

          <!-- Optional HTTP/2 Multiplexing Toggle -->
          <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-2.5">
            <input
              type="checkbox"
              class="mt-0.5 accent-[var(--hmdm-accent)]"
              checked={enableHttp2}
              onchange={(e) => handleToggleEnableHttp2((e.currentTarget as HTMLInputElement).checked)}
            />
            <div>
              <div class="font-bold">{t.optHttp2Title}</div>
              <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optHttp2Desc}</div>
            </div>
          </label>
        </div>

        <!-- Collapsed Advanced Section (most users never need this) -->
        <details class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)]">
          <summary class="flex cursor-pointer list-none items-center justify-between px-3 py-2.5 text-[11.5px] font-bold text-[var(--hmdm-text)]">
            <span>{lang === 'ar' ? 'إعدادات متقدمة (معظم المستخدمين لا يحتاجون لتغييرها)' : 'Advanced (most people never need this)'}</span>
            <span class="text-[10px] text-[var(--hmdm-text-muted)]">▾</span>
          </summary>
          <div class="space-y-3 border-t border-[var(--hmdm-border-subtle)] p-3">
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="font-bold">{lang === 'ar' ? 'تجاوز يدوي للحد الأقصى للاتصالات' : 'Manual Max Connections Ceiling'}</div>
                <button
                  type="button"
                  class="text-[10.5px] font-semibold text-[var(--hmdm-accent)] hover:underline"
                  onclick={() => {
                    onChangeMaxConnections(0);
                    handleDebridTimeoutChange(120);
                    handlePreferH264Change(true);
                    handleFallback404Change(true);
                  }}
                >
                  {lang === 'ar' ? 'إعادة للوضع الموصى به' : 'Reset to recommended'}
                </button>
              </div>
              <div class="mt-2 flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] border px-2.5 py-1 text-[11px] font-bold transition {maxConnections === 0
                    ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => onChangeMaxConnections(0)}
                >
                  {lang === 'ar' ? 'تلقائي' : 'Auto'}
                </button>
                {#each CONNECTION_PRESETS as count}
                  <button
                    type="button"
                    class="rounded-[var(--hmdm-radius-sm)] border px-2.5 py-1 text-[11px] font-bold transition {maxConnections === count
                      ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                      : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                    onclick={() => onChangeMaxConnections(count)}
                  >
                    <bdi dir="ltr">{count}</bdi>
                  </button>
                {/each}
              </div>
            </div>

            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3">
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
                  class="w-24 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
                />
                <span class="text-[11px] text-[var(--hmdm-text-muted)]">{t.optSecondsUnit}</span>
              </div>
            </div>

            <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3">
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

            <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3">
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
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3">
              <div class="mb-2 flex items-center justify-between gap-2">
                <div>
                  <div class="font-bold">{t.optSiteLimitsHeading}</div>
                  <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSiteLimitsDesc}</p>
                </div>
                <button
                  type="button"
                  disabled={loadingSites}
                  class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
                  onclick={() => void loadSiteConnections()}
                >
                  {t.refreshBtn}
                </button>
              </div>
              {#if siteConnections.length === 0}
                <p class="rounded-[var(--hmdm-radius-sm)] border border-dashed border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5 text-center text-[11px] text-[var(--hmdm-text-muted)]">
                  {t.optSiteLimitsEmpty}
                </p>
              {:else}
                <div class="max-h-40 overflow-y-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)]">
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
                          <td class="px-2.5 py-1.5 font-bold text-[var(--hmdm-accent)]"><bdi dir="ltr">{rec.max_connections}</bdi></td>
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
          </div>
        </details>

      <!-- TAB 3: SECURITY & TORRENT -->
      {:else if activeTab === 'security'}
        <!-- Mandatory Always-On Content Safety Shield (Read-Only, NO Disable Toggle) -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] p-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="font-bold text-[var(--hmdm-seg-done)]">🛡 {t.optSafetyShieldTitle}</div>
            <span class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10px] font-bold text-[var(--hmdm-seg-done)]">
              🔒 {t.optSafetyShieldBadge}
            </span>
          </div>
          <p class="mt-1 text-[11px] leading-relaxed text-[var(--hmdm-text-muted)]">
            {t.optSafetyShieldDesc}
          </p>
          <div class="mt-2.5 flex flex-wrap gap-1.5">
            <span class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--hmdm-text)]">
              ✓ {t.optSafetyCatAdult}
            </span>
            <span class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--hmdm-text)]">
              ✓ {t.optSafetyCatGambling}
            </span>
            <span class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--hmdm-text)]">
              ✓ {t.optSafetyCatMalware}
            </span>
            <span class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--hmdm-text)]">
              ✓ {t.optSafetyCatMasquerading}
            </span>
          </div>
        </div>

        <!-- Local Visual AI Filter (ONNX, Default ON, Toggleable) -->
        <div class="space-y-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div class="flex flex-wrap items-start justify-between gap-2">
            <label class="flex min-w-0 flex-1 cursor-pointer items-start gap-2.5">
              <input
                type="checkbox"
                class="mt-0.5 accent-[var(--hmdm-accent)]"
                checked={effectiveVisualNsfwEnabled}
                onchange={(e) => handleVisualNsfwToggle((e.currentTarget as HTMLInputElement).checked)}
              />
              <div>
                <div class="font-bold">{t.optVisualNsfwTitle}</div>
                <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optVisualNsfwDesc}</div>
              </div>
            </label>
            <span
              class="shrink-0 rounded-[4px] border px-2 py-0.5 text-[10px] font-bold {visualNsfwStatus?.ready
                ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
                : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text-muted)]'}"
            >
              {#if loadingVisualNsfwStatus}
                {t.optVisualNsfwChecking}
              {:else if visualNsfwStatus?.ready}
                ✓ {t.optVisualNsfwInstalled}
              {:else}
                {t.optVisualNsfwNotDownloaded}
              {/if}
            </span>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--hmdm-border-subtle)] pt-2">
            <span class="text-[10.5px] text-[var(--hmdm-text-muted)]">
              {t.optVisualNsfwOfflineNote}
              {#if !visualNsfwStatus?.ready}
                (<bdi dir="ltr">~{visualNsfwStatus?.total_size_mb_hint ?? 180} MB</bdi>)
              {/if}
            </span>
            {#if !visualNsfwStatus?.ready}
              <button
                type="button"
                disabled={installingVisualNsfw}
                class="shrink-0 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-55"
                onclick={() => void handleInstallVisualNsfwModel()}
              >
                {installingVisualNsfw ? t.optVisualNsfwDownloadingBtn : t.optVisualNsfwDownloadBtn}
              </button>
            {/if}
          </div>

          {#if visualNsfwError}
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-2.5 py-1.5 text-[11px] text-[var(--hmdm-danger)]">
              {visualNsfwError}
            </div>
          {/if}
        </div>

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

      <!-- TAB 4: BROWSER (3 Clean Single-Purpose Cards) -->
      {:else if activeTab === 'browser'}
        <!-- Card 1: Connection -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
            <div>
              <div class="font-bold">{lang === 'ar' ? '1. الاتصال بالمتصفحات' : '1. Connection'}</div>
              <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">
                {lang === 'ar'
                  ? 'حالة الربط مع المتصفحات المثبّتة على جهازك فقط.'
                  : 'Connection health for browsers installed on this PC.'}
              </p>
            </div>
            <button
              type="button"
              disabled={repairingAll || loadingBrowsers}
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
              onclick={() => void handleRepairAllBrowsers()}
            >
              {repairingAll ? t.optBrowserRepairing : (lang === 'ar' ? 'فحص وإصلاح الكل' : 'Check & Fix All')}
            </button>
          </div>

          {#if repairNotice}
            <div class="mb-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-seg-done)]">
              ✓ {repairNotice}
            </div>
          {/if}

          <ul class="space-y-1.5">
            {#each browserDiagnostics.filter((x) => x.installed) as b (b.id)}
              {@const badge = browserStatusBadge(b)}
              <li class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-3 py-2">
                <div class="min-w-0">
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="font-bold"><bdi dir="ltr">{b.name}</bdi></span>
                    <span class="rounded-[4px] border px-1.5 py-0.5 text-[10px] font-semibold {badge.cls}">
                      {badge.label}
                    </span>
                  </div>
                  {#if b.status === 'needs_repair' && b.message}
                    <p class="mt-0.5 text-[10.5px] text-[var(--hmdm-warning)]">
                      <bdi dir="ltr">{b.message}</bdi>
                    </p>
                  {/if}
                </div>
                {#if b.status !== 'healthy' && b.status !== 'ok'}
                  <button
                    type="button"
                    disabled={repairingId === b.id}
                    class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
                    onclick={() => void handleRepairBrowser(b.id)}
                  >
                    {repairingId === b.id ? t.optBrowserRepairing : t.optBrowserRepairBtn}
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
        </div>

        <!-- Card 2: Browser Downloads -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div class="font-bold">{lang === 'ar' ? '2. التقاط تحميلات المتصفح' : '2. What HMDM takes over'}</div>
          <p class="mt-1 text-[11px] leading-relaxed text-[var(--hmdm-text-muted)]">
            {lang === 'ar'
              ? 'يلتقط الملفات الأكبر من 512 KB تلقائيًا. اضغط Alt+Click على أي رابط لتجاوزه مرة واحدة.'
              : 'Automatically catches files larger than 512 KB. Hold Alt+Click on any link to bypass once.'}
          </p>
          <div class="mt-2.5 flex flex-wrap items-center gap-2">
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
              onclick={() => void handleOpenExtensionFolder()}
            >
              {t.optChromeOpenFolderBtn}
            </button>
            {#each FREE_STORES as store}
              <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1 text-[10.5px] font-semibold" style:color={store.color}>
                <bdi dir="ltr">{store.tag}</bdi> · $0
              </span>
            {/each}
          </div>
        </div>

        <!-- Card 3: On-Page Buttons -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div class="font-bold">{lang === 'ar' ? '3. أزرار التحميل داخل الصفحات' : '3. On-page buttons'}</div>
          <p class="mt-1 text-[11px] leading-relaxed text-[var(--hmdm-text-muted)]">
            {lang === 'ar'
              ? 'التصميم يُختار تلقائيًا حسب الموقع: سهم صغير ثابت داخل المنشورات والستوريز على إنستجرام وواتساب، والشريط الكامل مع قائمة الجودات على مواقع الفيديو.'
              : 'Style adapts automatically: a small fixed arrow icon inside posts and stories on Instagram and WhatsApp, and the full download bar with qualities on video sites.'}
          </p>
        </div>

        <!-- Card 4: Per-Site Custom Rules -->
        <div class="space-y-3 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div class="flex flex-wrap items-start justify-between gap-2">
            <div>
              <div class="font-bold">{t.optSiteRulesTitle}</div>
              <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSiteRulesDesc}</p>
            </div>
            <button
              type="button"
              disabled={loadingSiteRules}
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
              onclick={() => void loadSiteRules()}
            >
              {t.refreshBtn}
            </button>
          </div>

          {#if siteRules.length === 0}
            <p class="rounded-[var(--hmdm-radius-sm)] border border-dashed border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-2.5 text-center text-[11px] text-[var(--hmdm-text-muted)]">
              {t.optSiteRulesEmpty}
            </p>
          {:else}
            <ul class="space-y-1.5">
              {#each siteRules as rule (rule.id)}
                <li class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-3 py-2">
                  <div class="min-w-0 flex-1 space-y-1">
                    <div class="flex flex-wrap items-center gap-2">
                      <input
                        type="checkbox"
                        class="accent-[var(--hmdm-accent)]"
                        checked={rule.enabled}
                        onchange={(e) =>
                          void handleToggleSiteRuleEnabled(
                            rule,
                            (e.currentTarget as HTMLInputElement).checked
                          )}
                      />
                      <span class="font-mono font-bold {rule.enabled ? '' : 'line-through opacity-55'}">
                        <bdi dir="ltr">{rule.host_pattern}</bdi>
                      </span>
                      {#if rule.max_connections !== null}
                        <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold">
                          <bdi dir="ltr">{rule.max_connections}x</bdi>
                        </span>
                      {/if}
                      {#if rule.speed_limit_bps !== null && rule.speed_limit_bps > 0}
                        <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold">
                          <bdi dir="ltr">{Math.round(rule.speed_limit_bps / 1024)} KB/s</bdi>
                        </span>
                      {/if}
                      {#if rule.has_custom_headers}
                        <span
                          class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-seg-done)]"
                          title={rule.custom_header_keys.join(', ')}
                        >
                          🔒 {t.optSiteRulesBadgeHeaders} (<bdi dir="ltr">{rule.custom_header_keys.length}</bdi>)
                        </span>
                      {/if}
                      {#if rule.disable_floating_button}
                        <span class="rounded-[4px] border border-[var(--hmdm-warning-border)] bg-[var(--hmdm-warning-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-warning)]">
                          {t.optSiteRulesBadgeFloatingOff}
                        </span>
                      {/if}
                      {#if rule.bypass_interception}
                        <span class="rounded-[4px] border border-[var(--hmdm-warning-border)] bg-[var(--hmdm-warning-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-warning)]">
                          {t.optSiteRulesBadgeBypass}
                        </span>
                      {/if}
                    </div>
                    {#if rule.save_dir || rule.notes}
                      <div class="flex flex-wrap gap-2 text-[10.5px] text-[var(--hmdm-text-muted)]">
                        {#if rule.save_dir}
                          <span class="truncate"><bdi dir="ltr">{rule.save_dir}</bdi></span>
                        {/if}
                        {#if rule.notes}
                          <span>· {rule.notes}</span>
                        {/if}
                      </div>
                    {/if}
                  </div>
                  <div class="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 text-[10.5px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                      onclick={() => startEditSiteRule(rule)}
                    >
                      {t.optSiteRulesEditBtn}
                    </button>
                    <button
                      type="button"
                      class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--hmdm-danger)] hover:bg-[var(--hmdm-danger-soft)]"
                      onclick={() => void handleDeleteSiteRule(rule.id)}
                    >
                      {t.optSiteRulesDeleteBtn}
                    </button>
                  </div>
                </li>
              {/each}
            </ul>
          {/if}

          <!-- Add / Edit Site Rule Form -->
          <div class="space-y-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3">
            <div class="flex items-center justify-between gap-2">
              <span class="font-bold">
                {editingSiteRuleId !== null ? t.optSiteRulesEditHeading : t.optSiteRulesAddHeading}
              </span>
              {#if editingSiteRuleId !== null}
                <button
                  type="button"
                  class="text-[11px] font-semibold text-[var(--hmdm-text-muted)] hover:underline"
                  onclick={resetSiteRuleForm}
                >
                  {t.optSiteRulesCancelEditBtn}
                </button>
              {/if}
            </div>

            <div class="grid gap-2.5 sm:grid-cols-12">
              <div class="sm:col-span-6">
                <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optRuleHost">
                  {t.optSiteRulesHostLabel}
                </label>
                <input
                  id="optRuleHost"
                  type="text"
                  dir="ltr"
                  placeholder={t.optSiteRulesHostPlaceholder}
                  bind:value={ruleHostPattern}
                  class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
                />
              </div>
              <div class="sm:col-span-3">
                <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optRuleMaxConn">
                  {t.optSiteRulesMaxConnLabel}
                </label>
                <input
                  id="optRuleMaxConn"
                  type="number"
                  min="1"
                  max="32"
                  dir="ltr"
                  placeholder={t.optSiteRulesMaxConnPlaceholder}
                  bind:value={ruleMaxConnections}
                  class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
                />
              </div>
              <div class="sm:col-span-3">
                <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optRuleSpeed">
                  {t.optSiteRulesSpeedLimitLabel}
                </label>
                <input
                  id="optRuleSpeed"
                  type="number"
                  min="0"
                  step="64"
                  dir="ltr"
                  placeholder={t.optSiteRulesSpeedLimitPlaceholder}
                  bind:value={ruleSpeedLimitKbps}
                  class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
                />
              </div>
            </div>

            <div>
              <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optRuleSaveDir">
                {t.optSiteRulesSaveDirLabel}
              </label>
              <div class="flex gap-2">
                <input
                  id="optRuleSaveDir"
                  type="text"
                  dir="ltr"
                  placeholder={t.optSiteRulesSaveDirPlaceholder}
                  bind:value={ruleSaveDir}
                  class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
                />
                <button
                  type="button"
                  class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                  onclick={() => void handleBrowseSiteRuleSaveDir()}
                >
                  {t.dlgBrowseBtn}
                </button>
              </div>
            </div>

            <div>
              <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optRuleHeaders">
                {t.optSiteRulesHeadersLabel}
              </label>
              {#if editingHasSavedHeaders}
                <div class="mb-1.5 flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1 text-[10.5px] text-[var(--hmdm-seg-done)]">
                  <span>
                    🔒 {t.optSiteRulesHeadersSavedHint}
                    <bdi dir="ltr" class="font-mono font-bold"> {editingSavedHeaderKeys.join(', ')}</bdi>
                  </span>
                  <label class="inline-flex cursor-pointer items-center gap-1.5 font-semibold text-[var(--hmdm-danger)]">
                    <input
                      type="checkbox"
                      class="accent-[var(--hmdm-danger)]"
                      bind:checked={ruleClearCustomHeaders}
                      onchange={() => {
                        if (ruleClearCustomHeaders) ruleCustomHeadersJson = '';
                      }}
                    />
                    <span>{t.optSiteRulesHeadersClearLabel}</span>
                  </label>
                </div>
              {/if}
              <textarea
                id="optRuleHeaders"
                rows="2"
                dir="ltr"
                disabled={ruleClearCustomHeaders}
                placeholder={t.optSiteRulesHeadersPlaceholder}
                bind:value={ruleCustomHeadersJson}
                class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none disabled:opacity-55"
              ></textarea>
            </div>

            <div class="grid gap-2 sm:grid-cols-2">
              <label class="flex cursor-pointer items-center gap-2 text-[11px]">
                <input
                  type="checkbox"
                  class="accent-[var(--hmdm-accent)]"
                  bind:checked={ruleDisableFloatingButton}
                />
                <span>{t.optSiteRulesDisableFloatingLabel}</span>
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[11px]">
                <input
                  type="checkbox"
                  class="accent-[var(--hmdm-accent)]"
                  bind:checked={ruleBypassInterception}
                />
                <span>{t.optSiteRulesBypassInterceptLabel}</span>
              </label>
            </div>

            <div>
              <label class="mb-1 block text-[11px] font-semibold text-[var(--hmdm-text-muted)]" for="optRuleNotes">
                {t.optSiteRulesNotesLabel}
              </label>
              <input
                id="optRuleNotes"
                type="text"
                placeholder={t.optSiteRulesNotesPlaceholder}
                bind:value={ruleNotes}
                class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
              />
            </div>

            <div class="flex flex-wrap items-center gap-2 pt-0.5">
              <button
                type="button"
                disabled={savingSiteRule || !ruleHostPattern.trim()}
                class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] transition hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
                onclick={() => void handleSaveSiteRule()}
              >
                {savingSiteRule
                  ? t.optSiteRulesSavingBtn
                  : editingSiteRuleId !== null
                    ? t.optSiteRulesUpdateBtn
                    : t.optSiteRulesSaveBtn}
              </button>
              {#if siteRuleFeedback}
                <span
                  class="rounded-[var(--hmdm-radius-sm)] border px-2.5 py-1 text-[11px] font-semibold {siteRuleFeedback.ok
                    ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
                    : 'border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] text-[var(--hmdm-danger)]'}"
                >
                  {siteRuleFeedback.ok ? '✓' : '✕'} {siteRuleFeedback.text}
                </span>
              {/if}
            </div>
          </div>
        </div>

        <!-- Collapsed Technical Details -->
        <details class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)]">
          <summary class="flex cursor-pointer list-none items-center justify-between px-3 py-2 text-[11px] font-bold text-[var(--hmdm-text-muted)]">
            <span>{lang === 'ar' ? 'تفاصيل تقنية وسجل الاتصال' : 'Technical details & IPC log'}</span>
            <span>▾</span>
          </summary>
          <div class="space-y-3 border-t border-[var(--hmdm-border-subtle)] p-3">
            <code class="block rounded bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[10.5px] text-[var(--hmdm-text-muted)]">
              <bdi dir="ltr">%LOCALAPPDATA%\Programs\HMDM\extension\</bdi>
            </code>
            <div class="space-y-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-2.5">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <span class="text-[10.5px] font-bold text-[var(--hmdm-text-muted)]">
                  {lang === 'ar' ? 'معرّف إضافة Edge الرسمي (CRX ID)' : 'Official Edge Store CRX ID'}
                </span>
                <code class="select-all rounded bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--hmdm-accent)]">
                  <bdi dir="ltr">{EDGE_STORE_EXT_ID}</bdi>
                </code>
              </div>
              <div class="flex flex-wrap items-center gap-2 border-t border-[var(--hmdm-border-subtle)] pt-2">
                <input
                  type="text"
                  dir="ltr"
                  bind:value={customExtId}
                  placeholder={lang === 'ar' ? 'أضف Extension ID (32 حرف a–p أو chrome-extension://...)' : 'Link custom Extension ID (32 chars a–p or chrome-extension://...)'}
                  class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1 font-mono text-[10.5px] text-[var(--hmdm-text)]"
                />
                <button
                  type="button"
                  disabled={linkingCustomId || !customExtId.trim()}
                  class="shrink-0 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-2.5 py-1 text-[10.5px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
                  onclick={() => void handleLinkCustomExtId()}
                >
                  {lang === 'ar' ? 'ربط المعرّف' : 'Link ID'}
                </button>
              </div>
            </div>
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-2.5">
              <div class="mb-1.5 flex items-center justify-between gap-2">
                <span class="font-bold">{t.ipcHeading}</span>
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 text-[10.5px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                  onclick={onRefreshBackend}
                >
                  {t.refreshBtn}
                </button>
              </div>
              {#if appInfo}
                <p class="mb-1.5 text-[10.5px] text-[var(--hmdm-text-muted)]">
                  {t.pipeLabel}: <code class="text-[var(--hmdm-accent)]"><bdi dir="ltr">{appInfo.pipe_name}</bdi></code>
                </p>
              {/if}
              {#if ipcMessages.length === 0}
                <p class="text-[10.5px] text-[var(--hmdm-text-muted)]">{t.waitingIpc}</p>
              {:else}
                <ul class="max-h-32 space-y-1 overflow-y-auto">
                  {#each ipcMessages as msg}
                    <li class="rounded border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2 py-1 text-[10.5px]">
                      <span class="font-semibold text-[var(--hmdm-seg-done)]">{t.messageFrom}: <bdi dir="ltr">{msg.source}</bdi></span>
                      {#if msg.tab_url}
                        <span class="mx-1 text-[var(--hmdm-text-muted)]"><bdi dir="ltr">{msg.tab_url}</bdi></span>
                      {/if}
                    </li>
                  {/each}
                </ul>
              {/if}
            </div>
          </div>
        </details>

      <!-- TAB 5: TOOLS & UPDATES -->
      {:else if activeTab === 'tools'}
        <!-- HMDM Desktop App Updates ($0 GitHub Releases + Portable) -->
        {@const updPct =
          appUpdateProgress && appUpdateProgress.total_bytes && appUpdateProgress.total_bytes > 0
            ? Math.min(100, Math.round((appUpdateProgress.downloaded_bytes / appUpdateProgress.total_bytes) * 100))
            : null}
        <div class="space-y-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div>
              <div class="flex flex-wrap items-center gap-2">
                <span class="font-bold">{t.appUpdateHeading}</span>
                <span class="rounded-[4px] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] px-2 py-0.5 text-[10px] font-bold text-[var(--hmdm-accent)]">
                  <bdi dir="ltr">v{appInfo?.version ?? '0.3.0'}</bdi>
                </span>
                <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10px] font-semibold text-[var(--hmdm-text-muted)]">
                  {appInfo?.is_portable ? t.appUpdatePortableBadge : t.appUpdateInstalledBadge}
                </span>
              </div>
              <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.appUpdateAutoCheckDesc}</p>
            </div>
            <button
              type="button"
              disabled={checkingAppUpdate || installingAppUpdate}
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-55"
              onclick={() => onCheckAppUpdate?.()}
            >
              {checkingAppUpdate ? t.appUpdateCheckingBtn : t.appUpdateCheckBtn}
            </button>
          </div>

          <label class="flex cursor-pointer items-center gap-2 text-[11px]">
            <input
              type="checkbox"
              class="accent-[var(--hmdm-accent)]"
              checked={autoCheckAppUpdates}
              onchange={(e) => onToggleAutoCheckAppUpdates?.((e.currentTarget as HTMLInputElement).checked)}
            />
            <span class="font-semibold">{t.appUpdateAutoCheckTitle}</span>
          </label>

          {#if appInfo?.is_portable}
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] text-[var(--hmdm-text-muted)]">
              {t.appUpdatePortableHint}
            </div>
          {/if}

          {#if appUpdateInfo?.status === 'up_to_date'}
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--hmdm-seg-done)]">
              ✓ {t.appUpdateUpToDate}
            </div>
          {:else if appUpdateInfo?.status === 'no_release_yet'}
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px] text-[var(--hmdm-text-muted)]">
              {t.appUpdateNoRelease}
            </div>
          {:else if appUpdateInfo?.status === 'available'}
            <div class="space-y-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] p-2.5">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <span class="font-bold text-[var(--hmdm-text)]">
                  {t.appUpdateAvailablePrefix} <bdi dir="ltr">v{appUpdateInfo.latest_version}</bdi>
                </span>
                {#if !installingAppUpdate}
                  <button
                    type="button"
                    class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
                    onclick={() => onInstallOrOpenAppUpdate?.(false)}
                  >
                    {appUpdateInfo.is_portable || appUpdateInfo.action === 'open_release_page'
                      ? t.appUpdateDownloadPortableBtn
                      : t.appUpdateInstallBtn}
                  </button>
                {/if}
              </div>

              {#if appUpdateInfo.notes}
                <details class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px]">
                  <summary class="cursor-pointer font-semibold text-[var(--hmdm-text-muted)]">
                    {t.appUpdateReleaseNotesLabel}
                  </summary>
                  <pre class="mt-1.5 whitespace-pre-wrap font-sans text-[11px] text-[var(--hmdm-text)]">{appUpdateInfo.notes}</pre>
                </details>
              {/if}

              {#if confirmPauseForUpdate && !installingAppUpdate}
                <div class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-warning-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-[11px]">
                  <span class="font-medium text-[var(--hmdm-warning)]">
                    {t.appUpdateActiveWarnTitle} <bdi dir="ltr">({activeDownloadsForUpdate})</bdi>
                  </span>
                  <div class="flex items-center gap-1.5">
                    <button
                      type="button"
                      class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-warning)] px-2.5 py-0.5 font-bold text-black hover:opacity-90"
                      onclick={() => onInstallOrOpenAppUpdate?.(true)}
                    >
                      {t.appUpdateConfirmPauseBtn}
                    </button>
                    <button
                      type="button"
                      class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] px-2 py-0.5 text-[var(--hmdm-text-muted)]"
                      onclick={() => onCancelPauseForUpdate?.()}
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
                    {#if updPct !== null}
                      <span><bdi dir="ltr">{updPct}%</bdi></span>
                    {/if}
                  </div>
                  <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--hmdm-surface)]">
                    <div
                      class="h-full bg-[var(--hmdm-accent)] transition-all"
                      style:width={updPct !== null ? `${updPct}%` : '45%'}
                    ></div>
                  </div>
                </div>
              {/if}
            </div>
          {/if}

          {#if appUpdateError}
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-2.5 py-1.5 text-[11px] text-[var(--hmdm-danger)]">
              {appUpdateError}
            </div>
          {/if}
        </div>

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
        <!-- App Identity Card (Centered Hero) -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-5">
          <div class="flex flex-col items-center text-center">
            <img
              src="/hmdm-logo.png"
              alt="HMDM"
              class="h-32 w-32 sm:h-36 sm:w-36 object-contain drop-shadow-[0_6px_18px_rgba(0,0,0,0.45)]"
            />
            <div class="mt-3 text-base font-bold">
              <bdi dir="ltr">HMDM — {appInfo?.full_name ?? 'Hany Mansi Download Manager'}</bdi>
            </div>
            <div class="mt-1 max-w-md text-[11px] text-[var(--hmdm-text-muted)]">{t.aboutTagline}</div>
            <div class="mt-2.5 flex flex-wrap items-center justify-center gap-1.5 text-[11px]">
              <span class="rounded-[4px] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] px-2.5 py-0.5 font-bold text-[var(--hmdm-accent)]">
                <bdi dir="ltr">v{appInfo?.version ?? '0.3.0'}</bdi>
              </span>
              <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-0.5 font-semibold text-[var(--hmdm-text-muted)]">
                {t.aboutLicenseValue}
              </span>
              <button
                type="button"
                disabled={checkingAppUpdate || installingAppUpdate}
                class="rounded-[4px] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-surface)] px-2.5 py-0.5 font-semibold text-[var(--hmdm-accent)] hover:bg-[var(--hmdm-accent-soft)] disabled:opacity-55"
                onclick={() => {
                  activeTab = 'tools';
                  onCheckAppUpdate?.();
                }}
              >
                {checkingAppUpdate ? t.appUpdateCheckingBtn : t.appUpdateCheckBtn}
              </button>
            </div>
          </div>

          <div class="mt-4 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] p-3 text-center">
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
