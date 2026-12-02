<script setup lang="ts">
import { SwitchRoot, SwitchThumb } from "reka-ui";

withDefaults(
  defineProps<{
    modelValue: boolean;
    disabled?: boolean;
    id?: string;
    ariaLabel?: string;
    size?: "sm" | "md";
  }>(),
  {
    disabled: false,
    id: undefined,
    ariaLabel: undefined,
    size: "md",
  },
);

const emit = defineEmits<{
  "update:modelValue": [value: boolean];
}>();
</script>

<template>
  <SwitchRoot
    :id="id"
    :model-value="modelValue"
    :disabled="disabled"
    :aria-label="ariaLabel"
    class="app-switch"
    :class="`size-${size}`"
    @update:model-value="emit('update:modelValue', $event)"
  >
    <SwitchThumb class="app-switch-thumb" />
  </SwitchRoot>
</template>

<style scoped>
.app-switch {
  position: relative;
  display: inline-flex;
  align-items: center;
  padding: 2px;
  border: 1px solid var(--border-strong);
  border-radius: 999px;
  background: var(--control-track-off);
  cursor: pointer;
  outline: none;
  flex-shrink: 0;
  transition:
    background-color 0.14s ease,
    border-color 0.14s ease,
    box-shadow 0.14s ease,
    opacity 0.14s ease;
}

.app-switch.size-md {
  width: 34px;
  height: 19px;
}

.app-switch.size-sm {
  width: 28px;
  height: 16px;
}

.app-switch[data-state="checked"] {
  background: var(--accent-primary);
  border-color: var(--accent-primary);
}

.app-switch:hover:not(:disabled):not([data-state="checked"]) {
  background: var(--control-track-off-hover);
  border-color: var(--text-muted);
}

.app-switch:hover:not(:disabled)[data-state="checked"] {
  background: var(--accent-primary-hover);
  border-color: var(--accent-primary-hover);
}

.app-switch:focus-visible {
  box-shadow: 0 0 0 2px rgba(88, 166, 255, 0.28);
}

.app-switch:disabled,
.app-switch[data-disabled] {
  opacity: 0.48;
  filter: grayscale(0.35);
  cursor: not-allowed;
}

.app-switch-thumb {
  display: block;
  border-radius: 999px;
  background: #ffffff;
  box-shadow:
    0 1px 3px rgba(0, 0, 0, 0.32),
    0 0 0 0.5px rgba(0, 0, 0, 0.08);
  transition: transform 0.15s cubic-bezier(0.16, 1, 0.3, 1);
}

.size-md .app-switch-thumb {
  width: 13px;
  height: 13px;
}

.size-md[data-state="checked"] .app-switch-thumb {
  transform: translateX(15px);
}

.size-sm .app-switch-thumb {
  width: 10px;
  height: 10px;
}

.size-sm[data-state="checked"] .app-switch-thumb {
  transform: translateX(12px);
}
</style>
