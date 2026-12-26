<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { FORMAT_GROUPS, type FormatPresetId } from '../formats';
  import type { Lang, UiDictionary } from '../i18n';
  import ZipPreviewModal from './ZipPreviewModal.svelte';
  import {
    formatBytes,
    formatDuration,
    type DownloadItem,
    type DriveSpaceInfo,
    type PostActionId,
    type ProbedVideoFormat,
    type QueueRecord,
    type TorrentProbeInfo,
    type UrlProbeResult,
  } from '../types';

  interface Props {
    mode: 'add' | 'capture';
    initialDownloadId?: number | null;
    initialUrl?: string;
    initialTitle?: string | null;
    initialFilename?: string | null;
    defaultSaveDir: string;
    defaultFormatPreset: FormatPresetId;
    drives: DriveSpaceInfo[];
    lang: Lang;
    t: UiDictionary;
    onClose: (cancelledDownloadId?: number | null) => void;
    onConfirmed: (item: DownloadItem, started: boolean) => void;
    // v0.3 optional props (backward compatible with existing App.svelte)
    queues?: QueueRecord[];
    defaultQueueId?: string;
    defaultMaxConnections?: number;
    defaultStopSeeding?: boolean;
  }

  let {
    mode,
    initialDownloadId = null,
    initialUrl = '',
    initialTitle = null,
    initialFilename = null,
    defaultSaveDir,
    defaultFormatPreset,
    drives,
    lang,
    t,
    onClose,
    onConfirmed,
    queues = [],
    defaultQueueId = 'main',
    defaultMaxConnections = 16,
    defaultStopSeeding = true,
  }: Props = $props();

  const FAT32_MAX_BYTES = 4 * 1024 * 1024 * 1024 - 1;
  const LOW_SPACE_BYTES = 10 * 1024 * 1024 * 1024;

  let urlInput = $state('');
  let filenameInput = $state('');
  let filenameTouched = $state(false);
  let saveDir = $state('');
  let saveDirManuallySet = $state(false);
  let categoryDirHint = $state(false);
  let categoryId = $state<string>('video');
  let categoryTouched = $state(false);
  let fallbackPreset = $state<FormatPresetId>('mp4_720p');

  let queueId = $state<string>('main');
  let connectionsOverride = $state<number>(16);
  let postAction = $state<PostActionId>('none');

  let probing = $state(false);
  let probeResult = $state<UrlProbeResult | null>(null);
  let selectedFormatId = $state<string | null>(null);

  let torrentInfo = $state<TorrentProbeInfo | null>(null);
  let selectedTorrentIndices = $state<number[]>([]);
  let torrentStopSeeding = $state<boolean>(true);

  let submitting = $state(false);
  let localError = $state<string | null>(null);
  let lastProbedUrl = '';
  let showZipPreview = $state(false);

  function isTorrentSource(raw: string): boolean {
    const trimmed = raw.trim().toLowerCase();
    return trimmed.startsWith('magnet:?') || trimmed.endsWith('.torrent');
  }

  function isHttpUrl(raw: string): boolean {
    const lower = raw.trim().toLowerCase();
    return lower.startsWith('http://') || lower.startsWith('https://');
  }

  function urlPathEndsWithZip(raw: string): boolean {
    const trimmed = raw.trim();
    if (!isHttpUrl(trimmed)) return false;
    const withoutFragment = trimmed.split('#', 1)[0];
    const withoutQuery = withoutFragment.split('?', 1)[0];
    return withoutQuery.toLowerCase().endsWith('.zip');
  }

  let canPreviewZip = $derived.by(() => {
    const trimmed = urlInput.trim();
    if (!isHttpUrl(trimmed)) return false;
    if (urlPathEndsWithZip(trimmed)) return true;
    const probedName = probeResult?.suggested_filename?.trim().toLowerCase() ?? '';
    if (probedName.endsWith('.zip')) return true;
    const typedName = filenameInput.trim().toLowerCase();
    return typedName.endsWith('.zip');
  });

  let isTorrentMode = $derived(
    Boolean(torrentInfo) || probeResult?.route === 'torrent' || isTorrentSource(urlInput)
  );

  let selectedFormat = $derived<ProbedVideoFormat | null>(
    probeResult?.formats.find((f) => f.id === selectedFormatId) ?? null
  );

  let selectedTorrentBytes = $derived.by(() => {
    if (!torrentInfo) return 0;
    const set = new Set(selectedTorrentIndices);
    return torrentInfo.files.reduce((sum, f) => (set.has(f.index) ? sum + f.length : sum), 0);
  });

  let estimatedDownloadBytes = $derived.by(() => {
    if (torrentInfo) return selectedTorrentBytes;
    if (selectedFormat?.filesize_bytes) return selectedFormat.filesize_bytes;
    return probeResult?.total_bytes ?? 0;
  });

  let matchingDrive = $derived.by(() => {
    const clean = saveDir.trim();
    if (clean.length < 2) return null;
    const letter = clean[0].toUpperCase();
    return drives.find((d) => d.letter.toUpperCase() === letter) ?? null;
  });

  let driveUsedPercent = $derived.by(() => {
    if (!matchingDrive || matchingDrive.total_bytes <= 0) return 0;
    const used = Math.max(0, matchingDrive.total_bytes - matchingDrive.free_bytes);
    return Math.min(100, Math.round((used / matchingDrive.total_bytes) * 100));
  });

  let isSpaceInsufficient = $derived(
    Boolean(
      matchingDrive &&
        estimatedDownloadBytes > 0 &&
        estimatedDownloadBytes * 1.05 > matchingDrive.free_bytes
    )
  );

  let isFat32LimitExceeded = $derived(
    Boolean(
      matchingDrive &&
        matchingDrive.filesystem?.toUpperCase() === 'FAT32' &&
        estimatedDownloadBytes > FAT32_MAX_BYTES
    )
  );

  let isDriveLowSpace = $derived(
    Boolean(matchingDrive && matchingDrive.free_bytes < LOW_SPACE_BYTES)
  );

  let availableQueues = $derived.by(() => {
    if (queues.length > 0) return queues;
    return [
      {
        id: 'main',
        name: t.dlgMainQueueDefault,
        max_concurrent: 3,
        schedule_enabled: false,
        start_time: null,
        stop_time: null,
        post_action: null,
        days_mask: 127,
        retry_count: 3,
        move_failed_to_end: true,
      },
    ];
  });

  let postActionOptions = $derived<[PostActionId, string][]>([
    ['none', t.postActionNone],
    ['open_file', t.postActionOpenFile],
    ['open_folder', t.postActionOpenFolder],
    ['lock', t.postActionLock],
    ['sleep', t.postActionSleep],
    ['hibernate', t.postActionHibernate],
    ['shutdown', t.postActionShutdown],
  ]);

  function pickBestDefaultFormat(formats: ProbedVideoFormat[]): string | null {
    if (formats.length === 0) return null;
    if (defaultFormatPreset === 'audio_mp3') {
      return formats.find((f) => f.is_audio_only && f.container === 'mp3')?.id ?? formats[0].id;
    }
    if (defaultFormatPreset === 'audio_m4a') {
      return formats.find((f) => f.is_audio_only && f.container === 'm4a')?.id ?? formats[0].id;
    }
    if (defaultFormatPreset === 'audio_opus') {
      return formats.find((f) => f.is_audio_only && f.container === 'opus')?.id ?? formats[0].id;
    }
    if (defaultFormatPreset === 'mp4_1080p') {
      return (
        formats.find((f) => !f.is_audio_only && f.container === 'mp4' && f.height === 1080)?.id ??
        formats.find((f) => !f.is_audio_only && f.container === 'mp4')?.id ??
        formats[0].id
      );
    }
    if (defaultFormatPreset === 'mp4_720p') {
      return (
        formats.find((f) => !f.is_audio_only && f.container === 'mp4' && f.height === 720)?.id ??
        formats.find((f) => !f.is_audio_only && f.container === 'mp4')?.id ??
        formats[0].id
      );
    }
    if (defaultFormatPreset === 'mp4_480p') {
      return (
        formats.find((f) => !f.is_audio_only && f.container === 'mp4' && f.height === 480)?.id ??
        formats.find((f) => !f.is_audio_only && f.container === 'mp4')?.id ??
        formats[0].id
      );
    }
    if (defaultFormatPreset === 'webm_best') {
      return formats.find((f) => !f.is_audio_only && f.container === 'webm')?.id ?? formats[0].id;
    }
    return formats.find((f) => !f.is_audio_only)?.id ?? formats[0].id;
  }

  function applyExtensionToFilename(name: string, container: string): string {
    const clean = name.trim();
    if (!clean) return `video.${container}`;
    const dot = clean.lastIndexOf('.');
    if (dot > 0 && clean.length - dot <= 6) {
      return `${clean.slice(0, dot)}.${container}`;
    }
    return `${clean}.${container}`;
  }

  async function loadRememberedCategoryDir(catId: string) {
    if (!catId || saveDirManuallySet) return;
    try {
      const remembered = await invoke<string | null>('get_category_last_dir', {
        categoryId: catId,
      });
      if (remembered && remembered.trim()) {
        saveDir = remembered.trim();
        categoryDirHint = true;
      } else {
        categoryDirHint = false;
      }
    } catch {
      categoryDirHint = false;
    }
  }

  async function loadSiteConnectionHint(rawUrl: string) {
    try {
      const limit = await invoke<number | null>('get_site_connection_limit', { url: rawUrl });
      if (typeof limit === 'number' && limit >= 1 && limit <= 32) {
        connectionsOverride = limit;
      }
    } catch {
      // Optional v0.3 backend hint; ignore if unavailable.
    }
  }

  function handleCategoryChange(nextCategory: string) {
    categoryId = nextCategory;
    categoryTouched = true;
    saveDirManuallySet = false;
    void loadRememberedCategoryDir(nextCategory);
  }

  function selectFormatOption(fmt: ProbedVideoFormat) {
    selectedFormatId = fmt.id;
    if (fmt.is_audio_only) {
      if (!categoryTouched) {
        categoryId = 'music';
        void loadRememberedCategoryDir('music');
      }
      if (fmt.container === 'mp3') fallbackPreset = 'audio_mp3';
      else if (fmt.container === 'opus') fallbackPreset = 'audio_opus';
      else fallbackPreset = 'audio_m4a';
    } else {
      if (!categoryTouched) {
        categoryId = 'video';
        void loadRememberedCategoryDir('video');
      }
      if (fmt.container === 'webm') fallbackPreset = 'webm_best';
      else if (fmt.container === 'mkv') fallbackPreset = 'mkv_best';
      else if (fmt.height === 1080) fallbackPreset = 'mp4_1080p';
      else if (fmt.height === 480) fallbackPreset = 'mp4_480p';
      else if (fmt.height && fmt.height > 1080) fallbackPreset = 'mp4_best';
      else fallbackPreset = 'mp4_720p';
    }
    filenameInput = applyExtensionToFilename(filenameInput, fmt.container);
  }

  function toggleTorrentFile(index: number) {
    if (selectedTorrentIndices.includes(index)) {
      selectedTorrentIndices = selectedTorrentIndices.filter((i) => i !== index);
    } else {
      selectedTorrentIndices = [...selectedTorrentIndices, index];
    }
  }

  function selectAllTorrentFiles() {
    if (!torrentInfo) return;
    selectedTorrentIndices = torrentInfo.files.map((f) => f.index);
  }

  function selectNoTorrentFiles() {
    selectedTorrentIndices = [];
  }

  async function runProbe(rawUrl: string) {
    const trimmed = rawUrl.trim();
    const isHttp = trimmed.startsWith('http://') || trimmed.startsWith('https://');
    const isTorrent = isTorrentSource(trimmed);
    if (!isHttp && !isTorrent) return;

    lastProbedUrl = trimmed;
    probing = true;
    localError = null;
    torrentInfo = null;
    selectedTorrentIndices = [];

    try {
      if (isTorrent) {
        const info = await invoke<TorrentProbeInfo>('probe_torrent', { source: trimmed });
        torrentInfo = info;
        selectedTorrentIndices = info.files.map((f) => f.index);
        if (!filenameTouched && info.name) {
          filenameInput = info.name;
        }
        if (!categoryTouched) {
          categoryId = 'torrent';
          void loadRememberedCategoryDir('torrent');
        }
        return;
      }

      void loadSiteConnectionHint(trimmed);
      const res = await invoke<UrlProbeResult>('probe_download_url', {
        url: trimmed,
        downloadId: initialDownloadId,
      });
      probeResult = res;

      if (res.torrent_info) {
        torrentInfo = res.torrent_info;
        selectedTorrentIndices = res.torrent_info.files.map((f) => f.index);
      }

      if (!filenameTouched && res.suggested_filename) {
        filenameInput = res.suggested_filename;
      }
      if (!categoryTouched && res.category_id) {
        categoryId = res.category_id;
        void loadRememberedCategoryDir(res.category_id);
      }
      if (res.formats.length > 0) {
        const pickedId = pickBestDefaultFormat(res.formats);
        if (pickedId) {
          const pickedFmt = res.formats.find((f) => f.id === pickedId);
          if (pickedFmt) selectFormatOption(pickedFmt);
        }
      }
    } catch (err) {
      localError = String(err);
    } finally {
      probing = false;
    }
  }

  async function handleBrowseFolder() {
    localError = null;
    try {
      const picked = await invoke<string | null>('pick_download_folder', {
        initialDir: saveDir || defaultSaveDir,
      });
      if (picked) {
        saveDir = picked;
        saveDirManuallySet = true;
        categoryDirHint = false;
      }
    } catch (err) {
      localError = String(err);
    }
  }

  async function handleSubmit(startNow: boolean) {
    const trimmedUrl = urlInput.trim();
    if (!trimmedUrl) return;
    if (probeResult?.is_drm) {
      localError = t.dlgDrmWarning;
      return;
    }
    if (isFat32LimitExceeded) {
      localError = t.dlgFat32Warning;
      return;
    }
    if (torrentInfo && selectedTorrentIndices.length === 0) {
      localError = t.batchEmptyError;
      return;
    }

    submitting = true;
    localError = null;
    try {
      const fmt = selectedFormat;
      const item = await invoke<DownloadItem>('confirm_and_start_download', {
        req: {
          download_id: initialDownloadId,
          url: trimmedUrl,
          filename: filenameInput.trim() || null,
          save_dir: saveDir.trim() || null,
          category_id: categoryId || null,
          format_preset: fallbackPreset,
          format_selector: fmt ? fmt.yt_dlp_selector : null,
          video_stream_url: fmt?.is_fast_direct_eligible ? fmt.video_stream_url : null,
          audio_stream_url: fmt?.is_fast_direct_eligible ? fmt.audio_stream_url : null,
          stream_headers: fmt?.is_fast_direct_eligible ? fmt.stream_headers : {},
          start_now: startNow,
          queue_id: queueId || 'main',
          max_connections_override: isTorrentMode ? null : connectionsOverride,
          post_action: postAction === 'none' ? null : postAction,
          torrent_selected_files: torrentInfo ? selectedTorrentIndices : null,
          torrent_stop_seeding: isTorrentMode ? torrentStopSeeding : null,
        },
      });
      onConfirmed(item, startNow);
    } catch (err) {
      localError = String(err);
    } finally {
      submitting = false;
    }
  }

  onMount(() => {
    urlInput = initialUrl;
    saveDir = defaultSaveDir;
    fallbackPreset = defaultFormatPreset;
    queueId = defaultQueueId;
    connectionsOverride = Math.max(1, Math.min(32, defaultMaxConnections));
    torrentStopSeeding = defaultStopSeeding;
    filenameInput = initialFilename || initialTitle || '';
    if (initialUrl.trim()) {
      void runProbe(initialUrl);
    }
  });
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[1px]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="downloadDialogTitle"
>
  <div
    class="flex max-h-[92vh] w-full max-w-2xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <div class="flex items-center gap-2">
        <span
          class="flex h-6 w-6 items-center justify-center rounded-[5px] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]"
        >
          <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path d="M8 2.5v7.5m0 0L5.2 7.2M8 10l2.8-2.8M3 12.8h10" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </span>
        <h2 id="downloadDialogTitle" class="text-sm font-bold">
          {mode === 'capture' ? t.dlgCaptureTitle : t.dlgAddTitle}
        </h2>
      </div>
      <button
        type="button"
        title={t.closeIconLabel}
        aria-label={t.closeIconLabel}
        class="flex h-7 w-7 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
        onclick={() => onClose(mode === 'capture' ? initialDownloadId : null)}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
    </div>

    <div class="space-y-3 overflow-y-auto p-4 text-xs">
      {#if localError}
        <div
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] font-medium text-[var(--hmdm-danger)]"
        >
          {localError}
        </div>
      {/if}

      <div>
        <label class="mb-1 block font-bold" for="dlgUrlField">{t.dlgUrlLabel}</label>
        <div class="flex gap-2">
          <input
            id="dlgUrlField"
            type="text"
            dir="ltr"
            readonly={mode === 'capture'}
            bind:value={urlInput}
            placeholder={t.dlgUrlPlaceholder}
            onblur={() => {
              if (urlInput.trim() && urlInput.trim() !== lastProbedUrl) {
                void runProbe(urlInput);
              }
            }}
            class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          />
          <button
            type="button"
            disabled={probing || !urlInput.trim()}
            class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
            onclick={() => void runProbe(urlInput)}
          >
            {t.dlgProbeBtn}
          </button>
          {#if canPreviewZip}
            <button
              type="button"
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] px-3 py-1.5 font-semibold text-[var(--hmdm-accent)] transition hover:bg-[var(--hmdm-accent)] hover:text-[var(--hmdm-accent-text)]"
              onclick={() => (showZipPreview = true)}
            >
              {t.dlgPreviewZipBtn}
            </button>
          {/if}
        </div>
      </div>

      {#if probing}
        <div
          class="flex items-center gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-accent-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-accent)]"
        >
          <span class="inline-block h-3 w-3 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
          <span>{isTorrentSource(urlInput) ? t.dlgProbingTorrent : t.dlgProbingMsg}</span>
        </div>
      {/if}

      {#if probeResult?.is_drm}
        <div
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] font-semibold text-[var(--hmdm-danger)]"
        >
          {t.dlgDrmWarning}
        </div>
      {/if}

      {#if probeResult && probeResult.route === 'rust_http'}
        <div
          class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-2 text-[11px]"
        >
          <span>
            <span class="font-bold">{t.colSize}:</span>
            <bdi dir="ltr">{formatBytes(probeResult.total_bytes)}</bdi>
          </span>
          <span
            class="inline-flex items-center gap-1 rounded-[4px] border px-2 py-0.5 font-semibold {probeResult.supports_range
              ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
              : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text-muted)]'}"
          >
            {#if probeResult.supports_range}
              <span>✓</span>
            {/if}
            <span>{probeResult.supports_range ? t.dlgResumableYes : t.dlgResumableNo}</span>
          </span>
        </div>
      {/if}

      <!-- BitTorrent File Picker OR Video Quality Picker -->
      {#if torrentInfo}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2.5">
          <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <span class="font-bold text-[var(--hmdm-purple)]">{t.dlgTorrentFilesLabel}</span>
              <span class="text-[11px] text-[var(--hmdm-text-muted)]">
                (<bdi dir="ltr">{selectedTorrentIndices.length}/{torrentInfo.files.length}</bdi> {t.dlgTorrentSelectedCount} · <bdi dir="ltr">{formatBytes(selectedTorrentBytes)}</bdi>)
              </span>
            </div>
            <div class="flex items-center gap-1.5 text-[11px]">
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={selectAllTorrentFiles}
              >
                {t.dlgSelectAll}
              </button>
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={selectNoTorrentFiles}
              >
                {t.dlgSelectNone}
              </button>
            </div>
          </div>

          <div class="max-h-40 space-y-1 overflow-y-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] p-1.5">
            {#each torrentInfo.files as file (file.index)}
              {@const checked = selectedTorrentIndices.includes(file.index)}
              <label
                class="flex cursor-pointer items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] px-2 py-1 text-[11px] transition hover:bg-[var(--hmdm-surface-hover)]"
              >
                <span class="flex min-w-0 items-center gap-2">
                  <input
                    type="checkbox"
                    class="accent-[var(--hmdm-accent)]"
                    {checked}
                    onchange={() => toggleTorrentFile(file.index)}
                  />
                  <span class="truncate" title={file.path}><bdi dir="ltr">{file.path}</bdi></span>
                </span>
                <span class="shrink-0 text-[10px] font-semibold text-[var(--hmdm-text-muted)]">
                  <bdi dir="ltr">{formatBytes(file.length)}</bdi>
                </span>
              </label>
            {/each}
          </div>

          <label class="mt-2.5 flex cursor-pointer items-start gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-2">
            <input
              type="checkbox"
              class="mt-0.5 accent-[var(--hmdm-seg-done)]"
              bind:checked={torrentStopSeeding}
            />
            <div>
              <div class="text-[11px] font-bold text-[var(--hmdm-seg-done)]">{t.dlgTorrentStopSeeding}</div>
              <div class="text-[10px] text-[var(--hmdm-text-muted)]">{t.dlgTorrentStopSeedingDesc}</div>
            </div>
          </label>
        </div>
      {:else if isTorrentMode && !probing}
        <label class="flex cursor-pointer items-start gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-3 py-2">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-seg-done)]"
            bind:checked={torrentStopSeeding}
          />
          <div>
            <div class="text-[11px] font-bold text-[var(--hmdm-seg-done)]">{t.dlgTorrentStopSeeding}</div>
            <div class="text-[10px] text-[var(--hmdm-text-muted)]">{t.dlgTorrentStopSeedingDesc}</div>
          </div>
        </label>
      {:else if probeResult && probeResult.formats.length > 0}
        <div>
          <div class="mb-1.5 flex items-center justify-between gap-2">
            <span class="font-bold">{t.dlgQualitiesLabel}</span>
            <div class="flex items-center gap-2">
              {#if probeResult.supports_range}
                <span
                  class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-seg-done)]"
                >
                  ✓ {t.dlgResumableYes}
                </span>
              {/if}
              {#if probeResult.duration_secs}
                <span class="text-[11px] text-[var(--hmdm-text-muted)]">
                  <bdi dir="ltr">{formatDuration(probeResult.duration_secs)}</bdi>
                </span>
              {/if}
            </div>
          </div>
          <div class="max-h-44 space-y-1.5 overflow-y-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2">
            {#each probeResult.formats as fmt (fmt.id)}
              <button
                type="button"
                class="flex w-full items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border px-2.5 py-2 text-start transition {selectedFormatId === fmt.id
                  ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)]'
                  : 'border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => selectFormatOption(fmt)}
              >
                <div class="flex min-w-0 items-center gap-2">
                  <span
                    class="h-3 w-3 shrink-0 rounded-full border-2 {selectedFormatId === fmt.id
                      ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent)]'
                      : 'border-[var(--hmdm-border)]'}"
                  ></span>
                  <div class="min-w-0">
                    <div class="flex flex-wrap items-center gap-1.5 font-semibold">
                      <bdi dir="ltr">{fmt.label}</bdi>
                      {#if fmt.is_fast_direct_eligible}
                        <span
                          class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--hmdm-seg-done)]"
                        >
                          ⚡ {t.dlgFastBadge}
                        </span>
                      {/if}
                    </div>
                  </div>
                </div>
                <span class="shrink-0 text-[11px] font-semibold text-[var(--hmdm-text-muted)]">
                  <bdi dir="ltr">{formatBytes(fmt.filesize_bytes)}</bdi>
                </span>
              </button>
            {/each}
          </div>
        </div>
      {:else if !probing && (!probeResult || probeResult.route !== 'rust_http')}
        <div>
          <label class="mb-1 block font-bold" for="dlgFallbackFormat">{t.dlgPresetFallbackLabel}</label>
          <select
            id="dlgFallbackFormat"
            bind:value={fallbackPreset}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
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
      {/if}

      <!-- Filename & Category -->
      <div class="grid gap-3 sm:grid-cols-3">
        <div class="sm:col-span-2">
          <label class="mb-1 block font-bold" for="dlgFileName">{t.dlgFileNameLabel}</label>
          <input
            id="dlgFileName"
            type="text"
            dir="auto"
            bind:value={filenameInput}
            oninput={() => (filenameTouched = true)}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          />
        </div>
        <div>
          <label class="mb-1 block font-bold" for="dlgCategory">{t.dlgCategoryLabel}</label>
          <select
            id="dlgCategory"
            value={categoryId}
            onchange={(e) => handleCategoryChange((e.currentTarget as HTMLSelectElement).value)}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          >
            <option value="video">{t.catVideo}</option>
            <option value="images">{t.catImages}</option>
            <option value="music">{t.catMusic}</option>
            <option value="compressed">{t.catCompressed}</option>
            <option value="documents">{t.catDocuments}</option>
            <option value="programs">{t.catPrograms}</option>
            <option value="torrent">{t.catTorrent}</option>
          </select>
        </div>
      </div>

      <!-- Save Directory + Target Drive Free Space Bar -->
      <div>
        <div class="mb-1 flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <label class="font-bold" for="dlgSaveDir">{t.dlgSaveToLabel}</label>
            {#if categoryDirHint}
              <span class="rounded bg-[var(--hmdm-accent-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-accent)]">
                {t.dlgCategoryDirRemembered}
              </span>
            {/if}
          </div>
          {#if matchingDrive}
            <span class="text-[11px] font-medium text-[var(--hmdm-text-muted)]">
              <bdi dir="ltr">{matchingDrive.letter}: {formatBytes(matchingDrive.free_bytes)} / {formatBytes(matchingDrive.total_bytes)}</bdi> {t.dlgFreeSpace}
            </span>
          {/if}
        </div>
        <div class="flex gap-2">
          <input
            id="dlgSaveDir"
            type="text"
            dir="ltr"
            bind:value={saveDir}
            oninput={() => {
              saveDirManuallySet = true;
              categoryDirHint = false;
            }}
            class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          />
          <button
            type="button"
            class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
            onclick={() => void handleBrowseFolder()}
          >
            {t.dlgBrowseBtn}
          </button>
        </div>

        {#if matchingDrive}
          <div class="mt-1.5">
            <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--hmdm-seg-track)]">
              <div
                class="h-full rounded-full transition-[width] duration-200"
                style:width={`${driveUsedPercent}%`}
                style:background-color={isSpaceInsufficient || isFat32LimitExceeded
                  ? 'var(--hmdm-danger)'
                  : isDriveLowSpace || driveUsedPercent >= 88
                    ? 'var(--hmdm-warning)'
                    : 'var(--hmdm-seg-done)'}
              ></div>
            </div>
          </div>
        {/if}

        {#if isSpaceInsufficient}
          <p class="mt-1.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-2.5 py-1 text-[11px] font-semibold text-[var(--hmdm-danger)]">
            ⚠ {t.dlgSpaceInsufficient}
          </p>
        {/if}

        {#if isFat32LimitExceeded}
          <p class="mt-1.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-2.5 py-1 text-[11px] font-semibold text-[var(--hmdm-danger)]">
            ⚠ {t.dlgFat32Warning}
          </p>
        {/if}
      </div>

      <!-- Queue, Connections Slider, and Post-Completion Action -->
      <div class="grid gap-3 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3 sm:grid-cols-3">
        <div>
          <label class="mb-1 block text-[11px] font-bold" for="dlgQueueSelect">{t.dlgQueueLabel}</label>
          <select
            id="dlgQueueSelect"
            bind:value={queueId}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          >
            {#each availableQueues as q (q.id)}
              <option value={q.id}>{q.name}</option>
            {/each}
          </select>
        </div>

        <div>
          <div class="mb-1 flex items-center justify-between text-[11px]">
            <label class="font-bold" for="dlgConnRange">{t.dlgConnectionsLabel}</label>
            <span class="rounded bg-[var(--hmdm-accent-soft)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--hmdm-accent)]">
              <bdi dir="ltr">{connectionsOverride}</bdi>
            </span>
          </div>
          <input
            id="dlgConnRange"
            type="range"
            min="1"
            max="32"
            step="1"
            disabled={isTorrentMode}
            bind:value={connectionsOverride}
            class="mt-1.5 w-full accent-[var(--hmdm-accent)] disabled:opacity-45"
          />
        </div>

        <div>
          <label class="mb-1 block text-[11px] font-bold" for="dlgPostAction">{t.dlgPostActionLabel}</label>
          <select
            id="dlgPostAction"
            bind:value={postAction}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          >
            {#each postActionOptions as [id, label]}
              <option value={id}>{label}</option>
            {/each}
          </select>
        </div>
      </div>
    </div>

    <div class="flex items-center justify-end gap-2 border-t border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 py-3 text-xs">
      <button
        type="button"
        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
        onclick={() => onClose(mode === 'capture' ? initialDownloadId : null)}
      >
        {t.cancelBtn}
      </button>
      <button
        type="button"
        disabled={submitting || !urlInput.trim() || Boolean(probeResult?.is_drm) || isFat32LimitExceeded}
        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
        onclick={() => void handleSubmit(false)}
      >
        {t.dlgLaterBtn}
      </button>
      <button
        type="button"
        disabled={submitting || !urlInput.trim() || Boolean(probeResult?.is_drm) || isFat32LimitExceeded}
        class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
        onclick={() => void handleSubmit(true)}
      >
        {t.dlgStartNowBtn}
      </button>
    </div>
  </div>
</div>

{#if showZipPreview}
  <ZipPreviewModal
    url={urlInput.trim()}
    initialSaveDir={saveDir.trim() || defaultSaveDir}
    {t}
    onClose={() => (showZipPreview = false)}
  />
{/if}
