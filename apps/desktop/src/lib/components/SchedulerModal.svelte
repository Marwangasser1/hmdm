<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { UiDictionary } from '../i18n';
  import type { PostActionId, QueueRecord } from '../types';

  interface Props {
    t: UiDictionary;
    onClose: () => void;
    onQueuesChanged?: (queues: QueueRecord[]) => void;
  }

  let { t, onClose, onQueuesChanged }: Props = $props();

  let queues = $state<QueueRecord[]>([]);
  let selectedId = $state<string>('main');
  let draft = $state<QueueRecord>({
    id: 'main',
    name: 'Main Queue',
    max_concurrent: 3,
    schedule_enabled: false,
    start_time: '01:00',
    stop_time: '06:00',
    post_action: 'none',
    days_mask: 127,
    retry_count: 3,
    move_failed_to_end: true,
  });

  let loading = $state(false);
  let saving = $state(false);
  let savedNotice = $state(false);
  let errorMsg = $state<string | null>(null);

  let weekdayLabels = $derived([
    t.schedulerDaySun,
    t.schedulerDayMon,
    t.schedulerDayTue,
    t.schedulerDayWed,
    t.schedulerDayThu,
    t.schedulerDayFri,
    t.schedulerDaySat,
  ]);

  let postActionOptions = $derived<[PostActionId, string][]>([
    ['none', t.postActionNone],
    ['lock', t.postActionLock],
    ['sleep', t.postActionSleep],
    ['hibernate', t.postActionHibernate],
    ['shutdown', t.postActionShutdown],
  ]);

  let isOvernight = $derived(
    Boolean(
      draft.schedule_enabled &&
        draft.start_time &&
        draft.stop_time &&
        draft.stop_time < draft.start_time
    )
  );

  function selectQueue(q: QueueRecord) {
    selectedId = q.id;
    draft = {
      ...q,
      start_time: q.start_time ?? '01:00',
      stop_time: q.stop_time ?? '06:00',
      post_action: q.post_action ?? 'none',
    };
    savedNotice = false;
  }

  async function loadQueues() {
    loading = true;
    errorMsg = null;
    try {
      const list = await invoke<QueueRecord[]>('list_queues');
      if (list.length > 0) {
        queues = list;
        const found = list.find((q) => q.id === selectedId) ?? list[0];
        selectQueue(found);
        onQueuesChanged?.(list);
      } else {
        const fallback: QueueRecord = {
          id: 'main',
          name: t.dlgMainQueueDefault,
          max_concurrent: 3,
          schedule_enabled: false,
          start_time: '01:00',
          stop_time: '06:00',
          post_action: 'none',
          days_mask: 127,
          retry_count: 3,
          move_failed_to_end: true,
        };
        queues = [fallback];
        selectQueue(fallback);
      }
    } catch (err) {
      errorMsg = String(err);
    } finally {
      loading = false;
    }
  }

  function handleNewQueue() {
    const id = `queue_${Date.now()}`;
    const created: QueueRecord = {
      id,
      name: `Queue ${queues.length + 1}`,
      max_concurrent: 2,
      schedule_enabled: false,
      start_time: '02:00',
      stop_time: '07:00',
      post_action: 'none',
      days_mask: 127,
      retry_count: 3,
      move_failed_to_end: true,
    };
    queues = [...queues, created];
    selectQueue(created);
  }

  function toggleDayBit(dayIndex: number) {
    const bit = 1 << dayIndex;
    draft = { ...draft, days_mask: draft.days_mask ^ bit };
  }

  async function handleSaveQueue() {
    saving = true;
    errorMsg = null;
    savedNotice = false;
    try {
      const payload: QueueRecord = {
        ...draft,
        name: draft.name.trim() || 'Queue',
        max_concurrent: Math.max(1, Math.min(10, draft.max_concurrent || 1)),
        retry_count: Math.max(0, Math.min(20, draft.retry_count || 0)),
        post_action: draft.post_action === 'none' ? null : draft.post_action,
      };
      const saved = await invoke<QueueRecord>('upsert_queue', { queue: payload });
      const exists = queues.some((q) => q.id === saved.id);
      queues = exists ? queues.map((q) => (q.id === saved.id ? saved : q)) : [...queues, saved];
      selectQueue(saved);
      onQueuesChanged?.(queues);
      savedNotice = true;
      setTimeout(() => {
        savedNotice = false;
      }, 2000);
    } catch (err) {
      errorMsg = String(err);
    } finally {
      saving = false;
    }
  }

  async function handleDeleteQueue(id: string) {
    if (id === 'main') return;
    errorMsg = null;
    try {
      await invoke('delete_queue', { queueId: id });
      queues = queues.filter((q) => q.id !== id);
      if (queues.length > 0) selectQueue(queues[0]);
      onQueuesChanged?.(queues);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleStartQueue(id: string) {
    errorMsg = null;
    try {
      await invoke('start_queue', { queueId: id });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleStopQueue(id: string) {
    errorMsg = null;
    try {
      await invoke('stop_queue', { queueId: id });
    } catch (err) {
      errorMsg = String(err);
    }
  }

  onMount(() => {
    void loadQueues();
  });
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[1px]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="schedulerModalTitle"
>
  <div
    class="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-[var(--hmdm-radius)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] shadow-2xl"
  >
    <!-- Header -->
    <div class="flex items-center justify-between border-b border-[var(--hmdm-border)] px-4 py-3">
      <h2 id="schedulerModalTitle" class="text-sm font-bold">{t.schedulerTitle}</h2>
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

    {#if errorMsg}
      <div class="mx-4 mt-3 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-3 py-2 text-[11px] text-[var(--hmdm-danger)]">
        {errorMsg}
      </div>
    {/if}

    <!-- Split Layout -->
    <div class="grid min-h-0 flex-1 overflow-hidden md:grid-cols-3">
      <!-- Left: Queues List -->
      <aside class="flex flex-col border-b border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3 text-xs md:border-b-0 md:border-e">
        <div class="mb-2 flex items-center justify-between">
          <span class="text-[11px] font-bold uppercase text-[var(--hmdm-text-muted)]">
            {t.schedulerQueuesHeading}
          </span>
          <button
            type="button"
            class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-2 py-0.5 text-[10px] font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)]"
            onclick={handleNewQueue}
          >
            {t.schedulerNewQueueBtn}
          </button>
        </div>

        <ul class="flex-1 space-y-1 overflow-y-auto">
          {#each queues as q (q.id)}
            <li>
              <button
                type="button"
                class="flex w-full items-center justify-between gap-2 rounded-[var(--hmdm-radius-sm)] border px-2.5 py-2 text-start font-semibold transition {selectedId === q.id
                  ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent-soft)] text-[var(--hmdm-accent)]'
                  : 'border-transparent bg-[var(--hmdm-surface)] text-[var(--hmdm-text)] hover:bg-[var(--hmdm-surface-hover)]'}"
                onclick={() => selectQueue(q)}
              >
                <span class="truncate">{q.name}</span>
                {#if q.schedule_enabled}
                  <span class="h-2 w-2 shrink-0 rounded-full bg-[var(--hmdm-seg-done)]"></span>
                {/if}
              </button>
            </li>
          {/each}
        </ul>

        <div class="mt-3 flex flex-col gap-1.5 border-t border-[var(--hmdm-border)] pt-2.5">
          <div class="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              disabled={loading}
              class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-seg-done)] px-2 py-1.5 text-[11px] font-semibold text-white hover:opacity-90 disabled:opacity-45"
              onclick={() => void handleStartQueue(selectedId)}
            >
              ▶ {t.schedulerStartQueueBtn}
            </button>
            <button
              type="button"
              disabled={loading}
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-warning-border)] bg-[var(--hmdm-warning-soft)] px-2 py-1.5 text-[11px] font-semibold text-[var(--hmdm-warning)] hover:opacity-90 disabled:opacity-45"
              onclick={() => void handleStopQueue(selectedId)}
            >
              ■ {t.schedulerStopQueueBtn}
            </button>
          </div>
          {#if selectedId !== 'main'}
            <button
              type="button"
              class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-danger-border)] bg-[var(--hmdm-danger-soft)] px-2 py-1 text-[11px] font-semibold text-[var(--hmdm-danger)] hover:opacity-90"
              onclick={() => void handleDeleteQueue(selectedId)}
            >
              {t.schedulerDeleteQueueBtn}
            </button>
          {/if}
        </div>
      </aside>

      <!-- Right: Queue Editor -->
      <div class="space-y-3 overflow-y-auto p-4 text-xs md:col-span-2">
        <div class="grid gap-3 sm:grid-cols-3">
          <div class="sm:col-span-2">
            <label class="mb-1 block font-bold" for="schedName">{t.schedulerQueueNameLabel}</label>
            <input
              id="schedName"
              type="text"
              bind:value={draft.name}
              class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            />
          </div>
          <div>
            <label class="mb-1 block font-bold" for="schedMaxConc">{t.schedulerMaxConcurrentLabel}</label>
            <input
              id="schedMaxConc"
              type="number"
              min="1"
              max="10"
              dir="ltr"
              bind:value={draft.max_concurrent}
              class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            />
          </div>
        </div>

        <!-- Schedule Window -->
        <div class="space-y-2.5 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-3">
          <label class="flex cursor-pointer items-center gap-2 font-bold">
            <input
              type="checkbox"
              class="accent-[var(--hmdm-accent)]"
              bind:checked={draft.schedule_enabled}
            />
            <span>{t.schedulerEnableToggle}</span>
          </label>

          <div class="grid grid-cols-2 gap-3 {draft.schedule_enabled ? '' : 'opacity-55'}">
            <div>
              <label class="mb-1 block text-[11px] font-semibold" for="schedStart">{t.schedulerStartTimeLabel}</label>
              <input
                id="schedStart"
                type="time"
                dir="ltr"
                disabled={!draft.schedule_enabled}
                bind:value={draft.start_time}
                class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
              />
            </div>
            <div>
              <label class="mb-1 block text-[11px] font-semibold" for="schedStop">{t.schedulerStopTimeLabel}</label>
              <input
                id="schedStop"
                type="time"
                dir="ltr"
                disabled={!draft.schedule_enabled}
                bind:value={draft.stop_time}
                class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
              />
            </div>
          </div>

          {#if isOvernight}
            <p class="text-[11px] font-medium text-[var(--hmdm-cyan)]">🌙 {t.schedulerOvernightHint}</p>
          {/if}

          <!-- 7 Weekday Pill Buttons -->
          <div class={draft.schedule_enabled ? '' : 'opacity-55'}>
            <div class="mb-1.5 text-[11px] font-semibold">{t.schedulerDaysLabel}</div>
            <div class="flex flex-wrap gap-1.5">
              {#each weekdayLabels as label, idx}
                {@const active = Boolean(draft.days_mask & (1 << idx))}
                <button
                  type="button"
                  disabled={!draft.schedule_enabled}
                  class="rounded-full border px-2.5 py-1 text-[11px] font-bold transition {active
                    ? 'border-[var(--hmdm-accent)] bg-[var(--hmdm-accent)] text-[var(--hmdm-accent-text)]'
                    : 'border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] text-[var(--hmdm-text-muted)] hover:bg-[var(--hmdm-surface-hover)]'}"
                  onclick={() => toggleDayBit(idx)}
                >
                  {label}
                </button>
              {/each}
            </div>
          </div>
        </div>

        <!-- Retries + Move Failed + Post-Queue Action -->
        <div class="grid gap-3 sm:grid-cols-2">
          <div>
            <label class="mb-1 block font-bold" for="schedRetry">{t.schedulerRetryLabel}</label>
            <input
              id="schedRetry"
              type="number"
              min="0"
              max="20"
              dir="ltr"
              bind:value={draft.retry_count}
              class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            />
          </div>

          <div>
            <label class="mb-1 block font-bold" for="schedPostAction">{t.schedulerPostActionLabel}</label>
            <select
              id="schedPostAction"
              bind:value={draft.post_action}
              class="w-full rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-2.5 py-1.5 text-xs text-[var(--hmdm-text)]"
            >
              {#each postActionOptions as [id, label]}
                <option value={id}>{label}</option>
              {/each}
            </select>
          </div>
        </div>

        <label class="flex cursor-pointer items-center gap-2 rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface-subtle)] p-2.5 font-semibold">
          <input
            type="checkbox"
            class="accent-[var(--hmdm-accent)]"
            bind:checked={draft.move_failed_to_end}
          />
          <span>{t.schedulerMoveFailedLabel}</span>
        </label>
      </div>
    </div>

    <!-- Footer -->
    <div class="flex items-center justify-between gap-2 border-t border-[var(--hmdm-border)] bg-[var(--hmdm-frame)] px-4 py-3 text-xs">
      <div class="text-[11px] font-semibold text-[var(--hmdm-seg-done)]">
        {#if savedNotice}✓ {t.schedulerSaved}{/if}
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded-[var(--hmdm-radius-sm)] border border-[var(--hmdm-border)] bg-[var(--hmdm-surface)] px-3 py-1.5 font-semibold hover:bg-[var(--hmdm-surface-hover)]"
          onclick={onClose}
        >
          {t.cancelBtn}
        </button>
        <button
          type="button"
          disabled={saving}
          class="rounded-[var(--hmdm-radius-sm)] bg-[var(--hmdm-accent)] px-4 py-1.5 font-semibold text-[var(--hmdm-accent-text)] hover:bg-[var(--hmdm-accent-hover)] disabled:opacity-50"
          onclick={() => void handleSaveQueue()}
        >
          {saving ? t.schedulerSaving : t.schedulerSaveBtn}
        </button>
      </div>
    </div>
  </div>
</div>
