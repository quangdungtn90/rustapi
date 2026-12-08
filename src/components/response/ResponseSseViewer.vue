<script setup lang="ts">
import { computed, ref } from "vue";
import { Copy, Radio, Search, Square, Trash2 } from "@lucide/vue";
import StatusBadge from "@/components/common/StatusBadge.vue";
import { formatDuration } from "@/composables/useFormatters";
import { toast } from "@/composables/useToast";
import type { SseLogItem } from "@/types/http";

const props = defineProps<{
  status: "idle" | "streaming" | "completed" | "cancelled" | "error";
  statusCode: number | null;
  events: SseLogItem[];
}>();

const emit = defineEmits<{
  stop: [];
  clear: [];
}>();

const filterText = ref("");

const filteredEvents = computed(() => {
  const q = filterText.value.trim().toLowerCase();
  if (!q) return props.events;
  return props.events.filter(
    (e) =>
      e.eventType.toLowerCase().includes(q) ||
      e.data.toLowerCase().includes(q) ||
      (e.id?.toLowerCase().includes(q) ?? false),
  );
});

async function copyAllData(): Promise<void> {
  const combined = filteredEvents.value.map((e) => e.data).join("\n");
  try {
    await navigator.clipboard.writeText(combined);
    toast.success("Copied SSE stream data", `${filteredEvents.value.length} event(s)`);
  } catch (err) {
    toast.error("Copy failed", err instanceof Error ? err.message : String(err));
  }
}
</script>

<template>
  <div class="sse-viewer">
    <div class="sse-toolbar">
      <div class="sse-left">
        <span class="sse-badge" :class="`st-${status}`">
          <Radio :size="12" :class="{ pulse: status === 'streaming' }" />
          <span>
            {{
              status === "streaming"
                ? "Streaming SSE..."
                : status === "completed"
                  ? "SSE Completed"
                  : status === "cancelled"
                    ? "SSE Stopped"
                    : "SSE Stream"
            }}
          </span>
        </span>
        <StatusBadge v-if="statusCode !== null" :status-code="statusCode" status-text="" />
        <span class="sse-count mono">{{ events.length }} events</span>
      </div>

      <div class="sse-right">
        <div class="sse-filter">
          <Search :size="12" class="filter-ico" />
          <input
            v-model="filterText"
            type="text"
            class="filter-input"
            placeholder="Filter events..."
            spellcheck="false"
          />
        </div>

        <button
          v-if="status === 'streaming'"
          type="button"
          class="btn btn-danger btn-sm"
          @click="emit('stop')"
        >
          <Square :size="11" />
          <span>Stop</span>
        </button>

        <button
          v-if="events.length > 0"
          type="button"
          class="btn btn-sm"
          title="Copy all event data"
          @click="copyAllData"
        >
          <Copy :size="12" />
          <span>Copy</span>
        </button>

        <button
          v-if="status !== 'streaming' && events.length > 0"
          type="button"
          class="btn btn-sm"
          title="Clear stream"
          @click="emit('clear')"
        >
          <Trash2 :size="12" />
        </button>
      </div>
    </div>

    <div class="sse-list">
      <div v-if="filteredEvents.length === 0" class="sse-empty">
        {{
          status === "streaming"
            ? "Connected — waiting for Server-Sent Events..."
            : "No SSE events match the current filter."
        }}
      </div>

      <div
        v-for="ev in filteredEvents"
        :key="ev.index"
        class="sse-row"
      >
        <div class="sse-row-meta mono">
          <span class="ev-idx">#{{ ev.index }}</span>
          <span class="ev-type">{{ ev.eventType }}</span>
          <span v-if="ev.id" class="ev-id">id={{ ev.id }}</span>
          <span class="ev-time">+{{ formatDuration(ev.elapsedMs) }}</span>
        </div>
        <pre class="sse-row-data mono">{{ ev.data }}</pre>
      </div>
    </div>
  </div>
</template>

<style scoped>
.sse-viewer {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.sse-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface);
  flex-shrink: 0;
  flex-wrap: wrap;
}

.sse-left,
.sse-right {
  display: flex;
  align-items: center;
  gap: 8px;
}

.sse-badge {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11.5px;
  font-weight: 600;
  background: var(--bg-elevated);
  color: var(--text-secondary);
}

.sse-badge.st-streaming {
  background: rgba(34, 197, 94, 0.14);
  color: var(--status-2xx, #22c55e);
}

.sse-badge.st-completed {
  color: var(--accent-primary);
}

.pulse {
  animation: sse-pulse 1.2s ease-in-out infinite;
}

@keyframes sse-pulse {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.35; }
}

.sse-count {
  font-size: 11.5px;
  color: var(--text-muted);
}

.sse-filter {
  display: flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 7px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-default);
  background: var(--bg-input);
}

.filter-ico {
  color: var(--text-muted);
}

.filter-input {
  width: 140px;
  border: none;
  outline: none;
  background: transparent;
  color: var(--text-primary);
  font-size: 11.5px;
}

.sse-list {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 8px 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.sse-empty {
  padding: 24px;
  text-align: center;
  color: var(--text-muted);
  font-size: 12.5px;
}

.sse-row {
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  overflow: hidden;
}

.sse-row-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 8px;
  font-size: 11px;
  background: var(--bg-elevated);
  border-bottom: 1px solid var(--border-subtle);
}

.ev-idx {
  color: var(--text-muted);
}

.ev-type {
  font-weight: 600;
  color: var(--accent-primary);
}

.ev-id {
  color: var(--text-secondary);
}

.ev-time {
  margin-left: auto;
  color: var(--text-muted);
}

.sse-row-data {
  margin: 0;
  padding: 7px 9px;
  font-size: 12px;
  line-height: 1.45;
  white-space: pre-wrap;
  word-break: break-word;
  color: var(--text-primary);
}

.btn-sm {
  height: 26px;
  padding: 0 8px;
  font-size: 11.5px;
}
</style>
