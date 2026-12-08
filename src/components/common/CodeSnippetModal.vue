<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { Check, Copy } from "@lucide/vue";
import AppDialog from "@/components/common/AppDialog.vue";
import AppSelect from "@/components/common/AppSelect.vue";
import {
  CODE_LANGUAGE_OPTIONS,
  generateCodeSnippet,
  type CodeLanguage,
} from "@/composables/useCodeGenerator";
import { toast } from "@/composables/useToast";
import { useTabsStore } from "@/stores/useTabsStore";

const props = defineProps<{
  open: boolean;
}>();

const emit = defineEmits<{
  close: [];
}>();

const tabsStore = useTabsStore();
const language = ref<CodeLanguage>("curl");
const copied = ref(false);
let resetTimer: ReturnType<typeof setTimeout> | null = null;

const snippet = computed(() => {
  if (!props.open) return "";
  const input = tabsStore.buildRequestInput(tabsStore.activeTab);
  return generateCodeSnippet(input, language.value);
});

async function copySnippet(): Promise<void> {
  try {
    await navigator.clipboard.writeText(snippet.value);
    copied.value = true;
    toast.success("Code snippet copied");
    if (resetTimer !== null) clearTimeout(resetTimer);
    resetTimer = setTimeout(() => {
      resetTimer = null;
      copied.value = false;
    }, 1500);
  } catch (err) {
    toast.error("Copy failed", err instanceof Error ? err.message : String(err));
  }
}

onBeforeUnmount(() => {
  if (resetTimer !== null) {
    clearTimeout(resetTimer);
    resetTimer = null;
  }
});
</script>

<template>
  <AppDialog
    :open="open"
    title="Code Snippet"
    description="Environment {{variables}} are preserved intact so OS Secret Vault values are never exposed."
    max-width="640px"
    @close="emit('close')"
  >
    <div class="code-modal-body">
      <div class="code-toolbar">
        <div class="lang-select">
          <AppSelect
            :model-value="language"
            :options="CODE_LANGUAGE_OPTIONS"
            aria-label="Snippet language"
            @update:model-value="language = $event as CodeLanguage"
          />
        </div>

        <button type="button" class="btn btn-primary" @click="copySnippet">
          <Check v-if="copied" :size="13" />
          <Copy v-else :size="13" />
          <span>{{ copied ? "Copied" : "Copy Snippet" }}</span>
        </button>
      </div>

      <pre class="code-preview mono">{{ snippet }}</pre>
    </div>
  </AppDialog>
</template>

<style scoped>
.code-modal-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.code-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.lang-select {
  width: 220px;
}

.code-preview {
  margin: 0;
  padding: 12px;
  max-height: 380px;
  overflow: auto;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-default);
  background: var(--bg-input);
  color: var(--text-primary);
  font-size: 12px;
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-word;
}
</style>
