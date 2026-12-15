<script lang="ts">
  export type SegmentVisualState = 'done' | 'active' | 'pending';

  interface Props {
    segments?: SegmentVisualState[];
    percent?: number;
  }

  let { segments, percent = 0 }: Props = $props();

  let blocks = $derived.by(() => {
    if (segments && segments.length > 0) {
      return segments;
    }
    const total = 10;
    const clamped = Math.max(0, Math.min(100, percent));
    const filled = Math.round((clamped / 100) * total);
    const out: SegmentVisualState[] = [];
    for (let i = 0; i < total; i++) {
      if (i < filled) {
        out.push(clamped >= 100 ? 'done' : i === filled - 1 && clamped > 0 ? 'active' : 'done');
      } else {
        out.push('pending');
      }
    }
    return out;
  });
</script>

<div
  class="grid w-full gap-[2px] rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-[2px]"
  style={`grid-template-columns: repeat(${blocks.length}, minmax(0, 1fr));`}
  role="progressbar"
  aria-valuemin={0}
  aria-valuemax={100}
  aria-valuenow={Math.round(percent)}
>
  {#each blocks as state}
    <span
      class="h-[7px] rounded-[1px]"
      style:background-color={state === 'done'
        ? 'var(--hmdm-seg-done)'
        : state === 'active'
          ? 'var(--hmdm-seg-active)'
          : 'var(--hmdm-seg-track)'}
    ></span>
  {/each}
</div>
