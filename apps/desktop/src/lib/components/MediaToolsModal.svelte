<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import type { UiDictionary } from '../i18n';
  import {
    formatBytes,
    type DownloadItem,
    type MediaToolProgressPayload,
  } from '../types';

  type MediaMode = 'convert' | 'compress';
  type ConvertPreset = 'mp4_h264' | 'mkv_copy' | 'mp3_192k' | 'm4a_aac';
  type CompressPreset = 'crf23_light' | 'crf28_balanced' | 'whatsapp_720p';

  interface Props {
    item: DownloadItem;
    t: UiDictionary;
    onClose: () => void;
    onOpenFolder?: (outputPath: string) => void;
  }

  let { item, t, onClose, onOpenFolder }: Props = $props();

  let mode = $state<MediaMode>('convert');
  let convertPreset = $state<ConvertPreset>('mp4_h264');
  let compressPreset = $state<CompressPreset>('crf28_balanced');

  let activeJobId = $state<string | null>(null);
  let status = $state<'idle' | 'running' | 'completed' | 'failed'>('idle');
  let progressPercent = $state<number>(0);
  let outputPath = $state<string | null>(null);
  let errorMsg = $state<string | null>(null);

  let convertOptions = $derived<{ id: ConvertPreset; title: string; desc: string; tag: string }[]>([
    { id: 'mp4_h264', title: t.mediaPresetMp4, desc: t.mediaPresetMp4Desc, tag: 'MP4' },
    { id: 'mkv_copy', title: t.mediaPresetMkv, desc: t.mediaPresetMkvDesc, tag: 'MKV' },
    { id: 'mp3_192k', title: t.mediaPresetMp3, desc: t.mediaPresetMp3Desc, tag: 'MP3' },
    { id: 'm4a_aac', title: t.mediaPresetM4a, desc: t.mediaPresetM4aDesc, tag: 'M4A' },
  ]);

  let compressOptions = $derived<{ id: CompressPreset; title: string; desc: string; tag: string }[]>([
    { id: 'crf23_light', title: t.mediaCompressLight, desc: t.mediaCompressLightDesc, tag: 'CRF 23' },
    { id: 'crf28_balanced', title: t.mediaCompressBalanced, desc: t.mediaCompressBalancedDesc, tag: 'CRF 28' },
    { id: 'whatsapp_720p', title: t.mediaCompressWhatsapp, desc: t.mediaCompressWhatsappDesc, tag: '720p' },
  ]);

  async function handleRunTool() {
    status = 'running';
    progressPercent = 0;
    outputPath = null;
    errorMsg = null;
    const selectedPreset = mode === 'convert' ? convertPreset : compressPreset;
    try {
      const jobId = await invoke<string>('run_media_tool', {
        inputPath: item.save_path,
        mode,
        preset: selectedPreset,
      });
      activeJobId = jobId;
    } catch (err) {
      status = 'failed';
      errorMsg = String(err);
    }
  }

  async function handleOpenOutputFolder() {
    const target = outputPath || item.save_path;
    if (onOpenFolder) {
      onOpenFolder(target);
      return;
    }
    try {
      await invoke('open_path_in_explorer', { path: target });
    } catch {
      try {
        await invoke('open_download_folder', { id: item.id });
      } catch (err) {
        errorMsg = String(err);
      }
    }
  }

  onMount(() => {
    const unlistenPromise = listen<MediaToolProgressPayload>(
      'hmdm://media-tool-progress',
      (event) => {
        const p = event.payload;
        if (activeJobId && p.job_id !== activeJobId) return;
        activeJobId = p.job_id;
        progressPercent = Math.max(0, Math.min(100, p.percent));
        if (p.status === 'completed') {
          status = 'completed';
          progressPercent = 100;
          outputPath = p.output_path ?? null;
        } else if (p.status === 'failed') {
          status = 'failed';
          errorMsg = p.error ?? 'FFmpeg exited with an error';
        } else {
          status = 'running';
        }
      }
    );

    return () => {
      void unlistenPromise.then((fn) => fn());
    };
  });
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[1px]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="mediaToolsTitle"
>
  <div
    class="flex max-h-[90vh] w-full max-w-xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <div class="flex items-center gap-2">
        <span class="flex h-6 w-6 items-center justify-center rounded-[5px] bg-[var(--hmdm-purple-soft)] text-xs font-bold text-[var(--hmdm-purple)]">
          ▶
        </span>
        <h2 id="mediaToolsTitle" class="text-sm font-bold">{t.mediaTitle}</h2>
      </div>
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

    <!-- Mode Tabs -->
    <div class="flex gap-1 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 pt-2 text-xs">
      {#each [
        ['convert', t.mediaTabConvert],
        ['compress', t.mediaTabCompress],
      ] as [tabId, label]}
        <button
          type="button"
          disabled={status === 'running'}
          class="-mb-px rounded-t-[var(--hmdm-radius-sm)] border px-3 py-1.5 font-semibold transition disabled:opacity-50 {mode === tabId
            ? 'border-[var(--hmdm-border)] border-b-[var(--hmdm-surface)] bg-[var(--hmdm-surface)] text-[var(--hmdm-purple)]'
            : 'border-transparent text-[var(--hmdm-text-muted)] hover:text-[var(--hmdm-text)]'}"
          onclick={() => {
            mode = tabId as MediaMode;
            if (status !== 'running') {
              status = 'idle';
              errorMsg = null;
            }
          }}
        >
          {label}
        </button>
      {/each}
    </div>

    <!-- Body -->
    <div class="space-y-3 overflow-y-auto p-4 text-xs">
      <!-- Source File Card -->
      <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
        <div class="flex items-center justify-between gap-2 text-[11px]">
          <span class="font-bold text-[var(--hmdm-text-muted)]">{t.mediaSourceFile}</span>
          <span class="font-semibold text-[var(--hmdm-text-muted)]">
            <bdi dir="ltr">{formatBytes(item.total_bytes || item.downloaded_bytes)}</bdi>
          </span>
        </div>
        <div class="mt-0.5 truncate font-bold" title={item.filename}>
          <bdi dir="ltr">{item.filename}</bdi>
        </div>
        <div class="truncate text-[10px] text-[var(--hmdm-text-muted)]" title={item.save_path}>
          <bdi dir="ltr">{item.save_path}</bdi>
        </div>
      </div>

      <!-- Preset Selector Cards -->
      {#if mode === 'convert'}
        <div class="grid gap-2 sm:grid-cols-2">
          {#each convertOptions as opt (opt.id)}
            <button
              type="button"
              disabled={status === 'running'}
              class="flex flex-col rounded-[var(--hmdm-radius-sm)] border p-2.5 text-start transition disabled:opacity-55 {convertPreset === opt.id
                ? 'border-[var(--hmdm-purple)] bg-[var(--hmdm-purple-soft)]'
                : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] hover:bg-[var(--hmdm-surface-hover)]'}"
              onclick={() => (convertPreset = opt.id)}
            >
              <div class="flex w-full items-center justify-between gap-2">
                <span class="font-bold text-[var(--hmdm-text)]">{opt.title}</span>
                <span class="rounded bg-[var(--hmdm-surface)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--hmdm-purple)]">
                  <bdi dir="ltr">{opt.tag}</bdi>
                </span>
              </div>
              <span class="mt-1 text-[11px] text-[var(--hmdm-text-muted)]">{opt.desc}</span>
            </button>
          {/each}
        </div>
      {:else}
        <div class="space-y-2">
          {#each compressOptions as opt (opt.id)}
            <button
              type="button"
              disabled={status === 'running'}
              class="flex w-full items-start justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border p-2.5 text-start transition disabled:opacity-55 {compressPreset === opt.id
                ? 'border-[var(--hmdm-purple)] bg-[var(--hmdm-purple-soft)]'
                : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] hover:bg-[var(--hmdm-surface-hover)]'}"
              onclick={() => (compressPreset = opt.id)}
            >
              <div>
                <div class="font-bold text-[var(--hmdm-text)]">{opt.title}</div>
                <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{opt.desc}</div>
              </div>
              <span class="shrink-0 rounded bg-[var(--hmdm-surface)] px-2 py-0.5 text-[10px] font-bold text-[var(--hmdm-purple)]">
                <bdi dir="ltr">{opt.tag}</bdi>
              </span>
            </button>
          {/each}
        </div>
      {/if}

      <!-- Live Progress Bar -->
      {#if status === 'running'}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-3">
          <div class="mb-1.5 flex items-center justify-between text-[11px] font-semibold">
            <span class="flex items-center gap-2 text-[var(--hmdm-purple)]">
              <span class="inline-block h-3 w-3 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
              {t.mediaRunning}
            </span>
            <span><bdi dir="ltr">{progressPercent.toFixed(0)}%</bdi></span>
          </div>
          <div class="h-2.5 w-full overflow-hidden rounded-full bg-[var(--hmdm-seg-track)]">
            <div
              class="h-full rounded-full bg-[var(--hmdm-purple)] transition-[width] duration-150"
              style:width={`${progressPercent}%`}
            ></div>
          </div>
        </div>
      {:else if status === 'completed'}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] p-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="font-bold text-[var(--hmdm-seg-done)]">✓ {t.mediaDoneMsg}</span>
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-seg-done)] px-3 py-1 text-[11px] font-semibold text-white hover:opacity-90"
              onclick={() => void handleOpenOutputFolder()}
            >
              {t.mediaOpenOutputBtn}
            </button>
          </div>
          {#if outputPath}
            <div class="mt-1 truncate text-[10px] text-[var(--hmdm-text-muted)]" title={outputPath}>
              <bdi dir="ltr">{outputPath}</bdi>
            </div>
          {/if}
        </div>
      {:else if status === 'failed' && errorMsg}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-danger)]">
          <strong>{t.mediaFailedMsg}</strong> {errorMsg}
        </div>
      {/if}
    </div>

    <!-- Footer -->
    <div class="flex items-center justify-end gap-2 border-t border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 py-3 text-xs">
      <button
        type="button"
        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
        onclick={onClose}
      >
        {t.closeIconLabel}
      </button>
      <button
        type="button"
        disabled={status === 'running'}
        class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-purple)] px-4 py-1.5 font-semibold text-white hover:opacity-90 disabled:opacity-50"
        onclick={() => void handleRunTool()}
      >
        {status === 'running' ? t.mediaRunning : t.mediaRunBtn}
      </button>
    </div>
  </div>
</div>
