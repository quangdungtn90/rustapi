<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  AlertTriangle,
  ChevronsDownUp,
  ChevronsUpDown,
  Download,
  FileArchive,
  Search,
  WrapText,
} from "@lucide/vue";
import AppTooltip from "@/components/common/AppTooltip.vue";
import AsyncCodeEditor from "@/components/editor/AsyncCodeEditor.vue";
import { formatBytes, tryPrettyJson } from "@/composables/useFormatters";
import { formatShortcut } from "@/composables/usePlatform";
import { useSettingsStore } from "@/stores/useSettingsStore";
import type { HttpResponseOutput } from "@/types/http";

export type BodyViewMode = "pretty" | "raw" | "preview";

const props = defineProps<{
  response: HttpResponseOutput;
}>();

const emit = defineEmits<{
  (e: "download-full"): void;
}>();

const settingsStore = useSettingsStore();
const codeEditorRef = ref<InstanceType<typeof AsyncCodeEditor> | null>(null);
const viewMode = ref<BodyViewMode>("pretty");
const lineWrap = ref(true);
const searchNonce = ref(0);

const prettyResult = computed(() => {
  if (props.response.bodyKind === "json" && !props.response.isTruncated) {
    return tryPrettyJson(props.response.body);
  }
  return { formatted: props.response.body, valid: false };
});

const editorContent = computed(() => {
  if (viewMode.value === "pretty" && prettyResult.value.valid) {
    return prettyResult.value.formatted;
  }
  return props.response.body;
});

const editorLanguage = computed<"json" | "text">(() => {
  if (
    viewMode.value === "pretty" &&
    props.response.bodyKind === "json"
  ) {
    return "json";
  }
  return "text";
});

watch(
  () => props.response.executionId,
  () => {
    if (props.response.isBinary && props.response.binaryPreviewDataUrl) {
      viewMode.value = "preview";
    } else if (props.response.bodyKind === "json") {
      viewMode.value = "pretty";
    } else {
      viewMode.value = "pretty";
    }
  },
  { immediate: true },
);

function openSearch(): void {
  searchNonce.value += 1;
  codeEditorRef.value?.triggerSearch();
}

function getCopyText(): string {
  return editorContent.value;
}

defineExpose({ getCopyText });
</script>

<template>
  <div class="body-viewer">
    <!-- Truncated memory-protection banner -->
    <div v-if="response.isTruncated" class="truncated-banner">
      <div class="banner-left">
        <AlertTriangle :size="14" />
        <span>
          Large response ({{ formatBytes(response.sizeBytes) }}) — showing first
          {{ formatBytes(response.previewBytes) }} to protect memory.
        </span>
      </div>
      <button type="button" class="btn" @click="emit('download-full')">
        <Download :size="12" />
        <span>Download Full Response</span>
      </button>
    </div>

    <!-- Body Mode Toolbar -->
    <div class="viewer-toolbar">
      <div class="mode-group">
        <button
          type="button"
          class="mode-btn"
          :class="{ active: viewMode === 'pretty' }"
          @click="viewMode = 'pretty'"
        >
          Pretty
        </button>
        <button
          type="button"
          class="mode-btn"
          :class="{ active: viewMode === 'raw' }"
          @click="viewMode = 'raw'"
        >
          Raw
        </button>
        <button
          type="button"
          class="mode-btn"
          :class="{ active: viewMode === 'preview' }"
          @click="viewMode = 'preview'"
        >
          Preview
        </button>
      </div>

      <div v-if="viewMode !== 'preview' && !response.isBinary" class="viewer-tools">
        <span v-if="response.contentType" class="mime-pill mono truncate">
          {{ response.contentType.split(";")[0] }}
        </span>

        <template v-if="editorLanguage === 'json'">
          <AppTooltip text="Expand All JSON Nodes" side="bottom">
            <button
              type="button"
              class="tool-btn"
              aria-label="Expand All JSON Nodes"
              @click="codeEditorRef?.triggerUnfoldAll()"
            >
              <ChevronsUpDown :size="13" />
            </button>
          </AppTooltip>

          <AppTooltip text="Collapse All JSON Nodes" side="bottom">
            <button
              type="button"
              class="tool-btn"
              aria-label="Collapse All JSON Nodes"
              @click="codeEditorRef?.triggerFoldAll()"
            >
              <ChevronsDownUp :size="13" />
            </button>
          </AppTooltip>
        </template>

        <AppTooltip text="Toggle Word Wrap" side="bottom">
          <button
            type="button"
            class="tool-btn"
            :class="{ active: lineWrap }"
            aria-label="Toggle Word Wrap"
            @click="lineWrap = !lineWrap"
          >
            <WrapText :size="13" />
          </button>
        </AppTooltip>

        <AppTooltip text="Search in Response" :shortcut="formatShortcut('F')" side="bottom">
          <button
            type="button"
            class="tool-btn"
            aria-label="Search in Response"
            @click="openSearch"
          >
            <Search :size="13" />
          </button>
        </AppTooltip>
      </div>
    </div>

    <!-- Empty body -->
    <div v-if="response.bodyKind === 'empty'" class="empty-state">
      Response body is empty ({{ response.statusCode }} {{ response.statusText }}).
    </div>

    <!-- Binary payload -->
    <div v-else-if="response.isBinary" class="binary-preview">
      <img
        v-if="response.binaryPreviewDataUrl && viewMode === 'preview'"
        :src="response.binaryPreviewDataUrl"
        alt="Binary image response preview"
        class="preview-image"
      />
      <div v-else class="binary-card">
        <FileArchive :size="24" class="binary-icon" />
        <div class="binary-title">Binary Response</div>
        <div class="binary-meta mono">
          {{ response.contentType ?? "application/octet-stream" }} ·
          {{ formatBytes(response.sizeBytes) }}
        </div>
        <button type="button" class="btn btn-primary" @click="emit('download-full')">
          <Download :size="13" />
          <span>Download File</span>
        </button>
      </div>
    </div>

    <!-- Preview mode for HTML / Text / JSON -->
    <div v-else-if="viewMode === 'preview'" class="preview-pane">
      <!-- Strictly sandboxed iframe (sandbox="" disables ALL scripts, forms, popups, and top navigation) -->
      <iframe
        v-if="response.bodyKind === 'html'"
        class="html-sandbox"
        sandbox=""
        :srcdoc="response.body"
        title="Sandboxed HTML Response Preview"
      />
      <pre v-else class="text-preview mono">{{ editorContent }}</pre>
    </div>

    <!-- Pretty / Raw CodeMirror 6 Read-Only Viewer (Lazy-Loaded Syntax Highlighting + Folding + Search) -->
    <div v-else class="editor-wrap">
      <AsyncCodeEditor
        ref="codeEditorRef"
        :model-value="editorContent"
        :language="editorLanguage"
        :read-only="true"
        :theme="settingsStore.settings.theme"
        :line-wrap="lineWrap"
        :search-nonce="searchNonce"
      />
    </div>
  </div>
</template>

<style scoped>
.body-viewer {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.truncated-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 6px 10px;
  background: var(--warning-bg);
  border-bottom: 1px solid var(--warning-border);
  color: var(--warning-text);
  font-size: 12px;
  flex-wrap: wrap;
}

.banner-left {
  display: flex;
  align-items: center;
  gap: 6px;
}

.viewer-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 5px 10px;
  background: var(--bg-app);
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.mode-group {
  display: flex;
  align-items: center;
  gap: 2px;
  background: var(--bg-surface);
  padding: 2px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
}

.mode-btn {
  height: 22px;
  padding: 0 9px;
  border: none;
  border-radius: 3px;
  background: transparent;
  color: var(--text-secondary);
  font-size: 11.5px;
}

.mode-btn:hover {
  color: var(--text-primary);
}

.mode-btn.active {
  background: var(--bg-active);
  color: var(--text-primary);
  font-weight: 600;
}

.viewer-tools {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.mime-pill {
  max-width: 220px;
  font-size: 11px;
  color: var(--text-muted);
}

.tool-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
}

.tool-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tool-btn.active {
  background: var(--bg-elevated);
  border-color: var(--border-default);
  color: var(--accent-primary);
}

.editor-wrap {
  flex: 1;
  min-height: 0;
  padding: 6px 10px 8px;
  display: flex;
  flex-direction: column;
}

.empty-state {
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 1;
  color: var(--text-muted);
  font-size: 12.5px;
}

.binary-preview {
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 1;
  overflow: auto;
  padding: 16px;
}

.preview-image {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  background: repeating-conic-gradient(var(--bg-surface) 0% 25%, var(--bg-elevated) 0% 50%) 50% / 16px 16px;
}

.binary-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 20px 28px;
  background: var(--bg-surface);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-md);
}

.binary-icon {
  color: var(--text-secondary);
}

.binary-title {
  font-weight: 600;
  color: var(--text-primary);
}

.binary-meta {
  font-size: 12px;
  color: var(--text-secondary);
  margin-bottom: 4px;
}

.preview-pane {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.html-sandbox {
  flex: 1;
  width: 100%;
  border: none;
  background: #ffffff;
}

.text-preview {
  flex: 1;
  margin: 0;
  padding: 12px;
  overflow: auto;
  font-size: 12px;
  white-space: pre-wrap;
  word-break: break-word;
  color: var(--text-primary);
}
</style>
