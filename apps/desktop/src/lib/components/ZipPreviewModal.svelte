<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { UiDictionary } from '../i18n';
  import {
    formatBytes,
    type ZipPreviewEntry,
    type ZipPreviewResult,
    type ZipSelectiveExtractReport,
  } from '../types';

  interface Props {
    url: string;
    initialSaveDir: string;
    headers?: Record<string, string>;
    t: UiDictionary;
    onClose: () => void;
    onExtracted?: (report: ZipSelectiveExtractReport) => void;
  }

  let { url, initialSaveDir, headers, t, onClose, onExtracted }: Props = $props();

  let loading = $state(true);
  let errorMsg = $state<string | null>(null);
  let preview = $state<ZipPreviewResult | null>(null);

  let searchQuery = $state('');
  let selectedIndices = $state<number[]>([]);
  let saveDir = $state('');

  let extracting = $state(false);
  let extractReport = $state<ZipSelectiveExtractReport | null>(null);

  function isSelectable(entry: ZipPreviewEntry): boolean {
    return !entry.is_dir && !entry.is_encrypted;
  }

  let filteredEntries = $derived.by(() => {
    if (!preview) return [] as ZipPreviewEntry[];
    const q = searchQuery.trim().toLowerCase();
    if (!q) return preview.entries;
    return preview.entries.filter((e) => e.safe_relative_path.toLowerCase().includes(q));
  });

  let selectableEntries = $derived.by(() => {
    if (!preview) return [] as ZipPreviewEntry[];
    return preview.entries.filter(isSelectable);
  });

  let selectedSet = $derived(new Set(selectedIndices));

  let selectedSummary = $derived.by(() => {
    if (!preview) return { count: 0, uncompressedBytes: 0, compressedBytes: 0 };
    let count = 0;
    let uncompressedBytes = 0;
    let compressedBytes = 0;
    for (const entry of preview.entries) {
      if (selectedSet.has(entry.index) && isSelectable(entry)) {
        count++;
        uncompressedBytes += entry.uncompressed_size;
        compressedBytes += entry.compressed_size;
      }
    }
    return { count, uncompressedBytes, compressedBytes };
  });

  let previewRatioLabel = $derived.by(() => {
    if (!preview || preview.total_archive_bytes <= 0) return null;
    const pct = (preview.bytes_fetched_for_preview / preview.total_archive_bytes) * 100;
    if (pct < 0.01) return '<0.01%';
    if (pct < 1) return `${pct.toFixed(2)}%`;
    return `${pct.toFixed(1)}%`;
  });

  async function loadPreview() {
    const trimmed = url.trim();
    if (!trimmed) {
      loading = false;
      errorMsg = 'Missing ZIP archive URL.';
      return;
    }

    loading = true;
    errorMsg = null;
    extractReport = null;

    try {
      const res = await invoke<ZipPreviewResult>('preview_remote_zip', {
        url: trimmed,
        headers: headers && Object.keys(headers).length > 0 ? headers : null,
      });
      preview = res;
      selectedIndices = res.entries.filter(isSelectable).map((e) => e.index);
    } catch (err) {
      preview = null;
      selectedIndices = [];
      errorMsg = String(err);
    } finally {
      loading = false;
    }
  }

  function toggleEntry(entry: ZipPreviewEntry) {
    if (!isSelectable(entry)) return;
    if (selectedSet.has(entry.index)) {
      selectedIndices = selectedIndices.filter((i) => i !== entry.index);
    } else {
      selectedIndices = [...selectedIndices, entry.index];
    }
  }

  function selectAllVisible() {
    const visibleSelectable = filteredEntries.filter(isSelectable).map((e) => e.index);
    if (visibleSelectable.length === 0) return;
    const merged = new Set(selectedIndices);
    for (const idx of visibleSelectable) {
      merged.add(idx);
    }
    selectedIndices = Array.from(merged);
  }

  function selectNone() {
    selectedIndices = [];
  }

  async function handleBrowseFolder() {
    errorMsg = null;
    try {
      const picked = await invoke<string | null>('pick_download_folder', {
        initialDir: saveDir || initialSaveDir,
      });
      if (picked) {
        saveDir = picked;
      }
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleExtractSelected() {
    if (!preview) return;
    if (selectedSummary.count === 0) {
      errorMsg = t.zipSelectionEmptyError;
      return;
    }

    extracting = true;
    errorMsg = null;
    extractReport = null;

    try {
      const report = await invoke<ZipSelectiveExtractReport>('download_remote_zip_entries', {
        url: preview.url || url.trim(),
        entryIndices: selectedIndices,
        saveDir: saveDir.trim() || null,
        headers: headers && Object.keys(headers).length > 0 ? headers : null,
      });
      extractReport = report;
      onExtracted?.(report);
    } catch (err) {
      errorMsg = String(err);
    } finally {
      extracting = false;
    }
  }

  async function handleOpenExtractedFolder() {
    const firstPath = extractReport?.saved_paths[0];
    if (!firstPath) return;
    try {
      await invoke('open_path_in_explorer', { path: firstPath });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  onMount(() => {
    saveDir = initialSaveDir;
    void loadPreview();
  });
</script>

<div
  class="fixed inset-0 z-[60] flex items-center justify-center bg-black/60 p-4 backdrop-blur-[1px]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="zipPreviewModalTitle"
>
  <div
    class="flex max-h-[92vh] w-full max-w-3xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <div class="flex items-center gap-2">
        <span
          class="flex h-6 w-6 items-center justify-center rounded-[5px] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]"
        >
          <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path
              d="M3 2.5h10a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1Zm5 0v2m0 2v2m0 2v2"
              stroke="currentColor"
              stroke-width="1.4"
              stroke-linecap="round"
            />
          </svg>
        </span>
        <h2 id="zipPreviewModalTitle" class="text-sm font-bold">{t.zipPreviewTitle}</h2>
        <span
          class="rounded-[4px] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-seg-done)]"
        >
          {t.zipSavedBandwidthBadge}
        </span>
      </div>
      <button
        type="button"
        title={t.closeIconLabel}
        aria-label={t.closeIconLabel}
        disabled={extracting}
        class="flex h-7 w-7 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)] disabled:opacity-50"
        onclick={onClose}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
    </div>

    <!-- Body -->
    <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4 text-xs">
      <!-- Archive URL & Bandwidth Savings Bar -->
      <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2.5">
        <div class="mb-1 text-[10px] font-bold uppercase tracking-wide text-[var(--hmdm-text-muted)]">
          {t.zipArchiveUrlLabel}
        </div>
        <div class="truncate font-mono text-[11px] text-[var(--hmdm-text)]" title={preview?.url || url}>
          <bdi dir="ltr">{preview?.url || url}</bdi>
        </div>

        {#if preview}
          <div class="mt-2.5 grid gap-2 sm:grid-cols-3">
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-2.5 py-1.5">
              <div class="text-[10px] text-[var(--hmdm-text-muted)]">{t.zipTotalSizeLabel}</div>
              <div class="font-bold text-[var(--hmdm-text)]">
                <bdi dir="ltr">{formatBytes(preview.total_archive_bytes)}</bdi>
              </div>
            </div>
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1.5">
              <div class="text-[10px] text-[var(--hmdm-seg-done)]">{t.zipFetchedSizeLabel}</div>
              <div class="flex items-center gap-1.5 font-bold text-[var(--hmdm-seg-done)]">
                <bdi dir="ltr">{formatBytes(preview.bytes_fetched_for_preview)}</bdi>
                {#if previewRatioLabel}
                  <span class="rounded bg-[var(--hmdm-surface)] px-1 py-0.5 text-[10px] font-semibold">
                    <bdi dir="ltr">{previewRatioLabel}</bdi>
                  </span>
                {/if}
              </div>
            </div>
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-2.5 py-1.5">
              <div class="text-[10px] text-[var(--hmdm-text-muted)]">{t.zipTotalEntriesLabel}</div>
              <div class="font-bold text-[var(--hmdm-text)]">
                <bdi dir="ltr">{preview.entry_count}</bdi>
              </div>
            </div>
          </div>
        {/if}
      </div>

      {#if errorMsg}
        <div
          class="flex items-start justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] font-medium text-[var(--hmdm-danger)]"
        >
          <span class="break-words">{errorMsg}</span>
          {#if !preview && !loading}
            <button
              type="button"
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[11px] font-semibold text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
              onclick={() => void loadPreview()}
            >
              {t.zipRetryBtn}
            </button>
          {/if}
        </div>
      {/if}

      {#if loading}
        <div
          class="flex items-center justify-center gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-accent-soft)] px-4 py-8 text-xs font-medium text-[var(--hmdm-accent)]"
        >
          <span class="inline-block h-4 w-4 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
          <span>{t.zipLoadingMsg}</span>
        </div>
      {:else if preview}
        <!-- Filter & Selection Controls -->
        <div class="flex flex-wrap items-center justify-between gap-2">
          <input
            type="text"
            bind:value={searchQuery}
            placeholder={t.zipSearchPlaceholder}
            disabled={extracting}
            class="min-w-[180px] flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none disabled:opacity-50"
          />
          <div class="flex items-center gap-1.5 text-[11px]">
            <button
              type="button"
              disabled={extracting || selectableEntries.length === 0}
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1 font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
              onclick={selectAllVisible}
            >
              {t.zipSelectAllBtn}
            </button>
            <button
              type="button"
              disabled={extracting || selectedIndices.length === 0}
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1 font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
              onclick={selectNone}
            >
              {t.zipSelectNoneBtn}
            </button>
          </div>
        </div>

        <!-- Entry Table -->
        <div class="min-h-[180px] max-h-64 overflow-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)]">
          {#if preview.entries.length === 0}
            <div class="px-4 py-8 text-center text-[11px] text-[var(--hmdm-text-muted)]">
              {t.zipEmptyArchive}
            </div>
          {:else if filteredEntries.length === 0}
            <div class="px-4 py-8 text-center text-[11px] text-[var(--hmdm-text-muted)]">
              {t.zipEmptyFilter}
            </div>
          {:else}
            <table class="w-full border-collapse text-[11px]">
              <thead class="sticky top-0 z-10 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)]">
                <tr>
                  <th class="w-8 px-2 py-1.5 text-center"></th>
                  <th class="px-2 py-1.5 text-start font-bold">{t.zipColPath}</th>
                  <th class="w-24 px-2 py-1.5 text-end font-bold">{t.zipColUncompressed}</th>
                  <th class="w-24 px-2 py-1.5 text-end font-bold">{t.zipColCompressed}</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)]">
                {#each filteredEntries as entry (entry.index)}
                  {@const disabled = !isSelectable(entry) || extracting}
                  {@const checked = selectedSet.has(entry.index) && isSelectable(entry)}
                  <tr
                    class="transition {disabled
                      ? 'opacity-65'
                      : 'cursor-pointer hover:bg-[var(--hmdm-surface-hover)]'}"
                    onclick={() => {
                      if (!disabled) toggleEntry(entry);
                    }}
                  >
                    <td class="px-2 py-1.5 text-center">
                      <input
                        type="checkbox"
                        class="accent-[var(--hmdm-accent)]"
                        {checked}
                        {disabled}
                        onclick={(e) => e.stopPropagation()}
                        onchange={() => toggleEntry(entry)}
                      />
                    </td>
                    <td class="max-w-0 px-2 py-1.5">
                      <div class="flex items-center gap-1.5">
                        <span class="truncate font-medium text-[var(--hmdm-text)]" title={entry.safe_relative_path}>
                          <bdi dir="ltr">{entry.safe_relative_path}</bdi>
                        </span>
                        {#if entry.is_dir}
                          <span
                            class="shrink-0 rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-text-muted)]"
                          >
                            {t.zipBadgeDirectory}
                          </span>
                        {/if}
                        {#if entry.is_encrypted}
                          <span
                            class="shrink-0 rounded-[4px] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-danger)]"
                          >
                            {t.zipBadgeEncrypted}
                          </span>
                        {/if}
                      </div>
                    </td>
                    <td class="whitespace-nowrap px-2 py-1.5 text-end font-mono text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{entry.is_dir ? '—' : formatBytes(entry.uncompressed_size)}</bdi>
                    </td>
                    <td class="whitespace-nowrap px-2 py-1.5 text-end font-mono text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{entry.is_dir ? '—' : formatBytes(entry.compressed_size)}</bdi>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </div>

        <!-- Destination Folder Picker -->
        <div>
          <label class="mb-1 block font-bold" for="zipSaveDirInput">{t.zipSaveToLabel}</label>
          <div class="flex gap-2">
            <input
              id="zipSaveDirInput"
              type="text"
              dir="ltr"
              disabled={extracting}
              bind:value={saveDir}
              class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none disabled:opacity-50"
            />
            <button
              type="button"
              disabled={extracting}
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
              onclick={() => void handleBrowseFolder()}
            >
              {t.dlgBrowseBtn}
            </button>
          </div>
        </div>

        {#if extracting}
          <div
            class="flex items-center gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-accent-soft)] px-3 py-2 text-[11px] font-medium text-[var(--hmdm-accent)]"
          >
            <span class="inline-block h-3.5 w-3.5 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
            <span>{t.zipExtractingMsg}</span>
          </div>
        {/if}

        {#if extractReport}
          <div
            class="space-y-2 rounded-[var(--hmdm-radius-sm)] border px-3 py-2.5 text-[11px] {extractReport.failed_count > 0
              ? 'border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)]'
              : 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)]'}"
          >
            <div class="flex flex-wrap items-center justify-between gap-2">
              <span
                class="font-bold {extractReport.failed_count > 0 && extractReport.extracted_count === 0
                  ? 'text-[var(--hmdm-danger)]'
                  : 'text-[var(--hmdm-seg-done)]'}"
              >
                {t.zipExtractDonePrefix}
                <bdi dir="ltr">{extractReport.extracted_count}</bdi>
                {extractReport.extracted_count === 1 ? t.zipFileUnitSingular : t.zipFilesUnit}
                {#if extractReport.failed_count > 0}
                  · <bdi dir="ltr">{extractReport.failed_count}</bdi> {t.zipExtractFailedSuffix}
                {/if}
              </span>
              {#if extractReport.saved_paths.length > 0}
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]"
                  onclick={() => void handleOpenExtractedFolder()}
                >
                  {t.zipOpenFolderBtn}
                </button>
              {/if}
            </div>
            {#if extractReport.errors.length > 0}
              <ul class="max-h-24 list-disc space-y-0.5 overflow-y-auto ps-4 text-[10px] text-[var(--hmdm-danger)]">
                {#each extractReport.errors as errLine}
                  <li class="break-words">{errLine}</li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}
      {/if}
    </div>

    <!-- Footer -->
    <div class="flex items-center justify-end gap-2 border-t border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 py-3 text-xs">
      <button
        type="button"
        disabled={extracting}
        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
        onclick={onClose}
      >
        {t.zipCloseBtn}
      </button>
      <button
        type="button"
        disabled={loading || extracting || !preview || selectedSummary.count === 0}
        class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
        onclick={() => void handleExtractSelected()}
      >
        {t.zipDownloadSelectedBtn}
        (<bdi dir="ltr">{selectedSummary.count}</bdi>
        {selectedSummary.count === 1 ? t.zipFileUnitSingular : t.zipFilesUnit},
        <bdi dir="ltr">{selectedSummary.uncompressedBytes > 0 ? formatBytes(selectedSummary.uncompressedBytes) : '0 B'}</bdi>)
      </button>
    </div>
  </div>
</div>
