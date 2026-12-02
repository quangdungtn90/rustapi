<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { Check, Copy, Search } from "@lucide/vue";
import { toast } from "@/composables/useToast";
import type { ResponseHeader } from "@/types/http";

const props = defineProps<{
  headers: ResponseHeader[];
}>();

const filterText = ref("");
const copiedIndex = ref<number | null>(null);
let copyResetTimer: ReturnType<typeof setTimeout> | null = null;

const filteredHeaders = computed(() => {
  const q = filterText.value.trim().toLowerCase();
  if (!q) return props.headers;
  return props.headers.filter(
    (h) => h.key.toLowerCase().includes(q) || h.value.toLowerCase().includes(q),
  );
});

async function copyValue(value: string, index: number): Promise<void> {
  try {
    await navigator.clipboard.writeText(value);
    copiedIndex.value = index;
    toast.success("Header value copied");
    if (copyResetTimer !== null) clearTimeout(copyResetTimer);
    copyResetTimer = setTimeout(() => {
      copyResetTimer = null;
      if (copiedIndex.value === index) copiedIndex.value = null;
    }, 1200);
  } catch {
    // ignore
  }
}

onBeforeUnmount(() => {
  if (copyResetTimer !== null) {
    clearTimeout(copyResetTimer);
    copyResetTimer = null;
  }
});
</script>

<template>
  <div class="headers-view">
    <div class="filter-strip">
      <Search :size="13" class="search-icon" />
      <input
        v-model="filterText"
        type="text"
        class="filter-input"
        placeholder="Filter response headers..."
        spellcheck="false"
      />
    </div>

    <div class="table-scroll">
      <table v-if="filteredHeaders.length > 0" class="resp-table">
        <thead>
          <tr>
            <th class="col-key">Header</th>
            <th>Value</th>
            <th class="col-copy"></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(header, idx) in filteredHeaders" :key="`${header.key}-${idx}`">
            <td class="key-cell mono">{{ header.key }}</td>
            <td class="val-cell mono">{{ header.value }}</td>
            <td class="col-copy">
              <button
                type="button"
                class="copy-btn"
                title="Copy header value"
                @click="copyValue(header.value, idx)"
              >
                <Check v-if="copiedIndex === idx" :size="12" class="ok-icon" />
                <Copy v-else :size="12" />
              </button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-else class="empty-msg">No matching headers.</div>
    </div>
  </div>
</template>

<style scoped>
.headers-view {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.filter-strip {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface);
}

.search-icon {
  color: var(--text-muted);
}

.filter-input {
  flex: 1;
  border: none;
  outline: none;
  background: transparent;
  font-size: 12px;
  color: var(--text-primary);
}

.table-scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.resp-table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
}

.resp-table th {
  position: sticky;
  top: 0;
  text-align: left;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  color: var(--text-secondary);
  background: var(--bg-surface);
  padding: 5px 10px;
  border-bottom: 1px solid var(--border-subtle);
}

.resp-table td {
  padding: 5px 10px;
  border-bottom: 1px solid var(--border-subtle);
  font-size: 12px;
  vertical-align: top;
  word-break: break-word;
}

.col-key {
  width: 30%;
}

.col-copy {
  width: 34px;
  text-align: center;
}

.key-cell {
  color: var(--text-secondary);
  font-weight: 600;
}

.val-cell {
  color: var(--text-primary);
}

.copy-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border: none;
  border-radius: 3px;
  background: transparent;
  color: var(--text-muted);
}

.copy-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.ok-icon {
  color: var(--status-2xx);
}

.empty-msg {
  padding: 20px;
  text-align: center;
  color: var(--text-muted);
  font-size: 12px;
}
</style>
