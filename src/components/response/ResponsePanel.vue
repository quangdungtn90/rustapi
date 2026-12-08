<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { AlertCircle, AlertTriangle, Loader2, Square } from "@lucide/vue";
import ResponseBodyViewer from "@/components/response/ResponseBodyViewer.vue";
import ResponseCookiesTable from "@/components/response/ResponseCookiesTable.vue";
import ResponseHeadersTable from "@/components/response/ResponseHeadersTable.vue";
import ResponseMetaBar from "@/components/response/ResponseMetaBar.vue";
import ResponseSseViewer from "@/components/response/ResponseSseViewer.vue";
import ResponseTestsPanel from "@/components/response/ResponseTestsPanel.vue";
import { formatBytes } from "@/composables/useFormatters";
import { useTabsStore } from "@/stores/useTabsStore";

type ResponseSubTab = "body" | "headers" | "cookies" | "tests";

const tabsStore = useTabsStore();
const tab = computed(() => tabsStore.activeTab);

const activeSubTab = ref<ResponseSubTab>("body");
const metaBarRef = ref<InstanceType<typeof ResponseMetaBar> | null>(null);
const bodyViewerRef = ref<InstanceType<typeof ResponseBodyViewer> | null>(null);

function getCopyText(): string {
  return bodyViewerRef.value?.getCopyText() ?? tab.value.response?.body ?? "";
}

// Live elapsed timer while a request is in flight
const elapsedMs = ref(0);
let timerHandle: ReturnType<typeof setInterval> | null = null;

function stopElapsedTimer(): void {
  if (timerHandle !== null) {
    clearInterval(timerHandle);
    timerHandle = null;
  }
}

watch(
  () => tab.value.isLoading,
  (loading) => {
    stopElapsedTimer();
    if (loading) {
      const started = performance.now();
      elapsedMs.value = 0;
      timerHandle = setInterval(() => {
        elapsedMs.value = Math.round(performance.now() - started);
      }, 60);
    }
  },
  { immediate: true },
);

onBeforeUnmount(stopElapsedTimer);

const errorHint = computed(() => {
  const code = tab.value.error?.code;
  switch (code) {
    case "TIMEOUT":
      return "The server did not respond before the configured timeout. You can increase Request Timeout under the Settings tab.";
    case "NETWORK_ERROR":
      return "Check DNS resolution, host connectivity, proxy settings, or TLS certificate validity.";
    case "VALIDATION_ERROR":
      return "Verify the URL scheme (http:// or https://), header syntax, and request configuration.";
    case "CANCELLED":
      return "The request was cancelled before completion.";
    default:
      return null;
  }
});

const unresolvedLabel = computed(() =>
  tab.value.unresolvedVariables.map((name) => `{{${name}}}`).join(", "),
);

const loadingHeadline = computed(() => {
  const prog = tab.value.transferProgress;
  if (!prog) return "Sending request...";
  switch (prog.phase) {
    case "uploading":
      return "Uploading binary body...";
    case "headers":
      return prog.statusCode
        ? `Headers received (${prog.statusCode}) — reading body...`
        : "Headers received...";
    case "downloading":
      if (prog.targetFilePath) {
        const name = prog.targetFilePath.split(/[\\/]/).pop() || prog.targetFilePath;
        return `Downloading to ${name}...`;
      }
      return "Streaming response preview...";
    default:
      return "Sending request...";
  }
});

const loadingSubtext = computed<string | null>(() => {
  const prog = tab.value.transferProgress;
  if (!prog) return null;
  if (prog.phase === "uploading") {
    return prog.totalBytes
      ? `${formatBytes(prog.bytesTransferred)} / ${formatBytes(prog.totalBytes)}`
      : `${formatBytes(prog.bytesTransferred)} sent`;
  }
  if (prog.phase === "downloading") {
    const cap = prog.previewCapBytes ?? prog.totalBytes;
    const denom = prog.totalBytes && cap ? Math.min(prog.totalBytes, cap) : cap;
    const sizeText = denom
      ? `${formatBytes(prog.bytesTransferred)} / ${formatBytes(denom)}`
      : `${formatBytes(prog.bytesTransferred)} received`;
    if (prog.bytesPerSec && prog.bytesPerSec > 0) {
      return `${sizeText} · ${formatBytes(prog.bytesPerSec)}/s`;
    }
    return sizeText;
  }
  if (prog.phase === "headers" && prog.ttfbMs !== null) {
    return `TTFB ${prog.ttfbMs} ms`;
  }
  return null;
});

const loadingPercent = computed<number | null>(() => {
  const prog = tab.value.transferProgress;
  if (!prog) return null;
  if (prog.phase === "uploading" && prog.totalBytes && prog.totalBytes > 0) {
    return Math.min(100, Math.round((prog.bytesTransferred / prog.totalBytes) * 100));
  }
  if (prog.phase === "downloading") {
    const cap = prog.previewCapBytes ?? prog.totalBytes;
    const denom = prog.totalBytes && cap ? Math.min(prog.totalBytes, cap) : cap;
    if (denom && denom > 0) {
      return Math.min(100, Math.round((prog.bytesTransferred / denom) * 100));
    }
  }
  return null;
});

const passedAssertionsCount = computed(
  () => tab.value.assertionResults.filter((a) => a.passed).length,
);

const totalTestsCount = computed(
  () => tab.value.assertionResults.length + tab.value.extractedVariables.length,
);

const allTestsPassed = computed(
  () =>
    tab.value.assertionResults.every((a) => a.passed) &&
    tab.value.extractedVariables.every((e) => e.success),
);

function triggerDownload(): void {
  void metaBarRef.value?.downloadResponse();
}
</script>

<template>
  <section class="response-panel">
    <!-- Live SSE Event Stream State -->
    <ResponseSseViewer
      v-if="tab.sseStatus === 'streaming' || tab.sseEvents.length > 0"
      :status="tab.sseStatus"
      :status-code="tab.sseStatusCode"
      :events="tab.sseEvents"
      @stop="tabsStore.cancelRequest()"
      @clear="tabsStore.clearSseEvents()"
    />

    <!-- Loading State -->
    <div v-else-if="tab.isLoading" class="center-state">
      <Loader2 :size="20" class="spin accent-icon" />
      <div class="loading-title">{{ loadingHeadline }}</div>
      <div class="loading-elapsed mono">
        {{ elapsedMs }} ms
        <template v-if="loadingSubtext"> · {{ loadingSubtext }}</template>
        <template v-if="loadingPercent !== null"> ({{ loadingPercent }}%)</template>
      </div>
      <div v-if="loadingPercent !== null" class="transfer-bar-track">
        <div class="transfer-bar-fill" :style="{ width: `${loadingPercent}%` }" />
      </div>
      <button type="button" class="btn btn-danger" @click="tabsStore.cancelRequest()">
        <Square :size="12" />
        <span>Cancel Request</span>
      </button>
    </div>

    <!-- Error State -->
    <div v-else-if="tab.error" class="error-wrapper">
      <div class="error-card">
        <div class="error-head">
          <AlertCircle :size="17" />
          <span class="mono">{{ tab.error.code }}</span>
        </div>
        <p class="error-message mono">{{ tab.error.message }}</p>
        <p v-if="errorHint" class="error-hint">{{ errorHint }}</p>
      </div>
    </div>

    <!-- Response Content -->
    <template v-else-if="tab.response">
      <ResponseMetaBar
        ref="metaBarRef"
        :response="tab.response"
        :get-copy-text="getCopyText"
      />

      <div v-if="tab.unresolvedVariables.length > 0" class="unresolved-banner">
        <AlertTriangle :size="13" />
        <span>
          Unresolved variables:
          <code class="mono">{{ unresolvedLabel }}</code>
          — select or update your active Environment.
        </span>
      </div>

      <div class="resp-subtabs" role="tablist">
        <button
          type="button"
          role="tab"
          class="subtab-btn"
          :class="{ active: activeSubTab === 'body' }"
          @click="activeSubTab = 'body'"
        >
          Body
        </button>
        <button
          type="button"
          role="tab"
          class="subtab-btn"
          :class="{ active: activeSubTab === 'headers' }"
          @click="activeSubTab = 'headers'"
        >
          Headers
          <span class="count-pill mono">{{ tab.response.headers.length }}</span>
        </button>
        <button
          type="button"
          role="tab"
          class="subtab-btn"
          :class="{ active: activeSubTab === 'cookies' }"
          @click="activeSubTab = 'cookies'"
        >
          Cookies
          <span v-if="tab.response.cookies.length > 0" class="count-pill mono">
            {{ tab.response.cookies.length }}
          </span>
        </button>
        <button
          v-if="totalTestsCount > 0"
          type="button"
          role="tab"
          class="subtab-btn"
          :class="{ active: activeSubTab === 'tests' }"
          @click="activeSubTab = 'tests'"
        >
          Tests
          <span
            class="count-pill mono"
            :class="allTestsPassed ? 'tests-pass-pill' : 'tests-fail-pill'"
          >
            {{
              tab.assertionResults.length > 0
                ? `${passedAssertionsCount}/${tab.assertionResults.length}`
                : `${tab.extractedVariables.filter((e) => e.success).length}/${tab.extractedVariables.length}`
            }}
          </span>
        </button>
      </div>

      <ResponseBodyViewer
        v-if="activeSubTab === 'body'"
        ref="bodyViewerRef"
        :response="tab.response"
        @download-full="triggerDownload"
      />
      <ResponseHeadersTable
        v-else-if="activeSubTab === 'headers'"
        :headers="tab.response.headers"
      />
      <ResponseCookiesTable
        v-else-if="activeSubTab === 'cookies'"
        :cookies="tab.response.cookies"
      />
      <ResponseTestsPanel
        v-else
        :assertions="tab.assertionResults"
        :extracted="tab.extractedVariables"
      />
    </template>

    <!-- Initial Empty State -->
    <div v-else class="center-state">
      <div class="empty-title">Ready to send a request</div>
      <div class="shortcuts-grid">
        <span class="kbd mono">Ctrl + Enter</span>
        <span>Send / Cancel Request</span>
        <span class="kbd mono">Ctrl + S</span>
        <span>Save Request to Collection</span>
        <span class="kbd mono">Ctrl + L</span>
        <span>Focus URL Input</span>
        <span class="kbd mono">Ctrl + T</span>
        <span>New Request Tab</span>
        <span class="kbd mono">Ctrl + W</span>
        <span>Close Active Tab</span>
      </div>
    </div>
  </section>
</template>

<style scoped>
.response-panel {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
  background: var(--bg-app);
}

.center-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  flex: 1;
  padding: 20px;
  color: var(--text-secondary);
}

.accent-icon {
  color: var(--accent-primary);
}

.loading-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.loading-elapsed {
  font-size: 12px;
  color: var(--text-muted);
}

.transfer-bar-track {
  width: 240px;
  height: 5px;
  border-radius: 999px;
  background: var(--bg-elevated);
  overflow: hidden;
}

.transfer-bar-fill {
  height: 100%;
  background: var(--accent-primary);
  transition: width 80ms linear;
}

.error-wrapper {
  padding: 18px;
  overflow: auto;
}

.error-card {
  max-width: 680px;
  padding: 14px 16px;
  border-radius: var(--radius-md);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger-text);
}

.error-head {
  display: flex;
  align-items: center;
  gap: 8px;
  font-weight: 700;
  font-size: 13px;
  margin-bottom: 8px;
}

.error-message {
  margin: 0 0 8px;
  font-size: 12px;
  white-space: pre-wrap;
  word-break: break-word;
  color: var(--text-primary);
}

.unresolved-banner {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  font-size: 11.5px;
  color: var(--warning-text);
  background: var(--warning-bg);
  border-bottom: 1px solid var(--warning-border);
  flex-shrink: 0;
}

.error-hint {
  margin: 0;
  font-size: 12px;
  color: var(--text-secondary);
}

.resp-subtabs {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 32px;
  padding: 0 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface);
  flex-shrink: 0;
}

.subtab-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 100%;
  padding: 0 10px;
  border: none;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--text-secondary);
  font-size: 12px;
  font-weight: 500;
}

.subtab-btn:hover {
  color: var(--text-primary);
}

.subtab-btn.active {
  color: var(--text-primary);
  border-bottom-color: var(--accent-primary);
}

.count-pill {
  font-size: 10.5px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--bg-active);
  color: var(--text-primary);
}

.tests-pass-pill {
  background: rgba(34, 197, 94, 0.16);
  color: var(--status-2xx, #22c55e);
}

.tests-fail-pill {
  background: var(--danger-bg);
  color: var(--danger-text);
}

.empty-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-secondary);
  margin-bottom: 4px;
}

.shortcuts-grid {
  display: grid;
  grid-template-columns: auto auto;
  gap: 6px 14px;
  align-items: center;
  font-size: 12px;
  color: var(--text-muted);
}

.kbd {
  padding: 2px 6px;
  border-radius: 3px;
  background: var(--bg-surface);
  border: 1px solid var(--border-default);
  color: var(--text-secondary);
  font-size: 11px;
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}
</style>
