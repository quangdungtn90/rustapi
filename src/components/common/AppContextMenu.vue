<script setup lang="ts">
import type { Component } from "vue";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuPortal,
  ContextMenuRoot,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "reka-ui";

export type ContextMenuAction =
  | {
      type?: "item";
      id: string;
      label: string;
      icon?: Component;
      shortcut?: string;
      danger?: boolean;
      disabled?: boolean;
      onSelect: () => void;
    }
  | {
      type: "separator";
      id: string;
    };

defineProps<{
  items: ContextMenuAction[];
}>();
</script>

<template>
  <ContextMenuRoot>
    <ContextMenuTrigger as-child>
      <slot />
    </ContextMenuTrigger>

    <ContextMenuPortal>
      <ContextMenuContent class="app-ctx-content" :collision-padding="8">
        <template v-for="entry in items" :key="entry.id">
          <ContextMenuSeparator
            v-if="entry.type === 'separator'"
            class="app-ctx-separator"
          />
          <ContextMenuItem
            v-else
            class="app-ctx-item"
            :class="{ danger: entry.danger }"
            :disabled="entry.disabled"
            @select="entry.onSelect"
          >
            <span class="app-ctx-left">
              <component
                :is="entry.icon"
                v-if="entry.icon"
                :size="13"
                class="app-ctx-icon"
              />
              <span>{{ entry.label }}</span>
            </span>
            <kbd v-if="entry.shortcut" class="app-ctx-kbd mono">
              {{ entry.shortcut }}
            </kbd>
          </ContextMenuItem>
        </template>
      </ContextMenuContent>
    </ContextMenuPortal>
  </ContextMenuRoot>
</template>

<style>
.app-ctx-content {
  z-index: 2500;
  min-width: 196px;
  padding: 4px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: 8px;
  box-shadow:
    0 12px 32px rgba(0, 0, 0, 0.44),
    0 2px 8px rgba(0, 0, 0, 0.24);
  color: var(--text-primary);
  animation: appCtxIn 0.1s cubic-bezier(0.16, 1, 0.3, 1);
  transform-origin: var(--reka-context-menu-content-transform-origin);
}

.app-ctx-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  min-height: 28px;
  padding: 5px 9px;
  border-radius: 5px;
  font-size: 12.5px;
  color: var(--text-primary);
  cursor: pointer;
  outline: none;
  user-select: none;
  transition: background-color 0.08s ease;
}

.app-ctx-item[data-highlighted] {
  background: var(--bg-active);
}

.app-ctx-item[data-disabled] {
  opacity: 0.42;
  pointer-events: none;
}

.app-ctx-item.danger {
  color: var(--danger-text);
}

.app-ctx-item.danger[data-highlighted] {
  background: var(--danger-bg);
}

.app-ctx-left {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.app-ctx-icon {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.app-ctx-item.danger .app-ctx-icon {
  color: var(--danger-text);
}

.app-ctx-kbd {
  font-size: 10.5px;
  color: var(--text-muted);
}

.app-ctx-separator {
  height: 1px;
  margin: 4px 4px;
  background: var(--border-subtle);
}

@keyframes appCtxIn {
  from {
    opacity: 0;
    transform: scale(0.97);
  }
  to {
    opacity: 1;
    transform: scale(1);
  }
}
</style>
