<script setup lang="ts">
import { defineAsyncComponent, onBeforeUnmount, onMounted, ref } from "vue";
import { TooltipProvider } from "reka-ui";
import AppToaster from "@/components/common/AppToaster.vue";
import AppShell, { type SidebarSection } from "@/components/layout/AppShell.vue";
import HistoryList from "@/components/sidebar/HistoryList.vue";
import { useShortcuts } from "@/composables/useShortcuts";
import { isTauriRuntime } from "@/services/ipc";
import { useCollectionsStore } from "@/stores/useCollectionsStore";
import { useEnvironmentStore } from "@/stores/useEnvironmentStore";
import { useHistoryStore } from "@/stores/useHistoryStore";
import { useNetworkStore } from "@/stores/useNetworkStore";
import { useSettingsStore } from "@/stores/useSettingsStore";
import { useTabsStore } from "@/stores/useTabsStore";
import { useWebSocketStore } from "@/stores/useWebSocketStore";
import WorkspaceView from "@/views/WorkspaceView.vue";

// Lazy-loaded heavy secondary views & modals to keep initial cold-start JS chunk minimal
const CollectionsTree = defineAsyncComponent(
  () => import("@/components/sidebar/CollectionsTree.vue"),
);
const EnvironmentPanel = defineAsyncComponent(
  () => import("@/components/sidebar/EnvironmentPanel.vue"),
);
const WebSocketSidebar = defineAsyncComponent(
  () => import("@/components/websocket/WebSocketSidebar.vue"),
);
const WebSocketView = defineAsyncComponent(() => import("@/views/WebSocketView.vue"));
const SaveRequestModal = defineAsyncComponent(
  () => import("@/components/collections/SaveRequestModal.vue"),
);
const AppSettingsModal = defineAsyncComponent(
  () => import("@/components/settings/AppSettingsModal.vue"),
);
const CommandPalette = defineAsyncComponent(
  () => import("@/components/common/CommandPalette.vue"),
);

const settingsStore = useSettingsStore();
const tabsStore = useTabsStore();
const historyStore = useHistoryStore();
const collectionsStore = useCollectionsStore();
const envStore = useEnvironmentStore();
const networkStore = useNetworkStore();
const wsStore = useWebSocketStore();

const workspaceRef = ref<InstanceType<typeof WorkspaceView> | null>(null);
const wsViewRef = ref<{ focusUrl?: () => void } | null>(null);
const activeSection = ref<SidebarSection>("history");
const wsVisited = ref(false);
const settingsModalOpen = ref(false);
const commandPaletteOpen = ref(false);
const inTauri = isTauriRuntime();

let deferredLoaded = false;

function ensureDeferredStoresLoaded(): void {
  if (!inTauri || deferredLoaded) return;
  deferredLoaded = true;
  void collectionsStore.load();
  void networkStore.load();
}

function handleSectionChange(section: SidebarSection): void {
  activeSection.value = section;
  if (section === "websocket") {
    wsVisited.value = true;
    ensureDeferredStoresLoaded();
  } else if (section === "collections") {
    ensureDeferredStoresLoaded();
  }
}

function openSettingsModal(): void {
  ensureDeferredStoresLoaded();
  settingsModalOpen.value = true;
}

function openCommandPalette(): void {
  ensureDeferredStoresLoaded();
  commandPaletteOpen.value = true;
}

useShortcuts({
  onSend: () => {
    if (activeSection.value === "websocket") {
      if (wsStore.activeSession.status === "connected") {
        void wsStore.sendPayload();
      } else {
        void wsStore.connect();
      }
      return;
    }
    void tabsStore.sendRequest();
  },
  onSave: () => {
    if (activeSection.value === "websocket") return;
    ensureDeferredStoresLoaded();
    void tabsStore.saveTab();
  },
  onNewTab: () => {
    if (activeSection.value === "websocket") {
      wsStore.createSession();
      return;
    }
    tabsStore.createTab();
  },
  onCloseTab: () => {
    if (activeSection.value === "websocket") {
      void wsStore.closeSession(wsStore.activeSessionId);
      return;
    }
    tabsStore.closeTab(tabsStore.activeTabId);
  },
  onFocusUrl: () => {
    if (activeSection.value === "websocket") {
      wsViewRef.value?.focusUrl?.();
      return;
    }
    workspaceRef.value?.focusUrl();
  },
  onCommandPalette: () => {
    if (commandPaletteOpen.value) {
      commandPaletteOpen.value = false;
    } else {
      openCommandPalette();
    }
  },
});

let deferredIdleId: number | null = null;
let deferredFallbackTimer: ReturnType<typeof setTimeout> | null = null;

function handleBeforeUnload(): void {
  void tabsStore.flushSessionNow();
}

onMounted(() => {
  if (!inTauri) return;
  window.addEventListener("beforeunload", handleBeforeUnload);
  // Critical above-the-fold stores load immediately
  void settingsStore.load();
  void tabsStore.restoreSession();
  void historyStore.load();
  void envStore.load();

  // Defer off-screen sidebar/network stores until after initial paint
  if (typeof window.requestIdleCallback === "function") {
    deferredIdleId = window.requestIdleCallback(
      () => {
        deferredIdleId = null;
        ensureDeferredStoresLoaded();
      },
      { timeout: 300 },
    );
  } else {
    deferredFallbackTimer = setTimeout(() => {
      deferredFallbackTimer = null;
      ensureDeferredStoresLoaded();
    }, 60);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("beforeunload", handleBeforeUnload);
  void tabsStore.flushSessionNow();
  if (deferredIdleId !== null && typeof window.cancelIdleCallback === "function") {
    window.cancelIdleCallback(deferredIdleId);
    deferredIdleId = null;
  }
  if (deferredFallbackTimer !== null) {
    clearTimeout(deferredFallbackTimer);
    deferredFallbackTimer = null;
  }
});
</script>

<template>
  <TooltipProvider :delay-duration="260" :skip-delay-duration="120">
    <div class="root-wrapper">
      <div v-if="!inTauri" class="browser-banner">
        You are viewing Vite's dev URL in a regular web browser — Rust HTTP Engine &amp; SQLite are
        only active inside the native <strong>RustAPI</strong> desktop window.
      </div>
      <div class="shell-fill">
        <AppShell
          :section="activeSection"
          @open-settings="openSettingsModal"
          @open-command-palette="openCommandPalette"
          @section-change="handleSectionChange"
        >
          <template #sidebar="{ section }">
            <HistoryList v-if="section === 'history'" />
            <CollectionsTree v-else-if="section === 'collections'" />
            <EnvironmentPanel v-else-if="section === 'environments'" />
            <WebSocketSidebar v-else />
          </template>

          <template #default="{ section }">
            <WorkspaceView v-show="section !== 'websocket'" ref="workspaceRef" />
            <WebSocketView
              v-if="wsVisited"
              v-show="section === 'websocket'"
              ref="wsViewRef"
            />
          </template>
        </AppShell>
      </div>

      <SaveRequestModal v-if="tabsStore.saveModalTabId !== null" />
      <AppSettingsModal
        v-if="settingsModalOpen"
        :open="settingsModalOpen"
        @close="settingsModalOpen = false"
      />
      <CommandPalette
        v-if="commandPaletteOpen"
        :open="commandPaletteOpen"
        @close="commandPaletteOpen = false"
        @open-settings="openSettingsModal"
        @section-change="handleSectionChange"
      />
      <AppToaster />
    </div>
  </TooltipProvider>
</template>

<style scoped>
.root-wrapper {
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  overflow: hidden;
}

.shell-fill {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.browser-banner {
  padding: 6px 12px;
  font-size: 12px;
  background: var(--warning-bg);
  border-bottom: 1px solid var(--warning-border);
  color: var(--warning-text);
  text-align: center;
  flex-shrink: 0;
}
</style>
