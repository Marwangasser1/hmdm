<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { UiDictionary } from '../i18n';
  import {
    formatBytes,
    type GrabbedLink,
    type OpenPageLinksPayload,
    type QueueRecord,
  } from '../types';

  type FilterKey = 'all' | 'video' | 'docs' | 'audio' | 'archives' | 'images';

  interface Props {
    defaultSaveDir: string;
    queues?: QueueRecord[];
    initialLinks?: OpenPageLinksPayload | null;
    t: UiDictionary;
    onClose: () => void;
    onEnqueued?: (count: number) => void;
  }

  let {
    defaultSaveDir,
    queues = [],
    initialLinks = null,
    t,
    onClose,
    onEnqueued,
  }: Props = $props();

  const EXT_GROUPS: Record<Exclude<FilterKey, 'all'>, Set<string>> = {
    video: new Set(['mp4', 'mkv', 'webm', 'avi', 'mov', 'm4v', 'flv', 'ts', 'm3u8', 'mpd']),
    docs: new Set(['pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx', 'txt', 'epub', 'csv']),
    audio: new Set(['mp3', 'm4a', 'flac', 'wav', 'aac', 'ogg', 'opus']),
    archives: new Set(['zip', 'rar', '7z', 'tar', 'gz', 'bz2', 'xz', 'iso']),
    images: new Set(['jpg', 'jpeg', 'png', 'webp', 'gif', 'svg', 'bmp', 'avif']),
  };

  let step = $state<1 | 2 | 3 | 4>(1);
  let targetUrl = $state('');
  let crawlDepth = $state<0 | 1 | 2>(0);
  let pageTitle = $state<string | null>(null);
  let scanning = $state(false);

  let discoveredLinks = $state<GrabbedLink[]>([]);
  let activeFilters = $state<FilterKey[]>(['all']);
  let customExtensions = $state('');
  let searchFilter = $state('');
  let selectedUrls = $state<string[]>([]);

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

  let parsedCustomExts = $derived.by(() => {
    return new Set(
      customExtensions
        .split(/[\s,;]+/)
        .map((s) => s.trim().replace(/^\./, '').toLowerCase())
        .filter(Boolean)
    );
  });

  function linkMatchesFilters(link: GrabbedLink): boolean {
    const ext = (link.extension || '').replace(/^\./, '').toLowerCase();
    const cat = (link.category || '').toLowerCase();

    if (parsedCustomExts.size > 0 && parsedCustomExts.has(ext)) {
      return true;
    }
    if (activeFilters.includes('all') && parsedCustomExts.size === 0) {
      return true;
    }

    for (const f of activeFilters) {
      if (f === 'all') return true;
      if (EXT_GROUPS[f].has(ext)) return true;
      if (f === 'docs' && (cat === 'documents' || cat === 'docs')) return true;
      if (f === 'audio' && (cat === 'music' || cat === 'audio')) return true;
      if (f === 'archives' && (cat === 'compressed' || cat === 'archives')) return true;
      if (f === 'video' && cat === 'video') return true;
      if (f === 'images' && cat === 'images') return true;
    }
    return false;
  }

  let filteredLinks = $derived.by(() => {
    const q = searchFilter.trim().toLowerCase();
    return discoveredLinks.filter((link) => {
      if (!linkMatchesFilters(link)) return false;
      if (!q) return true;
      return (
        link.filename.toLowerCase().includes(q) ||
        link.url.toLowerCase().includes(q) ||
        link.link_text.toLowerCase().includes(q) ||
        link.extension.toLowerCase().includes(q)
      );
    });
  });

  let selectedSet = $derived(new Set(selectedUrls));

  function toggleFilter(key: FilterKey) {
    if (key === 'all') {
      activeFilters = ['all'];
      return;
    }
    const withoutAll = activeFilters.filter((k) => k !== 'all');
    if (withoutAll.includes(key)) {
      const next = withoutAll.filter((k) => k !== key);
      activeFilters = next.length > 0 ? next : ['all'];
    } else {
      activeFilters = [...withoutAll, key];
    }
  }

  function toggleLinkSelection(url: string) {
    if (selectedSet.has(url)) {
      selectedUrls = selectedUrls.filter((u) => u !== url);
    } else {
      selectedUrls = [...selectedUrls, url];
    }
  }

  function selectAllVisible() {
    const next = new Set(selectedUrls);
    for (const l of filteredLinks) next.add(l.url);
    selectedUrls = Array.from(next);
  }

  function selectNoneVisible() {
    const visible = new Set(filteredLinks.map((l) => l.url));
    selectedUrls = selectedUrls.filter((u) => !visible.has(u));
  }

  async function handleScanPage() {
    const trimmed = targetUrl.trim();
    if (!trimmed) return;
    scanning = true;
    errorMsg = null;
    try {
      const links = await invoke<GrabbedLink[]>('crawl_site_links', {
        url: trimmed,
        depth: crawlDepth,
      });
      discoveredLinks = links;
      selectedUrls = links.map((l) => l.url);
      step = 2;
    } catch (err) {
      errorMsg = String(err);
    } finally {
      scanning = false;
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

  async function handleEnqueueSelected() {
    if (selectedUrls.length === 0) {
      errorMsg = t.batchEmptyError;
      return;
    }
    submitting = true;
    errorMsg = null;
    try {
      await invoke('enqueue_batch_downloads', {
        urls: selectedUrls,
        saveDir: saveDir.trim() || defaultSaveDir,
        queueId: queueId || 'main',
      });
      onEnqueued?.(selectedUrls.length);
      onClose();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      submitting = false;
    }
  }

  onMount(() => {
    saveDir = defaultSaveDir;
    if (initialLinks) {
      targetUrl = initialLinks.page_url;
      pageTitle = initialLinks.page_title;
      discoveredLinks = initialLinks.links;
      selectedUrls = initialLinks.links.map((l) => l.url);
      step = 3;
    }
  });
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[1px]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="grabberModalTitle"
>
  <div
    class="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <div class="min-w-0">
        <h2 id="grabberModalTitle" class="text-sm font-bold">{t.grabberTitle}</h2>
        {#if pageTitle || targetUrl}
          <p class="truncate text-[11px] text-[var(--hmdm-text-muted)]">
            {t.grabberPageSource}: <bdi dir="auto">{pageTitle || targetUrl}</bdi>
          </p>
        {/if}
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

    <!-- 4-Step Wizard Indicator -->
    <div class="grid grid-cols-4 gap-1 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 py-2 text-[11px]">
      {#each [
        [1, t.grabberStep1],
        [2, t.grabberStep2],
        [3, t.grabberStep3],
        [4, t.grabberStep4],
      ] as [stepNum, label]}
        {@const n = stepNum as 1 | 2 | 3 | 4}
        <button
          type="button"
          disabled={n > 1 && discoveredLinks.length === 0}
          class="truncate rounded-[var(--hmdm-radius-sm)] border px-2 py-1 font-semibold transition disabled:opacity-45 {step === n
            ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
            : step > n
              ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
              : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text-muted)]'}"
          onclick={() => (step = n)}
        >
          {label}
        </button>
      {/each}
    </div>

    <!-- Step Content -->
    <div class="min-h-[290px] flex-1 space-y-3 overflow-y-auto p-4 text-xs">
      {#if errorMsg}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-danger)]">
          {errorMsg}
        </div>
      {/if}

      <!-- STEP 1: URL & DEPTH -->
      {#if step === 1}
        <div class="space-y-3">
          <div>
            <label class="mb-1 block font-bold" for="grabberUrlInput">{t.grabberUrlLabel}</label>
            <input
              id="grabberUrlInput"
              type="url"
              dir="ltr"
              bind:value={targetUrl}
              placeholder={t.grabberUrlPlaceholder}
              class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-3 py-2 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
            />
          </div>

          <div>
            <div class="mb-1.5 font-bold">{t.grabberDepthLabel}</div>
            <div class="grid gap-2 sm:grid-cols-3">
              {#each [
                [0, t.grabberDepth0],
                [1, t.grabberDepth1],
                [2, t.grabberDepth2],
              ] as [dVal, dLabel]}
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] border px-3 py-2.5 text-start font-semibold transition {crawlDepth === dVal
                    ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
                    : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => (crawlDepth = dVal as 0 | 1 | 2)}
                >
                  {dLabel}
                </button>
              {/each}
            </div>
          </div>

          <div class="flex justify-end pt-2">
            <button
              type="button"
              disabled={scanning || !targetUrl.trim()}
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-2 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
              onclick={() => void handleScanPage()}
            >
              {scanning ? t.grabberScanning : t.grabberScanBtn}
            </button>
          </div>
        </div>

      <!-- STEP 2: FILE TYPE FILTERS -->
      {:else if step === 2}
        <div class="space-y-3">
          <div class="flex items-center justify-between">
            <span class="font-bold">{t.grabberFilterHeading}</span>
            <span class="rounded bg-[var(--hmdm-accent-soft)] px-2 py-0.5 text-[11px] font-bold text-[var(--hmdm-accent)]">
              <bdi dir="ltr">{filteredLinks.length} / {discoveredLinks.length}</bdi>
            </span>
          </div>

          <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
            {#each [
              ['all', t.grabberFilterAll],
              ['video', t.grabberFilterVideo],
              ['docs', t.grabberFilterDocs],
              ['audio', t.grabberFilterAudio],
              ['archives', t.grabberFilterArchives],
              ['images', t.grabberFilterImages],
            ] as [key, label]}
              {@const active = activeFilters.includes(key as FilterKey)}
              <button
                type="button"
                class="flex items-center gap-2 rounded-[var(--hmdm-radius-sm)] border px-3 py-2 text-start font-semibold transition {active
                  ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
                  : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => toggleFilter(key as FilterKey)}
              >
                <span class="text-xs">{active ? '☑' : '☐'}</span>
                <span>{label}</span>
              </button>
            {/each}
          </div>

          <div>
            <label class="mb-1 block font-bold" for="grabberCustomExt">{t.grabberFilterCustom}</label>
            <input
              id="grabberCustomExt"
              type="text"
              dir="ltr"
              bind:value={customExtensions}
              placeholder={t.grabberCustomExtPlaceholder}
              class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
            />
          </div>
        </div>

      <!-- STEP 3: SELECT DISCOVERED LINKS -->
      {:else if step === 3}
        <div class="space-y-2.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <input
              type="search"
              bind:value={searchFilter}
              placeholder={t.grabberSearchPlaceholder}
              class="min-w-[180px] flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
            />
            <div class="flex items-center gap-1.5 text-[11px]">
              <span class="font-bold text-[var(--hmdm-accent)]">
                <bdi dir="ltr">{selectedUrls.length}</bdi> {t.grabberSelectedCount}
              </span>
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-1 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={selectAllVisible}
              >
                {t.dlgSelectAll}
              </button>
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-2 py-1 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={selectNoneVisible}
              >
                {t.dlgSelectNone}
              </button>
            </div>
          </div>

          {#if filteredLinks.length === 0}
            <p class="rounded-[var(--hmdm-radius-sm)] border border-dashed border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] p-6 text-center text-[11px] text-[var(--hmdm-text-muted)]">
              {t.grabberNoLinks}
            </p>
          {:else}
            <div class="max-h-64 overflow-y-auto rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)]">
              {#each filteredLinks as link (link.url)}
                {@const checked = selectedSet.has(link.url)}
                <label
                  class="flex cursor-pointer items-center justify-between gap-2 border-b border-[var(--hmdm-border-subtle)] px-2.5 py-1.5 text-[11px] last:border-b-0 hover:bg-[var(--hmdm-surface-hover)]"
                >
                  <div class="flex min-w-0 flex-1 items-center gap-2">
                    <input
                      type="checkbox"
                      class="accent-[var(--hmdm-accent)]"
                      {checked}
                      onchange={() => toggleLinkSelection(link.url)}
                    />
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-1.5">
                        <span class="truncate font-semibold" title={link.filename}>
                          <bdi dir="ltr">{link.filename || link.link_text || link.url}</bdi>
                        </span>
                        {#if link.extension}
                          <span class="shrink-0 rounded bg-[var(--hmdm-accent-soft)] px-1.5 py-0.5 text-[10px] font-bold uppercase text-[var(--hmdm-accent)]">
                            <bdi dir="ltr">{link.extension}</bdi>
                          </span>
                        {/if}
                      </div>
                      <div class="truncate text-[10px] text-[var(--hmdm-text-muted)]" title={link.url}>
                        <bdi dir="ltr">{link.url}</bdi>
                      </div>
                    </div>
                  </div>
                  {#if link.size_bytes}
                    <span class="shrink-0 text-[10px] font-semibold text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{formatBytes(link.size_bytes)}</bdi>
                    </span>
                  {/if}
                </label>
              {/each}
            </div>
          {/if}
        </div>

      <!-- STEP 4: FOLDER, QUEUE & ENQUEUE -->
      {:else if step === 4}
        <div class="space-y-3">
          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-accent)]/40 bg-[var(--hmdm-accent-soft)] px-3 py-2.5 text-xs font-bold text-[var(--hmdm-accent)]">
            <bdi dir="ltr">{selectedUrls.length}</bdi> {t.grabberSelectedCount}
          </div>

          <div>
            <label class="mb-1 block font-bold" for="grabberSaveDir">{t.dlgSaveToLabel}</label>
            <div class="flex gap-2">
              <input
                id="grabberSaveDir"
                type="text"
                dir="ltr"
                bind:value={saveDir}
                class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
              />
              <button
                type="button"
                class="shrink-0 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => void handleBrowseFolder()}
              >
                {t.dlgBrowseBtn}
              </button>
            </div>
          </div>

          <div>
            <label class="mb-1 block font-bold" for="grabberQueue">{t.dlgQueueLabel}</label>
            <select
              id="grabberQueue"
              bind:value={queueId}
              class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            >
              {#each availableQueues as q (q.id)}
                <option value={q.id}>{q.name}</option>
              {/each}
            </select>
          </div>
        </div>
      {/if}
    </div>

    <!-- Footer Wizard Navigation -->
    <div class="flex items-center justify-between gap-2 border-t border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 py-3 text-xs">
      <div>
        {#if step > 1}
          <button
            type="button"
            class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
            onclick={() => (step = (step - 1) as 1 | 2 | 3 | 4)}
          >
            {t.grabberBackBtn}
          </button>
        {/if}
      </div>

      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
          onclick={onClose}
        >
          {t.cancelBtn}
        </button>

        {#if step === 1}
          <button
            type="button"
            disabled={scanning || !targetUrl.trim()}
            class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
            onclick={() => void handleScanPage()}
          >
            {scanning ? t.grabberScanning : t.grabberScanBtn}
          </button>
        {:else if step === 2}
          <button
            type="button"
            class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
            onclick={() => {
              selectedUrls = filteredLinks.map((l) => l.url);
              step = 3;
            }}
          >
            {t.grabberNextBtn}
          </button>
        {:else if step === 3}
          <button
            type="button"
            disabled={selectedUrls.length === 0}
            class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
            onclick={() => (step = 4)}
          >
            {t.grabberNextBtn}
          </button>
        {:else}
          <button
            type="button"
            disabled={submitting || selectedUrls.length === 0}
            class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-seg-done)] px-4 py-1.5 font-semibold text-white hover:opacity-90 disabled:opacity-50"
            onclick={() => void handleEnqueueSelected()}
          >
            {submitting ? t.grabberEnqueuing : `${t.grabberEnqueueBtn} (${selectedUrls.length})`}
          </button>
        {/if}
      </div>
    </div>
  </div>
</div>
