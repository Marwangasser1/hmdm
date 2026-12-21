<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { DICTIONARY, type Lang, type UiDictionary } from '../i18n';
  import { applyThemePreference, loadInitialTheme } from '../theme';
  import SegmentProgressBar from '../SegmentProgressBar.svelte';
  import {
    formatBytes,
    formatEta,
    formatSpeed,
    type DownloadItem,
    type DownloadProgressPayload,
  } from '../types';

  interface Props {
    lang?: Lang;
    t?: UiDictionary;
    onClose?: () => void;
  }

  let { lang, t, onClose }: Props = $props();

  function detectInitialLang(): Lang {
    try {
      const saved = localStorage.getItem('hmdm.lang');
      if (saved === 'ar' || saved === 'en') return saved;
    } catch {
      // Ignore storage failures.
    }
    return 'en';
  }

  let localLang = $state<Lang>(detectInitialLang());
  let effectiveLang = $derived(lang ?? localLang);
  let dict = $derived(t ?? DICTIONARY[effectiveLang]);

  let downloads = $state<DownloadItem[]>([]);
  let busyId = $state<number | null>(null);

  let activeDownloads = $derived(downloads.filter((d) => d.status === 'downloading'));
  let totalSpeed = $derived(
    activeDownloads.reduce((sum, d) => sum + (d.speed_bytes_per_sec ?? 0), 0)
  );
  let topItem = $derived(
    activeDownloads[0] ??
      downloads.find((d) => d.status === 'paused' || d.status === 'queued') ??
      null
  );

  let topPercent = $derived.by(() => {
    if (!topItem) return 0;
    if (topItem.status === 'completed') return 100;
    if (!topItem.total_bytes || topItem.total_bytes <= 0) return 0;
    return Math.min(100, (topItem.downloaded_bytes / topItem.total_bytes) * 100);
  });

  async function refreshDownloads() {
    try {
      downloads = await invoke<DownloadItem[]>('list_downloads');
    } catch {
      // Ignore transient IPC errors.
    }
  }

  async function handleTogglePauseResume(item: DownloadItem) {
    busyId = item.id;
    try {
      if (item.status === 'downloading') {
        await invoke('pause_download', { id: item.id });
      } else {
        await invoke('start_or_resume_download', { id: item.id });
      }
    } catch {
      // Ignore error; next progress event syncs state.
    } finally {
      busyId = null;
    }
  }

  async function handleShowMain() {
    try {
      await invoke('show_main_window');
    } catch {
      // Ignore if invoked outside Tauri desktop runtime.
    }
  }

  function handleCloseMini() {
    if (onClose) {
      onClose();
    } else {
      void getCurrentWindow().close().catch(() => {});
    }
  }

  onMount(() => {
    document.documentElement.lang = effectiveLang;
    document.documentElement.dir = effectiveLang === 'ar' ? 'rtl' : 'ltr';
    applyThemePreference(loadInitialTheme());

    requestAnimationFrame(() => {
      void getCurrentWindow().show().catch(() => {});
    });

    void refreshDownloads();

    const unlisteners = [
      listen<number>('hmdm://downloads-changed', () => {
        void refreshDownloads();
      }),
      listen<DownloadProgressPayload>('hmdm://download-progress', (event) => {
        const p = event.payload;
        let found = false;
        downloads = downloads.map((item) => {
          if (item.id !== p.download_id) return item;
          found = true;
          return {
            ...item,
            status: p.status,
            downloaded_bytes: p.downloaded_bytes,
            total_bytes: p.total_bytes ?? item.total_bytes,
            speed_bytes_per_sec: p.speed_bytes_per_sec,
            eta_seconds: p.eta_seconds,
            segments: p.segments,
            segment_speeds: p.segment_speeds ?? [],
            phase: p.phase ?? null,
            error_code: p.error_code,
            error_message: p.error_message,
          };
        });
        if (!found) {
          void refreshDownloads();
        }
      }),
    ];

    return () => {
      for (const p of unlisteners) {
        void p.then((fn) => fn());
      }
    };
  });
</script>

<div
  class="flex h-screen w-screen flex-col overflow-hidden rounded-[8px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text)] shadow-2xl select-none"
>
  <!-- Draggable Header -->
  <header class="flex h-9 shrink-0 items-center justify-between border-b border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-frame)] px-2.5">
    <div
      class="flex h-full min-w-0 flex-1 items-center gap-2"
      data-tauri-drag-region
    >
      <img
        src="/hmdm-logo.png"
        alt="HMDM"
        class="pointer-events-none h-6 w-6 shrink-0 rounded-full object-cover ring-1 ring-[var(--hmdm-accent)]/35"
      />
      <span class="pointer-events-none truncate text-[11px] font-bold">
        {dict.miniTitle}
      </span>
      <span
        class="pointer-events-none rounded-full px-1.5 py-0.5 text-[10px] font-bold {activeDownloads.length > 0
          ? 'bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
          : 'bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)]'}"
      >
        {#if activeDownloads.length > 0}
          <bdi dir="ltr">{activeDownloads.length}</bdi> {dict.miniActiveJobs}
        {:else}
          {dict.miniIdle}
        {/if}
      </span>
      {#if totalSpeed > 0}
        <span class="pointer-events-none truncate rounded-full bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--hmdm-seg-active)]">
          <bdi dir="ltr">{formatSpeed(totalSpeed)}</bdi>
        </span>
      {/if}
    </div>

    <div class="flex shrink-0 items-center gap-1" dir="ltr">
      <button
        type="button"
        title={dict.miniExpandBtn}
        aria-label={dict.miniExpandBtn}
        class="flex h-6 w-6 items-center justify-center rounded-[4px] text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
        onclick={() => void handleShowMain()}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M9.5 2.5h4v4M13.5 2.5l-5 5M6.5 13.5h-4v-4M2.5 13.5l5-5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
      <button
        type="button"
        title={dict.miniCloseBtn}
        aria-label={dict.miniCloseBtn}
        class="flex h-6 w-6 items-center justify-center rounded-[4px] text-[var(--hmdm-text-muted)] transition hover:bg-[#c42b1c] hover:text-white"
        onclick={handleCloseMini}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
      </button>
    </div>
  </header>

  <!-- Active Download Body -->
  <div class="flex min-h-0 flex-1 flex-col justify-center gap-2 px-3 py-2 text-xs">
    {#if topItem}
      <div class="flex items-center justify-between gap-2">
        <span class="min-w-0 flex-1 truncate text-[11px] font-bold" title={topItem.filename}>
          <bdi dir="ltr">{topItem.filename}</bdi>
        </span>
        <button
          type="button"
          disabled={busyId === topItem.id}
          class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-0.5 text-[10px] font-bold transition hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-50"
          onclick={() => topItem && void handleTogglePauseResume(topItem)}
        >
          {topItem.status === 'downloading' ? dict.miniPauseBtn : dict.miniResumeBtn}
        </button>
      </div>

      <SegmentProgressBar
        segments={topItem.segments}
        percent={topPercent}
        status={topItem.status}
        phase={topItem.phase}
      />

      <div class="flex items-center justify-between gap-2 text-[10px] text-[var(--hmdm-text-muted)]">
        <span class="truncate">
          <bdi dir="ltr">{topPercent.toFixed(1)}% · {formatBytes(topItem.downloaded_bytes)} / {formatBytes(topItem.total_bytes)}</bdi>
        </span>
        <span class="shrink-0 font-semibold text-[var(--hmdm-text)]">
          <bdi dir="ltr">{formatSpeed(topItem.speed_bytes_per_sec)} · {formatEta(topItem.eta_seconds)}</bdi>
        </span>
      </div>
    {:else}
      <div class="flex items-center justify-between gap-2 text-[11px] text-[var(--hmdm-text-muted)]">
        <span>{dict.miniNoActive}</span>
        <button
          type="button"
          class="shrink-0 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-2.5 py-1 text-[10px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
          onclick={() => void handleShowMain()}
        >
          {dict.miniExpandBtn}
        </button>
      </div>
    {/if}
  </div>
</div>
