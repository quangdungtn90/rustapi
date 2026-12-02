<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import {
  Activity,
  AlertTriangle,
  ArrowDownLeft,
  ArrowUpRight,
  Bookmark,
  Check,
  Copy,
  Info,
  Loader2,
  Plug,
  PlugZap,
  Search,
  Send,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
  Unplug,
  X,
} from "@lucide/vue";
import AppSwitch from "@/components/common/AppSwitch.vue";
import AsyncCodeEditor from "@/components/editor/AsyncCodeEditor.vue";
import SplitPane from "@/components/layout/SplitPane.vue";
import KeyValueTable from "@/components/request/KeyValueTable.vue";
import WsAuthEditor from "@/components/websocket/WsAuthEditor.vue";
import { formatBytes } from "@/composables/useFormatters";
import { stripQueryFromUrl } from "@/composables/useQuerySync";
import { toast } from "@/composables/useToast";
import { useVirtualList } from "@/composables/useVirtualList";
import { useNetworkStore } from "@/stores/useNetworkStore";
import { useSettingsStore } from "@/stores/useSettingsStore";
import {
  useWebSocketStore,
  type WsFilterMode,
  type WsSubTab,
} from "@/stores/useWebSocketStore";
import type { WsLogItem } from "@/types/websocket";

const wsStore = useWebSocketStore();
const settingsStore = useSettingsStore();
const networkStore = useNetworkStore();

const session = computed(() => wsStore.activeSession);
const urlInputRef = ref<HTMLInputElement | null>(null);
const logScrollRef = ref<HTMLDivElement | null>(null);
const composerJsonError = ref<string | null>(null);
const copiedDetail = ref(false);
const savingPreset = ref(false);
const savedPresetAck = ref(false);
let presetAckTimer: ReturnType<typeof setTimeout> | null = null;
let copyDetailTimer: ReturnType<typeof setTimeout> | null = null;

onBeforeUnmount(() => {
  if (presetAckTimer !== null) {
    clearTimeout(presetAckTimer);
    presetAckTimer = null;
  }
  if (copyDetailTimer !== null) {
    clearTimeout(copyDetailTimer);
    copyDetailTimer = null;
  }
});

async function saveCurrentAsPreset(): Promise<void> {
  const s = session.value;
  if (!s.url.trim() || savingPreset.value) return;
  savingPreset.value = true;
  try {
    const subprotocols = s.subprotocolsText
      .split(",")
      .map((p) => p.trim())
      .filter((p) => p.length > 0);
    await networkStore.savePreset({
      name: wsStore.getDisplayTitle(s),
      url: stripQueryFromUrl(s.url),
      queryParams: s.queryParams
        .filter((r) => r.key.trim() !== "")
        .map(({ key, value, enabled }) => ({ key, value, enabled })),
      headers: s.headers
        .filter((r) => r.key.trim() !== "")
        .map(({ key, value, enabled }) => ({ key, value, enabled })),
      auth: s.auth,
      subprotocols,
      verifyTls: effectiveVerifyTls.value,
    });
    savedPresetAck.value = true;
    toast.success("WebSocket preset saved", wsStore.getDisplayTitle(s));
    if (presetAckTimer !== null) clearTimeout(presetAckTimer);
    presetAckTimer = setTimeout(() => {
      presetAckTimer = null;
      savedPresetAck.value = false;
    }, 1800);
  } catch (err) {
    s.errorMessage = err instanceof Error ? err.message : String(err);
  } finally {
    savingPreset.value = false;
  }
}

const effectiveVerifyTls = computed(
  () => session.value.verifyTls ?? settingsStore.settings.verifyTls,
);

const activeParamCount = computed(
  () => session.value.queryParams.filter((r) => r.enabled && r.key.trim() !== "").length,
);
const activeHeaderCount = computed(
  () => session.value.headers.filter((r) => r.enabled && r.key.trim() !== "").length,
);
const hasAuth = computed(() => session.value.auth.type !== "none");

const unresolvedLabel = computed(() =>
  session.value.unresolvedVariables.map((v) => `{{${v}}}`).join(", "),
);

const filteredMessages = computed<WsLogItem[]>(() => {
  const mode = session.value.filterMode;
  const q = session.value.searchQuery.trim().toLowerCase();
  return session.value.messages.filter((item) => {
    if (mode === "incoming" && item.direction !== "incoming") return false;
    if (mode === "outgoing" && item.direction !== "outgoing") return false;
    if (mode === "system" && item.entryType !== "system") return false;
    if (q && !item.text.toLowerCase().includes(q)) return false;
    return true;
  });
});

const selectedMessage = computed<WsLogItem | null>(() => {
  const id = session.value.selectedMessageId;
  if (!id) return null;
  return session.value.messages.find((m) => m.id === id) ?? null;
});

const formattedSelectedText = computed<string>(() => {
  const item = selectedMessage.value;
  if (!item) return "";
  if (item.kind === "text") {
    const trimmed = item.text.trim();
    if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
      try {
        return JSON.stringify(JSON.parse(trimmed), null, 2);
      } catch {
        return item.text;
      }
    }
  }
  return item.text;
});

const selectedIsJson = computed<boolean>(() => {
  const item = selectedMessage.value;
  if (!item || item.kind !== "text") return false;
  const trimmed = item.text.trim();
  if (!trimmed.startsWith("{") && !trimmed.startsWith("[")) return false;
  try {
    JSON.parse(trimmed);
    return true;
  } catch {
    return false;
  }
});

const {
  visibleItems: visibleMessages,
  totalHeight: virtualTotalHeight,
  offsetTop: virtualOffsetTop,
  scrollToBottom,
} = useVirtualList(filteredMessages, logScrollRef, { itemHeight: 28, overscan: 8 });

watch(
  () => filteredMessages.value.length,
  async () => {
    if (!session.value.autoScroll) return;
    await nextTick();
    scrollToBottom();
  },
);

function selectSubTab(tab: WsSubTab): void {
  session.value.activeSubTab = tab;
}

function setFilter(mode: WsFilterMode): void {
  session.value.filterMode = mode;
}

function formatComposerJson(): void {
  const raw = session.value.composerText.trim();
  if (!raw) {
    composerJsonError.value = null;
    return;
  }
  try {
    session.value.composerText = JSON.stringify(JSON.parse(raw), null, 2);
    composerJsonError.value = null;
  } catch (err) {
    composerJsonError.value = err instanceof Error ? err.message : "Invalid JSON";
  }
}

function onComposerChange(val: string): void {
  session.value.composerText = val;
  if (session.value.payloadKind !== "text" || session.value.composerFormat !== "json") {
    composerJsonError.value = null;
    return;
  }
  if (!val.trim()) {
    composerJsonError.value = null;
    return;
  }
  try {
    JSON.parse(val);
    composerJsonError.value = null;
  } catch (err) {
    composerJsonError.value = err instanceof Error ? err.message : "Invalid JSON";
  }
}

function formatClock(iso: string): string {
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return iso;
  const hh = String(dt.getHours()).padStart(2, "0");
  const mm = String(dt.getMinutes()).padStart(2, "0");
  const ss = String(dt.getSeconds()).padStart(2, "0");
  const ms = String(dt.getMilliseconds()).padStart(3, "0");
  return `${hh}:${mm}:${ss}.${ms}`;
}

async function copySelected(): Promise<void> {
  if (!selectedMessage.value) return;
  try {
    await navigator.clipboard.writeText(formattedSelectedText.value);
    copiedDetail.value = true;
    toast.success("Message copied to clipboard");
    if (copyDetailTimer !== null) clearTimeout(copyDetailTimer);
    copyDetailTimer = setTimeout(() => {
      copyDetailTimer = null;
      copiedDetail.value = false;
    }, 1500);
  } catch {
    // Ignore clipboard failure
  }
}

function focusUrl(): void {
  urlInputRef.value?.focus();
  urlInputRef.value?.select();
}

defineExpose({ focusUrl });
</script>

<template>
  <div class="ws-view">
    <!-- Connection Bar -->
    <div class="ws-bar">
      <div class="ws-protocol-badge mono">WS</div>

      <input
        ref="urlInputRef"
        type="text"
        class="input ws-url-input mono"
        :value="session.url"
        placeholder="wss://echo.websocket.events or ws://127.0.0.1:8080/ws (supports {{vars}})"
        spellcheck="false"
        :disabled="session.status === 'connected' || session.status === 'connecting'"
        @input="wsStore.updateUrl(session.id, ($event.target as HTMLInputElement).value)"
        @keydown.enter.prevent="wsStore.toggleConnection(session.id)"
      />

      <input
        v-model="session.subprotocolsText"
        type="text"
        class="input subproto-input mono"
        placeholder="Subprotocols (csv)"
        title="Optional Sec-WebSocket-Protocol list, comma-separated"
        spellcheck="false"
        :disabled="session.status === 'connected' || session.status === 'connecting'"
      />

      <button
        type="button"
        class="btn tls-btn"
        :class="{ insecure: !effectiveVerifyTls }"
        :disabled="session.status === 'connected' || session.status === 'connecting'"
        :title="
          effectiveVerifyTls
            ? 'TLS Verification ON (click to toggle for this session)'
            : 'TLS Verification OFF (insecure, click to re-enable)'
        "
        @click="session.verifyTls = !effectiveVerifyTls"
      >
        <ShieldCheck v-if="effectiveVerifyTls" :size="13" />
        <ShieldAlert v-else :size="13" />
        <span>TLS</span>
      </button>

      <button
        type="button"
        class="btn save-preset-btn"
        :disabled="!session.url.trim() || savingPreset"
        title="Bookmark this WebSocket endpoint in Saved Presets"
        @click="saveCurrentAsPreset"
      >
        <Check v-if="savedPresetAck" :size="13" class="ico-in" />
        <Bookmark v-else :size="13" />
        <span>{{ savedPresetAck ? "Saved" : "Save" }}</span>
      </button>

      <button
        type="button"
        class="btn connect-btn"
        :class="
          session.status === 'connected' || session.status === 'connecting'
            ? 'btn-danger'
            : 'btn-primary'
        "
        @click="wsStore.toggleConnection(session.id)"
      >
        <Loader2 v-if="session.status === 'connecting'" :size="13" class="spin" />
        <Unplug v-else-if="session.status === 'connected'" :size="13" />
        <Plug v-else :size="13" />
        <span>
          {{
            session.status === "connecting"
              ? "Cancel"
              : session.status === "connected"
                ? "Disconnect"
                : "Connect"
          }}
        </span>
      </button>
    </div>

    <!-- Security / Variable / Error Banners -->
    <div v-if="session.isInsecureWs && session.status === 'connected'" class="warn-banner">
      <AlertTriangle :size="13" />
      <span>
        {{ session.securityWarning || "Unencrypted remote ws:// connection." }}
      </span>
    </div>

    <div v-if="session.unresolvedVariables.length > 0" class="warn-banner">
      <AlertTriangle :size="13" />
      <span>
        Unresolved variables: <code class="mono">{{ unresolvedLabel }}</code> — check your active
        Environment.
      </span>
    </div>

    <div v-if="session.errorMessage" class="err-banner mono">
      <AlertTriangle :size="13" />
      <span class="flex-1">{{ session.errorMessage }}</span>
      <button type="button" class="clear-x" @click="session.errorMessage = null">
        <X :size="12" />
      </button>
    </div>

    <!-- Split Workspace: Top = Composer/Config, Bottom = Live Message Stream -->
    <SplitPane :orientation="settingsStore.settings.splitOrientation">
      <template #first>
        <section class="ws-composer-pane">
          <div class="subtab-bar" role="tablist">
            <button
              type="button"
              role="tab"
              class="subtab-btn"
              :class="{ active: session.activeSubTab === 'message' }"
              @click="selectSubTab('message')"
            >
              Message
            </button>
            <button
              type="button"
              role="tab"
              class="subtab-btn"
              :class="{ active: session.activeSubTab === 'params' }"
              @click="selectSubTab('params')"
            >
              Params
              <span v-if="activeParamCount > 0" class="count-pill mono">{{ activeParamCount }}</span>
            </button>
            <button
              type="button"
              role="tab"
              class="subtab-btn"
              :class="{ active: session.activeSubTab === 'headers' }"
              @click="selectSubTab('headers')"
            >
              Headers
              <span v-if="activeHeaderCount > 0" class="count-pill mono">{{ activeHeaderCount }}</span>
            </button>
            <button
              type="button"
              role="tab"
              class="subtab-btn"
              :class="{ active: session.activeSubTab === 'auth' }"
              @click="selectSubTab('auth')"
            >
              Auth
              <span v-if="hasAuth" class="dot-indicator" />
            </button>
            <button
              type="button"
              role="tab"
              class="subtab-btn"
              :class="{ active: session.activeSubTab === 'handshake' }"
              @click="selectSubTab('handshake')"
            >
              Handshake
              <span v-if="session.handshakeHeaders.length > 0" class="count-pill mono">
                {{ session.handshakeHeaders.length }}
              </span>
            </button>
          </div>

          <!-- Message Composer -->
          <div v-if="session.activeSubTab === 'message'" class="composer-body">
            <div class="composer-toolbar">
              <div class="mode-pills">
                <button
                  type="button"
                  class="mode-pill"
                  :class="{
                    active: session.payloadKind === 'text' && session.composerFormat === 'json',
                  }"
                  @click="
                    session.payloadKind = 'text';
                    session.composerFormat = 'json';
                  "
                >
                  JSON
                </button>
                <button
                  type="button"
                  class="mode-pill"
                  :class="{
                    active: session.payloadKind === 'text' && session.composerFormat === 'text',
                  }"
                  @click="
                    session.payloadKind = 'text';
                    session.composerFormat = 'text';
                  "
                >
                  Text
                </button>
                <button
                  type="button"
                  class="mode-pill"
                  :class="{ active: session.payloadKind === 'binaryBase64' }"
                  @click="session.payloadKind = 'binaryBase64'"
                >
                  Binary (Base64)
                </button>
              </div>

              <div class="composer-actions">
                <span
                  v-if="composerJsonError && session.payloadKind === 'text' && session.composerFormat === 'json'"
                  class="json-err truncate"
                  :title="composerJsonError"
                >
                  Invalid JSON
                </span>
                <button
                  v-if="session.payloadKind === 'text' && session.composerFormat === 'json'"
                  type="button"
                  class="btn btn-ghost small-btn"
                  @click="formatComposerJson"
                >
                  <Sparkles :size="12" />
                  <span>Beautify</span>
                </button>
                <button
                  type="button"
                  class="btn btn-ghost small-btn"
                  :disabled="session.status !== 'connected'"
                  title="Send RFC 6455 Ping Control Frame"
                  @click="wsStore.sendPayload(session.id, 'ping', 'ping')"
                >
                  <Activity :size="12" />
                  <span>Ping</span>
                </button>
                <button
                  type="button"
                  class="btn btn-primary small-btn"
                  :disabled="session.status !== 'connected'"
                  title="Send Frame (Ctrl+Enter)"
                  @click="wsStore.sendPayload(session.id)"
                >
                  <Send :size="12" />
                  <span>Send</span>
                </button>
              </div>
            </div>

            <div class="editor-fill">
              <AsyncCodeEditor
                :model-value="session.composerText"
                :language="
                  session.payloadKind === 'text' && session.composerFormat === 'json'
                    ? 'json'
                    : 'text'
                "
                :theme="settingsStore.settings.theme"
                :placeholder="
                  session.payloadKind === 'binaryBase64'
                    ? 'Enter Base64-encoded bytes (e.g. SGVsbG8=)...'
                    : 'Enter message payload to send...'
                "
                @update:model-value="onComposerChange"
              />
            </div>
          </div>

          <!-- Query Params -->
          <KeyValueTable
            v-else-if="session.activeSubTab === 'params'"
            :rows="session.queryParams"
            key-placeholder="Query Parameter"
            value-placeholder="Value or {{var}}"
            @update:rows="wsStore.updateQueryParams(session.id, $event)"
          />

          <!-- Handshake Headers -->
          <KeyValueTable
            v-else-if="session.activeSubTab === 'headers'"
            :rows="session.headers"
            key-placeholder="Handshake Header"
            value-placeholder="Value or {{var}}"
            @update:rows="wsStore.updateHeaders(session.id, $event)"
          />

          <!-- Handshake Auth -->
          <WsAuthEditor
            v-else-if="session.activeSubTab === 'auth'"
            :session-key="session.id"
            :model-value="session.auth"
            @update:model-value="session.auth = $event"
          />

          <!-- Handshake Response Details -->
          <div v-else class="handshake-pane">
            <div v-if="session.handshakeHeaders.length === 0" class="empty-sub">
              Connect to inspect HTTP 101 Switching Protocols response headers.
            </div>
            <template v-else>
              <div v-if="session.negotiatedProtocol" class="proto-row mono">
                Negotiated Subprotocol: <strong>{{ session.negotiatedProtocol }}</strong>
              </div>
              <table class="hdr-table">
                <thead>
                  <tr>
                    <th>Header</th>
                    <th>Value</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="(h, idx) in session.handshakeHeaders" :key="`${h.key}-${idx}`">
                    <td class="mono hdr-key">{{ h.key }}</td>
                    <td class="mono hdr-val">{{ h.value }}</td>
                  </tr>
                </tbody>
              </table>
            </template>
          </div>
        </section>
      </template>

      <template #second>
        <section class="ws-log-pane">
          <!-- Stream Toolbar -->
          <div class="log-toolbar">
            <div class="log-left">
              <span class="status-pill mono" :class="`pill-${session.status}`">
                {{ session.status.toUpperCase() }}
              </span>

              <div class="filter-pills">
                <button
                  type="button"
                  class="f-pill"
                  :class="{ active: session.filterMode === 'all' }"
                  @click="setFilter('all')"
                >
                  All
                </button>
                <button
                  type="button"
                  class="f-pill"
                  :class="{ active: session.filterMode === 'incoming' }"
                  @click="setFilter('incoming')"
                >
                  ↓ In ({{ session.receivedCount }})
                </button>
                <button
                  type="button"
                  class="f-pill"
                  :class="{ active: session.filterMode === 'outgoing' }"
                  @click="setFilter('outgoing')"
                >
                  ↑ Out ({{ session.sentCount }})
                </button>
                <button
                  type="button"
                  class="f-pill"
                  :class="{ active: session.filterMode === 'system' }"
                  @click="setFilter('system')"
                >
                  System
                </button>
              </div>
            </div>

            <div class="log-right">
              <span class="bytes-stat mono">{{ formatBytes(session.totalBytes) }}</span>

              <div class="search-mini">
                <Search :size="12" class="search-ico" />
                <input
                  v-model="session.searchQuery"
                  type="text"
                  class="search-mini-input"
                  placeholder="Filter frames..."
                  spellcheck="false"
                />
                <button
                  v-if="session.searchQuery"
                  type="button"
                  class="clear-x"
                  @click="session.searchQuery = ''"
                >
                  <X :size="11" />
                </button>
              </div>

              <div class="autoscroll-toggle" title="Auto-scroll to latest frame">
                <AppSwitch v-model="session.autoScroll" size="sm" aria-label="Auto-scroll" />
                <span>Auto-scroll</span>
              </div>

              <button
                type="button"
                class="btn btn-ghost small-btn"
                title="Clear message stream"
                @click="wsStore.clearMessages(session.id)"
              >
                <Trash2 :size="12" />
                <span>Clear</span>
              </button>
            </div>
          </div>

          <!-- Log List + Optional Inspector Drawer -->
          <div class="log-content-area">
            <div ref="logScrollRef" class="log-list">
              <div v-if="filteredMessages.length === 0" class="empty-log">
                <PlugZap :size="20" class="empty-ico" />
                <div v-if="session.messages.length === 0">
                  Enter a <code>ws://</code> or <code>wss://</code> endpoint above and click
                  <strong>Connect</strong>.
                </div>
                <div v-else>No frames match the current filter.</div>
              </div>

              <div
                v-else
                class="virtual-spacer"
                :style="{ height: `${virtualTotalHeight}px` }"
              >
                <div
                  class="virtual-window"
                  :style="{ transform: `translateY(${virtualOffsetTop}px)` }"
                >
                  <div
                    v-for="item in visibleMessages"
                    :key="item.id"
                    class="log-row"
                    :class="{
                      selected: session.selectedMessageId === item.id,
                      'row-system': item.entryType === 'system',
                      'row-error': item.isError,
                    }"
                    @click="
                      session.selectedMessageId =
                        session.selectedMessageId === item.id ? null : item.id
                    "
                  >
                    <span class="dir-icon">
                      <ArrowUpRight
                        v-if="item.direction === 'outgoing'"
                        :size="13"
                        class="ico-out"
                      />
                      <ArrowDownLeft
                        v-else-if="item.direction === 'incoming'"
                        :size="13"
                        class="ico-in"
                      />
                      <AlertTriangle v-else-if="item.isError" :size="12" class="ico-err" />
                      <Info v-else :size="12" class="ico-sys" />
                    </span>

                    <span v-if="item.kind" class="kind-badge mono">
                      {{ item.kind.toUpperCase() }}
                    </span>

                    <span class="msg-preview mono truncate">
                      {{ item.text || "(empty frame)" }}
                    </span>

                    <span v-if="item.isTruncated" class="trunc-tag mono">TRUNC</span>
                    <span v-if="item.sizeBytes > 0" class="msg-size mono">
                      {{ formatBytes(item.sizeBytes) }}
                    </span>
                    <span class="msg-time mono">{{ formatClock(item.timestamp) }}</span>
                  </div>
                </div>
              </div>
            </div>

            <!-- Selected Frame Detail Inspector -->
            <aside v-if="selectedMessage" class="detail-drawer">
              <div class="detail-head">
                <span class="detail-title mono">
                  {{
                    selectedMessage.entryType === "system"
                      ? "SYSTEM EVENT"
                      : `${selectedMessage.direction?.toUpperCase()} · ${selectedMessage.kind?.toUpperCase()} (${formatBytes(selectedMessage.sizeBytes)})`
                  }}
                </span>
                <div class="detail-actions">
                  <button
                    type="button"
                    class="btn btn-ghost small-btn"
                    title="Copy payload"
                    @click="copySelected"
                  >
                    <Check v-if="copiedDetail" :size="12" class="ico-in" />
                    <Copy v-else :size="12" />
                    <span>{{ copiedDetail ? "Copied" : "Copy" }}</span>
                  </button>
                  <button
                    type="button"
                    class="icon-btn"
                    title="Close inspector"
                    @click="session.selectedMessageId = null"
                  >
                    <X :size="13" />
                  </button>
                </div>
              </div>
              <div v-if="selectedMessage.isTruncated" class="trunc-note">
                Preview capped at 256 KiB to protect memory (full size:
                {{ formatBytes(selectedMessage.sizeBytes) }}).
              </div>
              <div class="detail-body">
                <AsyncCodeEditor
                  :model-value="formattedSelectedText"
                  :language="selectedIsJson ? 'json' : 'text'"
                  :theme="settingsStore.settings.theme"
                  :read-only="true"
                />
              </div>
            </aside>
          </div>
        </section>
      </template>
    </SplitPane>
  </div>
</template>

<style scoped>
.ws-view {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  background: var(--bg-app);
}

.ws-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 10px;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.ws-protocol-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 30px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  background: rgba(163, 113, 247, 0.16);
  border: 1px solid rgba(163, 113, 247, 0.35);
  color: #bc8cff;
  font-size: 11.5px;
  font-weight: 700;
  flex-shrink: 0;
}

.ws-url-input {
  flex: 1;
  min-width: 0;
  height: 30px;
}

.subproto-input {
  width: 150px;
  height: 30px;
  font-size: 11.5px;
}

.tls-btn {
  height: 30px;
  padding: 0 8px;
  font-size: 11.5px;
  color: var(--status-2xx);
}

.tls-btn.insecure {
  color: var(--warning-text);
  border-color: var(--warning-border);
  background: var(--warning-bg);
}

.connect-btn {
  height: 30px;
  min-width: 102px;
  justify-content: center;
}

.save-preset-btn {
  height: 30px;
  padding: 0 9px;
  font-size: 11.5px;
}

.warn-banner {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  font-size: 11.5px;
  background: var(--warning-bg);
  border-bottom: 1px solid var(--warning-border);
  color: var(--warning-text);
  flex-shrink: 0;
}

.err-banner {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  font-size: 11.5px;
  background: var(--danger-bg);
  border-bottom: 1px solid var(--danger-border);
  color: var(--danger-text);
  flex-shrink: 0;
}

.flex-1 {
  flex: 1;
  min-width: 0;
}

.ws-composer-pane,
.ws-log-pane {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
  background: var(--bg-app);
}

.subtab-bar {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 34px;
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
  font-size: 12.5px;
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

.dot-indicator {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--status-2xx);
}

.composer-body {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.composer-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface);
  flex-wrap: wrap;
}

.mode-pills,
.composer-actions {
  display: flex;
  align-items: center;
  gap: 6px;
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

.small-btn {
  height: 24px;
  padding: 0 8px;
  font-size: 11.5px;
}

.json-err {
  max-width: 180px;
  font-size: 11px;
  color: var(--danger-text);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  padding: 2px 6px;
  border-radius: 3px;
}

.editor-fill {
  flex: 1;
  min-height: 0;
  padding: 6px 10px 8px;
  display: flex;
  flex-direction: column;
}

.handshake-pane {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 10px 12px;
}

.empty-sub {
  color: var(--text-muted);
  font-size: 12px;
  padding: 18px 4px;
  text-align: center;
}

.proto-row {
  margin-bottom: 8px;
  font-size: 12px;
  color: var(--text-secondary);
}

.hdr-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;
}

.hdr-table th,
.hdr-table td {
  text-align: left;
  padding: 5px 8px;
  border-bottom: 1px solid var(--border-subtle);
}

.hdr-table th {
  font-size: 11px;
  color: var(--text-secondary);
  background: var(--bg-surface);
}

.hdr-key {
  width: 34%;
  color: var(--text-primary);
}

.hdr-val {
  color: var(--text-secondary);
  word-break: break-all;
}

.log-toolbar {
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

.log-left,
.log-right {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.status-pill {
  font-size: 10.5px;
  font-weight: 700;
  padding: 2px 7px;
  border-radius: 999px;
}

.pill-connected {
  background: rgba(63, 185, 80, 0.16);
  color: var(--status-2xx);
}

.pill-connecting {
  background: var(--warning-bg);
  color: var(--warning-text);
}

.pill-error {
  background: var(--danger-bg);
  color: var(--danger-text);
}

.pill-disconnected {
  background: var(--bg-elevated);
  color: var(--text-muted);
}

.filter-pills {
  display: flex;
  align-items: center;
  gap: 3px;
}

.f-pill {
  height: 22px;
  padding: 0 7px;
  border: 1px solid transparent;
  border-radius: 3px;
  background: transparent;
  color: var(--text-secondary);
  font-size: 11px;
}

.f-pill:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.f-pill.active {
  background: var(--bg-active);
  border-color: var(--border-default);
  color: var(--text-primary);
  font-weight: 600;
}

.bytes-stat {
  font-size: 11px;
  color: var(--text-muted);
}

.search-mini {
  display: flex;
  align-items: center;
  gap: 4px;
  height: 24px;
  padding: 0 6px;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
}

.search-ico {
  color: var(--text-muted);
}

.search-mini-input {
  width: 120px;
  border: none;
  outline: none;
  background: transparent;
  font-size: 11.5px;
  color: var(--text-primary);
}

.clear-x {
  display: inline-flex;
  align-items: center;
  border: none;
  background: transparent;
  color: inherit;
  padding: 0;
  cursor: pointer;
}

.autoscroll-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11px;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
}

.log-content-area {
  display: flex;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.log-list {
  flex: 1;
  min-width: 0;
  overflow-y: auto;
  position: relative;
}

.virtual-spacer {
  position: relative;
  width: 100%;
}

.virtual-window {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  will-change: transform;
}

.empty-log {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  height: 100%;
  padding: 20px;
  font-size: 12px;
  color: var(--text-muted);
  text-align: center;
}

.empty-ico {
  opacity: 0.5;
}

.log-row {
  display: flex;
  align-items: center;
  gap: 7px;
  height: 28px;
  padding: 0 10px;
  border-bottom: 1px solid var(--border-subtle);
  font-size: 11.5px;
  cursor: pointer;
}

.log-row:hover {
  background: var(--bg-hover);
}

.log-row.selected {
  background: var(--bg-active);
}

.row-system {
  color: var(--text-muted);
  font-style: italic;
}

.row-error {
  color: var(--danger-text);
  background: rgba(248, 81, 73, 0.08);
}

.dir-icon {
  display: inline-flex;
  align-items: center;
  width: 15px;
  flex-shrink: 0;
}

.ico-out {
  color: var(--accent-primary);
}

.ico-in {
  color: var(--status-2xx);
}

.ico-err {
  color: var(--danger-text);
}

.ico-sys {
  color: var(--text-muted);
}

.kind-badge {
  font-size: 9.5px;
  font-weight: 700;
  padding: 1px 4px;
  border-radius: 3px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
  flex-shrink: 0;
}

.msg-preview {
  flex: 1;
  min-width: 0;
  color: var(--text-primary);
}

.row-system .msg-preview {
  color: var(--text-secondary);
}

.row-error .msg-preview {
  color: var(--danger-text);
}

.trunc-tag {
  font-size: 9.5px;
  padding: 1px 4px;
  border-radius: 3px;
  background: var(--warning-bg);
  color: var(--warning-text);
  flex-shrink: 0;
}

.msg-size,
.msg-time {
  font-size: 10.5px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.detail-drawer {
  width: 42%;
  min-width: 260px;
  max-width: 520px;
  display: flex;
  flex-direction: column;
  border-left: 1px solid var(--border-default);
  background: var(--bg-surface);
  overflow: hidden;
}

.detail-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  height: 32px;
  padding: 0 8px 0 10px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.detail-title {
  font-size: 11px;
  font-weight: 600;
  color: var(--text-secondary);
}

.detail-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.trunc-note {
  padding: 5px 10px;
  font-size: 11px;
  background: var(--warning-bg);
  border-bottom: 1px solid var(--warning-border);
  color: var(--warning-text);
}

.detail-body {
  flex: 1;
  min-height: 0;
  padding: 6px 8px;
  display: flex;
  flex-direction: column;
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
