<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';

  interface Props {
    appName?: string;
    version?: string;
    minimizeLabel: string;
    maximizeLabel: string;
    restoreLabel: string;
    closeLabel: string;
  }

  let {
    appName = 'HMDM',
    version = '0.2.0',
    minimizeLabel,
    maximizeLabel,
    restoreLabel,
    closeLabel,
  }: Props = $props();

  let maximized = $state(false);
  const win = getCurrentWindow();

  onMount(() => {
    let unlisten: (() => void) | undefined;
    const syncMax = () => {
      void win.isMaximized().then((m) => (maximized = m)).catch(() => {});
    };
    syncMax();
    void win
      .onResized(syncMax)
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      unlisten?.();
    };
  });
</script>

<div
  class="flex h-9 shrink-0 select-none items-center justify-between border-b border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]"
>
  <div
    class="flex h-full min-w-0 flex-1 items-center gap-2 px-3"
    data-tauri-drag-region
  >
    <div
      class="pointer-events-none flex h-5 w-5 shrink-0 items-center justify-center rounded-[4px] bg-[var(--hmdm-accent)] text-[11px] font-bold text-[var(--hmdm-accent-text)] shadow-xs"
    >
      <bdi dir="ltr">H</bdi>
    </div>
    <span class="pointer-events-none truncate text-xs font-bold tracking-tight text-[var(--hmdm-text)]">
      <bdi dir="ltr">{appName}</bdi>
    </span>
    <span
      class="pointer-events-none rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold leading-none text-[var(--hmdm-text-muted)]"
    >
      <bdi dir="ltr">v{version}</bdi>
    </span>
  </div>

  <div class="flex h-full shrink-0 items-stretch" dir="ltr">
    <button
      type="button"
      title={minimizeLabel}
      aria-label={minimizeLabel}
      class="flex w-11 items-center justify-center text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
      onclick={() => void win.minimize().catch(() => {})}
    >
      <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path d="M3 8.5h10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
    </button>

    <button
      type="button"
      title={maximized ? restoreLabel : maximizeLabel}
      aria-label={maximized ? restoreLabel : maximizeLabel}
      class="flex w-11 items-center justify-center text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
      onclick={() => void win.toggleMaximize().catch(() => {})}
    >
      {#if maximized}
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <rect x="3.5" y="5.5" width="7" height="7" rx="1" stroke="currentColor" stroke-width="1.3" />
          <path d="M5.5 5.5V4a.8.8 0 0 1 .8-.8h6.2a.8.8 0 0 1 .8.8v6.2a.8.8 0 0 1-.8.8H10.5" stroke="currentColor" stroke-width="1.3" />
        </svg>
      {:else}
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <rect x="3.5" y="3.5" width="9" height="9" rx="1.2" stroke="currentColor" stroke-width="1.3" />
        </svg>
      {/if}
    </button>

    <button
      type="button"
      title={closeLabel}
      aria-label={closeLabel}
      class="flex w-11 items-center justify-center text-[var(--hmdm-text-muted)] transition hover:bg-[#c42b1c] hover:text-white"
      onclick={() => void win.close().catch(() => {})}
    >
      <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
    </button>
  </div>
</div>
