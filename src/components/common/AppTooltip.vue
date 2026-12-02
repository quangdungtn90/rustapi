<script setup lang="ts">
import {
  TooltipContent,
  TooltipPortal,
  TooltipRoot,
  TooltipTrigger,
} from "reka-ui";

withDefaults(
  defineProps<{
    text: string;
    shortcut?: string;
    side?: "top" | "right" | "bottom" | "left";
    align?: "start" | "center" | "end";
    disabled?: boolean;
  }>(),
  {
    shortcut: undefined,
    side: "top",
    align: "center",
    disabled: false,
  },
);
</script>

<template>
  <TooltipRoot :disabled="disabled || !text">
    <TooltipTrigger as-child>
      <slot />
    </TooltipTrigger>
    <TooltipPortal>
      <TooltipContent
        class="app-tooltip-content"
        :side="side"
        :align="align"
        :side-offset="6"
        :collision-padding="8"
      >
        <span>{{ text }}</span>
        <kbd v-if="shortcut" class="app-tooltip-kbd mono">{{ shortcut }}</kbd>
      </TooltipContent>
    </TooltipPortal>
  </TooltipRoot>
</template>

<style>
.app-tooltip-content {
  z-index: 2600;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 280px;
  padding: 5px 8px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: 6px;
  color: var(--text-primary);
  font-size: 11.5px;
  font-weight: 500;
  line-height: 1.3;
  box-shadow: 0 6px 20px rgba(0, 0, 0, 0.36);
  user-select: none;
  pointer-events: none;
  animation: appTooltipIn 0.1s cubic-bezier(0.16, 1, 0.3, 1);
}

.app-tooltip-kbd {
  padding: 1px 5px;
  border-radius: 4px;
  border: 1px solid var(--border-default);
  background: var(--bg-input);
  color: var(--text-secondary);
  font-size: 10.5px;
  line-height: 1.2;
}

@keyframes appTooltipIn {
  from {
    opacity: 0;
    transform: scale(0.96);
  }
  to {
    opacity: 1;
    transform: scale(1);
  }
}
</style>
