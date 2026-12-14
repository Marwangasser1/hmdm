<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { DICTIONARY, type Lang } from './lib/i18n';

  interface AppInfo {
    name: string;
    full_name: string;
    version: string;
    pipe_name: string;
  }

  interface ToolEntry {
    version: string;
    archive_type: string;
    url: string;
    sha256: string;
    entrypoint: string;
  }

  interface ToolsManifest {
    schema_version: number;
    tools: Record<string, ToolEntry>;
  }

  interface IpcEventPayload {
    id: number;
    source: string;
    tab_url: string | null;
    timestamp_ms: number;
  }

  type ToolStatus =
    | { state: 'missing' }
    | { state: 'installed'; version: string; entrypoint_path: string }
    | { state: 'corrupted'; version: string; reason: string };

  const LANG_STORAGE_KEY = 'hmdm.lang';

  function loadInitialLang(): Lang {
    try {
      const saved = localStorage.getItem(LANG_STORAGE_KEY);
      if (saved === 'ar' || saved === 'en') return saved;
    } catch {
      // Ignore storage access errors in restricted contexts.
    }
    return 'en';
  }

  let lang = $state<Lang>(loadInitialLang());
  let uiMode = $state<'senior' | 'classic'>('classic');
  let appInfo = $state<AppInfo | null>(null);
  let manifest = $state<ToolsManifest | null>(null);
  let toolStatuses = $state<Record<string, ToolStatus>>({});
  let ipcMessages = $state<IpcEventPayload[]>([]);
  let errorMsg = $state<string | null>(null);

  let t = $derived(DICTIONARY[lang]);

  $effect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
    try {
      localStorage.setItem(LANG_STORAGE_KEY, lang);
    } catch {
      // Ignore storage write errors.
    }
  });

  function mergeIpcEvents(incoming: IpcEventPayload[]) {
    const byId = new Map<number, IpcEventPayload>();
    for (const item of [...incoming, ...ipcMessages]) {
      byId.set(item.id, item);
    }
    ipcMessages = Array.from(byId.values())
      .sort((a, b) => b.id - a.id)
      .slice(0, 12);
  }

  async function refreshBackendInfo() {
    errorMsg = null;
    try {
      const [info, toolsManifest, statuses, recentEvents] = await Promise.all([
        invoke<AppInfo>('get_app_info'),
        invoke<ToolsManifest>('get_tools_manifest'),
        invoke<Record<string, ToolStatus>>('get_tools_status'),
        invoke<IpcEventPayload[]>('get_recent_ipc_events'),
      ]);
      appInfo = info;
      manifest = toolsManifest;
      toolStatuses = statuses;
      mergeIpcEvents(recentEvents);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  onMount(() => {
    void refreshBackendInfo();
    const unlistenPromise = listen<IpcEventPayload>('hmdm://ipc-message', (event) => {
      mergeIpcEvents([event.payload]);
    });
    return () => {
      void unlistenPromise.then((fn) => fn());
    };
  });
</script>

<main class="min-h-screen bg-[#f0f2f5] text-[#1f2328]">
  <header class="border-b border-[#c8ced8] bg-[#ffffff] px-5 py-3 shadow-xs">
    <div class="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-3">
        <div class="flex h-9 w-9 items-center justify-center rounded border border-[#155ca3] bg-[#1a6fc4] text-sm font-bold text-white">
          <bdi dir="ltr">H</bdi>
        </div>
        <div>
          <div class="flex items-center gap-2">
            <h1 class="text-lg font-bold tracking-tight text-[#0f172a]">
              <bdi dir="ltr">{appInfo ? appInfo.name : 'HMDM'}</bdi>
            </h1>
            {#if appInfo}
              <span class="rounded border border-[#d0d7de] bg-[#f6f8fa] px-1.5 py-0.5 text-[11px] font-medium text-[#57606a]">
                <bdi dir="ltr">v{appInfo.version}</bdi>
              </span>
            {/if}
          </div>
          <p class="text-xs text-[#57606a]">{t.subtitle}</p>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <div class="inline-flex overflow-hidden rounded border border-[#c8ced8] bg-[#f6f8fa]" role="group">
          <button
            type="button"
            class="px-2.5 py-1 text-xs font-semibold transition {lang === 'en'
              ? 'bg-[#1a6fc4] text-white'
              : 'text-[#475569] hover:bg-[#e8edf3]'}"
            onclick={() => (lang = 'en')}
          >
            <bdi dir="ltr">EN</bdi>
          </button>
          <button
            type="button"
            class="px-2.5 py-1 text-xs font-semibold transition {lang === 'ar'
              ? 'bg-[#1a6fc4] text-white'
              : 'text-[#475569] hover:bg-[#e8edf3]'}"
            onclick={() => (lang = 'ar')}
          >
            العربية
          </button>
        </div>

        <div class="inline-flex overflow-hidden rounded border border-[#c8ced8] bg-[#f6f8fa]" role="group">
          <button
            type="button"
            class="px-3 py-1 text-xs font-semibold transition {uiMode === 'classic'
              ? 'bg-[#1a6fc4] text-white'
              : 'text-[#475569] hover:bg-[#e8edf3]'}"
            onclick={() => (uiMode = 'classic')}
          >
            {t.classicMode}
          </button>
          <button
            type="button"
            class="px-3 py-1 text-xs font-semibold transition {uiMode === 'senior'
              ? 'bg-[#16a34a] text-white'
              : 'text-[#475569] hover:bg-[#e8edf3]'}"
            onclick={() => (uiMode = 'senior')}
          >
            {t.seniorMode}
          </button>
        </div>
      </div>
    </div>
  </header>

  <div class="mx-auto max-w-5xl p-5">
    {#if errorMsg}
      <div class="mb-4 rounded border border-[#fecaca] bg-[#fef2f2] px-3 py-2.5 text-sm text-[#991b1b]">
        {errorMsg}
      </div>
    {/if}

    <section class="grid gap-4 md:grid-cols-2">
      <div class="rounded border border-[#c8ced8] bg-[#ffffff] p-4 shadow-2xs">
        <div class="flex items-center justify-between border-b border-[#e5e9f0] pb-2.5">
          <h2 class="text-sm font-bold text-[#0f172a]">{t.ipcHeading}</h2>
          <button
            type="button"
            class="rounded border border-[#c8ced8] bg-[#f6f8fa] px-2.5 py-1 text-xs font-semibold text-[#1f2328] hover:bg-[#eaeef3]"
            onclick={refreshBackendInfo}
          >
            {t.refreshBtn}
          </button>
        </div>

        {#if appInfo}
          <p class="mt-2.5 text-xs text-[#57606a]">
            {t.pipeLabel}:
            <code class="rounded bg-[#f6f8fa] px-1.5 py-0.5 text-[11px] text-[#1a6fc4] border border-[#e5e9f0]">
              <bdi dir="ltr">{appInfo.pipe_name}</bdi>
            </code>
          </p>
        {/if}

        {#if ipcMessages.length === 0}
          <p class="mt-3 rounded border border-dashed border-[#c8ced8] bg-[#f8fafc] p-4 text-center text-xs text-[#57606a]">
            {t.waitingIpc}
          </p>
        {:else}
          <ul class="mt-3 space-y-2">
            {#each ipcMessages as msg}
              <li class="rounded border border-[#bbf7d0] bg-[#f0fdf4] px-3 py-2 text-xs">
                <div class="font-semibold text-[#166534]">
                  {t.messageFrom}: <bdi dir="ltr">{msg.source}</bdi>
                </div>
                {#if msg.tab_url}
                  <div class="mt-1 truncate text-[11px] text-[#334155]">
                    <bdi dir="ltr">{msg.tab_url}</bdi>
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      <div class="rounded border border-[#c8ced8] bg-[#ffffff] p-4 shadow-2xs">
        <div class="border-b border-[#e5e9f0] pb-2.5">
          <h2 class="text-sm font-bold text-[#0f172a]">{t.toolsHeading}</h2>
        </div>
        {#if manifest}
          <ul class="mt-3 space-y-2 text-xs">
            {#each Object.entries(manifest.tools) as [name, tool]}
              {@const st = toolStatuses[name]}
              <li class="flex items-center justify-between gap-2 rounded border border-[#e5e9f0] bg-[#f8fafc] px-3 py-2">
                <div class="min-w-0">
                  <span class="font-bold text-[#0f172a]"><bdi dir="ltr">{name}</bdi></span>
                  <span class="mx-1.5 text-[#57606a]"><bdi dir="ltr">{tool.version}</bdi></span>
                </div>
                <div class="flex items-center gap-2 shrink-0">
                  {#if st?.state === 'installed'}
                    <span class="rounded border border-[#bbf7d0] bg-[#f0fdf4] px-2 py-0.5 text-[11px] font-semibold text-[#166534]">
                      {t.toolInstalled}
                    </span>
                  {:else if st?.state === 'corrupted'}
                    <span
                      class="rounded border border-[#fecaca] bg-[#fef2f2] px-2 py-0.5 text-[11px] font-semibold text-[#991b1b]"
                      title={st.reason}
                    >
                      {t.toolCorrupted}
                    </span>
                  {:else}
                    <span class="rounded border border-[#d0d7de] bg-[#ffffff] px-2 py-0.5 text-[11px] font-medium text-[#57606a]">
                      {t.toolMissing}
                    </span>
                  {/if}
                  <span class="font-mono text-[11px] text-[#64748b]">
                    <bdi dir="ltr">{tool.sha256.slice(0, 10)}…</bdi>
                  </span>
                </div>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="mt-3 text-xs text-[#57606a]">{t.loadingTools}</p>
        {/if}
      </div>
    </section>

    <section class="mt-4 rounded border border-[#c8ced8] bg-[#ffffff] p-4 shadow-2xs">
      {#if uiMode === 'senior'}
        <div class="py-2 text-center">
          <p class="text-base font-bold text-[#0f172a]">{t.seniorBannerTitle}</p>
          <p class="mt-1.5 text-xs text-[#57606a]">{t.seniorBannerDesc}</p>
        </div>
      {:else}
        <div class="text-xs text-[#334155]">
          <span class="font-bold text-[#1a6fc4]">{t.classicShellTag}:</span>
          {t.classicShellDesc}
        </div>
      {/if}
    </section>
  </div>
</main>
