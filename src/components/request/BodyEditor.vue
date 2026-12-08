<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { ChevronsDownUp, ChevronsUpDown, FileUp, Sparkles, Trash2, X } from "@lucide/vue";
import AppCheckbox from "@/components/common/AppCheckbox.vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import AsyncCodeEditor from "@/components/editor/AsyncCodeEditor.vue";
import KeyValueTable from "@/components/request/KeyValueTable.vue";
import { formatBytes } from "@/composables/useFormatters";
import { getFileMetadata } from "@/services/httpService";
import { isTauriRuntime } from "@/services/ipc";
import { useSettingsStore } from "@/stores/useSettingsStore";
import {
  createFormDataRow,
  useTabsStore,
  type BodyMode,
  type FormDataRow,
} from "@/stores/useTabsStore";

const tabsStore = useTabsStore();
const settingsStore = useSettingsStore();

const tab = computed(() => tabsStore.activeTab);
const jsonEditorRef = ref<InstanceType<typeof AsyncCodeEditor> | null>(null);
const jsonError = ref<string | null>(null);
const binaryFileSize = ref<number | null>(null);
const binaryFileMissing = ref(false);

const FORM_KIND_OPTIONS: SelectOption[] = [
  { value: "text", label: "Text" },
  { value: "file", label: "File" },
];

watch(
  () => [tab.value.id, tab.value.bodyMode, tab.value.binaryFilePath] as const,
  async ([, mode, filePath]) => {
    binaryFileSize.value = null;
    binaryFileMissing.value = false;
    if (mode !== "binary" || !filePath.trim() || !isTauriRuntime()) return;
    try {
      const meta = await getFileMetadata(filePath);
      if (tab.value.binaryFilePath === filePath) {
        binaryFileSize.value = meta.sizeBytes;
      }
    } catch {
      if (tab.value.binaryFilePath === filePath) {
        binaryFileMissing.value = true;
      }
    }
  },
  { immediate: true },
);

const BODY_MODES: { value: BodyMode; label: string }[] = [
  { value: "none", label: "None" },
  { value: "json", label: "JSON" },
  { value: "graphql", label: "GraphQL" },
  { value: "text", label: "Text" },
  { value: "formData", label: "Form Data" },
  { value: "urlEncoded", label: "URL Encoded" },
  { value: "binary", label: "Binary" },
];

const TEXT_CONTENT_TYPES = [
  "text/plain; charset=utf-8",
  "application/xml",
  "text/html",
  "text/csv",
  "application/javascript",
];

function setBodyMode(mode: BodyMode): void {
  tab.value.bodyMode = mode;
  tabsStore.markDirty(tab.value.id);
}

function formatJson(): void {
  const raw = tab.value.jsonBody.trim();
  if (!raw) {
    jsonError.value = null;
    return;
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    tab.value.jsonBody = JSON.stringify(parsed, null, 2);
    tabsStore.markDirty(tab.value.id);
    jsonError.value = null;
  } catch (err) {
    jsonError.value = err instanceof Error ? err.message : "Invalid JSON";
  }
}

function onJsonChange(value: string): void {
  tab.value.jsonBody = value;
  tabsStore.markDirty(tab.value.id);
  if (!value.trim()) {
    jsonError.value = null;
    return;
  }
  try {
    JSON.parse(value);
    jsonError.value = null;
  } catch (err) {
    jsonError.value = err instanceof Error ? err.message : "Invalid JSON";
  }
}

function ensureTrailingFormRow(list: FormDataRow[]): FormDataRow[] {
  const last = list[list.length - 1];
  if (!last || last.key !== "" || last.value !== "" || last.filePath !== "") {
    return [...list, createFormDataRow()];
  }
  return list;
}

function updateFormRow(index: number, patch: Partial<FormDataRow>): void {
  const next = tab.value.formDataItems.map((row, i) =>
    i === index ? { ...row, ...patch } : row,
  );
  tab.value.formDataItems = ensureTrailingFormRow(next);
  tabsStore.markDirty(tab.value.id);
}

function removeFormRow(index: number): void {
  const next = tab.value.formDataItems.filter((_, i) => i !== index);
  tab.value.formDataItems = ensureTrailingFormRow(next);
  tabsStore.markDirty(tab.value.id);
}

async function pickFormFile(index: number): Promise<void> {
  try {
    const selected = await openFileDialog({ multiple: false, directory: false });
    if (typeof selected === "string" && selected) {
      updateFormRow(index, { kind: "file", filePath: selected });
    }
  } catch (err) {
    console.warn("File dialog failed:", err);
  }
}

async function pickBinaryFile(): Promise<void> {
  try {
    const selected = await openFileDialog({ multiple: false, directory: false });
    if (typeof selected === "string" && selected) {
      tab.value.binaryFilePath = selected;
      tabsStore.markDirty(tab.value.id);
    }
  } catch (err) {
    console.warn("File dialog failed:", err);
  }
}
</script>

<template>
  <div class="body-editor">
    <div class="body-toolbar">
      <div class="mode-pills" role="radiogroup" aria-label="Request Body Type">
        <button
          v-for="mode in BODY_MODES"
          :key="mode.value"
          type="button"
          class="mode-pill"
          :class="{ active: tab.bodyMode === mode.value }"
          @click="setBodyMode(mode.value)"
        >
          {{ mode.label }}
        </button>
      </div>

      <div class="toolbar-right">
        <template v-if="tab.bodyMode === 'json'">
          <span v-if="jsonError" class="json-err truncate" :title="jsonError">
            Invalid JSON
          </span>
          <button
            type="button"
            class="btn btn-ghost"
            title="Expand All JSON Nodes"
            @click="jsonEditorRef?.triggerUnfoldAll()"
          >
            <ChevronsUpDown :size="13" />
          </button>
          <button
            type="button"
            class="btn btn-ghost"
            title="Collapse All JSON Nodes"
            @click="jsonEditorRef?.triggerFoldAll()"
          >
            <ChevronsDownUp :size="13" />
          </button>
          <button type="button" class="btn btn-ghost" @click="formatJson">
            <Sparkles :size="13" />
            <span>Beautify</span>
          </button>
        </template>

        <template v-else-if="tab.bodyMode === 'text'">
          <div class="ct-select-wrap">
            <AppSelect
              :model-value="tab.textContentType"
              :options="TEXT_CONTENT_TYPES.map((ct) => ({ value: ct, label: ct }))"
              size="xs"
              mono
              align="end"
              aria-label="Text Content-Type"
              @update:model-value="
                tab.textContentType = $event;
                tabsStore.markDirty(tab.id);
              "
            />
          </div>
        </template>
      </div>
    </div>

    <!-- None -->
    <div v-if="tab.bodyMode === 'none'" class="empty-body">
      This request does not have a body.
    </div>

    <!-- JSON -->
    <div v-else-if="tab.bodyMode === 'json'" class="editor-fill">
      <AsyncCodeEditor
        ref="jsonEditorRef"
        :model-value="tab.jsonBody"
        language="json"
        :theme="settingsStore.settings.theme"
        placeholder='{ "key": "value" }'
        @update:model-value="onJsonChange"
      />
    </div>

    <!-- Text -->
    <div v-else-if="tab.bodyMode === 'text'" class="editor-fill">
      <AsyncCodeEditor
        :model-value="tab.textBody"
        language="text"
        :theme="settingsStore.settings.theme"
        placeholder="Enter raw text payload..."
        @update:model-value="(val) => { tab.textBody = val; tabsStore.markDirty(tab.id); }"
      />
    </div>

    <!-- URL Encoded -->
    <KeyValueTable
      v-else-if="tab.bodyMode === 'urlEncoded'"
      :rows="tab.urlEncodedItems"
      key-placeholder="Field"
      value-placeholder="Value"
      @update:rows="(rows) => { tab.urlEncodedItems = rows; tabsStore.markDirty(tab.id); }"
    />

    <!-- GraphQL Split Editor (Query + Variables JSON) -->
    <div v-else-if="tab.bodyMode === 'graphql'" class="graphql-split">
      <div class="gql-pane">
        <div class="gql-pane-label">QUERY</div>
        <textarea
          :value="tab.graphqlQuery"
          class="gql-textarea mono"
          spellcheck="false"
          placeholder="query GetUser($id: ID!) {&#10;  user(id: $id) {&#10;    id&#10;    name&#10;  }&#10;}"
          @input="
            tab.graphqlQuery = ($event.target as HTMLTextAreaElement).value;
            tabsStore.markDirty(tab.id);
          "
        />
      </div>
      <div class="gql-pane">
        <div class="gql-pane-label">VARIABLES (JSON)</div>
        <div class="gql-vars-editor">
          <AsyncCodeEditor
            :model-value="tab.graphqlVariables"
            language="json"
            :theme="settingsStore.settings.theme"
            @update:model-value="
              tab.graphqlVariables = $event;
              tabsStore.markDirty(tab.id);
            "
          />
        </div>
      </div>
    </div>

    <!-- Form Data (Multipart) -->
    <div v-else-if="tab.bodyMode === 'formData'" class="form-table-wrap">
      <table class="form-table">
        <thead>
          <tr>
            <th class="col-check"></th>
            <th class="col-key">Field</th>
            <th class="col-kind">Type</th>
            <th>Value / File</th>
            <th class="col-action"></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(row, idx) in tab.formDataItems" :key="row.id">
            <td class="col-check">
              <AppCheckbox
                :model-value="row.enabled"
                aria-label="Enable form field"
                @update:model-value="updateFormRow(idx, { enabled: $event })"
              />
            </td>
            <td>
              <input
                type="text"
                class="cell-input mono"
                :value="row.key"
                placeholder="field_name"
                spellcheck="false"
                @input="updateFormRow(idx, { key: ($event.target as HTMLInputElement).value })"
              />
            </td>
            <td>
              <div class="kind-select-wrap">
                <AppSelect
                  :model-value="row.kind"
                  :options="FORM_KIND_OPTIONS"
                  size="xs"
                  @update:model-value="updateFormRow(idx, { kind: $event as 'text' | 'file' })"
                />
              </div>
            </td>
            <td>
              <input
                v-if="row.kind === 'text'"
                type="text"
                class="cell-input mono"
                :value="row.value"
                placeholder="Value"
                @input="updateFormRow(idx, { value: ($event.target as HTMLInputElement).value })"
              />
              <div v-else class="file-cell">
                <button type="button" class="btn" @click="pickFormFile(idx)">
                  <FileUp :size="13" />
                  <span>Select File</span>
                </button>
                <span class="file-path mono truncate" :title="row.filePath">
                  {{ row.filePath || "No file selected" }}
                </span>
              </div>
            </td>
            <td class="col-action">
              <button
                v-if="idx < tab.formDataItems.length - 1 || row.key !== ''"
                type="button"
                class="icon-btn"
                title="Delete field"
                @click="removeFormRow(idx)"
              >
                <Trash2 :size="13" />
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <!-- Binary -->
    <div v-else-if="tab.bodyMode === 'binary'" class="binary-panel">
      <div class="binary-row">
        <button type="button" class="btn" @click="pickBinaryFile">
          <FileUp :size="14" />
          <span>Choose File</span>
        </button>
        <span class="file-path mono truncate" :title="tab.binaryFilePath">
          {{ tab.binaryFilePath || "No file selected (streamed directly from disk)" }}
        </span>
        <span v-if="binaryFileSize !== null" class="file-size-badge mono">
          {{ formatBytes(binaryFileSize) }}
        </span>
        <span v-else-if="binaryFileMissing" class="file-missing-badge">
          File not found
        </span>
        <button
          v-if="tab.binaryFilePath"
          type="button"
          class="icon-btn"
          title="Clear file"
          @click="tab.binaryFilePath = ''; tabsStore.markDirty(tab.id)"
        >
          <X :size="14" />
        </button>
      </div>
      <div class="binary-ct">
        <label class="field-label">Content-Type</label>
        <input
          v-model="tab.binaryContentType"
          type="text"
          class="input mono"
          placeholder="application/octet-stream"
          @input="tabsStore.markDirty(tab.id)"
        />
      </div>
    </div>
  </div>
</template>

<style scoped>
.body-editor {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.body-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface);
  flex-wrap: wrap;
}

.mode-pills {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-wrap: wrap;
}

.mode-pill {
  height: 24px;
  padding: 0 9px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-size: 12px;
}

.mode-pill:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.mode-pill.active {
  background: var(--bg-active);
  border-color: var(--border-default);
  color: var(--text-primary);
  font-weight: 600;
}

.toolbar-right {
  display: flex;
  align-items: center;
  gap: 8px;
}

.json-err {
  max-width: 220px;
  font-size: 11px;
  color: var(--danger-text);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  padding: 2px 6px;
  border-radius: 3px;
}

.ct-select-wrap {
  width: 158px;
}

.kind-select-wrap {
  width: 78px;
}

.editor-fill {
  flex: 1;
  min-height: 0;
  padding: 6px 10px 8px;
  display: flex;
  flex-direction: column;
}

.empty-body {
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 1;
  color: var(--text-muted);
  font-size: 12.5px;
}

.form-table-wrap {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.form-table {
  width: 100%;
  border-collapse: collapse;
}

.form-table th {
  text-align: left;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  color: var(--text-secondary);
  background: var(--bg-surface);
  padding: 5px 8px;
  border-bottom: 1px solid var(--border-subtle);
}

.form-table td {
  border-bottom: 1px solid var(--border-subtle);
  border-right: 1px solid var(--border-subtle);
  padding: 0;
}

.col-check,
.col-action {
  width: 34px;
  text-align: center;
}

.col-key {
  width: 28%;
}

.col-kind {
  width: 78px;
}

.cell-input {
  width: 100%;
  height: 30px;
  padding: 0 8px;
  border: none;
  outline: none;
  background: transparent;
  font-size: 12px;
}

.kind-select {
  width: 100%;
  height: 30px;
  padding: 0 6px;
  border: none;
  background: transparent;
  color: var(--text-secondary);
  outline: none;
}

.kind-select option {
  background: var(--bg-surface);
  color: var(--text-primary);
}

.file-cell {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 2px 6px;
}

.file-path {
  font-size: 12px;
  color: var(--text-secondary);
  flex: 1;
  min-width: 0;
}

.file-size-badge {
  font-size: 11px;
  padding: 2px 6px;
  border-radius: 3px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  color: var(--text-primary);
  white-space: nowrap;
}

.file-missing-badge {
  font-size: 11px;
  padding: 2px 6px;
  border-radius: 3px;
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger-text);
  white-space: nowrap;
}

.binary-panel {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  max-width: 560px;
}

.binary-row {
  display: flex;
  align-items: center;
  gap: 10px;
}

.binary-ct {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-width: 300px;
}

.field-label {
  font-size: 12px;
  color: var(--text-secondary);
}

.graphql-split {
  display: grid;
  grid-template-columns: 1.3fr 1fr;
  gap: 8px;
  flex: 1;
  min-height: 0;
  padding: 8px 10px;
  overflow: hidden;
}

.gql-pane {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: var(--bg-input);
}

.gql-pane-label {
  padding: 4px 8px;
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 0.05em;
  color: var(--text-muted);
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-subtle);
}

.gql-textarea {
  flex: 1;
  width: 100%;
  padding: 8px 10px;
  border: none;
  outline: none;
  resize: none;
  background: transparent;
  color: var(--text-primary);
  font-size: 12.5px;
  line-height: 1.5;
}

.gql-vars-editor {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
</style>
