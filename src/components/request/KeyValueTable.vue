<script setup lang="ts">
import { Trash2 } from "@lucide/vue";
import AppCheckbox from "@/components/common/AppCheckbox.vue";
import { createKeyValueRow, type KeyValueRow } from "@/composables/useQuerySync";

const props = withDefaults(
  defineProps<{
    rows: KeyValueRow[];
    keyPlaceholder?: string;
    valuePlaceholder?: string;
  }>(),
  {
    keyPlaceholder: "Key",
    valuePlaceholder: "Value",
  },
);

const emit = defineEmits<{
  (e: "update:rows", rows: KeyValueRow[]): void;
}>();

function ensureTrailingBlank(list: KeyValueRow[]): KeyValueRow[] {
  const last = list[list.length - 1];
  if (!last || last.key !== "" || last.value !== "") {
    return [...list, createKeyValueRow()];
  }
  return list;
}

function updateRow(index: number, patch: Partial<KeyValueRow>): void {
  const next = props.rows.map((row, i) => (i === index ? { ...row, ...patch } : row));
  emit("update:rows", ensureTrailingBlank(next));
}

function removeRow(index: number): void {
  const next = props.rows.filter((_, i) => i !== index);
  emit("update:rows", ensureTrailingBlank(next));
}
</script>

<template>
  <div class="kv-table-wrap">
    <table class="kv-table">
      <thead>
        <tr>
          <th class="col-check"></th>
          <th>{{ keyPlaceholder }}</th>
          <th>{{ valuePlaceholder }}</th>
          <th class="col-action"></th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="(row, idx) in rows"
          :key="row.id"
          :class="{ disabled: !row.enabled && (row.key !== '' || row.value !== '') }"
        >
          <td class="col-check">
            <AppCheckbox
              :model-value="row.enabled"
              :disabled="idx === rows.length - 1 && row.key === '' && row.value === ''"
              aria-label="Enable row"
              @update:model-value="updateRow(idx, { enabled: $event })"
            />
          </td>
          <td>
            <input
              type="text"
              class="cell-input mono"
              :value="row.key"
              :placeholder="keyPlaceholder"
              spellcheck="false"
              @input="updateRow(idx, { key: ($event.target as HTMLInputElement).value })"
            />
          </td>
          <td>
            <input
              type="text"
              class="cell-input mono"
              :value="row.value"
              :placeholder="valuePlaceholder"
              spellcheck="false"
              @input="updateRow(idx, { value: ($event.target as HTMLInputElement).value })"
            />
          </td>
          <td class="col-action">
            <button
              v-if="idx < rows.length - 1 || row.key !== '' || row.value !== ''"
              type="button"
              class="icon-btn del-btn"
              title="Delete row"
              @click="removeRow(idx)"
            >
              <Trash2 :size="13" />
            </button>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.kv-table-wrap {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.kv-table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
}

.kv-table th {
  position: sticky;
  top: 0;
  z-index: 1;
  text-align: left;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: var(--text-secondary);
  background: var(--bg-surface);
  padding: 5px 8px;
  border-bottom: 1px solid var(--border-subtle);
}

.kv-table td {
  padding: 0;
  border-bottom: 1px solid var(--border-subtle);
  border-right: 1px solid var(--border-subtle);
}

.kv-table td:last-child {
  border-right: none;
}

.col-check {
  width: 34px;
  text-align: center;
}

.col-action {
  width: 34px;
  text-align: center;
}

.cell-input {
  width: 100%;
  height: 30px;
  padding: 0 8px;
  border: none;
  outline: none;
  background: transparent;
  font-size: 12px;
  color: var(--text-primary);
}

.cell-input:focus {
  background: var(--bg-input);
  box-shadow: inset 0 0 0 1px var(--border-focus);
}

.cell-input::placeholder {
  color: var(--text-muted);
}

tr.disabled .cell-input {
  color: var(--text-muted);
  text-decoration: line-through;
}

.del-btn {
  width: 24px;
  height: 24px;
}

.del-btn:hover {
  color: var(--danger-text);
}
</style>
