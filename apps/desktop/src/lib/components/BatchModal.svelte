<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { UiDictionary } from '../i18n';
  import type {
    DetectedBatchSequence,
    QueueRecord,
    SmartProbeResult,
  } from '../types';

  type BatchTab = 'pattern' | 'paste';

  interface Props {
    defaultSaveDir: string;
    queues?: QueueRecord[];
    t: UiDictionary;
    onClose: () => void;
    onEnqueued?: (count: number) => void;
  }

  let { defaultSaveDir, queues = [], t, onClose, onEnqueued }: Props = $props();

  let activeTab = $state<BatchTab>('pattern');
  let firstUrl = $state('');
  let detected = $state<DetectedBatchSequence | null>(null);
  let endNumber = $state<number>(10);
  let patternUrl = $state('');
  let probing = $state(false);
  let probeInfo = $state<SmartProbeResult | null>(null);

  let pasteText = $state('');
  let saveDir = $state('');
  let queueId = $state('main');

  let submitting = $state(false);
  let errorMsg = $state<string | null>(null);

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

  function isValidUrl(raw: string): boolean {
    const s = raw.trim().toLowerCase();
    return s.startsWith('http://') || s.startsWith('https://') || s.startsWith('magnet:?');
  }

  // Client-side expansion mirroring Rust batch syntax: [001-100], [01-20:2], [a-z], or *
  function expandPatternUrls(pattern: string): string[] {
    const trimmed = pattern.trim();
    if (!trimmed || (!trimmed.startsWith('http://') && !trimmed.startsWith('https://'))) {
      return [];
    }

    // Numeric range: [001-100] or [001-100:2]
    const numMatch = trimmed.match(/\[(\d+)-(\d+)(?::(\d+))?\]/);
    if (numMatch && numMatch.index !== undefined) {
      const startStr = numMatch[1];
      const endStr = numMatch[2];
      const step = Math.max(1, parseInt(numMatch[3] ?? '1', 10) || 1);
      const start = parseInt(startStr, 10);
      const end = parseInt(endStr, 10);
      const pad = startStr.startsWith('0') && startStr.length > 1 ? startStr.length : 0;
      const prefix = trimmed.slice(0, numMatch.index);
      const suffix = trimmed.slice(numMatch.index + numMatch[0].length);
      const out: string[] = [];
      const MAX_ITEMS = 2000;
      if (start <= end) {
        for (let n = start; n <= end && out.length < MAX_ITEMS; n += step) {
          const token = pad > 0 ? String(n).padStart(pad, '0') : String(n);
          out.push(`${prefix}${token}${suffix}`);
        }
      } else {
        for (let n = start; n >= end && out.length < MAX_ITEMS; n -= step) {
          const token = pad > 0 ? String(n).padStart(pad, '0') : String(n);
          out.push(`${prefix}${token}${suffix}`);
        }
      }
      return out;
    }

    // Alpha range: [a-z] or [A-Z]
    const alphaMatch = trimmed.match(/\[([a-zA-Z])-([a-zA-Z])\]/);
    if (alphaMatch && alphaMatch.index !== undefined) {
      const startCode = alphaMatch[1].charCodeAt(0);
      const endCode = alphaMatch[2].charCodeAt(0);
      const prefix = trimmed.slice(0, alphaMatch.index);
      const suffix = trimmed.slice(alphaMatch.index + alphaMatch[0].length);
      const out: string[] = [];
      const dir = startCode <= endCode ? 1 : -1;
      for (let c = startCode; dir > 0 ? c <= endCode : c >= endCode; c += dir) {
        out.push(`${prefix}${String.fromCharCode(c)}${suffix}`);
      }
      return out;
    }

    // Single wildcard '*' defaults to 1..endNumber preview
    if (trimmed.includes('*')) {
      const count = Math.max(1, Math.min(2000, endNumber || 10));
      const pad = detected?.pad_width ?? 0;
      const out: string[] = [];
      for (let n = 1; n <= count; n++) {
        const token = pad > 1 ? String(n).padStart(pad, '0') : String(n);
        out.push(trimmed.replace('*', token));
      }
      return out;
    }

    return [trimmed];
  }

  let patternUrls = $derived(expandPatternUrls(patternUrl));

  let pastedUrls = $derived.by(() => {
    const seen = new Set<string>();
    const out: string[] = [];
    for (const line of pasteText.split(/\r?\n/)) {
      const clean = line.trim();
      if (!clean || !isValidUrl(clean) || seen.has(clean)) continue;
      seen.add(clean);
      out.push(clean);
    }
    return out;
  });

  let activeUrls = $derived(activeTab === 'pattern' ? patternUrls : pastedUrls);

  let previewSlice = $derived.by(() => {
    if (patternUrls.length <= 7) {
      return { head: patternUrls, tail: [] as string[], omitted: 0 };
    }
    return {
      head: patternUrls.slice(0, 5),
      tail: patternUrls.slice(-2),
      omitted: patternUrls.length - 7,
    };
  });

  function fallbackDetectSequence(raw: string): DetectedBatchSequence | null {
    const trimmed = raw.trim();
    if (!trimmed.startsWith('http://') && !trimmed.startsWith('https://')) return null;
    // Match last numeric segment in path before query/extension
    const match = trimmed.match(/^(.*?)(\d+)([^\d/?#]*?(?:\?.*)?)$/);
    if (!match) return null;
    const prefix = match[1];
    const digits = match[2];
    const suffix = match[3];
    const start = parseInt(digits, 10);
    if (!Number.isFinite(start)) return null;
    const pad_width = digits.startsWith('0') && digits.length > 1 ? digits.length : 1;
    const endToken = String(start + 9).padStart(pad_width, '0');
    return {
      prefix,
      suffix,
      start,
      pad_width,
      sample_pattern: `${prefix}[${digits}-${endToken}]${suffix}`,
    };
  }

  async function detectFirstUrlSequence(raw: string) {
    const trimmed = raw.trim();
    probeInfo = null;
    if (!trimmed.startsWith('http://') && !trimmed.startsWith('https://')) {
      detected = null;
      return;
    }
    try {
      const res = await invoke<DetectedBatchSequence | null>('detect_batch_sequence', {
        url: trimmed,
      });
      detected = res ?? fallbackDetectSequence(trimmed);
    } catch {
      detected = fallbackDetectSequence(trimmed);
    }

    if (detected) {
      endNumber = Math.max(detected.start + 9, endNumber);
      applyDetectedSequence();
    }
  }

  function applyDetectedSequence() {
    if (!detected) return;
    const startToken =
      detected.pad_width > 1
        ? String(detected.start).padStart(detected.pad_width, '0')
        : String(detected.start);
    const safeEnd = Math.max(detected.start, Number.isFinite(endNumber) ? endNumber : detected.start + 9);
    const endToken =
      detected.pad_width > 1 ? String(safeEnd).padStart(detected.pad_width, '0') : String(safeEnd);
    patternUrl = `${detected.prefix}[${startToken}-${endToken}]${detected.suffix}`;
  }

  async function handleSmartProbe() {
    const pat = patternUrl.trim() || firstUrl.trim();
    if (!pat) return;
    probing = true;
    errorMsg = null;
    probeInfo = null;
    try {
      const res = await invoke<SmartProbeResult>('smart_probe_batch', { pattern: pat });
      probeInfo = res;
      if (res.matched_pattern) {
        patternUrl = res.matched_pattern;
      }
    } catch (err) {
      errorMsg = String(err);
    } finally {
      probing = false;
    }
  }

  async function handleBrowseFolder() {
    try {
      const picked = await invoke<string | null>('pick_download_folder', {
        initialDir: saveDir || defaultSaveDir,
      });
      if (picked) saveDir = picked;
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleEnqueueAll() {
    if (activeUrls.length === 0) {
      errorMsg = t.batchEmptyError;
      return;
    }
    submitting = true;
    errorMsg = null;
    try {
      await invoke('enqueue_batch_downloads', {
        urls: activeUrls,
        saveDir: saveDir.trim() || defaultSaveDir,
        queueId: queueId || 'main',
      });
      onEnqueued?.(activeUrls.length);
      onClose();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      submitting = false;
    }
  }

  onMount(() => {
    saveDir = defaultSaveDir;
  });
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[1px]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="batchModalTitle"
>
  <div
    class="flex max-h-[90vh] w-full max-w-2xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <h2 id="batchModalTitle" class="text-sm font-bold">{t.batchTitle}</h2>
      <button
        type="button"
        title={t.closeIconLabel}
        aria-label={t.closeIconLabel}
        class="flex h-7 w-7 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
        onclick={onClose}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
    </div>

    <!-- 2 Tabs -->
    <div class="flex gap-1 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 pt-2 text-xs">
      {#each [
        ['pattern', t.batchTabPattern],
        ['paste', t.batchTabPaste],
      ] as [id, label]}
        <button
          type="button"
          class="-mb-px rounded-t-[var(--hmdm-radius-sm)] border px-3 py-1.5 font-semibold transition {activeTab === id
            ? 'border-[var(--hmdm-border)] border-b-[var(--hmdm-surface)] bg-[var(--hmdm-surface)] text-[var(--hmdm-accent)]'
            : 'border-transparent text-[var(--hmdm-text-muted)] hover:text-[var(--hmdm-text)]'}"
          onclick={() => (activeTab = id as BatchTab)}
        >
          {label}
        </button>
      {/each}
    </div>

    <!-- Body -->
    <div class="space-y-3 overflow-y-auto p-4 text-xs">
      {#if errorMsg}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-danger)]">
          {errorMsg}
        </div>
      {/if}

      {#if activeTab === 'pattern'}
        <!-- Auto-detect from First URL -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <label class="mb-1 block font-bold" for="batchFirstUrl">{t.batchFirstUrlLabel}</label>
          <input
            id="batchFirstUrl"
            type="url"
            dir="ltr"
            bind:value={firstUrl}
            placeholder={t.batchFirstUrlPlaceholder}
            oninput={() => void detectFirstUrlSequence(firstUrl)}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          />

          {#if detected}
            <div class="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] px-2.5 py-2 text-[11px]">
              <div class="min-w-0 flex-1">
                <div class="font-bold text-[var(--hmdm-accent)]">{t.batchDetectedBanner}</div>
                <div class="mt-0.5 truncate font-mono text-[10px]" dir="ltr">
                  <span class="text-[var(--hmdm-text-muted)]">{detected.prefix}</span><span class="rounded bg-[var(--hmdm-accent)] px-1 font-bold text-white">{String(detected.start).padStart(detected.pad_width, '0')}</span><span class="text-[var(--hmdm-text-muted)]">{detected.suffix}</span>
                </div>
              </div>
              <div class="flex shrink-0 items-center gap-1.5">
                <label class="font-semibold text-[var(--hmdm-text)]" for="batchEndNum">{t.batchEndNumberLabel}:</label>
                <input
                  id="batchEndNum"
                  type="number"
                  min={detected.start}
                  max={detected.start + 1999}
                  dir="ltr"
                  bind:value={endNumber}
                  oninput={applyDetectedSequence}
                  class="w-20 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1 text-xs text-[var(--hmdm-text)]"
                />
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-2.5 py-1 text-[11px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
                  onclick={applyDetectedSequence}
                >
                  {t.batchApplySequenceBtn}
                </button>
              </div>
            </div>
          {/if}
        </div>

        <!-- Pattern Input + Smart Probe -->
        <div>
          <label class="mb-1 block font-bold" for="batchPatternInput">{t.batchPatternLabel}</label>
          <div class="flex gap-2">
            <input
              id="batchPatternInput"
              type="text"
              dir="ltr"
              bind:value={patternUrl}
              placeholder={t.batchPatternPlaceholder}
              class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 font-mono text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
            />
            <button
              type="button"
              disabled={probing || (!patternUrl.trim() && !firstUrl.trim())}
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-cyan)]/50 bg-[var(--hmdm-cyan-soft)] px-3 py-1.5 font-semibold text-[var(--hmdm-cyan)] transition hover:opacity-90 disabled:opacity-45"
              onclick={() => void handleSmartProbe()}
            >
              {probing ? t.batchSmartProbing : `⚡ ${t.batchSmartProbeBtn}`}
            </button>
          </div>
          <p class="mt-1 text-[11px] text-[var(--hmdm-text-muted)]">{t.batchPatternHelp}</p>

          {#if probeInfo}
            <div class="mt-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1.5 text-[11px] text-[var(--hmdm-seg-done)]">
              ✓ {t.batchSmartProbeFound} <bdi dir="ltr">{probeInfo.status_code}</bdi> · <bdi dir="ltr">{probeInfo.sample_url}</bdi>
            </div>
          {/if}
        </div>

        <!-- Live Preview (First 5 & Last 2) -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2.5">
          <div class="mb-1.5 flex items-center justify-between text-[11px]">
            <span class="font-bold">{t.batchPreviewHeading}</span>
            <span class="rounded bg-[var(--hmdm-accent-soft)] px-2 py-0.5 font-bold text-[var(--hmdm-accent)]">
              <bdi dir="ltr">{patternUrls.length}</bdi> {t.batchTotalUrls}
            </span>
          </div>
          {#if patternUrls.length === 0}
            <p class="py-2 text-center text-[11px] text-[var(--hmdm-text-muted)]">—</p>
          {:else}
            <ul class="space-y-1 font-mono text-[11px]" dir="ltr">
              {#each previewSlice.head as u}
                <li class="truncate rounded bg-[var(--hmdm-surface)] px-2 py-1 text-[var(--hmdm-text)]">{u}</li>
              {/each}
              {#if previewSlice.omitted > 0}
                <li class="px-2 py-0.5 text-center text-[10px] font-sans text-[var(--hmdm-text-muted)]">
                  ··· +{previewSlice.omitted} ···
                </li>
              {/if}
              {#each previewSlice.tail as u}
                <li class="truncate rounded bg-[var(--hmdm-surface)] px-2 py-1 text-[var(--hmdm-text)]">{u}</li>
              {/each}
            </ul>
          {/if}
        </div>

      {:else}
        <!-- Paste URLs List Tab -->
        <div>
          <div class="mb-1 flex items-center justify-between">
            <label class="font-bold" for="batchPasteArea">{t.batchPasteLabel}</label>
            <span class="rounded bg-[var(--hmdm-accent-soft)] px-2 py-0.5 text-[11px] font-bold text-[var(--hmdm-accent)]">
              <bdi dir="ltr">{pastedUrls.length}</bdi> {t.batchUniqueUrls}
            </span>
          </div>
          <textarea
            id="batchPasteArea"
            rows="9"
            dir="ltr"
            bind:value={pasteText}
            placeholder={t.batchPastePlaceholder}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2.5 font-mono text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          ></textarea>
        </div>
      {/if}

      <!-- Save Folder & Queue Picker -->
      <div class="grid gap-3 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3 sm:grid-cols-3">
        <div class="sm:col-span-2">
          <label class="mb-1 block text-[11px] font-bold" for="batchSaveDir">{t.dlgSaveToLabel}</label>
          <div class="flex gap-2">
            <input
              id="batchSaveDir"
              type="text"
              dir="ltr"
              bind:value={saveDir}
              class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            />
            <button
              type="button"
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs font-semibold hover:bg-[var(--hmdm-surface-hover)]"
              onclick={() => void handleBrowseFolder()}
            >
              {t.dlgBrowseBtn}
            </button>
          </div>
        </div>
        <div>
          <label class="mb-1 block text-[11px] font-bold" for="batchQueue">{t.dlgQueueLabel}</label>
          <select
            id="batchQueue"
            bind:value={queueId}
            class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-1.5 text-xs text-[var(--hmdm-text)]"
          >
            {#each availableQueues as q (q.id)}
              <option value={q.id}>{q.name}</option>
            {/each}
          </select>
        </div>
      </div>
    </div>

    <!-- Footer -->
    <div class="flex items-center justify-end gap-2 border-t border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 py-3 text-xs">
      <button
        type="button"
        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
        onclick={onClose}
      >
        {t.cancelBtn}
      </button>
      <button
        type="button"
        disabled={submitting || activeUrls.length === 0}
        class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
        onclick={() => void handleEnqueueAll()}
      >
        {submitting ? t.batchEnqueuing : `${t.batchEnqueueBtn} (${activeUrls.length})`}
      </button>
    </div>
  </div>
</div>
