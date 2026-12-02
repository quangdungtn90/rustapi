<script setup lang="ts">
import { computed, ref } from "vue";
import { AlertTriangle, Check, Save, Send, Square } from "@lucide/vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import AppTooltip from "@/components/common/AppTooltip.vue";
import { formatShortcut } from "@/composables/usePlatform";
import { isInsecureRemoteHttp } from "@/composables/useQuerySync";
import { useSettingsStore } from "@/stores/useSettingsStore";
import { useTabsStore } from "@/stores/useTabsStore";
import { HTTP_METHODS, type HttpMethod } from "@/types/http";

const tabsStore = useTabsStore();
const settingsStore = useSettingsStore();

const urlInputRef = ref<HTMLInputElement | null>(null);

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

      <AppTooltip v-if="!tab.isLoading" text="Send Request" :shortcut="formatShortcut('Enter')" side="bottom">
        <button
          type="button"
          class="btn btn-primary send-btn"
          @click="tabsStore.sendRequest()"
        >
          <Send :size="13" />
          <span>Send</span>
        </button>
      </AppTooltip>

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

.save-btn {
  height: 34px;
  padding: 0 11px;
}

.save-btn.saved {
  color: var(--text-secondary);
}

.send-btn {
  height: 34px;
  min-width: 86px;
  padding: 0 14px;
}
</style>
