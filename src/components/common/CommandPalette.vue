<script setup lang="ts">
import { computed, nextTick, ref, watch, type Component } from "vue";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  Check,
  Columns2,
  FolderOpen,
  Globe,
  History,
  Moon,
  PlugZap,
  Plus,
  Search,
  Settings,
  Sun,
  Terminal,
} from "@lucide/vue";
import AppDialog from "@/components/common/AppDialog.vue";
import MethodBadge from "@/components/common/MethodBadge.vue";
import type { SidebarSection } from "@/components/layout/AppShell.vue";
import { buildCurlCommand } from "@/composables/useCurlExport";
import { isCurlCommand, parseCurlCommand } from "@/composables/useCurlImport";
import { formatShortcut } from "@/composables/usePlatform";
import { toast } from "@/composables/useToast";
import { importHarFile } from "@/services/importExportService";
import { useCollectionsStore } from "@/stores/useCollectionsStore";
import { useEnvironmentStore } from "@/stores/useEnvironmentStore";
import { useSettingsStore } from "@/stores/useSettingsStore";
import { useTabsStore } from "@/stores/useTabsStore";
import { useWebSocketStore } from "@/stores/useWebSocketStore";
import type { FolderTreeNode } from "@/types/collection";
import type { HttpMethod } from "@/types/http";

const props = defineProps<{
  open: boolean;
}>();

const emit = defineEmits<{
  close: [];
  openSettings: [];
  sectionChange: [section: SidebarSection];
}>();

const collectionsStore = useCollectionsStore();
const envStore = useEnvironmentStore();
const settingsStore = useSettingsStore();
const tabsStore = useTabsStore();
const wsStore = useWebSocketStore();

const query = ref("");
const activeIdx = ref(0);
const searchInputRef = ref<HTMLInputElement | null>(null);
const listRef = ref<HTMLDivElement | null>(null);

interface PaletteItem {
  id: string;
  group: "Requests" | "Environments" | "Commands";
  title: string;
  subtitle?: string;
  method?: HttpMethod;
  icon?: Component;
  badge?: string;
  shortcut?: string;
  searchHaystack: string;
  run: () => void | Promise<void>;
}

function collectFolderRequests(
  folderNode: FolderTreeNode,
  pathPrefix: string,
  out: PaletteItem[],
): void {
  const currentPath = `${pathPrefix} / ${folderNode.folder.name}`;
  for (const req of folderNode.requests) {
    out.push({
      id: `req:${req.id}`,
      group: "Requests",
      title: req.name,
      subtitle: `${currentPath} · ${req.url}`,
      method: req.method,
      searchHaystack: `${req.method} ${req.name} ${req.url} ${currentPath}`.toLowerCase(),
      run: async () => {
        emit("sectionChange", "collections");
        await collectionsStore.openRequest(req.id);
      },
    });
  }
  for (const child of folderNode.folders) {
    collectFolderRequests(child, currentPath, out);
  }
}

const allItems = computed<PaletteItem[]>(() => {
  const items: PaletteItem[] = [];

  // 1. Saved Requests across all Collections
  for (const tree of collectionsStore.trees) {
    const colName = tree.collection.name;
    for (const req of tree.requests) {
      items.push({
        id: `req:${req.id}`,
        group: "Requests",
        title: req.name,
        subtitle: `${colName} · ${req.url}`,
        method: req.method,
        searchHaystack: `${req.method} ${req.name} ${req.url} ${colName}`.toLowerCase(),
        run: async () => {
          emit("sectionChange", "collections");
          await collectionsStore.openRequest(req.id);
        },
      });
    }
    for (const folder of tree.folders) {
      collectFolderRequests(folder, colName, items);
    }
  }

  // 2. Environments
  items.push({
    id: "env:none",
    group: "Environments",
    title: "No Environment",
    subtitle: "Disable active environment variables",
    icon: Globe,
    badge: envStore.activeEnvironmentId === null ? "Active" : undefined,
    searchHaystack: "no environment disable clear env",
    run: async () => {
      await envStore.setActiveEnvironment(null);
      toast.info("Environment cleared", "Running with No Environment");
    },
  });

  for (const env of envStore.environments) {
    items.push({
      id: `env:${env.id}`,
      group: "Environments",
      title: `Switch to ${env.name}`,
      subtitle: `${env.variableCount} variable${env.variableCount === 1 ? "" : "s"}`,
      icon: Globe,
      badge: envStore.activeEnvironmentId === env.id ? "Active" : undefined,
      searchHaystack: `environment env switch ${env.name}`.toLowerCase(),
      run: async () => {
        await envStore.setActiveEnvironment(env.id);
        toast.success(`Active Environment: ${env.name}`);
      },
    });
  }

  // 3. Quick Commands
  items.push(
    {
      id: "cmd:new-tab",
      group: "Commands",
      title: "New HTTP Request Tab",
      icon: Plus,
      shortcut: formatShortcut("T"),
      searchHaystack: "new http request tab create",
      run: () => {
        emit("sectionChange", "history");
        tabsStore.createTab();
      },
    },
    {
      id: "cmd:new-ws",
      group: "Commands",
      title: "New WebSocket Session",
      icon: PlugZap,
      searchHaystack: "new websocket ws session socket",
      run: () => {
        emit("sectionChange", "websocket");
        wsStore.createSession();
      },
    },
    {
      id: "cmd:import-curl-clipboard",
      group: "Commands",
      title: "Import cURL from Clipboard",
      subtitle: "Parse copied cURL command into a new HTTP tab",
      icon: Terminal,
      searchHaystack: "import curl paste clipboard new request",
      run: async () => {
        const text = await navigator.clipboard.readText();
        if (!isCurlCommand(text)) {
          toast.error("No cURL found in clipboard", "Copy a curl command first");
          return;
        }
        try {
          const { request } = parseCurlCommand(text);
          emit("sectionChange", "history");
          tabsStore.openRequestInNewTab(request);
          toast.success("Imported cURL command", `${request.method} ${request.url}`);
        } catch (err) {
          toast.error(
            "Invalid cURL command",
            err instanceof Error ? err.message : String(err),
          );
        }
      },
    },
    {
      id: "cmd:import-har",
      group: "Commands",
      title: "Import HAR Recording (.har)",
      subtitle: "Extract browser DevTools API calls into a new Collection (API-only filter)",
      icon: Globe,
      searchHaystack: "import har chrome devtools browser recording collection",
      run: async () => {
        try {
          const selected = await openDialog({
            title: "Import HAR Recording (Chrome / Edge / Firefox DevTools)",
            multiple: false,
            directory: false,
            filters: [{ name: "HAR Recording (.har)", extensions: ["har", "json"] }],
          });
          if (typeof selected !== "string" || !selected) return;
          const report = await importHarFile(selected, true);
          emit("sectionChange", "collections");
          collectionsStore.expandNode(report.collectionId);
          await collectionsStore.load();
          toast.success(
            "HAR recording imported",
            `"${report.collectionName}": ${report.requestsImported} request(s) (${report.filteredOutCount} filtered)`,
          );
        } catch (err) {
          toast.error("HAR import failed", err instanceof Error ? err.message : String(err));
        }
      },
    },
    {
      id: "cmd:copy-curl",
      group: "Commands",
      title: "Copy Active Request as cURL",
      subtitle: tabsStore.activeTab.url || "Current HTTP tab",
      icon: Terminal,
      searchHaystack: "copy curl export active request command",
      run: async () => {
        const input = tabsStore.buildRequestInput(tabsStore.activeTab);
        const curl = buildCurlCommand(input);
        await navigator.clipboard.writeText(curl);
        toast.success("Copied as cURL", "Environment {{variables}} kept intact");
      },
    },
    {
      id: "cmd:theme",
      group: "Commands",
      title:
        settingsStore.settings.theme === "dark"
          ? "Switch to Light Theme"
          : "Switch to Dark Theme",
      icon: settingsStore.settings.theme === "dark" ? Sun : Moon,
      searchHaystack: "theme dark light appearance color mode",
      run: () => {
        void settingsStore.toggleTheme();
      },
    },
    {
      id: "cmd:split",
      group: "Commands",
      title: "Toggle Split Orientation (Horizontal / Vertical)",
      icon: Columns2,
      searchHaystack: "layout split horizontal vertical pane",
      run: () => {
        void settingsStore.toggleSplitOrientation();
      },
    },
    {
      id: "cmd:nav-history",
      group: "Commands",
      title: "Go to History",
      icon: History,
      searchHaystack: "sidebar history recent requests",
      run: () => emit("sectionChange", "history"),
    },
    {
      id: "cmd:nav-collections",
      group: "Commands",
      title: "Go to Collections",
      icon: FolderOpen,
      searchHaystack: "sidebar collections folders saved",
      run: () => emit("sectionChange", "collections"),
    },
    {
      id: "cmd:nav-envs",
      group: "Commands",
      title: "Manage Environments",
      icon: Globe,
      searchHaystack: "sidebar manage environments variables secrets",
      run: () => emit("sectionChange", "environments"),
    },
    {
      id: "cmd:nav-ws",
      group: "Commands",
      title: "Go to WebSocket Client",
      icon: PlugZap,
      searchHaystack: "sidebar websocket client ws wss",
      run: () => emit("sectionChange", "websocket"),
    },
    {
      id: "cmd:settings",
      group: "Commands",
      title: "Open Application Settings",
      subtitle: "General, Network & TLS, Backup & Restore, Diagnostics",
      icon: Settings,
      searchHaystack: "settings preferences proxy ca certificate backup restore diagnostics",
      run: () => emit("openSettings"),
    },
  );

  return items;
});

const filteredItems = computed<PaletteItem[]>(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) {
    // Show quick commands + top saved requests + environments
    return allItems.value.slice(0, 40);
  }
  const tokens = q.split(/\s+/).filter(Boolean);
  return allItems.value
    .filter((item) => tokens.every((tok) => item.searchHaystack.includes(tok)))
    .slice(0, 50);
});

interface GroupedSection {
  group: PaletteItem["group"];
  entries: { item: PaletteItem; flatIndex: number }[];
}

const groupedItems = computed<GroupedSection[]>(() => {
  const order: PaletteItem["group"][] = ["Requests", "Environments", "Commands"];
  const map = new Map<PaletteItem["group"], { item: PaletteItem; flatIndex: number }[]>();
  filteredItems.value.forEach((item, idx) => {
    const list = map.get(item.group) ?? [];
    list.push({ item, flatIndex: idx });
    map.set(item.group, list);
  });
  return order
    .filter((g) => (map.get(g)?.length ?? 0) > 0)
    .map((group) => ({ group, entries: map.get(group)! }));
});

watch(
  () => props.open,
  async (isOpen) => {
    if (!isOpen) return;
    query.value = "";
    activeIdx.value = 0;
    await nextTick();
    searchInputRef.value?.focus();
  },
);

watch(filteredItems, () => {
  activeIdx.value = 0;
});

function scrollActiveIntoView(): void {
  nextTick(() => {
    const el = listRef.value?.querySelector<HTMLElement>(`[data-idx="${activeIdx.value}"]`);
    el?.scrollIntoView({ block: "nearest" });
  });
}

function executeItem(item: PaletteItem): void {
  emit("close");
  void item.run();
}

function onKeyDown(event: KeyboardEvent): void {
  const total = filteredItems.value.length;
  if (event.key === "ArrowDown") {
    event.preventDefault();
    if (total > 0) {
      activeIdx.value = (activeIdx.value + 1) % total;
      scrollActiveIntoView();
    }
  } else if (event.key === "ArrowUp") {
    event.preventDefault();
    if (total > 0) {
      activeIdx.value = (activeIdx.value - 1 + total) % total;
      scrollActiveIntoView();
    }
  } else if (event.key === "Enter") {
    event.preventDefault();
    const target = filteredItems.value[activeIdx.value];
    if (target) {
      executeItem(target);
    }
  }
}
</script>

<template>
  <AppDialog
    :open="open"
    title="Command Palette"
    width="560px"
    max-height="72vh"
    @close="emit('close')"
  >
    <div class="palette-shell" @keydown="onKeyDown">
      <div class="palette-search">
        <Search :size="15" class="search-icon" />
        <input
          ref="searchInputRef"
          v-model="query"
          type="text"
          class="palette-input"
          placeholder="Search requests, environments, or commands..."
          spellcheck="false"
          autocomplete="off"
        />
        <kbd class="esc-hint mono">Esc</kbd>
      </div>

      <div ref="listRef" class="palette-list">
        <div v-if="groupedItems.length === 0" class="palette-empty">
          No matching requests, environments, or commands.
        </div>

        <div v-for="section in groupedItems" :key="section.group" class="palette-group">
          <div class="group-heading">{{ section.group }}</div>
          <button
            v-for="{ item, flatIndex } in section.entries"
            :key="item.id"
            :data-idx="flatIndex"
            type="button"
            class="palette-row"
            :class="{ active: flatIndex === activeIdx }"
            @mouseenter="activeIdx = flatIndex"
            @click="executeItem(item)"
          >
            <div class="row-left">
              <MethodBadge v-if="item.method" :method="item.method" compact />
              <component :is="item.icon" v-else-if="item.icon" :size="14" class="row-icon" />
              <div class="row-text">
                <span class="row-title truncate">{{ item.title }}</span>
                <span v-if="item.subtitle" class="row-sub mono truncate">{{ item.subtitle }}</span>
              </div>
            </div>

            <div class="row-right">
              <span v-if="item.badge" class="active-badge">
                <Check :size="11" />
                <span>{{ item.badge }}</span>
              </span>
              <kbd v-if="item.shortcut" class="row-kbd mono">{{ item.shortcut }}</kbd>
            </div>
          </button>
        </div>
      </div>

      <div class="palette-footer">
        <span><kbd class="mono">↑↓</kbd> navigate</span>
        <span><kbd class="mono">↵</kbd> select</span>
        <span><kbd class="mono">Esc</kbd> close</span>
      </div>
    </div>
  </AppDialog>
</template>

<style scoped>
.palette-shell {
  display: flex;
  flex-direction: column;
  max-height: 72vh;
  overflow: hidden;
}

.palette-search {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 11px 14px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface);
  flex-shrink: 0;
}

.search-icon {
  color: var(--text-muted);
  flex-shrink: 0;
}

.palette-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: var(--text-primary);
  font-size: 13.5px;
}

.palette-input::placeholder {
  color: var(--text-muted);
}

.esc-hint {
  padding: 2px 6px;
  border: 1px solid var(--border-default);
  border-radius: 4px;
  background: var(--bg-input);
  color: var(--text-muted);
  font-size: 10.5px;
}

.palette-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 6px;
}

.palette-empty {
  padding: 28px 16px;
  text-align: center;
  font-size: 12.5px;
  color: var(--text-muted);
}

.palette-group + .palette-group {
  margin-top: 6px;
  padding-top: 6px;
  border-top: 1px solid var(--border-subtle);
}

.group-heading {
  padding: 4px 8px 4px;
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.palette-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  width: 100%;
  padding: 7px 9px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--text-primary);
  text-align: left;
  cursor: pointer;
}

.palette-row.active {
  background: var(--bg-active);
}

.row-left {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
  flex: 1;
}

.row-icon {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.row-text {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.row-title {
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-primary);
}

.row-sub {
  font-size: 11px;
  color: var(--text-muted);
}

.row-right {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.active-badge {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 1px 6px;
  border-radius: 999px;
  background: rgba(63, 185, 80, 0.14);
  color: var(--status-2xx);
  font-size: 10.5px;
  font-weight: 600;
}

.row-kbd {
  padding: 2px 6px;
  border: 1px solid var(--border-default);
  border-radius: 4px;
  background: var(--bg-input);
  color: var(--text-secondary);
  font-size: 10.5px;
}

.palette-footer {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 7px 14px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-app);
  font-size: 11px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.palette-footer kbd {
  padding: 1px 4px;
  margin-right: 3px;
  border: 1px solid var(--border-default);
  border-radius: 3px;
  background: var(--bg-surface);
  color: var(--text-secondary);
  font-size: 10px;
}
</style>
