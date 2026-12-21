<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import type { Lang } from '../i18n';
  import type { DensityPreference, ThemePreference } from '../theme';

  interface Props {
    appName?: string;
    version?: string;
    minimizeLabel: string;
    maximizeLabel: string;
    restoreLabel: string;
    closeLabel: string;
    density?: DensityPreference;
    onToggleDensity?: () => void;
    miniWindowOpen?: boolean;
    onToggleMiniWindow?: () => void;
    oneClickDownload?: boolean;
    onToggleOneClick?: () => void;
    formatPresetLabel?: string;
    theme?: ThemePreference;
    onCycleTheme?: () => void;
    lang?: Lang;
    onToggleLang?: () => void;
    densityLabel?: string;
    miniWindowLabel?: string;
    oneClickLabel?: string;
    themeLabel?: string;
    langLabel?: string;
  }

  let {
    appName = 'HMDM',
    version = '0.3.0',
    minimizeLabel,
    maximizeLabel,
    restoreLabel,
    closeLabel,
    density = 'comfortable',
    onToggleDensity,
    miniWindowOpen = false,
    onToggleMiniWindow,
    oneClickDownload = true,
    onToggleOneClick,
    formatPresetLabel,
    theme = 'auto',
    onCycleTheme,
    lang = 'en',
    onToggleLang,
    densityLabel,
    miniWindowLabel,
    oneClickLabel,
    themeLabel,
    langLabel,
  }: Props = $props();

  let maximized = $state(false);
  const win = getCurrentWindow();

  let resolvedDensityTip = $derived(
    densityLabel ?? (density === 'compact' ? 'Compact Density (Click for Comfortable)' : 'Comfortable Density (Click for Compact)')
  );
  let resolvedMiniTip = $derived(miniWindowLabel ?? 'Mini Status Window');
  let resolvedOneClickTip = $derived(
    oneClickLabel
      ? `${oneClickLabel} (${oneClickDownload ? 'ON' : 'OFF'}${formatPresetLabel ? ` · ${formatPresetLabel}` : ''})`
      : oneClickDownload
        ? `1-Click Instant: ON${formatPresetLabel ? ` · ${formatPresetLabel}` : ''}`
        : '1-Click Instant: OFF'
  );
  let resolvedThemeTip = $derived(
    themeLabel ?? `Theme: ${theme === 'graphite' ? 'Graphite' : theme === 'daylight' ? 'Daylight' : 'Auto'}`
  );
  let resolvedLangTip = $derived(langLabel ?? (lang === 'ar' ? 'Switch to English' : 'التبديل للعربية'));

  let hasQuickActions = $derived(
    Boolean(onToggleOneClick || onToggleMiniWindow || onToggleDensity || onCycleTheme || onToggleLang)
  );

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
  class="flex h-10 shrink-0 select-none items-center justify-between border-b border-[var(--hmdm-border)] bg-[var(--hmdm-surface)]"
>
  <div
    class="flex h-full min-w-0 flex-1 items-center gap-2 px-3"
    data-tauri-drag-region
  >
    <img
      src="/hmdm-logo.png"
      alt="HMDM"
      class="pointer-events-none h-7 w-7 shrink-0 rounded-full object-cover ring-1 ring-[var(--hmdm-accent)]/35"
    />
    <span class="pointer-events-none truncate text-xs font-bold tracking-tight text-[var(--hmdm-text)]">
      <bdi dir="ltr">{appName}</bdi>
    </span>
    <span
      class="pointer-events-none rounded-[4px] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold leading-none text-[var(--hmdm-text-muted)]"
    >
      <bdi dir="ltr">v{version}</bdi>
    </span>
  </div>

  {#if hasQuickActions}
    <div class="flex h-full shrink-0 items-center gap-1 px-2">
      {#if onToggleOneClick}
        <button
          type="button"
          title={resolvedOneClickTip}
          aria-label={resolvedOneClickTip}
          class="inline-flex h-6 items-center gap-1 rounded-[var(--hmdm-radius-sm)] border px-2 text-[10px] font-semibold transition {oneClickDownload
            ? 'border-[var(--hmdm-seg-done-border)] bg-[var(--hmdm-seg-done-soft)] text-[var(--hmdm-seg-done)]'
            : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]'}"
          onclick={onToggleOneClick}
        >
          <svg class="h-3 w-3 shrink-0" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path d="M9.2 1.8L3.8 8.7h4l-1 5.5 5.4-6.9h-4l1-5.5Z" fill="currentColor" />
          </svg>
          <span class="hidden sm:inline">
            <bdi dir="ltr">{oneClickDownload && formatPresetLabel ? `1-Click · ${formatPresetLabel}` : '1-Click'}</bdi>
          </span>
        </button>
      {/if}

      {#if onToggleMiniWindow}
        <button
          type="button"
          title={resolvedMiniTip}
          aria-label={resolvedMiniTip}
          class="flex h-6 w-7 items-center justify-center rounded-[var(--hmdm-radius-sm)] border transition {miniWindowOpen
            ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
            : 'border-transparent text-[var(--hmdm-text-muted)] hover:border-[var(--hmdm-border)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]'}"
          onclick={onToggleMiniWindow}
        >
          <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <rect x="2" y="3" width="12" height="10" rx="1.6" stroke="currentColor" stroke-width="1.3" />
            <rect x="7.5" y="7.5" width="4.8" height="3.8" rx="0.8" fill="currentColor" />
          </svg>
        </button>
      {/if}

      {#if onToggleDensity}
        <button
          type="button"
          title={resolvedDensityTip}
          aria-label={resolvedDensityTip}
          class="flex h-6 w-7 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-transparent text-[var(--hmdm-text-muted)] transition hover:border-[var(--hmdm-border)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
          onclick={onToggleDensity}
        >
          {#if density === 'compact'}
            <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M2.5 4h11M2.5 6.7h11M2.5 9.3h11M2.5 12h11" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
            </svg>
          {:else}
            <svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M2.5 4.2h11M2.5 8h11M2.5 11.8h11" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
            </svg>
          {/if}
        </button>
      {/if}

      {#if onCycleTheme}
        <button
          type="button"
          title={resolvedThemeTip}
          aria-label={resolvedThemeTip}
          class="flex h-6 w-7 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-transparent text-[var(--hmdm-text-muted)] transition hover:border-[var(--hmdm-border)] hover:bg-[var(--hmdm-surface-hover)] hover:text-[var(--hmdm-text)]"
          onclick={onCycleTheme}
        >
          {#if theme === 'graphite'}
            <svg class="h-3.5 w-3.5 text-[var(--hmdm-purple)]" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M12.6 9.8A5.2 5.2 0 0 1 6.2 3.4a5.4 5.4 0 1 0 6.4 6.4Z"
                stroke="currentColor"
                stroke-width="1.35"
                stroke-linejoin="round"
              />
            </svg>
          {:else if theme === 'daylight'}
            <svg class="h-3.5 w-3.5 text-[var(--hmdm-warning)]" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <circle cx="8" cy="8" r="2.7" stroke="currentColor" stroke-width="1.35" />
              <path
                d="M8 2v1.4M8 12.6V14M2 8h1.4M12.6 8H14M3.8 3.8l1 1M11.2 11.2l1 1M12.2 3.8l-1 1M4.8 11.2l-1 1"
                stroke="currentColor"
                stroke-width="1.3"
                stroke-linecap="round"
              />
            </svg>
          {:else}
            <svg class="h-3.5 w-3.5 text-[var(--hmdm-cyan)]" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <circle cx="8" cy="8" r="5.3" stroke="currentColor" stroke-width="1.35" />
              <path d="M8 2.7A5.3 5.3 0 0 1 8 13.3V2.7Z" fill="currentColor" />
            </svg>
          {/if}
        </button>
      {/if}

      {#if onToggleLang}
        <button
          type="button"
          title={resolvedLangTip}
          aria-label={resolvedLangTip}
          class="flex h-6 items-center justify-center rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] px-1.5 text-[10px] font-bold text-[var(--hmdm-text)] transition hover:bg-[var(--hmdm-surface-hover)]"
          onclick={onToggleLang}
        >
          {lang === 'ar' ? 'EN' : 'عربي'}
        </button>
      {/if}

      <span class="mx-0.5 h-4 w-px bg-[var(--hmdm-border)]"></span>
    </div>
  {/if}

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
