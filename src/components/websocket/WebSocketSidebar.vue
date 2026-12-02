<script setup lang="ts">
import { onBeforeUnmount, ref } from "vue";
import { Bookmark, PlugZap, Plus, Trash2, X } from "@lucide/vue";
import { useNetworkStore } from "@/stores/useNetworkStore";
import { useWebSocketStore, type WsSession } from "@/stores/useWebSocketStore";

const wsStore = useWebSocketStore();
const networkStore = useNetworkStore();
const confirmDeletePresetId = ref<string | null>(null);
let deletePresetTimer: ReturnType<typeof setTimeout> | null = null;

onBeforeUnmount(() => {
  if (deletePresetTimer !== null) {
    clearTimeout(deletePresetTimer);
    deletePresetTimer = null;
  }
});

async function handleDeletePreset(id: string): Promise<void> {
  if (confirmDeletePresetId.value !== id) {
    confirmDeletePresetId.value = id;
    if (deletePresetTimer !== null) clearTimeout(deletePresetTimer);
    deletePresetTimer = setTimeout(() => {
      deletePresetTimer = null;
      if (confirmDeletePresetId.value === id) confirmDeletePresetId.value = null;
    }, 3000);
    return;
  }
  if (deletePresetTimer !== null) {
    clearTimeout(deletePresetTimer);
    deletePresetTimer = null;
  }
  confirmDeletePresetId.value = null;
  await networkStore.removePreset(id);
}

function statusTitle(session: WsSession): string {
  switch (session.status) {
    case "connected":
      return "Connected";
    case "connecting":
      return "Connecting...";
    case "error":
      return session.errorMessage ?? "Connection Error";
    default:
      return "Disconnected";
  }
}
</script>

<template>
  <div class="ws-sidebar">
    <div class="panel-header">
      <div class="header-left">
        <span class="panel-title">WEBSOCKET</span>
        <span class="count-badge mono">{{ wsStore.sessions.length }}</span>
      </div>
      <div class="header-actions">
        <button
          type="button"
          class="icon-btn"
          title="New WebSocket Session"
          @click="wsStore.createSession()"
        >
          <Plus :size="14" />
        </button>
      </div>
    </div>

    <div class="sessions-scroll">
      <div class="section-caption">ACTIVE SESSIONS</div>

      <div
        v-for="session in wsStore.sessions"
        :key="session.id"
        class="session-row"
        :class="{ active: wsStore.activeSessionId === session.id }"
        :title="session.url || session.name"
        @click="wsStore.selectSession(session.id)"
      >
        <span
          class="status-dot"
          :class="`st-${session.status}`"
          :title="statusTitle(session)"
        />
        <PlugZap :size="12" class="ws-icon" />
        <div class="session-meta">
          <div class="session-name truncate">{{ wsStore.getDisplayTitle(session) }}</div>
          <div class="session-sub mono">
            {{ session.status }}
            <template v-if="session.sentCount > 0 || session.receivedCount > 0">
              · ↑{{ session.sentCount }} ↓{{ session.receivedCount }}
            </template>
          </div>
        </div>
        <button
          type="button"
          class="close-btn"
          title="Close Session"
          @click.stop="wsStore.closeSession(session.id)"
        >
          <X :size="12" />
        </button>
      </div>

      <div class="section-caption presets-caption">
        <span>SAVED PRESETS</span>
        <span v-if="networkStore.wsPresets.length > 0" class="count-badge mono">
          {{ networkStore.wsPresets.length }}
        </span>
      </div>

      <div v-if="networkStore.wsPresets.length === 0" class="empty-presets">
        Click <strong>Save</strong> in the WebSocket bar to bookmark an endpoint.
      </div>

      <div
        v-for="preset in networkStore.wsPresets"
        :key="preset.id"
        class="session-row"
        :title="preset.url"
        @click="wsStore.openPreset(preset)"
      >
        <Bookmark :size="12" class="preset-icon" />
        <div class="session-meta">
          <div class="session-name truncate">{{ preset.name }}</div>
          <div class="session-sub mono truncate">{{ preset.url }}</div>
        </div>
        <button
          type="button"
          class="close-btn danger-hover"
          :class="{ confirming: confirmDeletePresetId === preset.id }"
          :title="confirmDeletePresetId === preset.id ? 'Click again to delete' : 'Delete Preset'"
          @click.stop="handleDeletePreset(preset.id)"
        >
          <Trash2 :size="11" />
        </button>
      </div>

      <div class="sidebar-tip">
        Connections run natively in Rust (<code>tokio-tungstenite</code>) and stay alive in the
        background when you switch to HTTP tabs.
      </div>
    </div>
  </div>
</template>

<style scoped>
.ws-sidebar {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  overflow: hidden;
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 36px;
  padding: 0 8px 0 12px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.header-left {
  display: flex;
  align-items: center;
  gap: 6px;
}

.panel-title {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--text-secondary);
}

.count-badge {
  font-size: 10.5px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.sessions-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 6px 0;
}

.section-caption {
  padding: 4px 12px 6px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--text-muted);
}

.presets-caption {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 10px;
  padding-top: 10px;
  border-top: 1px solid var(--border-subtle);
}

.empty-presets {
  padding: 4px 12px 8px;
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.4;
}

.preset-icon {
  color: var(--accent-primary);
  flex-shrink: 0;
}

.danger-hover:hover,
.confirming {
  color: var(--danger-text);
  background: var(--danger-bg);
}

.session-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 7px 8px 7px 12px;
  cursor: pointer;
  border-left: 2px solid transparent;
}

.session-row:hover {
  background: var(--bg-hover);
}

.session-row.active {
  background: var(--bg-active);
  border-left-color: var(--accent-primary);
}

.status-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  flex-shrink: 0;
}

.st-connected {
  background: var(--status-2xx);
  box-shadow: 0 0 6px rgba(63, 185, 80, 0.55);
}

.st-connecting {
  background: var(--status-3xx);
}

.st-error {
  background: var(--danger-text);
}

.st-disconnected {
  background: var(--text-muted);
}

.ws-icon {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.session-meta {
  flex: 1;
  min-width: 0;
}

.session-name {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-primary);
}

.session-sub {
  font-size: 10.5px;
  color: var(--text-muted);
  text-transform: capitalize;
}

.close-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  padding: 0;
  border: none;
  border-radius: 3px;
  background: transparent;
  color: var(--text-muted);
  opacity: 0;
}

.session-row:hover .close-btn,
.session-row.active .close-btn {
  opacity: 1;
}

.close-btn:hover {
  background: var(--bg-elevated);
  color: var(--text-primary);
}

.sidebar-tip {
  margin: 14px 10px 8px;
  padding: 8px 10px;
  font-size: 11px;
  line-height: 1.45;
  color: var(--text-muted);
  background: var(--bg-app);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
}
</style>
