<script setup lang="ts">
import { onBeforeUnmount, ref } from "vue";
import { Play, RefreshCw, Search, Trash2, X } from "@lucide/vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import MethodBadge from "@/components/common/MethodBadge.vue";
import { formatDuration, formatRelativeTime } from "@/composables/useFormatters";
import { useHistoryStore } from "@/stores/useHistoryStore";
import { HTTP_METHODS, type HttpMethod } from "@/types/http";

function getMethodColor(method: HttpMethod): string {
  switch (method) {
    case "GET":
      return "var(--method-get)";
    case "POST":
      return "var(--method-post)";
    case "PUT":
      return "var(--method-put)";
    case "PATCH":
      return "var(--method-patch)";
    case "DELETE":
      return "var(--method-delete)";
    case "HEAD":
      return "var(--method-head)";
    case "OPTIONS":
      return "var(--method-options)";
  }
}

const METHOD_FILTER_OPTIONS: SelectOption[] = [
  { value: "", label: "ALL" },
  ...HTTP_METHODS.map((m) => ({
    value: m,
    label: m,
    color: getMethodColor(m),
  })),
];

const historyStore = useHistoryStore();
const confirmingClear = ref(false);
let confirmTimer: ReturnType<typeof setTimeout> | null = null;

function statusColor(statusCode: number | null): string {
  if (statusCode === null) return "var(--status-5xx)";
  if (statusCode >= 200 && statusCode < 300) return "var(--status-2xx)";
  if (statusCode >= 300 && statusCode < 400) return "var(--status-3xx)";
  if (statusCode >= 400 && statusCode < 500) return "var(--status-4xx)";
  return "var(--status-5xx)";
}

function compactUrl(raw: string): string {
  try {
    const u = new URL(raw);
    const tail = `${u.pathname}${u.search}`;
    return tail === "/" ? u.host : `${u.host}${tail}`;
  } catch {
    return raw;
  }
}

function onClearClick(): void {
  if (!confirmingClear.value) {
    confirmingClear.value = true;
    if (confirmTimer) clearTimeout(confirmTimer);
    confirmTimer = setTimeout(() => {
      confirmingClear.value = false;
    }, 3500);
    return;
  }
  confirmingClear.value = false;
  if (confirmTimer) clearTimeout(confirmTimer);
  void historyStore.clearAll();
}

onBeforeUnmount(() => {
  if (confirmTimer) {
    clearTimeout(confirmTimer);
    confirmTimer = null;
  }
});
</script>

<template>
  <div class="history-panel">
    <div class="panel-header">
      <div class="header-left">
        <span class="panel-title">HISTORY</span>
        <span class="count-badge mono">{{ historyStore.items.length }}</span>
      </div>
      <div class="header-actions">
        <button
          type="button"
          class="icon-btn"
          title="Refresh history"
          @click="historyStore.load()"
        >
          <RefreshCw :size="13" />
        </button>

        <button
          v-if="historyStore.items.length > 0 && !confirmingClear"
          type="button"
          class="icon-btn danger-hover"
          title="Clear all history"
          @click="onClearClick"
        >
          <Trash2 :size="13" />
        </button>

        <button
          v-else-if="confirmingClear"
          type="button"
          class="confirm-clear-btn"
          title="Click again to permanently clear history"
          @click="onClearClick"
        >
          Clear all?
        </button>
      </div>
    </div>

    <div class="filter-bar">
      <div class="search-box">
        <Search :size="13" class="search-icon" />
        <input
          type="text"
          class="search-input"
          :value="historyStore.searchQuery"
          placeholder="Search URL..."
          spellcheck="false"
          @input="historyStore.setSearch(($event.target as HTMLInputElement).value)"
        />
        <button
          v-if="historyStore.searchQuery"
          type="button"
          class="clear-search-btn"
          title="Clear search"
          @click="historyStore.setSearch('')"
        >
          <X :size="12" />
        </button>
      </div>

      <div class="method-filter-wrap">
        <AppSelect
          :model-value="historyStore.methodFilter"
          :options="METHOD_FILTER_OPTIONS"
          size="xs"
          mono
          align="end"
          :match-trigger-width="false"
          aria-label="Filter by HTTP Method"
          @update:model-value="historyStore.setMethodFilter($event)"
        />
      </div>
    </div>

    <div v-if="historyStore.error" class="history-error mono">
      {{ historyStore.error }}
    </div>

    <div class="history-list">
      <div v-if="!historyStore.loading && historyStore.items.length === 0" class="empty-history">
        No requests recorded yet.
      </div>

      <div
        v-for="item in historyStore.items"
        :key="item.id"
        class="history-item"
        :title="item.url"
        @click="historyStore.openHistoryEntry(item.id, false)"
      >
        <div class="item-top">
          <MethodBadge :method="item.method" compact />
          <span class="item-status mono" :style="{ color: statusColor(item.statusCode) }">
            {{ item.statusCode ?? "ERR" }}
          </span>
          <span class="item-duration mono">{{ formatDuration(item.durationMs) }}</span>
          <span class="item-time">{{ formatRelativeTime(item.executedAt) }}</span>
        </div>

        <div class="item-bottom">
          <span class="item-url mono truncate">{{ compactUrl(item.url) }}</span>
          <div class="item-actions">
            <button
              type="button"
              class="mini-btn"
              title="Open & Re-send"
              @click.stop="historyStore.openHistoryEntry(item.id, true)"
            >
              <Play :size="11" />
            </button>
            <button
              type="button"
              class="mini-btn danger-hover"
              title="Delete entry"
              @click.stop="historyStore.removeItem(item.id)"
            >
              <Trash2 :size="11" />
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.history-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  overflow: hidden;
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 36px;
  padding: 0 8px 0 12px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.header-left {
  display: flex;
  align-items: center;
  gap: 6px;
}

.panel-title {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--text-secondary);
}

.count-badge {
  font-size: 10.5px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.confirm-clear-btn {
  height: 22px;
  padding: 0 7px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-sm);
  background: var(--danger-bg);
  color: var(--danger-text);
  font-size: 11px;
  font-weight: 600;
}

.filter-bar {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 6px 8px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.search-box {
  display: flex;
  align-items: center;
  flex: 1;
  min-width: 0;
  height: 26px;
  padding: 0 6px;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  gap: 5px;
}

.search-box:focus-within {
  border-color: var(--border-focus);
}

.search-icon {
  color: var(--text-muted);
  flex-shrink: 0;
}

.search-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  font-size: 12px;
  color: var(--text-primary);
}

.clear-search-btn {
  display: inline-flex;
  align-items: center;
  border: none;
  background: transparent;
  color: var(--text-muted);
  padding: 0;
}

.method-filter-wrap {
  width: 78px;
  flex-shrink: 0;
}

.method-filter-wrap :deep(.app-select-trigger) {
  height: 26px;
  font-size: 11px;
  font-weight: 600;
}

.history-error {
  margin: 6px 8px;
  padding: 6px 8px;
  font-size: 11px;
  color: var(--danger-text);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-sm);
}

.history-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
}

.empty-history {
  padding: 24px 12px;
  text-align: center;
  font-size: 12px;
  color: var(--text-muted);
}

.history-item {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--border-subtle);
  cursor: pointer;
}

.history-item:hover {
  background: var(--bg-hover);
}

.item-top {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 11px;
}

.item-status {
  font-weight: 700;
}

.item-duration {
  color: var(--text-secondary);
}

.item-time {
  margin-left: auto;
  color: var(--text-muted);
  font-size: 10.5px;
}

.item-bottom {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.item-url {
  flex: 1;
  font-size: 11.5px;
  color: var(--text-primary);
}

.item-actions {
  display: none;
  align-items: center;
  gap: 2px;
  flex-shrink: 0;
}

.history-item:hover .item-actions {
  display: flex;
}

.mini-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: none;
  border-radius: 3px;
  background: transparent;
  color: var(--text-secondary);
}

.mini-btn:hover {
  background: var(--bg-active);
  color: var(--text-primary);
}

.danger-hover:hover {
  color: var(--danger-text);
}
</style>
