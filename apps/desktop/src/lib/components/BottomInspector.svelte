<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import type { UiDictionary } from '../i18n';
  import {
    formatBytes,
    formatSpeed,
    type DownloadItem,
    type PostActionId,
  } from '../types';

  export type InspectorTab = 'connections' | 'speed' | 'info' | 'completion';

  interface Props {
    item: DownloadItem | null;
    speedHistory?: number[];
    collapsed?: boolean;
    t: UiDictionary;
    onToggleCollapse?: () => void;
    onOpenFolder?: (id: number) => void;
    onRefreshLink?: (item: DownloadItem) => void;
    onOpenMediaTools?: (item: DownloadItem) => void;
    onChangePostAction?: (id: number, action: PostActionId) => void;
  }

  let {
    item,
    speedHistory = [],
    collapsed = false,
    t,
    onToggleCollapse,
    onOpenFolder,
    onRefreshLink,
    onOpenMediaTools,
    onChangePostAction,
  }: Props = $props();

  let activeTab = $state<InspectorTab>('connections');
  let urlCopied = $state(false);

  const SVG_WIDTH = 640;
  const SPECTRAL_HEIGHT = 24;
  const GRAPH_WIDTH = 560;
  const GRAPH_HEIGHT = 110;
  const SPECTRAL_VARS = [
    'var(--hmdm-spec-0)',
    'var(--hmdm-spec-1)',
    'var(--hmdm-spec-2)',
    'var(--hmdm-spec-3)',
    'var(--hmdm-spec-4)',
    'var(--hmdm-spec-5)',
    'var(--hmdm-spec-6)',
    'var(--hmdm-spec-7)',
  ];

  function spectralColorFor(idx: number): string {
    return SPECTRAL_VARS[Math.abs(idx) % SPECTRAL_VARS.length];
  }

  let pct = $derived.by(() => {
    if (!item) return 0;
    if (item.status === 'completed') return 100;
    if (!item.total_bytes || item.total_bytes <= 0) return 0;
    return Math.min(100, (item.downloaded_bytes / item.total_bytes) * 100);
  });

  // Build continuous SVG spectral byte map rectangles across 0..SVG_WIDTH.
  let spectralRects = $derived.by(() => {
    if (!item) return [];
    const total = item.total_bytes ?? 0;

    if (!item.segments || item.segments.length === 0 || total <= 0) {
      const doneWidth = Math.max(0, Math.min(SVG_WIDTH, (pct / 100) * SVG_WIDTH));
      const state =
        item.status === 'completed'
          ? 'completed'
          : item.status === 'failed' || item.status === 'needs_refresh'
            ? 'failed'
            : item.status === 'downloading'
              ? 'active'
              : 'pending';
      return [
        { key: 'bg', x: 0, w: SVG_WIDTH, kind: 'pending' as const, color: 'var(--hmdm-seg-track)' },
        ...(doneWidth > 0
          ? [
              {
                key: 'fg',
                x: 0,
                w: doneWidth,
                kind: state as 'completed' | 'active' | 'pending' | 'failed',
                color:
                  state === 'completed'
                    ? 'var(--hmdm-seg-done)'
                    : state === 'failed'
                      ? 'var(--hmdm-danger)'
                      : 'var(--hmdm-accent)',
              },
            ]
          : []),
      ];
    }

    const rects: { key: string; x: number; w: number; kind: 'completed' | 'active' | 'pending' | 'failed'; color: string }[] = [];
    for (const seg of item.segments) {
      const sStart = Math.max(0, seg.start_byte ?? 0);
      const sEnd = Math.min(total, (seg.end_byte ?? total - 1) + 1);
      const span = Math.max(1, sEnd - sStart);
      const segX = (sStart / total) * SVG_WIDTH;
      const segW = Math.max(1.5, (span / total) * SVG_WIDTH);

      // Pending track for this segment
      rects.push({ key: `t-${seg.segment_index}`, x: segX, w: segW, kind: 'pending', color: 'var(--hmdm-seg-track)' });

      const dl = Math.min(span, Math.max(0, seg.downloaded_bytes ?? 0));
      const fillRatio =
        item.status === 'completed' || seg.state === 'completed' ? 1 : dl / span;
      const fillW = Math.max(0, segW * fillRatio);

      if (fillW > 0.3 || seg.state === 'failed') {
        const kind =
          item.status === 'completed' || seg.state === 'completed'
            ? 'completed'
            : seg.state === 'failed'
              ? 'failed'
              : 'active';
        const color =
          kind === 'failed'
            ? 'var(--hmdm-danger)'
            : item.status === 'completed'
              ? 'var(--hmdm-seg-done)'
              : spectralColorFor(seg.segment_index);
        rects.push({
          key: `f-${seg.segment_index}`,
          x: segX,
          w: seg.state === 'failed' ? Math.max(fillW, segW * 0.25) : fillW,
          kind,
          color,
        });
      }
    }
    return rects;
  });

  // 60-second speed graph geometry & statistics
  let speedStats = $derived.by(() => {
    const samples = speedHistory.slice(-60);
    if (samples.length === 0) {
      return { current: item?.speed_bytes_per_sec ?? 0, peak: 0, avg: 0, hasData: false };
    }
    let peak = 0;
    let sum = 0;
    for (const v of samples) {
      const safe = Number.isFinite(v) && v > 0 ? v : 0;
      if (safe > peak) peak = safe;
      sum += safe;
    }
    const current = item?.speed_bytes_per_sec ?? samples[samples.length - 1] ?? 0;
    return {
      current,
      peak: Math.max(peak, current),
      avg: sum / samples.length,
      hasData: peak > 0 || current > 0,
    };
  });

  let sparklinePaths = $derived.by(() => {
    const raw = speedHistory.slice(-60);
    if (raw.length === 0) return { line: '', area: '', maxScale: 1 };
    const padded = raw.length === 1 ? [raw[0], raw[0]] : raw;
    const maxVal = Math.max(1024, ...padded);
    const stepX = GRAPH_WIDTH / Math.max(1, padded.length - 1);
    const padTop = 8;
    const usableH = GRAPH_HEIGHT - padTop - 4;

    const coords = padded.map((v, idx) => {
      const safe = Math.max(0, Number.isFinite(v) ? v : 0);
      const x = idx * stepX;
      const y = GRAPH_HEIGHT - 4 - (safe / maxVal) * usableH;
      return { x, y };
    });

    const line = coords
      .map((pt, idx) => `${idx === 0 ? 'M' : 'L'}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
      .join(' ');
    const area = `${line} L${GRAPH_WIDTH},${GRAPH_HEIGHT} L0,${GRAPH_HEIGHT} Z`;
    return { line, area, maxScale: maxVal };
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

  function engineBadgeLabel(kind: DownloadItem['source_kind']): string {
    switch (kind) {
      case 'torrent':
        return 'BitTorrent (librqbit)';
      case 'hls':
        return 'HLS (N_m3u8DL-RE)';
      case 'dash':
        return 'DASH (N_m3u8DL-RE)';
      case 'platform':
        return 'Platform (yt-dlp)';
      default:
        return 'Direct HTTP (Rust)';
    }
  }

  function avBadgeInfo(status: DownloadItem['av_scan_status']): { label: string; cls: string; icon: string } {
    switch (status) {
      case 'clean':
        return {
          icon: '✓',
          label: t.inspectorAvClean,
          cls: 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]',
        };
      case 'pending':
        return {
          icon: '⟳',
          label: t.inspectorAvPending,
          cls: 'border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]',
        };
      case 'threat_detected':
        return {
          icon: '⚠',
          label: t.inspectorAvThreat,
          cls: 'border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] text-[var(--hmdm-danger)]',
        };
      case 'error':
        return {
          icon: '!',
          label: t.inspectorAvError,
          cls: 'border-[var(--hmdm-warning-border)] bg-[var(--hmdm-warning-soft)] text-[var(--hmdm-warning)]',
        };
      default:
        return {
          icon: '–',
          label: t.inspectorAvSkipped,
          cls: 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)]',
        };
    }
  }

  async function handleCopyUrl(url: string) {
    try {
      void invoke('mark_internal_clipboard_copy', { url }).catch(() => {});
      await navigator.clipboard.writeText(url);
      urlCopied = true;
      setTimeout(() => {
        urlCopied = false;
      }, 2000);
    } catch {
      // Ignore clipboard failures in restricted contexts.
    }
  }
</script>

<section
  class="flex shrink-0 flex-col border-t border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-xs"
  aria-label={t.inspectorTitle}
>
  <!-- Compact Tab Strip + Collapse Button -->
  <div class="flex h-8 shrink-0 items-center justify-between gap-2 border-b border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-frame)] px-2.5">
    <div class="flex min-w-0 items-center gap-1 overflow-x-auto">
      {#each [
        ['connections', t.inspectorTabConnections],
        ['speed', t.inspectorTabSpeed],
        ['info', t.inspectorTabInfo],
        ['completion', t.inspectorTabCompletion],
      ] as [tabId, tabLabel]}
        <button
          type="button"
          class="shrink-0 rounded-[var(--hmdm-radius-sm)] px-2.5 py-1 text-[11px] font-semibold transition {activeTab === tabId && !collapsed
            ? 'bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
            : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]'}"
          onclick={() => {
            activeTab = tabId as InspectorTab;
            if (collapsed && onToggleCollapse) onToggleCollapse();
          }}
        >
          {tabLabel}
        </button>
      {/each}
    </div>

    <div class="flex shrink-0 items-center gap-2">
      {#if item}
        <span class="hidden max-w-[200px] truncate text-[11px] font-medium text-[var(--hmdm-text-muted)] md:inline">
          <bdi dir="ltr">{item.filename}</bdi>
        </span>
      {/if}
      {#if onToggleCollapse}
        <button
          type="button"
          title={collapsed ? t.inspectorExpand : t.inspectorCollapse}
          aria-label={collapsed ? t.inspectorExpand : t.inspectorCollapse}
          class="flex h-6 w-6 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
          onclick={onToggleCollapse}
        >
          <svg
            class="h-3.5 w-3.5 transition-transform {collapsed ? 'rotate-180' : ''}"
            viewBox="0 0 16 16"
            fill="none"
            aria-hidden="true"
          >
            <path d="M4 6l4 4 4-4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      {/if}
    </div>
  </div>

  <!-- Inspector Body -->
  {#if !collapsed}
    <div class="h-44 overflow-y-auto p-3">
      {#if !item}
        <div class="flex h-full items-center justify-center text-center text-[11px] text-[var(--hmdm-text-muted)]">
          {t.inspectorSelectHint}
        </div>

      <!-- TAB 1: CONNECTIONS & SPECTRAL MAP -->
      {:else if activeTab === 'connections'}
        <div class="space-y-2.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2 text-[11px]">
              <span class="font-bold text-[var(--hmdm-text)]">{t.inspectorSpectralMap}</span>
              <span class="text-[var(--hmdm-text-muted)]">
                (<bdi dir="ltr">{pct.toFixed(1)}%</bdi> · <bdi dir="ltr">{item.segments.length}</bdi> {t.dlgConnectionsLabel.toLowerCase()})
              </span>
              {#if item.source_kind === 'torrent' && (item.peers_live !== null || item.upload_speed_bps !== null)}
                <span class="rounded bg-[var(--hmdm-purple-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--hmdm-purple)]">
                  {t.inspectorPeersLabel}: <bdi dir="ltr">{item.peers_live ?? 0}</bdi> · {t.inspectorUploadLabel}: <bdi dir="ltr">{formatSpeed(item.upload_speed_bps)}</bdi>
                </span>
              {/if}
            </div>
            <div class="flex items-center gap-3 text-[10px] text-[var(--hmdm-text-muted)]">
              <span class="inline-flex items-center gap-1">
                <span class="h-2 w-2 rounded-[2px]" style="background-color: var(--hmdm-seg-done)"></span>
                {t.legendDone}
              </span>
              <span class="inline-flex items-center gap-1">
                <span class="h-2 w-2 rounded-[2px]" style="background-color: var(--hmdm-seg-active)"></span>
                {t.legendActive}
              </span>
              <span class="inline-flex items-center gap-1">
                <span class="h-2 w-2 rounded-[2px]" style="background-color: var(--hmdm-seg-track)"></span>
                {t.legendPending}
              </span>
              <span class="inline-flex items-center gap-1">
                <span class="h-2 w-2 rounded-[2px]" style="background-color: var(--hmdm-danger)"></span>
                {t.legendFailed}
              </span>
            </div>
          </div>

          <!-- SVG Spectral Byte Map -->
          <div class="overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-1">
            <svg
              class="block h-5 w-full"
              viewBox={`0 0 ${SVG_WIDTH} ${SPECTRAL_HEIGHT}`}
              preserveAspectRatio="none"
              role="img"
              aria-label={t.inspectorSpectralMap}
            >
              <rect x="0" y="0" width={SVG_WIDTH} height={SPECTRAL_HEIGHT} rx="3" fill="var(--hmdm-seg-track)" />
              {#each spectralRects as r (r.key)}
                <rect
                  x={r.x}
                  y="0"
                  width={r.w}
                  height={SPECTRAL_HEIGHT}
                  rx="1"
                  class={r.kind === 'active' ? 'hmdm-seg-pulse' : ''}
                  fill={r.color}
                />
              {/each}
            </svg>
          </div>

          <!-- Compact Connections Table -->
          {#if item.segments.length === 0}
            <p class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface-subtle)] p-2.5 text-center text-[11px] text-[var(--hmdm-text-muted)]">
              {t.detailsNoSegments}
            </p>
          {:else}
            <div class="overflow-x-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)]">
              <table class="w-full border-collapse text-[11px]">
                <thead>
                  <tr class="border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] text-[var(--hmdm-text-muted)]">
                    <th class="px-2 py-1 text-start font-semibold">{t.detailsConnColIdx}</th>
                    <th class="px-2 py-1 text-start font-semibold">{t.detailsConnColRange}</th>
                    <th class="px-2 py-1 text-start font-semibold">{t.detailsConnColDownloaded}</th>
                    <th class="px-2 py-1 text-start font-semibold">{t.detailsConnColSpeed}</th>
                    <th class="px-2 py-1 text-start font-semibold">{t.detailsConnColState}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each item.segments as seg, i (seg.segment_index)}
                    <tr class="border-b border-[var(--hmdm-border-subtle)] last:border-b-0">
                      <td class="px-2 py-1 font-semibold">
                        <span class="inline-flex items-center gap-1.5">
                          <span
                            class="h-2 w-2 rounded-full"
                            style:background-color={seg.state === 'failed'
                              ? 'var(--hmdm-danger)'
                              : item.status === 'completed'
                                ? 'var(--hmdm-seg-done)'
                                : spectralColorFor(seg.segment_index)}
                          ></span>
                          <bdi dir="ltr">#{seg.segment_index + 1}</bdi>
                        </span>
                      </td>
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

      <!-- TAB 2: SPEED GRAPH (60s) -->
      {:else if activeTab === 'speed'}
        <div class="grid h-full gap-3 md:grid-cols-4">
          <div class="flex flex-col justify-between rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-2 md:col-span-3">
            {#if speedStats.hasData}
              <svg
                class="h-full w-full"
                viewBox={`0 0 ${GRAPH_WIDTH} ${GRAPH_HEIGHT}`}
                preserveAspectRatio="none"
                role="img"
                aria-label={t.inspectorTabSpeed}
              >
                <defs>
                  <linearGradient id="hmdmSpeedGrad" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0%" stop-color="var(--hmdm-seg-active)" stop-opacity="0.38" />
                    <stop offset="100%" stop-color="var(--hmdm-seg-active)" stop-opacity="0.02" />
                  </linearGradient>
                </defs>
                <!-- Subtle Grid Lines -->
                <line x1="0" y1={GRAPH_HEIGHT * 0.25} x2={GRAPH_WIDTH} y2={GRAPH_HEIGHT * 0.25} stroke="var(--hmdm-border-subtle)" stroke-dasharray="4 4" />
                <line x1="0" y1={GRAPH_HEIGHT * 0.5} x2={GRAPH_WIDTH} y2={GRAPH_HEIGHT * 0.5} stroke="var(--hmdm-border-subtle)" stroke-dasharray="4 4" />
                <line x1="0" y1={GRAPH_HEIGHT * 0.75} x2={GRAPH_WIDTH} y2={GRAPH_HEIGHT * 0.75} stroke="var(--hmdm-border-subtle)" stroke-dasharray="4 4" />

                <path d={sparklinePaths.area} fill="url(#hmdmSpeedGrad)" />
                <path
                  d={sparklinePaths.line}
                  fill="none"
                  stroke="var(--hmdm-seg-active)"
                  stroke-width="2"
                  stroke-linejoin="round"
                  stroke-linecap="round"
                />
              </svg>
            {:else}
              <div class="flex h-full items-center justify-center text-[11px] text-[var(--hmdm-text-muted)]">
                {t.inspectorSpeedNoData}
              </div>
            {/if}
          </div>

          <div class="flex flex-col justify-between gap-1.5">
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5">
              <div class="text-[10px] font-semibold text-[var(--hmdm-text-muted)]">{t.inspectorSpeedCurrent}</div>
              <div class="text-xs font-bold text-[var(--hmdm-seg-active)]">
                <bdi dir="ltr">{formatSpeed(speedStats.current)}</bdi>
              </div>
            </div>
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5">
              <div class="text-[10px] font-semibold text-[var(--hmdm-text-muted)]">{t.inspectorSpeedPeak}</div>
              <div class="text-xs font-bold text-[var(--hmdm-seg-done)]">
                <bdi dir="ltr">{formatSpeed(speedStats.peak)}</bdi>
              </div>
            </div>
            <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5">
              <div class="text-[10px] font-semibold text-[var(--hmdm-text-muted)]">{t.inspectorSpeedAvg}</div>
              <div class="text-xs font-bold text-[var(--hmdm-text)]">
                <bdi dir="ltr">{formatSpeed(speedStats.avg)}</bdi>
              </div>
            </div>
          </div>
        </div>

      <!-- TAB 3: FILE INFO & TOOLS -->
      {:else if activeTab === 'info'}
        {@const av = avBadgeInfo(item.av_scan_status)}
        <div class="space-y-2.5">
          <!-- URL Row -->
          <div class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5">
            <div class="min-w-0 flex-1">
              <span class="me-1.5 text-[10px] font-bold uppercase text-[var(--hmdm-text-muted)]">{t.detailsUrl}:</span>
              <span class="inline-block max-w-full truncate align-bottom text-[11px]" title={item.url}>
                <bdi dir="ltr">{item.url}</bdi>
              </span>
            </div>
            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => void handleCopyUrl(item.url)}
              >
                {urlCopied ? t.inspectorCopied : t.inspectorCopyUrlBtn}
              </button>
              {#if onRefreshLink}
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] border px-2 py-0.5 text-[11px] font-semibold transition {item.status === 'needs_refresh'
                    ? 'border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger)] text-white hover:opacity-90'
                    : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => onRefreshLink(item)}
                >
                  {t.inspectorRefreshLinkBtn}
                </button>
              {/if}
            </div>
          </div>

          <!-- Save Path Row -->
          <div class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface-subtle)] px-2.5 py-1.5">
            <div class="min-w-0 flex-1">
              <span class="me-1.5 text-[10px] font-bold uppercase text-[var(--hmdm-text-muted)]">{t.detailsSavePath}:</span>
              <span class="inline-block max-w-full truncate align-bottom text-[11px]" title={item.save_path}>
                <bdi dir="ltr">{item.save_path}</bdi>
              </span>
            </div>
            {#if onOpenFolder}
              <button
                type="button"
                class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2 py-0.5 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => onOpenFolder(item.id)}
              >
                {t.openFolderBtn}
              </button>
            {/if}
          </div>

          <!-- Badges + FFmpeg Media Tools -->
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-wrap items-center gap-1.5 text-[11px]">
              <span class="rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 font-semibold text-[var(--hmdm-text)]">
                {t.inspectorEngineLabel}: <bdi dir="ltr">{engineBadgeLabel(item.source_kind)}</bdi>
              </span>

              <span
                class="rounded-[4px] border px-2 py-0.5 font-semibold {item.supports_range
                  ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
                  : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)]'}"
              >
                {item.supports_range ? `✓ ${t.dlgResumableYes}` : t.dlgResumableNo}
              </span>

              <span
                class="rounded-[4px] border px-2 py-0.5 font-semibold {av.cls}"
                title={item.av_scan_detail ?? av.label}
              >
                {t.inspectorAvLabel}: {av.icon} {av.label}
              </span>
            </div>

            {#if onOpenMediaTools}
              <button
                type="button"
                disabled={item.status !== 'completed'}
                title={item.status !== 'completed' ? t.inspectorMediaToolsDisabledTip : t.inspectorMediaToolsBtn}
                class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-purple)] px-3 py-1 text-[11px] font-semibold text-white transition hover:opacity-90 disabled:pointer-events-none disabled:opacity-45"
                onclick={() => onOpenMediaTools(item)}
              >
                FFmpeg · {t.inspectorMediaToolsBtn}
              </button>
            {/if}
          </div>
        </div>

      <!-- TAB 4: ON COMPLETION -->
      {:else if activeTab === 'completion'}
        <div class="space-y-2">
          <div class="flex items-center justify-between">
            <span class="font-bold text-[var(--hmdm-text)]">{t.postActionLabel}</span>
            <span class="text-[11px] text-[var(--hmdm-text-muted)]">{t.postActionHint}</span>
          </div>
          <div class="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
            {#each postActionOptions as [actionId, label]}
              {@const active = (item.post_action ?? 'none') === actionId}
              <button
                type="button"
                class="flex items-center gap-2 rounded-[var(--hmdm-radius-sm)] border px-2.5 py-2 text-start text-[11px] font-semibold transition {active
                  ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
                  : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => onChangePostAction?.(item.id, actionId)}
              >
                <span
                  class="h-2.5 w-2.5 shrink-0 rounded-full border-2 {active
                    ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent)]'
                    : 'border-[var(--hmdm-border)]'}"
                ></span>
                <span class="truncate">{label}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}
</section>
