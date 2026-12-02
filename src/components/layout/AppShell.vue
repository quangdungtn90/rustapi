<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";
import {
  Clock,
  Columns2,
  FolderClosed,
  Globe,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  PlugZap,
  Plus,
  Rows2,
  Search,
  Settings,
  Sun,
  Terminal,
  X,
} from "@lucide/vue";
import AppTooltip from "@/components/common/AppTooltip.vue";
import EnvironmentSwitcher from "@/components/layout/EnvironmentSwitcher.vue";
import WorkspaceTabs from "@/components/layout/WorkspaceTabs.vue";
import { formatShortcut } from "@/composables/usePlatform";
import { useSettingsStore } from "@/stores/useSettingsStore";
import { useWebSocketStore } from "@/stores/useWebSocketStore";

export type SidebarSection = "history" | "collections" | "environments" | "websocket";

const props = withDefaults(
  defineProps<{
    section?: SidebarSection;
  }>(),
  {
    section: "history",
  },
);

const emit = defineEmits<{
  openSettings: [];
  openCommandPalette: [];
  sectionChange: [section: SidebarSection];
}>();

const settingsStore = useSettingsStore();
const wsStore = useWebSocketStore();

const activeSection = ref<SidebarSection>(props.section);
const sidebarOpen = ref(true);
const resizingSidebar = ref(false);
let rafId: number | null = null;

watch(
  () => props.section,
  (next) => {
    if (next !== activeSection.value) {
      activeSection.value = next;
      sidebarOpen.value = true;
    }
  },
);

function selectSection(section: SidebarSection): void {
  if (activeSection.value === section && sidebarOpen.value) {
    sidebarOpen.value = false;
  } else {
    activeSection.value = section;
    sidebarOpen.value = true;
    emit("sectionChange", section);
  }
}

function onPointerMove(event: PointerEvent): void {
  if (!resizingSidebar.value) return;
  const targetWidth = event.clientX - 44; // subtract activity rail width
  if (rafId !== null) cancelAnimationFrame(rafId);
  rafId = requestAnimationFrame(() => {
    settingsStore.setSidebarWidth(targetWidth);
    rafId = null;
  });
}

function stopResize(): void {
  if (!resizingSidebar.value) return;
  resizingSidebar.value = false;
  window.removeEventListener("pointermove", onPointerMove);
  window.removeEventListener("pointerup", stopResize);
  document.body.style.userSelect = "";
  document.body.style.cursor = "";
}

function startResize(event: PointerEvent): void {
  event.preventDefault();
  resizingSidebar.value = true;
  document.body.style.userSelect = "none";
  document.body.style.cursor = "col-resize";
  window.addEventListener("pointermove", onPointerMove);
  window.addEventListener("pointerup", stopResize);
}

onBeforeUnmount(() => {
  stopResize();
  if (rafId !== null) cancelAnimationFrame(rafId);
});
</script>

<template>
  <div class="app-shell">
    <!-- Left Activity Rail -->
    <aside class="activity-rail">
      <div class="rail-brand" title="RustAPI">
        <Terminal :size="18" />
      </div>

      <nav class="rail-nav">
        <AppTooltip text="History" side="right">
          <button
            type="button"
            class="rail-btn"
            :class="{ active: sidebarOpen && activeSection === 'history' }"
            aria-label="History"
            @click="selectSection('history')"
          >
            <Clock :size="17" />
          </button>
        </AppTooltip>

        <AppTooltip text="Collections" side="right">
          <button
            type="button"
            class="rail-btn"
            :class="{ active: sidebarOpen && activeSection === 'collections' }"
            aria-label="Collections"
            @click="selectSection('collections')"
          >
            <FolderClosed :size="17" />
          </button>
        </AppTooltip>

        <AppTooltip text="Environments" side="right">
          <button
            type="button"
            class="rail-btn"
            :class="{ active: sidebarOpen && activeSection === 'environments' }"
            aria-label="Environments"
            @click="selectSection('environments')"
          >
            <Globe :size="17" />
          </button>
        </AppTooltip>

        <AppTooltip text="WebSocket Client" side="right">
          <button
            type="button"
            class="rail-btn ws-rail-btn"
            :class="{ active: activeSection === 'websocket' }"
            aria-label="WebSocket Client"
            @click="selectSection('websocket')"
          >
            <PlugZap :size="17" />
            <span v-if="wsStore.connectedCount > 0" class="ws-live-dot" />
          </button>
        </AppTooltip>
      </nav>

      <div class="rail-footer">
        <AppTooltip text="Settings & Database Backup" side="right">
          <button
            type="button"
            class="rail-btn"
            aria-label="Settings"
            @click="emit('openSettings')"
          >
            <Settings :size="16" />
          </button>
        </AppTooltip>

        <AppTooltip :text="sidebarOpen ? 'Collapse Sidebar' : 'Expand Sidebar'" side="right">
          <button
            type="button"
            class="rail-btn"
            :aria-label="sidebarOpen ? 'Collapse Sidebar' : 'Expand Sidebar'"
            @click="sidebarOpen = !sidebarOpen"
          >
            <PanelLeftClose v-if="sidebarOpen" :size="16" />
            <PanelLeftOpen v-else :size="16" />
          </button>
        </AppTooltip>
      </div>
    </aside>

    <!-- Collapsible Resizable Sidebar -->
    <aside
      v-if="sidebarOpen"
      class="sidebar-panel"
      :style="{ width: `${settingsStore.settings.sidebarWidth}px` }"
    >
      <slot name="sidebar" :section="activeSection" />
    </aside>

    <div
      v-if="sidebarOpen"
      class="sidebar-resizer"
      :class="{ dragging: resizingSidebar }"
      title="Drag to resize sidebar"
      @pointerdown="startResize"
    />

    <!-- Main Workspace Area -->
    <div class="main-area">
      <header class="workspace-topbar">
        <WorkspaceTabs v-if="activeSection !== 'websocket'" />
        <div v-else class="ws-tabs-bar" role="tablist">
          <div class="ws-tabs-scroll">
            <button
              v-for="ws in wsStore.sessions"
              :key="ws.id"
              type="button"
              role="tab"
              class="ws-tab"
              :class="{ active: ws.id === wsStore.activeSessionId }"
              :title="ws.url || ws.name"
              @click="wsStore.selectSession(ws.id)"
            >
              <span class="ws-tab-dot" :class="`st-${ws.status}`" />
              <span class="ws-tab-title truncate">{{ wsStore.getDisplayTitle(ws) }}</span>
              <span
                class="ws-tab-close"
                title="Close Session (Ctrl+W)"
                @click.stop="wsStore.closeSession(ws.id)"
              >
                <X :size="11" />
              </span>
            </button>
          </div>
          <button
            type="button"
            class="icon-btn ws-new-btn"
            title="New WebSocket Session (Ctrl+T)"
            @click="wsStore.createSession()"
          >
            <Plus :size="14" />
          </button>
        </div>

        <div class="topbar-actions">
          <AppTooltip text="Command Palette" :shortcut="formatShortcut('K')" side="bottom">
            <button
              type="button"
              class="cmd-trigger"
              aria-label="Open Command Palette"
              @click="emit('openCommandPalette')"
            >
              <Search :size="12" />
              <kbd class="mono">{{ formatShortcut("K") }}</kbd>
            </button>
          </AppTooltip>

          <EnvironmentSwitcher
            @manage="
              activeSection = 'environments';
              sidebarOpen = true;
              emit('sectionChange', 'environments');
            "
          />

          <AppTooltip
            :text="
              settingsStore.settings.splitOrientation === 'vertical'
                ? 'Switch to Side-by-Side Split'
                : 'Switch to Top-Bottom Split'
            "
            side="bottom"
          >
            <button
              type="button"
              class="icon-btn"
              aria-label="Toggle Split Orientation"
              @click="settingsStore.toggleSplitOrientation()"
            >
              <Columns2 v-if="settingsStore.settings.splitOrientation === 'vertical'" :size="15" />
              <Rows2 v-else :size="15" />
            </button>
          </AppTooltip>

          <AppTooltip
            :text="
              settingsStore.settings.theme === 'dark'
                ? 'Switch to Light Theme'
                : 'Switch to Dark Theme'
            "
            side="bottom"
          >
            <button
              type="button"
              class="icon-btn"
              aria-label="Toggle Theme"
              @click="settingsStore.toggleTheme()"
            >
              <Sun v-if="settingsStore.settings.theme === 'dark'" :size="15" />
              <Moon v-else :size="15" />
            </button>
          </AppTooltip>
        </div>
      </header>

      <main class="workspace-body">
        <slot :section="activeSection" />
      </main>
    </div>
  </div>
</template>

<style scoped>
.app-shell {
  display: flex;
  width: 100%;
  height: 100%;
  overflow: hidden;
  background: var(--bg-app);
}

.activity-rail {
  display: flex;
  flex-direction: column;
  align-items: center;
  width: 44px;
  flex-shrink: 0;
  background: var(--bg-surface);
  border-right: 1px solid var(--border-subtle);
  padding: 6px 0;
}

.rail-brand {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  margin-bottom: 8px;
  color: var(--accent-primary);
}

.rail-nav {
  display: flex;
  flex-direction: column;
  gap: 4px;
  flex: 1;
}

.rail-footer {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.rail-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  border: none;
  border-left: 2px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
}

.rail-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.rail-btn.active {
  color: var(--accent-primary);
  background: var(--bg-elevated);
  border-left-color: var(--accent-primary);
}

.ws-rail-btn {
  position: relative;
}

.ws-live-dot {
  position: absolute;
  top: 6px;
  right: 6px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--status-2xx);
  box-shadow: 0 0 5px rgba(63, 185, 80, 0.7);
}

.ws-tabs-bar {
  display: flex;
  align-items: center;
  flex: 1;
  min-width: 0;
  height: 100%;
  overflow: hidden;
}

.ws-tabs-scroll {
  display: flex;
  align-items: stretch;
  overflow-x: auto;
  height: 100%;
  min-width: 0;
}

.ws-tab {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 210px;
  padding: 0 8px 0 10px;
  border: none;
  border-right: 1px solid var(--border-subtle);
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--text-secondary);
  font-size: 12px;
  flex-shrink: 0;
}

.ws-tab:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.ws-tab.active {
  background: var(--bg-app);
  color: var(--text-primary);
  border-bottom-color: var(--accent-primary);
}

.ws-tab-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  flex-shrink: 0;
}

.ws-tab-dot.st-connected {
  background: var(--status-2xx);
}

.ws-tab-dot.st-connecting {
  background: var(--status-3xx);
}

.ws-tab-dot.st-error {
  background: var(--danger-text);
}

.ws-tab-dot.st-disconnected {
  background: var(--text-muted);
}

.ws-tab-title {
  min-width: 0;
}

.ws-tab-close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  border-radius: 3px;
  color: var(--text-muted);
}

.ws-tab-close:hover {
  background: var(--bg-elevated);
  color: var(--text-primary);
}

.ws-new-btn {
  margin-left: 4px;
  flex-shrink: 0;
}

.sidebar-panel {
  display: flex;
  flex-direction: column;
  flex-shrink: 0;
  background: var(--bg-surface);
  overflow: hidden;
}

.sidebar-resizer {
  width: 3px;
  flex-shrink: 0;
  background: var(--border-subtle);
  cursor: col-resize;
}

.sidebar-resizer:hover,
.sidebar-resizer.dragging {
  background: var(--accent-primary);
}

.main-area {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}

.workspace-topbar {
  display: flex;
  align-items: center;
  height: 36px;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-subtle);
}

.topbar-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 0 6px;
  border-left: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.cmd-trigger {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  padding: 0 7px;
  margin-right: 4px;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  font-size: 11px;
  cursor: pointer;
  transition:
    border-color 0.12s ease,
    color 0.12s ease,
    background-color 0.12s ease;
}

.cmd-trigger:hover {
  border-color: var(--border-strong);
  color: var(--text-primary);
  background: var(--bg-hover);
}

.cmd-trigger kbd {
  font-size: 10.5px;
  color: var(--text-secondary);
}

.workspace-body {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}
</style>
