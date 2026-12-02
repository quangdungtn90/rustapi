<script setup lang="ts">
import { computed } from "vue";
import { Check, ChevronDown } from "@lucide/vue";
import {
  SelectContent,
  SelectItem,
  SelectItemIndicator,
  SelectItemText,
  SelectPortal,
  SelectRoot,
  SelectTrigger,
  SelectValue,
  SelectViewport,
} from "reka-ui";

export interface SelectOption {
  value: string;
  label: string;
  color?: string;
  description?: string;
  disabled?: boolean;
}

const EMPTY_SENTINEL = "__RUSTAPI_SELECT_EMPTY__";

const props = withDefaults(
  defineProps<{
    modelValue: string;
    options: SelectOption[];
    id?: string;
    ariaLabel?: string;
    placeholder?: string;
    disabled?: boolean;
    mono?: boolean;
    size?: "xs" | "sm" | "md";
    triggerColor?: string;
    align?: "start" | "center" | "end";
    matchTriggerWidth?: boolean;
  }>(),
  {
    id: undefined,
    ariaLabel: undefined,
    placeholder: "Select...",
    disabled: false,
    mono: false,
    size: "sm",
    triggerColor: undefined,
    align: "start",
    matchTriggerWidth: true,
  },
);

const emit = defineEmits<{
  "update:modelValue": [value: string];
}>();

function toInternal(val: string): string {
  return val === "" ? EMPTY_SENTINEL : val;
}

function fromInternal(val: string): string {
  return val === EMPTY_SENTINEL ? "" : val;
}

const internalValue = computed<string>({
  get: () => toInternal(props.modelValue),
  set: (next) => emit("update:modelValue", fromInternal(next)),
});

const selectedOption = computed<SelectOption | undefined>(() =>
  props.options.find((opt) => opt.value === props.modelValue),
);

const effectiveTriggerColor = computed<string | undefined>(
  () => props.triggerColor ?? selectedOption.value?.color,
);
</script>

<template>
  <SelectRoot v-model="internalValue" :disabled="disabled">
    <SelectTrigger
      :id="id"
      class="app-select-trigger"
      :class="[`size-${size}`, { mono }]"
      :aria-label="ariaLabel"
      :style="effectiveTriggerColor ? { color: effectiveTriggerColor } : undefined"
    >
      <SelectValue :placeholder="placeholder" class="app-select-value" />
      <ChevronDown :size="size === 'xs' ? 12 : 13" class="app-select-chevron" />
    </SelectTrigger>

    <SelectPortal>
      <SelectContent
        class="app-select-content"
        :class="{ mono, 'match-width': matchTriggerWidth }"
        position="popper"
        :side-offset="4"
        :align="align"
        :collision-padding="8"
      >
        <SelectViewport class="app-select-viewport">
          <SelectItem
            v-for="opt in options"
            :key="toInternal(opt.value)"
            :value="toInternal(opt.value)"
            :disabled="opt.disabled"
            class="app-select-item"
          >
            <SelectItemIndicator class="app-select-check">
              <Check :size="13" />
            </SelectItemIndicator>
            <div class="app-select-item-body">
              <SelectItemText as-child>
                <span
                  class="app-select-item-label"
                  :style="opt.color ? { color: opt.color, fontWeight: 700 } : undefined"
                >
                  {{ opt.label }}
                </span>
              </SelectItemText>
              <span v-if="opt.description" class="app-select-item-desc">
                {{ opt.description }}
              </span>
            </div>
          </SelectItem>
        </SelectViewport>
      </SelectContent>
    </SelectPortal>
  </SelectRoot>
</template>

<style scoped>
.app-select-trigger {
  display: inline-flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  width: 100%;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  color: var(--text-primary);
  font-family: inherit;
  cursor: pointer;
  outline: none;
  user-select: none;
  transition:
    border-color 0.12s ease,
    background-color 0.12s ease,
    box-shadow 0.12s ease;
}

.app-select-trigger.mono {
  font-family: var(--font-mono);
}

.app-select-trigger.size-xs {
  height: 24px;
  padding: 0 6px 0 8px;
  font-size: 11.5px;
}

.app-select-trigger.size-sm {
  height: 28px;
  padding: 0 8px 0 10px;
  font-size: 12.5px;
}

.app-select-trigger.size-md {
  height: 32px;
  padding: 0 8px 0 10px;
  font-size: 12.5px;
}

.app-select-trigger:hover:not(:disabled) {
  border-color: var(--border-strong);
  background: var(--bg-surface);
}

.app-select-trigger:focus-visible,
.app-select-trigger[data-state="open"] {
  border-color: var(--border-focus);
  box-shadow: 0 0 0 2px rgba(88, 166, 255, 0.18);
}

.app-select-trigger:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.app-select-value {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
  text-align: left;
}

.app-select-chevron {
  flex-shrink: 0;
  color: var(--text-muted);
  transition: transform 0.14s ease, color 0.12s ease;
}

.app-select-trigger:hover:not(:disabled) .app-select-chevron,
.app-select-trigger[data-state="open"] .app-select-chevron {
  color: var(--text-secondary);
}

.app-select-trigger[data-state="open"] .app-select-chevron {
  transform: rotate(180deg);
}
</style>

<!-- Portal styles must be unscoped because SelectPortal teleports content to document.body -->
<style>
.app-select-content {
  z-index: 2200;
  min-width: 140px;
  max-width: min(360px, calc(100vw - 24px));
  max-height: var(--reka-select-content-available-height, 280px);
  overflow: hidden;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: 8px;
  box-shadow:
    0 10px 28px rgba(0, 0, 0, 0.36),
    0 2px 8px rgba(0, 0, 0, 0.2);
  color: var(--text-primary);
  animation: appSelectFadeIn 0.11s cubic-bezier(0.16, 1, 0.3, 1);
  transform-origin: var(--reka-select-content-transform-origin);
}

.app-select-content.match-width {
  min-width: var(--reka-select-trigger-width);
}

.app-select-content.mono {
  font-family: var(--font-mono);
}

.app-select-viewport {
  padding: 4px;
  max-height: 268px;
  overflow-y: auto;
}

.app-select-item {
  position: relative;
  display: flex;
  align-items: center;
  min-height: 28px;
  padding: 5px 10px 5px 28px;
  border-radius: 5px;
  font-size: 12.5px;
  line-height: 1.3;
  color: var(--text-primary);
  cursor: pointer;
  outline: none;
  user-select: none;
  transition: background-color 0.08s ease;
}

.app-select-item[data-highlighted] {
  background: var(--bg-active);
  color: var(--text-primary);
}

.app-select-item[data-state="checked"] {
  background: rgba(88, 166, 255, 0.12);
}

.app-select-item[data-state="checked"][data-highlighted] {
  background: rgba(88, 166, 255, 0.2);
}

.app-select-item[data-disabled] {
  opacity: 0.42;
  pointer-events: none;
}

.app-select-check {
  position: absolute;
  left: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--accent-primary);
}

.app-select-item-body {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.app-select-item-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.app-select-item-desc {
  font-size: 11px;
  color: var(--text-muted);
  font-family: var(--font-sans);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@keyframes appSelectFadeIn {
  from {
    opacity: 0;
    transform: translateY(-3px) scale(0.985);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}
</style>
