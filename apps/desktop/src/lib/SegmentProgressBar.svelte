<script lang="ts">
  export type SegmentVisualState = 'done' | 'active' | 'pending' | 'failed';

  export interface SegmentProgressSlice {
    segment_index: number;
    start_byte?: number;
    end_byte?: number | null;
    downloaded_bytes?: number;
    state: 'pending' | 'active' | 'completed' | 'failed';
  }

  interface Props {
    segments?: SegmentProgressSlice[];
    percent?: number;
    status?: 'queued' | 'downloading' | 'paused' | 'completed' | 'failed' | 'needs_refresh';
    phase?: string | null;
  }

  let { segments, percent = 0, status = 'queued', phase = null }: Props = $props();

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

  let clampedPercent = $derived(
    status === 'completed' ? 100 : Math.max(0, Math.min(100, Number.isFinite(percent) ? percent : 0))
  );

  let multiSegments = $derived.by(() => {
    if (!segments || segments.length <= 1) return null;
    const valid = segments.filter((s) => s.end_byte !== null && s.end_byte !== undefined);
    if (valid.length <= 1) return null;

    return segments.map((s, idx) => {
      const start = Math.max(0, s.start_byte ?? 0);
      const end = s.end_byte ?? start;
      const span = Math.max(1, end - start + 1);
      const dl = Math.max(0, s.downloaded_bytes ?? 0);
      const segPct =
        status === 'completed' || s.state === 'completed'
          ? 100
          : Math.max(0, Math.min(100, (dl / span) * 100));
      const fillColor =
        status === 'completed'
          ? 'var(--hmdm-seg-done)'
          : s.state === 'failed' || status === 'failed' || status === 'needs_refresh'
            ? 'var(--hmdm-danger)'
            : status === 'paused' || phase === 'muxing'
              ? 'var(--hmdm-warning)'
              : SPECTRAL_VARS[(s.segment_index ?? idx) % SPECTRAL_VARS.length];
      return {
        index: s.segment_index,
        span,
        segPct,
        fillColor,
      };
    });
  });

  let singleFillColor = $derived.by(() => {
    if (status === 'completed' || clampedPercent >= 100) return 'var(--hmdm-seg-done)';
    if (status === 'failed' || status === 'needs_refresh') return 'var(--hmdm-danger)';
    if (status === 'paused' || phase === 'muxing') return 'var(--hmdm-warning)';
    return 'var(--hmdm-accent)';
  });
</script>

{#if multiSegments}
  <div
    class="flex w-full gap-[2px] overflow-hidden rounded-full bg-[var(--hmdm-seg-track)] p-[1.5px]"
    role="progressbar"
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.round(clampedPercent)}
  >
    {#each multiSegments as seg (seg.index)}
      <div
        class="h-[6px] min-w-[3px] overflow-hidden rounded-full bg-[var(--hmdm-frame)]/50"
        style:flex-grow={seg.span}
        style:flex-basis="0px"
      >
        <div
          class="h-full rounded-full transition-[width] duration-150"
          style:width={`${seg.segPct.toFixed(1)}%`}
          style:background-color={seg.fillColor}
        ></div>
      </div>
    {/each}
  </div>
{:else}
  <div
    class="h-[8px] w-full overflow-hidden rounded-full bg-[var(--hmdm-seg-track)]"
    role="progressbar"
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.round(clampedPercent)}
  >
    <div
      class="h-full rounded-full transition-[width] duration-150"
      style:width={`${clampedPercent.toFixed(1)}%`}
      style:background-color={singleFillColor}
    ></div>
  </div>
{/if}
