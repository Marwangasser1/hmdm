<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';

  interface AppInfo {
    name: string;
    arabic_name: string;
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

  let uiMode = $state<'senior' | 'classic'>('senior');
  let appInfo = $state<AppInfo | null>(null);
  let manifest = $state<ToolsManifest | null>(null);
  let toolStatuses = $state<Record<string, ToolStatus>>({});
  let ipcMessages = $state<IpcEventPayload[]>([]);
  let errorMsg = $state<string | null>(null);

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

<main class="min-h-screen bg-slate-950 text-slate-100 p-5">
  <header class="flex flex-wrap items-center justify-between gap-4 border-b border-slate-800 pb-4">
    <div>
      <h1 class="text-2xl font-bold text-emerald-400">HMDM — هاني منسي داونلود مانجر</h1>
      <p class="text-sm text-slate-400">Hany Mansi Download Manager • Phase 0 Live Foundation</p>
    </div>

    <div class="flex items-center gap-2 rounded-lg bg-slate-900 p-1 border border-slate-800">
      <button
        type="button"
        class="rounded-md px-3 py-1.5 text-sm font-semibold transition {uiMode === 'senior'
          ? 'bg-emerald-600 text-white'
          : 'text-slate-300 hover:bg-slate-800'}"
        onclick={() => (uiMode = 'senior')}
      >
        وضع كبار السن (Senior)
      </button>
      <button
        type="button"
        class="rounded-md px-3 py-1.5 text-sm font-semibold transition {uiMode === 'classic'
          ? 'bg-sky-600 text-white'
          : 'text-slate-300 hover:bg-slate-800'}"
        onclick={() => (uiMode = 'classic')}
      >
        الوضع الكلاسيكي (IDM Classic)
      </button>
    </div>
  </header>

  {#if errorMsg}
    <div class="mt-4 rounded-lg border border-rose-500/40 bg-rose-950/50 p-3 text-sm text-rose-200">
      {errorMsg}
    </div>
  {/if}

  <section class="mt-5 grid gap-4 md:grid-cols-2">
    <div class="rounded-xl border border-slate-800 bg-slate-900/70 p-4">
      <div class="flex items-center justify-between">
        <h2 class="text-lg font-bold text-slate-100">اتصال المتصفح (Native Messaging IPC)</h2>
        <button
          type="button"
          class="rounded-md bg-slate-800 px-3 py-1 text-xs font-medium text-slate-200 hover:bg-slate-700"
          onclick={refreshBackendInfo}
        >
          تحديث الحالة
        </button>
      </div>

      {#if appInfo}
        <p class="mt-2 text-xs text-slate-400" dir="ltr">
          Pipe: <code class="text-emerald-300">{appInfo.pipe_name}</code> • v{appInfo.version}
        </p>
      {/if}

      {#if ipcMessages.length === 0}
        <p class="mt-4 rounded-lg border border-dashed border-slate-700 p-4 text-center text-sm text-slate-400">
          في انتظار أول رسالة من إضافة المتصفح أو جسر <code dir="ltr">hmdm-nmh.exe</code>...
        </p>
      {:else}
        <ul class="mt-3 space-y-2">
          {#each ipcMessages as msg}
            <li class="rounded-lg border border-emerald-500/30 bg-emerald-950/30 p-3 text-sm">
              <div class="font-semibold text-emerald-300">
                رسالة من: <span dir="ltr">{msg.source}</span>
              </div>
              {#if msg.tab_url}
                <div class="mt-1 truncate text-xs text-slate-300" dir="ltr">{msg.tab_url}</div>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>

    <div class="rounded-xl border border-slate-800 bg-slate-900/70 p-4">
      <h2 class="text-lg font-bold text-slate-100">الأدوات المعتمدة (tools.json • SHA-256)</h2>
      {#if manifest}
        <ul class="mt-3 space-y-2 text-sm">
          {#each Object.entries(manifest.tools) as [name, tool]}
            {@const st = toolStatuses[name]}
            <li class="flex items-center justify-between gap-2 rounded-lg bg-slate-950/70 px-3 py-2 border border-slate-800">
              <div>
                <span class="font-bold text-amber-300" dir="ltr">{name}</span>
                <span class="mx-2 text-xs text-slate-400" dir="ltr">{tool.version}</span>
              </div>
              <div class="flex items-center gap-2">
                {#if st?.state === 'installed'}
                  <span class="rounded bg-emerald-950/80 border border-emerald-500/40 px-2 py-0.5 text-xs font-medium text-emerald-300">
                    مثبّت وموثّق
                  </span>
                {:else if st?.state === 'corrupted'}
                  <span
                    class="rounded bg-rose-950/80 border border-rose-500/40 px-2 py-0.5 text-xs font-medium text-rose-300"
                    title={st.reason}
                  >
                    تالف
                  </span>
                {:else}
                  <span class="rounded bg-slate-800/80 border border-slate-700 px-2 py-0.5 text-xs font-medium text-slate-300">
                    غير مثبّت
                  </span>
                {/if}
                <span class="font-mono text-xs text-slate-500" dir="ltr">
                  {tool.sha256.slice(0, 12)}…
                </span>
              </div>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="mt-3 text-sm text-slate-400">جاري تحميل قائمة الأدوات...</p>
      {/if}
    </div>
  </section>

  <section class="mt-5 rounded-xl border border-slate-800 bg-slate-900/50 p-4">
    {#if uiMode === 'senior'}
      <div class="text-center py-4">
        <p class="text-xl font-bold text-slate-100">
          الوضع المبسط جاهز — اضغط على زرار "تحميل الفيديو" فوق أي فيديو في المتصفح
        </p>
        <p class="mt-2 text-sm text-slate-400">
          سيتم التحميل تلقائيًا بأفضل جودة متوافقة (H.264 720p MP4) داخل مجلد Videos\HMDM
        </p>
      </div>
    {:else}
      <div class="text-sm text-slate-300">
        <span class="font-bold text-sky-400">IDM Classic Shell:</span> جاهز لربط جدول المهام وشريط الأدوات وشجرة التصنيفات في المرحلة القادمة (v0.1 / v0.2).
      </div>
    {/if}
  </section>
</main>
