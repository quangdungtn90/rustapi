import { defineStore } from "pinia";
import { markRaw, ref } from "vue";
import {
  clearHistory,
  deleteHistoryItem,
  getHistoryDetail,
  listHistory,
} from "@/services/historyService";
import { useTabsStore } from "@/stores/useTabsStore";
import type { HistorySummary } from "@/types/history";
import type { HttpRequestInput } from "@/types/http";

const MAX_IN_MEMORY_HISTORY = 200;

export const useHistoryStore = defineStore("history", () => {
  const items = ref<HistorySummary[]>([]);
  const loading = ref(false);
  const searchQuery = ref("");
  const methodFilter = ref<string>("");
  const error = ref<string | null>(null);

  let searchDebounceTimer: ReturnType<typeof setTimeout> | null = null;
  let subscribed = false;

  function matchesActiveFilters(entry: HistorySummary): boolean {
    if (
      methodFilter.value &&
      entry.method.toUpperCase() !== methodFilter.value.toUpperCase()
    ) {
      return false;
    }
    const q = searchQuery.value.trim().toLowerCase();
    if (q && !entry.url.toLowerCase().includes(q)) {
      return false;
    }
    return true;
  }

  function ensureSubscribed(): void {
    if (subscribed) return;
    subscribed = true;
    const tabsStore = useTabsStore();
    tabsStore.onHistoryRecorded((entry) => {
      if (matchesActiveFilters(entry)) {
        const next = [markRaw(entry), ...items.value.filter((i) => i.id !== entry.id)];
        items.value =
          next.length > MAX_IN_MEMORY_HISTORY ? next.slice(0, MAX_IN_MEMORY_HISTORY) : next;
      }
    });
  }

  async function load(): Promise<void> {
    ensureSubscribed();
    loading.value = true;
    error.value = null;
    try {
      const rows = await listHistory({
        search: searchQuery.value.trim() || null,
        method: methodFilter.value || null,
        limit: MAX_IN_MEMORY_HISTORY,
        offset: 0,
      });
      items.value = rows.map((row) => markRaw(row));
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    } finally {
      loading.value = false;
    }
  }

  function setSearch(next: string): void {
    searchQuery.value = next;
    if (searchDebounceTimer) {
      clearTimeout(searchDebounceTimer);
    }
    searchDebounceTimer = setTimeout(() => {
      void load();
    }, 180);
  }

  function setMethodFilter(next: string): void {
    methodFilter.value = next;
    void load();
  }

  async function openHistoryEntry(id: string, autoSend = false): Promise<void> {
    const tabsStore = useTabsStore();
    try {
      const detail = await getHistoryDetail(id);
      const snapshot = JSON.parse(detail.requestSnapshotJson) as HttpRequestInput;
      const tab = tabsStore.openRequestInNewTab(snapshot);
      if (autoSend) {
        void tabsStore.sendRequest(tab.id);
      }
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    }
  }

  async function removeItem(id: string): Promise<void> {
    try {
      await deleteHistoryItem(id);
      items.value = items.value.filter((i) => i.id !== id);
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    }
  }

  async function clearAll(): Promise<void> {
    try {
      await clearHistory();
      items.value = [];
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    }
  }

  return {
    items,
    loading,
    searchQuery,
    methodFilter,
    error,
    load,
    setSearch,
    setMethodFilter,
    openHistoryEntry,
    removeItem,
    clearAll,
  };
});
