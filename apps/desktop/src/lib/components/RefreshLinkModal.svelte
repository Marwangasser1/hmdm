<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import type { UiDictionary } from '../i18n';
  import { formatBytes, type DownloadItem } from '../types';

  interface Props {
    item: DownloadItem;
    t: UiDictionary;
    onClose: () => void;
    onRefreshed?: (id: number) => void;
  }

  let { item, t, onClose, onRefreshed }: Props = $props();

  let newUrl = $state('');
  let submitting = $state(false);
  let errorMsg = $state<string | null>(null);

  let sourcePageUrl = $derived(item.page_url?.trim() || item.url);

  let keptPercent = $derived.by(() => {
    if (!item.total_bytes || item.total_bytes <= 0) return 0;
    return Math.min(100, (item.downloaded_bytes / item.total_bytes) * 100);
  });

  async function handleOpenSourcePage() {
    errorMsg = null;
    try {
      await invoke('open_external_url', { url: sourcePageUrl });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handlePasteUrl() {
    try {
      const clip = await navigator.clipboard.readText();
      if (clip.trim()) newUrl = clip.trim();
    } catch {
      // Clipboard read may be blocked; user can paste manually.
    }
  }

  async function handleSubmit() {
    const trimmed = newUrl.trim();
    if (!trimmed) return;
    submitting = true;
    errorMsg = null;
    try {
      await invoke('refresh_download_link', {
        id: item.id,
        newUrl: trimmed,
      });
      onRefreshed?.(item.id);
      onClose();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      submitting = false;
    }
  }
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[1px]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="refreshLinkTitle"
>
  <div
    class="flex w-full max-w-lg flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <div class="min-w-0">
        <h2 id="refreshLinkTitle" class="text-sm font-bold">{t.refreshTitle}</h2>
        <p class="truncate text-[11px] text-[var(--hmdm-text-muted)]">
          <bdi dir="ltr">{item.filename}</bdi>
        </p>
      </div>
      <button
        type="button"
        title={t.closeIconLabel}
        aria-label={t.closeIconLabel}
        class="flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
        onclick={onClose}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
    </div>

    <!-- Body -->
    <div class="space-y-3 p-4 text-xs">
      <p class="text-[11px] text-[var(--hmdm-text-muted)]">{t.refreshDesc}</p>

      {#if errorMsg}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-danger)]">
          {errorMsg}
        </div>
      {/if}

      <!-- Preserved Progress Card -->
      <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
        <div class="mb-1.5 flex items-center justify-between text-[11px]">
          <span class="font-bold">{t.refreshKeptProgress}</span>
          <span class="font-bold text-[var(--hmdm-seg-done)]">
            <bdi dir="ltr">{formatBytes(item.downloaded_bytes)} / {formatBytes(item.total_bytes)}</bdi>
            {#if item.total_bytes}
              (<bdi dir="ltr">{keptPercent.toFixed(1)}%</bdi>)
            {/if}
          </span>
        </div>
        <div class="h-2 w-full overflow-hidden rounded-full bg-[var(--hmdm-seg-track)]">
          <div
            class="h-full rounded-full bg-[var(--hmdm-seg-done)]"
            style:width={`${keptPercent}%`}
          ></div>
        </div>
      </div>

      <!-- Open Original Page in Browser -->
      <div class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-frame)] px-3 py-2">
        <span class="min-w-0 flex-1 truncate text-[11px] text-[var(--hmdm-text-muted)]" title={sourcePageUrl}>
          <bdi dir="ltr">{sourcePageUrl}</bdi>
        </span>
        <button
          type="button"
          class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-accent)]/50 bg-[var(--hmdm-accent-soft)] px-2.5 py-1 text-[11px] font-semibold text-[var(--hmdm-accent)] hover:opacity-90"
          onclick={() => void handleOpenSourcePage()}
        >
          ↗ {t.refreshOpenPageBtn}
        </button>
      </div>

      <!-- New URL Input -->
      <div>
        <label class="mb-1 block font-bold" for="refreshNewUrlInput">{t.refreshNewUrlLabel}</label>
        <div class="flex gap-2">
          <input
            id="refreshNewUrlInput"
            type="url"
            dir="ltr"
            bind:value={newUrl}
            placeholder={t.refreshNewUrlPlaceholder}
            class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          />
          <button
            type="button"
            class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
            onclick={() => void handlePasteUrl()}
          >
            {t.refreshPasteBtn}
          </button>
        </div>
      </div>

      <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-seg-done)]">
        ✓ {t.refreshOverlapNote}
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
        disabled={submitting || !newUrl.trim()}
        class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
        onclick={() => void handleSubmit()}
      >
        {submitting ? t.refreshApplying : t.refreshApplyBtn}
      </button>
    </div>
  </div>
</div>
