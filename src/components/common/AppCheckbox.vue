<script setup lang="ts">
import { Check } from "@lucide/vue";
import { CheckboxIndicator, CheckboxRoot } from "reka-ui";

withDefaults(
  defineProps<{
    modelValue: boolean;
    disabled?: boolean;
    id?: string;
    ariaLabel?: string;
  }>(),
  {
    disabled: false,
    id: undefined,
    ariaLabel: undefined,
  },
);

const emit = defineEmits<{
  "update:modelValue": [value: boolean];
}>();

function onUpdate(val: boolean | "indeterminate"): void {
  emit("update:modelValue", val === true);
}
</script>

<template>
  <CheckboxRoot
    :id="id"
    :model-value="modelValue"
    :disabled="disabled"
    :aria-label="ariaLabel"
    class="app-checkbox"
    @update:model-value="onUpdate"
  >
    <CheckboxIndicator class="app-checkbox-indicator">
      <Check :size="11" :stroke-width="2.8" />
    </CheckboxIndicator>
  </CheckboxRoot>
</template>

<style scoped>
.app-checkbox {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 15px;
  height: 15px;
  padding: 0;
  border-radius: 4px;
  border: 1px solid var(--border-strong);
  background: var(--bg-input);
  color: #ffffff;
  cursor: pointer;
  outline: none;
  flex-shrink: 0;
  transition:
    background-color 0.1s ease,
    border-color 0.1s ease,
    box-shadow 0.1s ease;
}

.app-checkbox:hover:not(:disabled):not([data-state="checked"]) {
  border-color: var(--accent-primary);
  background: var(--bg-surface);
}

.app-checkbox[data-state="checked"] {
  background: var(--accent-primary);
  border-color: var(--accent-primary);
}

.app-checkbox:focus-visible {
  box-shadow: 0 0 0 2px rgba(88, 166, 255, 0.28);
}

.app-checkbox:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.app-checkbox-indicator {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  line-height: 1;
}
</style>
