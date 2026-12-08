<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { save as saveFileDialog } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  ArrowRightLeft,
  Check,
  Copy,
  Download,
  GitCompareArrows,
  Loader2,
  Pin,
  X,
} from "@lucide/vue";
import ResponseDiffModal from "@/components/response/ResponseDiffModal.vue";
import StatusBadge from "@/components/common/StatusBadge.vue";
import {
  formatBytes,
  formatDuration,
  suggestDownloadFilename,
} from "@/composables/useFormatters";
import { toast } from "@/composables/useToast";
import {
  cancelHttpRequest,
  downloadHttpResponse,
  saveResponseBody,
} from "@/services/httpService";
import { IpcError } from "@/services/ipc";
import { useTabsStore } from "@/stores/useTabsStore";
import type { HttpResponseOutput } from "@/types/http";

const props = defineProps<{
  response: HttpResponseOutput;
  getCopyText: () => string;
}>();

interface ActiveDownloadState {
  executionId: string;
  bytesReceived: number;
  totalBytes: number | null;
  bytesPerSec: number;
}

const tabsStore = useTabsStore();
const copied = ref(false);
const diffModalOpen = ref(false);
const downloading = ref(false);
const downloadNote = ref<string | null>(null);
const downloadNoteError = ref(false);
const activeDownload = ref<ActiveDownloadState | null>(null);
let copyResetTimer: ReturnType<typeof setTimeout> | null = null;
let noteResetTimer: ReturnType<typeof setTimeout> | null = null;

function scheduleNoteReset(delayMs: number): void {
  if (noteResetTimer !== null) clearTimeout(noteResetTimer);
  noteResetTimer = setTimeout(() => {
    noteResetTimer = null;
    downloadNote.value = null;
  }, delayMs);
}

onBeforeUnmount(() => {
  if (copyResetTimer !== null) {
    clearTimeout(copyResetTimer);
    copyResetTimer = null;
  }
  if (noteResetTimer !== null) {
    clearTimeout(noteResetTimer);
    noteResetTimer = null;
  }
});

const redirectTooltip = computed(() => {
  if (props.response.redirectChain.length === 0) return "";
  return [...props.response.redirectChain, props.response.finalUrl].join(" → ");
});

const downloadPercent = computed<number | null>(() => {
  const dl = activeDownload.value;
  if (!dl || !dl.totalBytes || dl.totalBytes <= 0) return null;
  return Math.min(100, Math.round((dl.bytesReceived / dl.totalBytes) * 100));
});

function pinCurrentAsBaseline(): void {
  const title = tabsStore.getTabDisplayTitle(tabsStore.activeTab);
  tabsStore.pinBaseline(
    `${title} (${props.response.statusCode})`,
    props.getCopyText(),
  );
  toast.success("Pinned as Diff baseline", title);
}

async function copyResponse(): Promise<void> {
  try {
    await navigator.clipboard.writeText(props.getCopyText());
    copied.value = true;
    toast.success("Response copied to clipboard");
    if (copyResetTimer !== null) clearTimeout(copyResetTimer);
    copyResetTimer = setTimeout(() => {
      copyResetTimer = null;
      copied.value = false;
    }, 1500);
  } catch (err) {
    console.warn("Clipboard write failed:", err);
  }
}

async function cancelActiveDownload(): Promise<void> {
  const execId = activeDownload.value?.executionId;
  if (!execId) return;
  try {
    await cancelHttpRequest(execId);
  } catch (err) {
    console.warn("Cancel download failed:", err);
  }
}

async function downloadResponse(): Promise<void> {
  if (downloading.value) return;
  downloadNote.value = null;
  downloadNoteError.value = false;

  try {
    const defaultPath = suggestDownloadFilename(
      props.response.finalUrl,
      props.response.contentType,
      props.response.suggestedFilename,
    );
    const chosen = await saveFileDialog({ defaultPath });
    if (!chosen) return;

    downloading.value = true;
    if (props.response.isTruncated || props.response.isBinary) {
      const downloadExecutionId = crypto.randomUUID();
      const input = tabsStore.buildRequestInput(tabsStore.activeTab, downloadExecutionId);
      activeDownload.value = {
        executionId: downloadExecutionId,
        bytesReceived: 0,
        totalBytes: props.response.sizeBytes > 0 ? props.response.sizeBytes : null,
        bytesPerSec: 0,
      };

      const out = await downloadHttpResponse(input, chosen, (event) => {
        if (activeDownload.value?.executionId !== downloadExecutionId) return;
        switch (event.type) {
          case "started":
            activeDownload.value = {
              executionId: downloadExecutionId,
              bytesReceived: 0,
              totalBytes: event.totalBytes,
              bytesPerSec: 0,
            };
            break;
          case "progress":
            activeDownload.value = {
              executionId: downloadExecutionId,
              bytesReceived: event.bytesReceived,
              totalBytes: event.totalBytes,
              bytesPerSec: event.bytesPerSec,
            };
            break;
        }
      });
      downloadNote.value = `Saved ${formatBytes(out.bytesWritten)} (${formatDuration(out.totalMs)})`;
    } else {
      const bytes = await saveResponseBody(chosen, props.getCopyText());
      downloadNote.value = `Saved ${formatBytes(bytes)}`;
    }

    scheduleNoteReset(3500);
  } catch (err) {
    if (err instanceof IpcError && err.code === "CANCELLED") {
      downloadNote.value = "Download cancelled";
      downloadNoteError.value = false;
      scheduleNoteReset(2500);
    } else {
      downloadNote.value = err instanceof Error ? err.message : "Download failed";
      downloadNoteError.value = true;
    }
  } finally {
    downloading.value = false;
    activeDownload.value = null;
  }
}

defineExpose({ downloadResponse });
</script>

<template>
  <div class="meta-wrapper">
    <div class="meta-bar">
      <div class="meta-left">
        <StatusBadge
          :status-code="response.statusCode"
          :status-text="response.statusText"
        />

        <span class="meta-chip mono" title="HTTP Protocol">
          {{ response.httpVersion }}
        </span>

        <span
          class="meta-chip mono"
          :title="`Total: ${response.totalMs} ms | TTFB: ${response.ttfbMs} ms`"
        >
          {{ formatDuration(response.totalMs) }}
        </span>

        <span
          class="meta-chip mono"
          :title="
            response.isTruncated
              ? `Previewed ${formatBytes(response.previewBytes)} of ${formatBytes(response.sizeBytes)}`
              : `${response.sizeBytes} bytes`
          "
        >
          {{ formatBytes(response.sizeBytes) }}
        </span>

        <span
          v-if="response.redirectChain.length > 0"
          class="meta-chip redirect-chip mono"
          :title="redirectTooltip"
        >
          <ArrowRightLeft :size="11" />
          {{ response.redirectChain.length }}
          {{ response.redirectChain.length === 1 ? "redirect" : "redirects" }}
        </span>

        <span
          v-if="response.isInsecureHttp"
          class="meta-chip warn-chip"
          :title="response.securityWarning ?? 'Unencrypted HTTP response'"
        >
          <AlertTriangle :size="11" />
          Insecure HTTP
        </span>
      </div>

      <div class="meta-right">
        <span
          v-if="downloadNote"
          class="download-note mono"
          :class="{ 'download-err': downloadNoteError }"
        >
          {{ downloadNote }}
        </span>

        <button
          v-if="!response.isBinary"
          type="button"
          class="btn btn-ghost action-btn"
          title="Pin this response as Diff baseline"
          @click="pinCurrentAsBaseline"
        >
          <Pin :size="13" />
          <span>Pin</span>
        </button>

        <button
          v-if="!response.isBinary"
          type="button"
          class="btn btn-ghost action-btn"
          title="Compare response against Pinned Baseline or another Tab"
          @click="diffModalOpen = true"
        >
          <GitCompareArrows :size="13" />
          <span>Diff</span>
        </button>

        <button
          v-if="!response.isBinary"
          type="button"
          class="btn btn-ghost action-btn"
          title="Copy response body"
          @click="copyResponse"
        >
          <Check v-if="copied" :size="13" class="ok-icon" />
          <Copy v-else :size="13" />
          <span>{{ copied ? "Copied" : "Copy" }}</span>
        </button>

        <button
          type="button"
          class="btn btn-ghost action-btn"
          :disabled="downloading"
          :title="
            response.isTruncated || response.isBinary
              ? 'Stream full response directly to disk'
              : 'Save response to file'
          "
          @click="downloadResponse"
        >
          <Loader2 v-if="downloading" :size="13" class="spin" />
          <Download v-else :size="13" />
          <span>{{ response.isTruncated ? "Download Full" : "Save" }}</span>
        </button>
      </div>
    </div>

    <!-- Live Streaming Download Progress Strip -->
    <div v-if="activeDownload" class="dl-progress-strip">
      <div class="dl-info mono">
        <span class="dl-label">Downloading to disk:</span>
        <span>
          {{ formatBytes(activeDownload.bytesReceived) }}
          <template v-if="activeDownload.totalBytes">
            / {{ formatBytes(activeDownload.totalBytes) }}
          </template>
        </span>
        <span v-if="downloadPercent !== null" class="dl-pct">
          ({{ downloadPercent }}%)
        </span>
        <span v-if="activeDownload.bytesPerSec > 0" class="dl-speed">
          · {{ formatBytes(activeDownload.bytesPerSec) }}/s
        </span>
      </div>

      <div class="dl-track">
        <div
          v-if="downloadPercent !== null"
          class="dl-fill"
          :style="{ width: `${downloadPercent}%` }"
        />
        <div v-else class="dl-fill dl-indeterminate" />
      </div>

      <button
        type="button"
        class="btn btn-danger dl-cancel-btn"
        title="Cancel download and remove partial file"
        @click="cancelActiveDownload"
      >
        <X :size="12" />
        <span>Cancel</span>
      </button>
    </div>
    <ResponseDiffModal
      :open="diffModalOpen"
      :current-text="diffModalOpen ? getCopyText() : ''"
      @close="diffModalOpen = false"
    />
  </div>
</template>

<style scoped>
.meta-wrapper {
  display: flex;
  flex-direction: column;
  flex-shrink: 0;
}

.meta-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 36px;
  padding: 4px 10px;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-subtle);
  flex-wrap: wrap;
}

.meta-left,
.meta-right {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.meta-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.redirect-chip {
  color: var(--status-3xx);
}

.warn-chip {
  padding: 1px 6px;
  border-radius: 3px;
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  color: var(--warning-text);
  font-size: 11px;
  font-weight: 600;
}

.action-btn {
  height: 24px;
  padding: 0 8px;
  font-size: 11.5px;
}

.ok-icon {
  color: var(--status-2xx);
}

.download-note {
  font-size: 11px;
  color: var(--status-2xx);
}

.download-err {
  color: var(--danger-text);
}

.dl-progress-strip {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 6px 10px;
  background: var(--bg-elevated);
  border-bottom: 1px solid var(--border-subtle);
  font-size: 11.5px;
}

.dl-info {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--text-primary);
  white-space: nowrap;
}

.dl-label {
  color: var(--text-secondary);
}

.dl-pct {
  color: var(--accent-primary);
  font-weight: 600;
}

.dl-speed {
  color: var(--text-muted);
}

.dl-track {
  flex: 1;
  min-width: 80px;
  height: 5px;
  border-radius: 999px;
  background: var(--bg-app);
  overflow: hidden;
  position: relative;
}

.dl-fill {
  height: 100%;
  background: var(--accent-primary);
  transition: width 80ms linear;
}

.dl-indeterminate {
  width: 35%;
  position: absolute;
  animation: slide 1.1s ease-in-out infinite;
}

.dl-cancel-btn {
  height: 22px;
  padding: 0 7px;
  font-size: 11px;
  flex-shrink: 0;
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

@keyframes slide {
  0% {
    left: -35%;
  }
  100% {
    left: 100%;
  }
}
</style>
