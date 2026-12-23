<script lang="ts">
  import SegmentProgressBar from '../SegmentProgressBar.svelte';
  import type { UiDictionary } from '../i18n';
  import { formatBytes, formatEta, formatSpeed, type DownloadItem } from '../types';

  interface Props {
    item: DownloadItem;
    t: UiDictionary;
    onClose: () => void;
    onOpenFolder: (id: number) => void;
  }

  let { item, t, onClose, onOpenFolder }: Props = $props();

  let pct = $derived(
    item.status === 'completed'
      ? 100
      : item.total_bytes && item.total_bytes > 0
        ? Math.min(100, (item.downloaded_bytes / item.total_bytes) * 100)
        : 0
  );

  // Build 64-cell visual byte map across the file from active/completed segments.
  let byteMapCells = $derived.by(() => {
    const CELLS = 64;
    const total = item.total_bytes ?? 0;
    if (!item.segments || item.segments.length === 0 || total <= 0) {
      const filledCount = Math.round((pct / 100) * CELLS);
      return Array.from({ length: CELLS }, (_, idx) =>
        idx < filledCount ? (item.status === 'completed' ? 'done' : 'active') : 'empty'
      );
    }

    const perCell = total / CELLS;
    const cells: ('done' | 'active' | 'empty')[] = [];
    for (let c = 0; c < CELLS; c++) {
      const cellStart = c * perCell;
      const cellEnd = cellStart + perCell;
      const seg = item.segments.find((s) => {
        const sStart = s.start_byte ?? 0;
        const sEnd = s.end_byte ?? total - 1;
        return cellStart >= sStart && cellStart <= sEnd;
      });
      if (!seg) {
        cells.push('empty');
        continue;
      }
      const writtenEnd = (seg.start_byte ?? 0) + (seg.downloaded_bytes ?? 0);
      if (writtenEnd >= cellEnd || seg.state === 'completed') {
        cells.push('done');
      } else if (writtenEnd > cellStart) {
        cells.push('active');
      } else {
        cells.push('empty');
      }
    }
    return cells;
  });

  function formatRange(start?: number, end?: number | null): string {
    const s = start ?? 0;
    if (end === null || end === undefined) return `${formatBytes(s)} – ∞`;
    return `${formatBytes(s)} – ${formatBytes(end + 1)}`;
  }

  function segmentStateLabel(state: string): string {
    switch (state) {
      case 'completed':
        return t.statusCompleted;
      case 'active':
        return t.statusDownloading;
      case 'failed':
        return t.statusFailed;
      default:
        return t.statusQueued;
    }
  }
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
  role="dialog"
  aria-modal="true"
  aria-labelledby="detailsModalTitle"
>
  <div
    class="flex max-h-[88vh] w-full max-w-2xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-xl"
  >
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <div class="min-w-0">
        <h2 id="detailsModalTitle" class="truncate text-sm font-bold">{t.detailsTitle}</h2>
        <p class="truncate text-[11px] text-[var(--hmdm-text-muted)]">
          <bdi dir="ltr">{item.filename}</bdi>
        </p>
      </div>
      <button
        type="button"
        title={t.closeIconLabel}
        aria-label={t.closeIconLabel}
        class="flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
        onclick={onClose}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
    </div>

    <div class="space-y-3 overflow-y-auto p-4 text-xs">
      <div class="grid gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
        <div class="flex items-center justify-between gap-2">
          <span class="font-bold text-[var(--hmdm-text-muted)]">{t.detailsUrl}:</span>
          <span class="max-w-[72%] truncate text-[11px]" title={item.url}>
            <bdi dir="ltr">{item.url}</bdi>
          </span>
        </div>
        <div class="flex items-center justify-between gap-2">
          <span class="font-bold text-[var(--hmdm-text-muted)]">{t.detailsSavePath}:</span>
          <div class="flex max-w-[72%] items-center gap-2">
            <span class="truncate text-[11px]" title={item.save_path}>
              <bdi dir="ltr">{item.save_path}</bdi>
            </span>
            <button
              type="button"
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
              onclick={() => onOpenFolder(item.id)}
            >
              {t.openFolderBtn}
            </button>
          </div>
        </div>
      </div>

      <div class="grid grid-cols-3 gap-2">
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
          <div class="text-[10px] font-semibold text-[var(--hmdm-text-muted)]">{t.detailsDownloaded}</div>
          <div class="mt-0.5 font-bold">
            <bdi dir="ltr">{formatBytes(item.downloaded_bytes)} / {formatBytes(item.total_bytes)}</bdi>
            (<bdi dir="ltr">{pct.toFixed(1)}%</bdi>)
          </div>
        </div>
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
          <div class="text-[10px] font-semibold text-[var(--hmdm-text-muted)]">{t.detailsSpeed}</div>
          <div class="mt-0.5 font-bold"><bdi dir="ltr">{formatSpeed(item.speed_bytes_per_sec)}</bdi></div>
        </div>
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
          <div class="text-[10px] font-semibold text-[var(--hmdm-text-muted)]">{t.detailsEta}</div>
          <div class="mt-0.5 font-bold"><bdi dir="ltr">{formatEta(item.eta_seconds)}</bdi></div>
        </div>
      </div>

      <SegmentProgressBar
        segments={item.segments}
        percent={pct}
        status={item.status}
        phase={item.phase}
      />

      <div>
        <div class="mb-1.5 text-[11px] font-bold text-[var(--hmdm-text-muted)]">{t.detailsByteMap}</div>
        <div class="grid grid-cols-16 gap-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2">
          {#each byteMapCells as cell, idx (idx)}
            <span
              class="h-2.5 rounded-[2px]"
              style:background-color={cell === 'done'
                ? 'var(--hmdm-seg-done)'
                : cell === 'active'
                  ? 'var(--hmdm-seg-active)'
                  : 'var(--hmdm-seg-track)'}
            ></span>
          {/each}
        </div>
      </div>

      <div>
        <div class="mb-1.5 text-[11px] font-bold text-[var(--hmdm-text-muted)]">
          {t.detailsConnections} ({item.segments.length})
        </div>
        {#if item.segments.length === 0}
          <p class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3 text-center text-[11px] text-[var(--hmdm-text-muted)]">
            {t.detailsNoSegments}
          </p>
        {:else}
          <div class="max-h-48 overflow-y-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)]">
            <table class="w-full border-collapse text-[11px]">
              <thead>
                <tr class="border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] text-[var(--hmdm-text-muted)]">
                  <th class="px-2 py-1.5 text-start">{t.detailsConnColIdx}</th>
                  <th class="px-2 py-1.5 text-start">{t.detailsConnColRange}</th>
                  <th class="px-2 py-1.5 text-start">{t.detailsConnColDownloaded}</th>
                  <th class="px-2 py-1.5 text-start">{t.detailsConnColSpeed}</th>
                  <th class="px-2 py-1.5 text-start">{t.detailsConnColState}</th>
                </tr>
              </thead>
              <tbody>
                {#each item.segments as seg, i (seg.segment_index)}
                  <tr class="border-b border-[var(--hmdm-border-subtle)] last:border-b-0">
                    <td class="px-2 py-1 font-semibold"><bdi dir="ltr">#{seg.segment_index + 1}</bdi></td>
                    <td class="px-2 py-1 text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{formatRange(seg.start_byte, seg.end_byte)}</bdi>
                    </td>
                    <td class="px-2 py-1"><bdi dir="ltr">{formatBytes(seg.downloaded_bytes)}</bdi></td>
                    <td class="px-2 py-1 text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{formatSpeed(item.segment_speeds?.[i])}</bdi>
                    </td>
                    <td class="px-2 py-1 font-medium">{segmentStateLabel(seg.state)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>
