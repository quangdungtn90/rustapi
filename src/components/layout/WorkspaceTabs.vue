<script setup lang="ts">
import { Copy, Link, Plus, Terminal, X } from "@lucide/vue";
import AppContextMenu, { type ContextMenuAction } from "@/components/common/AppContextMenu.vue";
import AppTooltip from "@/components/common/AppTooltip.vue";
import MethodBadge from "@/components/common/MethodBadge.vue";
import { buildCurlCommand } from "@/composables/useCurlExport";
import { formatShortcut } from "@/composables/usePlatform";
import { toast } from "@/composables/useToast";
import { useTabsStore, type RequestTab } from "@/stores/useTabsStore";

const tabsStore = useTabsStore();

function onMiddleClick(event: MouseEvent, id: string): void {
  if (event.button === 1) {
    event.preventDefault();
    tabsStore.closeTab(id);
  }
}

async function copyTabUrl(tab: RequestTab): Promise<void> {
  if (!tab.url.trim()) {
    toast.warning("Request URL is empty");
    return;
  }
  try {
    await navigator.clipboard.writeText(tab.url);
    toast.success("URL copied to clipboard");
  } catch {
    toast.error("Failed to copy URL");
  }
}

async function copyTabCurl(tab: RequestTab): Promise<void> {
  try {
    const input = tabsStore.buildRequestInput(tab);
    await navigator.clipboard.writeText(buildCurlCommand(input));
    toast.success("Copied as cURL", "Environment {{variables}} preserved");
  } catch {
    toast.error("Failed to copy cURL command");
  }
}

function getTabContextItems(tab: RequestTab, idx: number): ContextMenuAction[] {
  const hasOthers = tabsStore.tabs.length > 1;
  const hasRight = idx < tabsStore.tabs.length - 1;
  return [
    {
      id: "duplicate",
      label: "Duplicate Tab",
      icon: Copy,
      onSelect: () => {
        tabsStore.duplicateTab(tab.id);
      },
    },
    {
      id: "copy-url",
      label: "Copy URL",
      icon: Link,
      disabled: !tab.url.trim(),
      onSelect: () => {
        void copyTabUrl(tab);
      },
    },
    {
      id: "copy-curl",
      label: "Copy as cURL",
      icon: Terminal,
      onSelect: () => {
        void copyTabCurl(tab);
      },
    },
    { type: "separator", id: "sep-1" },
    {
      id: "close",
      label: "Close Tab",
      icon: X,
      shortcut: formatShortcut("W"),
      onSelect: () => {
        tabsStore.closeTab(tab.id);
      },
    },
    {
      id: "close-others",
      label: "Close Other Tabs",
      disabled: !hasOthers,
      onSelect: () => {
        tabsStore.closeOtherTabs(tab.id);
      },
    },
    {
      id: "close-right",
      label: "Close Tabs to the Right",
      disabled: !hasRight,
      onSelect: () => {
        tabsStore.closeTabsToRight(tab.id);
      },
    },
  ];
}
</script>

<template>
  <div class="tabs-bar" role="tablist">
    <div class="tabs-scroll">
      <AppContextMenu
        v-for="(tab, idx) in tabsStore.tabs"
        :key="tab.id"
        :items="getTabContextItems(tab, idx)"
      >
        <div
          role="tab"
          :aria-selected="tab.id === tabsStore.activeTabId"
          class="tab-item"
          :class="{ active: tab.id === tabsStore.activeTabId }"
          @click="tabsStore.setActiveTab(tab.id)"
          @auxclick="onMiddleClick($event, tab.id)"
        >
          <MethodBadge :method="tab.method" compact />
          <span class="tab-title truncate">{{ tabsStore.getTabDisplayTitle(tab) }}</span>
          <span v-if="tab.isLoading" class="loading-dot" title="Sending request..." />
          <span v-else-if="tab.dirty" class="dirty-dot" title="Unsaved changes (Ctrl+S)" />
          <button
            type="button"
            class="close-btn"
            aria-label="Close tab"
            @click.stop="tabsStore.closeTab(tab.id)"
          >
            <X :size="12" />
          </button>
        </div>
      </AppContextMenu>
    </div>

    <AppTooltip text="New Request Tab" :shortcut="formatShortcut('T')" side="bottom">
      <button
        type="button"
        class="icon-btn new-tab-btn"
        aria-label="New Request Tab"
        @click="tabsStore.createTab()"
      >
        <Plus :size="15" />
      </button>
    </AppTooltip>
  </div>
</template>

<style scoped>
.tabs-bar {
  display: flex;
  align-items: center;
  height: 36px;
  min-width: 0;
  flex: 1;
  background: var(--bg-surface);
  overflow: hidden;
}

.tabs-scroll {
  display: flex;
  align-items: stretch;
  height: 100%;
  min-width: 0;
  overflow-x: auto;
  overflow-y: hidden;
  scrollbar-width: none;
}

.tabs-scroll::-webkit-scrollbar {
  display: none;
}

.tab-item {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 120px;
  max-width: 210px;
  padding: 0 8px 0 10px;
  border-right: 1px solid var(--border-subtle);
  border-top: 2px solid transparent;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
}

.tab-item:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tab-item.active {
  background: var(--bg-app);
  color: var(--text-primary);
  border-top-color: var(--accent-primary);
}

.tab-title {
  flex: 1;
  font-size: 12px;
}

.loading-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent-primary);
  flex-shrink: 0;
}

.dirty-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--warning-text);
  flex-shrink: 0;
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
  opacity: 0.7;
}

.close-btn:hover {
  background: var(--bg-active);
  color: var(--text-primary);
  opacity: 1;
}

.new-tab-btn {
  margin: 0 4px;
  flex-shrink: 0;
}
</style>
