<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { FORMAT_GROUPS, type FormatPresetId } from '../formats';
  import type { Lang, UiDictionary } from '../i18n';
  import {
    formatBytes,
    formatDuration,
    type DownloadItem,
    type DriveSpaceInfo,
    type ProbedVideoFormat,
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
  }: Props = $props();

  let urlInput = $state('');
  let filenameInput = $state('');
  let filenameTouched = $state(false);
  let saveDir = $state('');
  let categoryId = $state<string>('video');
  let categoryTouched = $state(false);
  let fallbackPreset = $state<FormatPresetId>('mp4_720p');

  let probing = $state(false);
  let probeResult = $state<UrlProbeResult | null>(null);
  let selectedFormatId = $state<string | null>(null);
  let submitting = $state(false);
  let localError = $state<string | null>(null);
  let lastProbedUrl = '';

  let selectedFormat = $derived<ProbedVideoFormat | null>(
    probeResult?.formats.find((f) => f.id === selectedFormatId) ?? null
  );

  let matchingDrive = $derived.by(() => {
    const clean = saveDir.trim();
    if (clean.length < 2) return null;
    const letter = clean[0].toUpperCase();
    return drives.find((d) => d.letter === letter) ?? null;
  });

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

  function selectFormatOption(fmt: ProbedVideoFormat) {
    selectedFormatId = fmt.id;
    if (fmt.is_audio_only) {
      if (!categoryTouched) categoryId = 'music';
      if (fmt.container === 'mp3') fallbackPreset = 'audio_mp3';
      else if (fmt.container === 'opus') fallbackPreset = 'audio_opus';
      else fallbackPreset = 'audio_m4a';
    } else {
      if (!categoryTouched) categoryId = 'video';
      if (fmt.container === 'webm') fallbackPreset = 'webm_best';
      else if (fmt.container === 'mkv') fallbackPreset = 'mkv_best';
      else if (fmt.height === 1080) fallbackPreset = 'mp4_1080p';
      else if (fmt.height === 480) fallbackPreset = 'mp4_480p';
      else if (fmt.height && fmt.height > 1080) fallbackPreset = 'mp4_best';
      else fallbackPreset = 'mp4_720p';
    }
    filenameInput = applyExtensionToFilename(filenameInput, fmt.container);
  }

  async function runProbe(rawUrl: string) {
    const trimmed = rawUrl.trim();
    if (!trimmed.startsWith('http://') && !trimmed.startsWith('https://')) return;
    lastProbedUrl = trimmed;
    probing = true;
    localError = null;
    try {
      const res = await invoke<UrlProbeResult>('probe_download_url', {
        url: trimmed,
        downloadId: initialDownloadId,
      });
      probeResult = res;
      if (!filenameTouched && res.suggested_filename) {
        filenameInput = res.suggested_filename;
      }
      if (!categoryTouched && res.category_id) {
        categoryId = res.category_id;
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
    filenameInput = initialFilename || initialTitle || '';
    if (initialUrl.trim()) {
      void runProbe(initialUrl);
    }
  });
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
  role="dialog"
  aria-modal="true"
  aria-labelledby="downloadDialogTitle"
>
  <div
    class="flex max-h-[90vh] w-full max-w-xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-xl"
  >
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <h2 id="downloadDialogTitle" class="text-sm font-bold">
        {mode === 'capture' ? t.dlgCaptureTitle : t.dlgAddTitle}
      </h2>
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
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-danger)]"
        >
          {localError}
        </div>
      {/if}

      <div>
        <label class="mb-1 block font-bold" for="dlgUrlField">{t.dlgUrlLabel}</label>
        <div class="flex gap-2">
          <input
            id="dlgUrlField"
            type="url"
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
        </div>
      </div>

      {#if probing}
        <div
          class="flex items-center gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-accent-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-accent)]"
        >
          <span class="inline-block h-3 w-3 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
          <span>{t.dlgProbingMsg}</span>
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
            class="rounded-[4px] border px-2 py-0.5 font-semibold {probeResult.supports_range
              ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
              : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text-muted)]'}"
          >
            {probeResult.supports_range ? t.dlgResumableYes : t.dlgResumableNo}
          </span>
        </div>
      {/if}

      {#if probeResult && probeResult.formats.length > 0}
        <div>
          <div class="mb-1.5 flex items-center justify-between gap-2">
            <span class="font-bold">{t.dlgQualitiesLabel}</span>
            {#if probeResult.duration_secs}
              <span class="text-[11px] text-[var(--hmdm-text-muted)]">
                <bdi dir="ltr">{formatDuration(probeResult.duration_secs)}</bdi>
              </span>
            {/if}
          </div>
          <div class="max-h-48 space-y-1.5 overflow-y-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2">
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
            bind:value={categoryId}
            onchange={() => (categoryTouched = true)}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          >
            <option value="video">{t.catVideo}</option>
            <option value="music">{t.catMusic}</option>
            <option value="compressed">{t.catCompressed}</option>
            <option value="documents">{t.catDocuments}</option>
            <option value="programs">{t.catPrograms}</option>
          </select>
        </div>
      </div>

      <div>
        <div class="mb-1 flex items-center justify-between">
          <label class="font-bold" for="dlgSaveDir">{t.dlgSaveToLabel}</label>
          {#if matchingDrive}
            <span class="text-[11px] text-[var(--hmdm-text-muted)]">
              <bdi dir="ltr">{matchingDrive.letter}: {formatBytes(matchingDrive.free_bytes)}</bdi> {t.dlgFreeSpace}
            </span>
          {/if}
        </div>
        <div class="flex gap-2">
          <input
            id="dlgSaveDir"
            type="text"
            dir="ltr"
            bind:value={saveDir}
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
        disabled={submitting || !urlInput.trim() || Boolean(probeResult?.is_drm)}
        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
        onclick={() => void handleSubmit(false)}
      >
        {t.dlgLaterBtn}
      </button>
      <button
        type="button"
        disabled={submitting || !urlInput.trim() || Boolean(probeResult?.is_drm)}
        class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
        onclick={() => void handleSubmit(true)}
      >
        {t.dlgStartNowBtn}
      </button>
    </div>
  </div>
</div>
