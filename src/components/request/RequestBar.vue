<script setup lang="ts">
import { computed, ref } from "vue";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  Code2,
  Download,
  Radio,
  Save,
  Send,
  Square,
} from "@lucide/vue";
import {
  PopoverContent,
  PopoverPortal,
  PopoverRoot,
  PopoverTrigger,
} from "reka-ui";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import AppTooltip from "@/components/common/AppTooltip.vue";
import CodeSnippetModal from "@/components/common/CodeSnippetModal.vue";
import { isCurlCommand, parseCurlCommand } from "@/composables/useCurlImport";
import { formatShortcut } from "@/composables/usePlatform";
import { isInsecureRemoteHttp } from "@/composables/useQuerySync";
import { toast } from "@/composables/useToast";
import { useSettingsStore } from "@/stores/useSettingsStore";
import { useTabsStore } from "@/stores/useTabsStore";
import { HTTP_METHODS, type HttpMethod } from "@/types/http";

const tabsStore = useTabsStore();
const settingsStore = useSettingsStore();

const urlInputRef = ref<HTMLInputElement | null>(null);
const sendMenuOpen = ref(false);
const codeModalOpen = ref(false);

const tab = computed(() => tabsStore.activeTab);

const showHttpWarning = computed(
  () =>
    settingsStore.settings.warnInsecureHttp &&
    isInsecureRemoteHttp(tab.value.url),
);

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

const METHOD_OPTIONS: SelectOption[] = HTTP_METHODS.map((m) => ({
  value: m,
  label: m,
  color: getMethodColor(m),
}));

const methodColorVar = computed(() => getMethodColor(tab.value.method));

function onMethodChange(value: string): void {
  tab.value.method = value as HttpMethod;
  tabsStore.markDirty(tab.value.id);
}

function onUrlInput(event: Event): void {
  const value = (event.target as HTMLInputElement).value;
  tabsStore.updateUrl(tab.value.id, value);
}

function onUrlPaste(event: ClipboardEvent): void {
  const text = event.clipboardData?.getData("text") ?? "";
  if (!isCurlCommand(text)) return;
  event.preventDefault();
  try {
    const { request, warnings } = parseCurlCommand(text);
    tabsStore.applyRequestSnapshotToTab(tab.value.id, request);
    toast.success(
      "Imported cURL into tab",
      warnings.length > 0
        ? `${request.method} ${request.url} (${warnings.length} warning)`
        : `${request.method} ${request.url}`,
    );
  } catch (err) {
    toast.error(
      "Invalid cURL command",
      err instanceof Error ? err.message : String(err),
    );
  }
}

function onSendAndDownload(): void {
  sendMenuOpen.value = false;
  void tabsStore.sendAndDownload();
}

function onSendAsSse(): void {
  sendMenuOpen.value = false;
  void tabsStore.sendAsSse();
}

function focusUrl(): void {
  urlInputRef.value?.focus();
  urlInputRef.value?.select();
}

defineExpose({ focusUrl });
</script>

<template>
  <div class="request-bar-wrapper">
    <div class="request-bar">
      <div class="method-select-wrap">
        <AppSelect
          :model-value="tab.method"
          :options="METHOD_OPTIONS"
          :trigger-color="methodColorVar"
          size="md"
          mono
          aria-label="HTTP Method"
          @update:model-value="onMethodChange"
        />
      </div>

      <div class="url-box">
        <input
          ref="urlInputRef"
          :value="tab.url"
          type="text"
          class="url-input mono"
          placeholder="https://api.example.com/v1/resource"
          spellcheck="false"
          autocomplete="off"
          @input="onUrlInput"
          @paste="onUrlPaste"
          @keydown.enter.prevent="tabsStore.sendRequest()"
        />
        <span
          v-if="showHttpWarning"
          class="insecure-pill"
          title="Unencrypted HTTP to a remote host — credentials and payloads are transmitted in plaintext"
        >
          <AlertTriangle :size="12" />
          <span>HTTP</span>
        </span>
      </div>

      <AppTooltip text="Generate Code Snippet (cURL, JS, Python, Rust, Go, C#)" side="bottom">
        <button
          type="button"
          class="btn code-btn"
          aria-label="Generate Code Snippet"
          @click="codeModalOpen = true"
        >
          <Code2 :size="14" />
        </button>
      </AppTooltip>

      <AppTooltip
        :text="
          tab.requestId
            ? tab.dirty
              ? 'Save Changes'
              : 'Saved'
            : 'Save to Collection'
        "
        :shortcut="formatShortcut('S')"
        side="bottom"
      >
        <button
          type="button"
          class="btn save-btn"
          :class="{ saved: tab.requestId && !tab.dirty && !tab.isSaving }"
          :disabled="tab.isSaving"
          @click="tabsStore.saveTab()"
        >
          <Check v-if="tab.requestId && !tab.dirty && !tab.isSaving" :size="13" />
          <Save v-else :size="13" />
          <span>{{ tab.isSaving ? "Saving" : tab.requestId && !tab.dirty ? "Saved" : "Save" }}</span>
        </button>
      </AppTooltip>

      <div v-if="!tab.isLoading" class="send-split">
        <AppTooltip text="Send Request" :shortcut="formatShortcut('Enter')" side="bottom">
          <button
            type="button"
            class="btn btn-primary send-btn send-main-btn"
            @click="tabsStore.sendRequest()"
          >
            <Send :size="13" />
            <span>Send</span>
          </button>
        </AppTooltip>

        <PopoverRoot v-model:open="sendMenuOpen">
          <PopoverTrigger as-child>
            <button
              type="button"
              class="btn btn-primary send-chevron-btn"
              title="More send options"
              aria-label="More send options"
            >
              <ChevronDown :size="13" />
            </button>
          </PopoverTrigger>
          <PopoverPortal>
            <PopoverContent
              side="bottom"
              align="end"
              :side-offset="4"
              class="send-menu-popover"
            >
              <button
                type="button"
                class="send-menu-item"
                @click="onSendAndDownload"
              >
                <Download :size="13" />
                <div class="send-menu-text">
                  <span>Send &amp; Download</span>
                  <span class="send-menu-hint">Stream full response directly to disk</span>
                </div>
              </button>
              <button
                type="button"
                class="send-menu-item"
                @click="onSendAsSse"
              >
                <Radio :size="13" />
                <div class="send-menu-text">
                  <span>Send &amp; Stream (SSE)</span>
                  <span class="send-menu-hint">Live text/event-stream viewer (AI/LLM APIs)</span>
                </div>
              </button>
            </PopoverContent>
          </PopoverPortal>
        </PopoverRoot>
      </div>

      <button
        v-else
        type="button"
        class="btn btn-danger send-btn"
        title="Cancel Request (Ctrl+Enter)"
        @click="tabsStore.cancelRequest()"
      >
        <Square :size="12" />
        <span>Cancel</span>
      </button>
    </div>

    <CodeSnippetModal :open="codeModalOpen" @close="codeModalOpen = false" />
  </div>
</template>

<style scoped>
.request-bar-wrapper {
  padding: 8px 10px;
  background: var(--bg-app);
  border-bottom: 1px solid var(--border-subtle);
}

.request-bar {
  display: flex;
  align-items: stretch;
  gap: 6px;
  height: 34px;
}

.method-select-wrap {
  width: 110px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
}

.method-select-wrap :deep(.app-select-trigger) {
  height: 34px;
  font-weight: 700;
  background: var(--bg-surface);
}

.url-box {
  display: flex;
  align-items: center;
  flex: 1;
  min-width: 0;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  padding-right: 6px;
}

.url-box:focus-within {
  border-color: var(--border-focus);
}

.url-input {
  flex: 1;
  min-width: 0;
  height: 100%;
  padding: 0 10px;
  background: transparent;
  border: none;
  outline: none;
  font-size: 12.5px;
  color: var(--text-primary);
}

.url-input::placeholder {
  color: var(--text-muted);
}

.insecure-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 6px;
  border-radius: 3px;
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  color: var(--warning-text);
  font-size: 11px;
  font-weight: 600;
  flex-shrink: 0;
}

.code-btn {
  height: 34px;
  width: 34px;
  padding: 0;
  flex-shrink: 0;
}

.save-btn {
  height: 34px;
  padding: 0 11px;
}

.save-btn.saved {
  color: var(--text-secondary);
}

.send-split {
  display: inline-flex;
  align-items: stretch;
  height: 34px;
  flex-shrink: 0;
}

.send-btn {
  height: 34px;
  min-width: 86px;
  padding: 0 14px;
}

.send-main-btn {
  min-width: 78px;
  padding: 0 12px;
  border-top-right-radius: 0;
  border-bottom-right-radius: 0;
}

.send-chevron-btn {
  height: 34px;
  width: 26px;
  padding: 0;
  border-top-left-radius: 0;
  border-bottom-left-radius: 0;
  border-left: 1px solid rgba(255, 255, 255, 0.2);
}
</style>

<style>
.send-menu-popover {
  z-index: 950;
  min-width: 230px;
  padding: 4px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-lg);
}

.send-menu-item {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  width: 100%;
  padding: 7px 9px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-primary);
  font-size: 12.5px;
  text-align: left;
  cursor: pointer;
}

.send-menu-item:hover {
  background: var(--bg-hover);
}

.send-menu-item svg {
  margin-top: 2px;
  color: var(--accent);
  flex-shrink: 0;
}

.send-menu-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.send-menu-hint {
  font-size: 11px;
  color: var(--text-muted);
}
</style>
