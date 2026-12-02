<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ChevronDown, ChevronUp } from "@lucide/vue";

const props = withDefaults(
  defineProps<{
    modelValue: number | null;
    min?: number;
    max?: number;
    step?: number;
    nullable?: boolean;
    placeholder?: string;
    suffix?: string;
    disabled?: boolean;
    id?: string;
    ariaLabel?: string;
  }>(),
  {
    min: undefined,
    max: undefined,
    step: 1,
    nullable: false,
    placeholder: "",
    suffix: undefined,
    disabled: false,
    id: undefined,
    ariaLabel: undefined,
  },
);

const emit = defineEmits<{
  "update:modelValue": [value: number | null];
}>();

const focused = ref(false);
const draft = ref<string>(formatVal(props.modelValue));

function formatVal(val: number | null): string {
  if (val === null || val === undefined || !Number.isFinite(val)) return "";
  return String(val);
}

function roundForStep(val: number, step: number): number {
  const stepStr = String(step);
  const decIdx = stepStr.indexOf(".");
  if (decIdx < 0) return Math.round(val);
  const decimals = stepStr.length - decIdx - 1;
  const factor = Math.pow(10, decimals);
  return Math.round(val * factor) / factor;
}

function clamp(val: number): number {
  let next = val;
  if (props.min !== undefined && next < props.min) next = props.min;
  if (props.max !== undefined && next > props.max) next = props.max;
  return roundForStep(next, props.step);
}

watch(
  () => props.modelValue,
  (next) => {
    if (!focused.value) {
      draft.value = formatVal(next);
    }
  },
);

const canIncrement = computed(() => {
  if (props.disabled) return false;
  if (props.max === undefined || props.modelValue === null) return true;
  return props.modelValue < props.max;
});

const canDecrement = computed(() => {
  if (props.disabled) return false;
  if (props.min === undefined || props.modelValue === null) return true;
  return props.modelValue > props.min;
});

function parseDraft(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parsed = Number(trimmed);
  return Number.isFinite(parsed) ? parsed : null;
}

function onInput(event: Event): void {
  const raw = (event.target as HTMLInputElement).value;
  draft.value = raw;

  const trimmed = raw.trim();
  if (!trimmed) {
    if (props.nullable) {
      emit("update:modelValue", null);
    }
    return;
  }

  // Allow intermediate decimal typing such as "1." without snapping immediately
  if (trimmed === "-" || trimmed.endsWith(".")) {
    return;
  }

  const parsed = Number(trimmed);
  if (Number.isFinite(parsed)) {
    emit("update:modelValue", parsed);
  }
}

function onFocus(): void {
  focused.value = true;
}

function onBlur(): void {
  focused.value = false;
  const parsed = parseDraft(draft.value);
  if (parsed === null) {
    if (props.nullable) {
      draft.value = "";
      emit("update:modelValue", null);
    } else {
      const fallback = props.modelValue ?? props.min ?? 0;
      const clamped = clamp(fallback);
      draft.value = formatVal(clamped);
      emit("update:modelValue", clamped);
    }
    return;
  }

  const clamped = clamp(parsed);
  draft.value = formatVal(clamped);
  emit("update:modelValue", clamped);
}

function stepBy(direction: 1 | -1, multiplier = 1): void {
  if (props.disabled) return;
  const parsedDraft = parseDraft(draft.value);
  const placeholderNum = parseDraft(props.placeholder);
  const base =
    parsedDraft ?? props.modelValue ?? placeholderNum ?? (props.min !== undefined ? props.min : 0);
  const delta = props.step * multiplier * direction;
  const next = clamp(base + delta);
  draft.value = formatVal(next);
  emit("update:modelValue", next);
}

function onKeyDown(event: KeyboardEvent): void {
  if (event.key === "ArrowUp") {
    event.preventDefault();
    stepBy(1, event.shiftKey ? 10 : 1);
  } else if (event.key === "ArrowDown") {
    event.preventDefault();
    stepBy(-1, event.shiftKey ? 10 : 1);
  }
}
</script>

<template>
  <div class="app-num-field" :class="{ focused, disabled }">
    <input
      :id="id"
      type="text"
      inputmode="decimal"
      role="spinbutton"
      class="app-num-input mono"
      :value="draft"
      :placeholder="placeholder"
      :disabled="disabled"
      :aria-label="ariaLabel"
      :aria-valuemin="min"
      :aria-valuemax="max"
      :aria-valuenow="modelValue ?? undefined"
      autocomplete="off"
      spellcheck="false"
      @input="onInput"
      @focus="onFocus"
      @blur="onBlur"
      @keydown="onKeyDown"
    />

    <span v-if="suffix" class="app-num-suffix mono">{{ suffix }}</span>

    <div class="app-num-steppers">
      <button
        type="button"
        class="app-num-step"
        tabindex="-1"
        aria-label="Increment value"
        :disabled="!canIncrement"
        @mousedown.prevent
        @click="stepBy(1)"
      >
        <ChevronUp :size="11" />
      </button>
      <button
        type="button"
        class="app-num-step"
        tabindex="-1"
        aria-label="Decrement value"
        :disabled="!canDecrement"
        @mousedown.prevent
        @click="stepBy(-1)"
      >
        <ChevronDown :size="11" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.app-num-field {
  display: inline-flex;
  align-items: stretch;
  width: 100%;
  height: 28px;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  overflow: hidden;
  transition:
    border-color 0.12s ease,
    box-shadow 0.12s ease,
    background-color 0.12s ease;
}

.app-num-field:hover:not(.disabled) {
  border-color: var(--border-strong);
}

.app-num-field.focused {
  border-color: var(--border-focus);
  box-shadow: 0 0 0 2px rgba(88, 166, 255, 0.18);
}

.app-num-field.disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.app-num-input {
  flex: 1;
  min-width: 0;
  width: 100%;
  height: 100%;
  padding: 0 6px 0 8px;
  border: none;
  background: transparent;
  color: var(--text-primary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  text-align: right;
  outline: none;
}

.app-num-input::placeholder {
  color: var(--text-muted);
}

.app-num-input:disabled {
  cursor: not-allowed;
}

.app-num-suffix {
  display: inline-flex;
  align-items: center;
  padding-right: 6px;
  font-size: 11px;
  color: var(--text-muted);
  user-select: none;
  flex-shrink: 0;
}

.app-num-steppers {
  display: flex;
  flex-direction: column;
  width: 20px;
  border-left: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.app-num-step {
  flex: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 0;
  border: none;
  background: var(--bg-surface);
  color: var(--text-secondary);
  cursor: pointer;
  line-height: 1;
  transition:
    background-color 0.08s ease,
    color 0.08s ease;
}

.app-num-step + .app-num-step {
  border-top: 1px solid var(--border-subtle);
}

.app-num-step:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.app-num-step:active:not(:disabled) {
  background: var(--bg-active);
}

.app-num-step:disabled {
  opacity: 0.35;
  cursor: not-allowed;
}
</style>
