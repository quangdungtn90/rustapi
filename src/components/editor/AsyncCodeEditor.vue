<script setup lang="ts">
import { defineAsyncComponent, h, ref, watch } from "vue";
import type { ThemeMode } from "@/types/settings";

const props = withDefaults(
  defineProps<{
    modelValue: string;
    language?: "json" | "text";
    readOnly?: boolean;
    theme?: ThemeMode;
    placeholder?: string;
    lineWrap?: boolean;
    searchNonce?: number;
  }>(),
  {
    language: "text",
    readOnly: false,
    theme: "dark",
    placeholder: "",
    lineWrap: false,
    searchNonce: 0,
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
}>();

const LoadingPlaceholder = {
  render() {
    return h("div", { class: "cm-async-skeleton mono" }, "Loading editor...");
  },
};

const LazyCodeEditor = defineAsyncComponent({
  loader: () => import("@/components/editor/CodeEditor.vue"),
  loadingComponent: LoadingPlaceholder,
  delay: 60,
});

interface CodeEditorExposed {
  triggerSearch: () => void;
  triggerFoldAll: () => void;
  triggerUnfoldAll: () => void;
}

const innerRef = ref<CodeEditorExposed | null>(null);
const pendingSearch = ref(false);

function triggerSearch(): void {
  if (innerRef.value?.triggerSearch) {
    innerRef.value.triggerSearch();
  } else {
    pendingSearch.value = true;
  }
}

function triggerFoldAll(): void {
  innerRef.value?.triggerFoldAll?.();
}

function triggerUnfoldAll(): void {
  innerRef.value?.triggerUnfoldAll?.();
}

watch(
  () => props.searchNonce,
  (next, prev) => {
    if (next && next !== prev) {
      triggerSearch();
    }
  },
);

watch(innerRef, (instance) => {
  if (instance && pendingSearch.value) {
    pendingSearch.value = false;
    instance.triggerSearch();
  }
});

defineExpose({ triggerSearch, triggerFoldAll, triggerUnfoldAll });
</script>

<template>
  <LazyCodeEditor
    ref="innerRef"
    :model-value="modelValue"
    :language="language"
    :read-only="readOnly"
    :theme="theme"
    :placeholder="placeholder"
    :line-wrap="lineWrap"
    @update:model-value="emit('update:modelValue', $event)"
  />
</template>

<style scoped>
:deep(.cm-async-skeleton) {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 100%;
  min-height: 80px;
  font-size: 11.5px;
  color: var(--text-muted);
  background: var(--bg-input);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
}
</style>
