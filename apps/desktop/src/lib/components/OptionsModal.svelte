<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { FORMAT_GROUPS, type FormatPresetId } from '../formats';
  import type { Lang, UiDictionary } from '../i18n';
  import type { ThemePreference } from '../theme';
  import {
    formatBytes,
    type AppInfo,
    type DriveSpaceInfo,
    type IpcEventPayload,
    type ToolStatus,
    type ToolsBootstrapState,
    type ToolsManifest,
  } from '../types';

  type OptionsTab = 'general' | 'connection' | 'browser' | 'tools';

  interface Props {
    lang: Lang;
    theme: ThemePreference;
    oneClickDownload: boolean;
    defaultFormatPreset: FormatPresetId;
    downloadDir: string;
    useCategorySubfolders: boolean;
    maxConnections: number;
    maxConcurrentDownloads: number;
    speedLimitKbps: number;
    autoUpdateTools: boolean;
    autostartEnabled: boolean;
    drives: DriveSpaceInfo[];
    appInfo: AppInfo | null;
    ipcMessages: IpcEventPayload[];
    manifest: ToolsManifest | null;
    toolStatuses: Record<string, ToolStatus>;
    toolsBootstrap: ToolsBootstrapState;
    t: UiDictionary;
    onClose: () => void;
    onSelectLang: (next: Lang) => void;
    onSelectTheme: (next: ThemePreference) => void;
    onToggleOneClick: (checked: boolean) => void;
    onSelectDefaultFormat: (next: string) => void;
    onChangeDownloadDir: (next: string) => void;
    onToggleSubfolders: (checked: boolean) => void;
    onChangeMaxConnections: (n: number) => void;
    onChangeMaxConcurrent: (n: number) => void;
    onChangeSpeedLimitKbps: (kbps: number) => void;
    onToggleAutoUpdateTools: (checked: boolean) => void;
    onToggleAutostart: (checked: boolean) => void;
    onSyncTools: () => void;
    onRefreshBackend: () => void;
  }

  let {
    lang,
    theme,
    oneClickDownload,
    defaultFormatPreset,
    downloadDir,
    useCategorySubfolders,
    maxConnections,
    maxConcurrentDownloads,
    speedLimitKbps,
    autoUpdateTools,
    autostartEnabled,
    drives,
    appInfo,
    ipcMessages,
    manifest,
    toolStatuses,
    toolsBootstrap,
    t,
    onClose,
    onSelectLang,
    onSelectTheme,
    onToggleOneClick,
    onSelectDefaultFormat,
    onChangeDownloadDir,
    onToggleSubfolders,
    onChangeMaxConnections,
    onChangeMaxConcurrent,
    onChangeSpeedLimitKbps,
    onToggleAutoUpdateTools,
    onToggleAutostart,
    onSyncTools,
    onRefreshBackend,
  }: Props = $props();

  let activeTab = $state<OptionsTab>('general');
  let diagCopied = $state(false);
  let errorMsg = $state<string | null>(null);

  const THEME_MODES: ThemePreference[] = ['auto', 'daylight', 'graphite'];
  const CONNECTION_PRESETS = [4, 8, 16, 32];
  const CONCURRENT_PRESETS = [1, 2, 3, 4, 5];
  const LOW_SPACE_BYTES = 30 * 1024 * 1024 * 1024;

  let currentDrive = $derived.by(() => {
    const clean = downloadDir.trim();
    if (clean.length < 2) return null;
    const letter = clean[0].toUpperCase();
    return drives.find((d) => d.letter === letter) ?? null;
  });

  async function handleBrowseFolder() {
    errorMsg = null;
    try {
      const picked = await invoke<string | null>('pick_download_folder', {
        initialDir: downloadDir,
      });
      if (picked) {
        onChangeDownloadDir(picked);
      }
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleCopyDiagnostics() {
    errorMsg = null;
    try {
      const report = await invoke<string>('get_diagnostic_report');
      await navigator.clipboard.writeText(report);
      diagCopied = true;
      setTimeout(() => {
        diagCopied = false;
      }, 2400);
    } catch (err) {
      errorMsg = String(err);
    }
  }
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
  role="dialog"
  aria-modal="true"
  aria-labelledby="optionsModalTitle"
>
  <div
    class="flex max-h-[88vh] w-full max-w-2xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-xl"
  >
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <h2 id="optionsModalTitle" class="text-sm font-bold">{t.optionsTitle}</h2>
      <button
        type="button"
        title={t.closeIconLabel}
        aria-label={t.closeIconLabel}
        class="flex h-7 w-7 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] text-[var(--hmdm-text-muted)] transition hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
        onclick={onClose}
      >
        <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
    </div>

    <!-- Tabs -->
    <div class="flex flex-wrap gap-1 border-b border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 pt-2 text-xs">
      {#each [
        ['general', t.tabGeneral],
        ['connection', t.tabConnection],
        ['browser', t.tabBrowser],
        ['tools', t.tabTools],
      ] as [tabId, tabLabel]}
        <button
          type="button"
          class="-mb-px rounded-t-[var(--hmdm-radius-sm)] border px-3 py-1.5 font-semibold transition {activeTab === tabId
            ? 'border-[var(--hmdm-border)] border-b-[var(--hmdm-surface)] bg-[var(--hmdm-surface)] text-[var(--hmdm-accent)]'
            : 'border-transparent text-[var(--hmdm-text-muted)] hover:text-[var(--hmdm-text)]'}"
          onclick={() => (activeTab = tabId as OptionsTab)}
        >
          {tabLabel}
        </button>
      {/each}
    </div>

    <div class="space-y-3 overflow-y-auto p-4 text-xs">
      {#if errorMsg}
        <div
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-danger)]"
        >
          {errorMsg}
        </div>
      {/if}

      {#if activeTab === 'general'}
        <!-- Save Folder + Drive Free Space -->
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="font-bold">{t.optDownloadDirLabel}</div>
          <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optDownloadDirDesc}</p>
          <div class="mt-2 flex gap-2">
            <input
              type="text"
              readonly
              dir="ltr"
              value={downloadDir}
              class="min-w-0 flex-1 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            />
            <button
              type="button"
              class="shrink-0 rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-3 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
              onclick={() => void handleBrowseFolder()}
            >
              {t.dlgBrowseBtn}
            </button>
          </div>

          {#if drives.length > 0}
            <div class="mt-2.5 flex flex-wrap items-center gap-1.5 text-[11px]">
              {#each drives as d (d.letter)}
                {@const suggestedPath = `${d.letter}:\\Downloads\\HMDM`}
                <button
                  type="button"
                  class="rounded-[var(--hmdm-radius-sm)] border px-2 py-1 font-medium transition {downloadDir
                    .toUpperCase()
                    .startsWith(`${d.letter}:`)
                    ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
                    : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => onChangeDownloadDir(suggestedPath)}
                >
                  <bdi dir="ltr">{t.optUseDrive} {d.letter}:\ ({formatBytes(d.free_bytes)} {t.dlgFreeSpace})</bdi>
                </button>
              {/each}
            </div>
          {/if}

          {#if currentDrive && currentDrive.free_bytes < LOW_SPACE_BYTES}
            <p class="mt-2 text-[11px] font-semibold text-[var(--hmdm-warning)]">
              ⚠ {t.optLowDiskWarning} (<bdi dir="ltr">{currentDrive.letter}: {formatBytes(currentDrive.free_bytes)}</bdi>)
            </p>
          {/if}
        </div>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={useCategorySubfolders}
            onchange={(e) => onToggleSubfolders((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optSubfoldersLabel}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSubfoldersDesc}</div>
          </div>
        </label>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={oneClickDownload}
            onchange={(e) => onToggleOneClick((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optOneClickTitle}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optOneClickDesc}</div>
          </div>
        </label>

        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <label class="block font-bold" for="optDefaultFormatSelect">{t.optDefaultFormatLabel}</label>
          <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optDefaultFormatDesc}</p>
          <select
            id="optDefaultFormatSelect"
            value={defaultFormatPreset}
            onchange={(e) => onSelectDefaultFormat((e.currentTarget as HTMLSelectElement).value)}
            class="mt-2 w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)] focus:border-[var(--hmdm-accent)] focus:outline-none"
          >
            {#each FORMAT_GROUPS as group}
              <optgroup label={lang === 'ar' ? group.arLabel : group.enLabel}>
                {#each group.options as opt}
                  <option value={opt.id}>{lang === 'ar' ? opt.ar : opt.en}</option>
                {/each}
              </optgroup>
            {/each}
          </select>
        </div>

        <div class="grid grid-cols-2 gap-2.5">
          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
            <div class="mb-1.5 text-[11px] font-bold">{t.optThemeLabel}</div>
            <div class="inline-flex w-full overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
              {#each THEME_MODES as mode}
                <button
                  type="button"
                  class="flex-1 px-1.5 py-1 text-[11px] font-semibold transition {theme === mode
                    ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => onSelectTheme(mode)}
                >
                  {mode === 'auto' ? t.themeAuto : mode === 'daylight' ? t.themeDaylight : t.themeGraphite}
                </button>
              {/each}
            </div>
          </div>

          <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5">
            <div class="mb-1.5 text-[11px] font-bold">{t.optLangLabel}</div>
            <div class="inline-flex w-full overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
              <button
                type="button"
                class="flex-1 px-2 py-1 text-[11px] font-semibold transition {lang === 'en'
                  ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                  : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => onSelectLang('en')}
              >
                <bdi dir="ltr">EN</bdi>
              </button>
              <button
                type="button"
                class="flex-1 px-2 py-1 text-[11px] font-semibold transition {lang === 'ar'
                  ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                  : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => onSelectLang('ar')}
              >
                العربية
              </button>
            </div>
          </div>
        </div>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={autostartEnabled}
            onchange={(e) => onToggleAutostart((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optAutostartTitle}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optAutostartDesc}</div>
          </div>
        </label>
      {:else if activeTab === 'connection'}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="font-bold">{t.optConnectionsLabel}</div>
          <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optConnectionsDesc}</p>
          <div class="mt-2.5 inline-flex overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
            {#each CONNECTION_PRESETS as count}
              <button
                type="button"
                class="px-4 py-1.5 text-xs font-bold transition {maxConnections === count
                  ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                  : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => onChangeMaxConnections(count)}
              >
                <bdi dir="ltr">{count}</bdi>
              </button>
            {/each}
          </div>
        </div>

        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="font-bold">{t.optMaxConcurrentLabel}</div>
          <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optMaxConcurrentDesc}</p>
          <div class="mt-2.5 inline-flex overflow-hidden rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]">
            {#each CONCURRENT_PRESETS as count}
              <button
                type="button"
                class="px-4 py-1.5 text-xs font-bold transition {maxConcurrentDownloads === count
                  ? 'bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                  : 'text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => onChangeMaxConcurrent(count)}
              >
                <bdi dir="ltr">{count}</bdi>
              </button>
            {/each}
          </div>
        </div>

        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <label class="block font-bold" for="optSpeedLimitInput">{t.optSpeedLimitLabel}</label>
          <p class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optSpeedLimitDesc}</p>
          <div class="mt-2 flex items-center gap-2">
            <input
              id="optSpeedLimitInput"
              type="number"
              min="0"
              step="128"
              dir="ltr"
              value={speedLimitKbps}
              onchange={(e) => {
                const raw = parseInt((e.currentTarget as HTMLInputElement).value || '0', 10);
                onChangeSpeedLimitKbps(Number.isFinite(raw) && raw > 0 ? raw : 0);
              }}
              class="w-36 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            />
            <span class="text-[11px] text-[var(--hmdm-text-muted)]">{t.optSpeedUnitKbps}</span>
            {#if speedLimitKbps > 0}
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => onChangeSpeedLimitKbps(0)}
              >
                {t.optSpeedUnlimited}
              </button>
            {/if}
          </div>
        </div>
      {:else if activeTab === 'browser'}
        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="mb-1.5 flex items-center justify-between gap-2">
            <div>
              <div class="font-bold">{t.ipcHeading}</div>
              <div class="text-[11px] text-[var(--hmdm-text-muted)]">{t.ipcDesc}</div>
            </div>
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
              onclick={onRefreshBackend}
            >
              {t.refreshBtn}
            </button>
          </div>
          {#if appInfo}
            <p class="mb-2 text-[11px] text-[var(--hmdm-text-muted)]">
              {t.pipeLabel}:
              <code class="rounded bg-[var(--hmdm-surface)] px-1.5 py-0.5 text-[var(--hmdm-accent)]">
                <bdi dir="ltr">{appInfo.pipe_name}</bdi>
              </code>
            </p>
          {/if}
          {#if ipcMessages.length === 0}
            <p class="rounded-[var(--hmdm-radius-sm)] border border-dashed border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] p-3 text-center text-[11px] text-[var(--hmdm-text-muted)]">
              {t.waitingIpc}
            </p>
          {:else}
            <ul class="space-y-1.5">
              {#each ipcMessages as msg}
                <li class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-2.5 py-1.5 text-[11px]">
                  <div class="font-semibold text-[var(--hmdm-seg-done)]">
                    {t.messageFrom}: <bdi dir="ltr">{msg.source}</bdi>
                  </div>
                  {#if msg.tab_url}
                    <div class="truncate text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{msg.tab_url}</bdi>
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {:else if activeTab === 'tools'}
        <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <input
            type="checkbox"
            class="mt-0.5 accent-[var(--hmdm-accent)]"
            checked={autoUpdateTools}
            onchange={(e) => onToggleAutoUpdateTools((e.currentTarget as HTMLInputElement).checked)}
          />
          <div>
            <div class="font-bold">{t.optAutoUpdateToolsTitle}</div>
            <div class="mt-0.5 text-[11px] text-[var(--hmdm-text-muted)]">{t.optAutoUpdateToolsDesc}</div>
          </div>
        </label>

        <div class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
            <div class="font-bold">{t.toolsHeading}</div>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)]"
                onclick={() => void handleCopyDiagnostics()}
              >
                {diagCopied ? t.copyDiagDone : t.copyDiagBtn}
              </button>
              <button
                type="button"
                disabled={toolsBootstrap.phase === 'preparing'}
                class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1 text-[11px] font-semibold hover:bg-[var(--hmdm-surface-hover)] disabled:opacity-55"
                onclick={onSyncTools}
              >
                {toolsBootstrap.phase === 'preparing' ? t.toolsUpdatingBtn : t.toolsUpdateBtn}
              </button>
            </div>
          </div>

          {#if manifest}
            <ul class="space-y-1.5 text-[11px]">
              {#each Object.entries(manifest.tools) as [name, tool]}
                {@const st = toolStatuses[name]}
                <li class="flex items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border-subtle)] bg-[var(--hmdm-surface)] px-2.5 py-1.5">
                  <div>
                    <span class="font-bold"><bdi dir="ltr">{name}</bdi></span>
                    <span class="mx-1 text-[var(--hmdm-text-muted)]">
                      <bdi dir="ltr">{st?.state === 'installed' ? st.version : tool.version}</bdi>
                    </span>
                  </div>
                  <div>
                    {#if st?.state === 'installed'}
                      <span class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] px-1.5 py-0.5 font-semibold text-[var(--hmdm-seg-done)]">
                        {t.toolInstalled}
                      </span>
                    {:else if st?.state === 'corrupted'}
                      <span
                        class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-1.5 py-0.5 font-semibold text-[var(--hmdm-danger)]"
                        title={st.reason}
                      >
                        {t.toolCorrupted}
                      </span>
                    {:else}
                      <span class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[var(--hmdm-text-muted)]">
                        {t.toolMissing}
                      </span>
                    {/if}
                  </div>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="text-[11px] text-[var(--hmdm-text-muted)]">{t.loadingTools}</p>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>
