<script setup lang="ts">
import { ref, watch } from "vue";
import { AlertCircle, Terminal } from "@lucide/vue";
import AppDialog from "@/components/common/AppDialog.vue";
import { parseCurlCommand } from "@/composables/useCurlImport";
import { toast } from "@/composables/useToast";
import { useTabsStore } from "@/stores/useTabsStore";

const props = defineProps<{
  open: boolean;
}>();

const emit = defineEmits<{
  close: [];
  imported: [];
}>();

const tabsStore = useTabsStore();
const rawCurl = ref("");
const errorText = ref<string | null>(null);

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      errorText.value = null;
    }
  },
);

function handleImport(): void {
  errorText.value = null;
  const text = rawCurl.value.trim();
  if (!text) {
    errorText.value = "Please paste a cURL command.";
    return;
  }

  try {
    const { request, warnings } = parseCurlCommand(text);
    tabsStore.openRequestInNewTab(request);
    rawCurl.value = "";
    toast.success(
      "Imported cURL command",
      warnings.length > 0
        ? `${request.method} ${request.url} (${warnings.length} warning)`
        : `${request.method} ${request.url}`,
    );
    emit("imported");
    emit("close");
  } catch (err) {
    errorText.value = err instanceof Error ? err.message : String(err);
  }
}
</script>

<template>
  <AppDialog
    :open="open"
    title="Import cURL"
    description="Paste a cURL command from Chrome DevTools, Swagger, or terminal to create a new HTTP request tab."
    max-width="580px"
    @close="emit('close')"
  >
    <div class="curl-modal-body">
      <textarea
        v-model="rawCurl"
        class="curl-textarea mono"
        rows="9"
        spellcheck="false"
        placeholder="curl -X POST 'https://api.example.com/v1/items' \&#10;  -H 'Authorization: Bearer {{token}}' \&#10;  -H 'Content-Type: application/json' \&#10;  -d '{&quot;name&quot;:&quot;demo&quot;}'"
        @keydown.ctrl.enter.prevent="handleImport"
        @keydown.meta.enter.prevent="handleImport"
      />

      <div v-if="errorText" class="curl-error">
        <AlertCircle :size="13" />
        <span>{{ errorText }}</span>
      </div>

      <div class="curl-hint">
        Tip: You can also paste any <code>curl ...</code> command directly into the URL bar.
      </div>
    </div>

    <template #footer>
      <button type="button" class="btn" @click="emit('close')">Cancel</button>
      <button type="button" class="btn btn-primary" @click="handleImport">
        <Terminal :size="13" />
        <span>Import to Tab</span>
      </button>
    </template>
  </AppDialog>
</template>

<style scoped>
.curl-modal-body {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.curl-textarea {
  width: 100%;
  min-height: 170px;
  padding: 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-default);
  background: var(--bg-input);
  color: var(--text-primary);
  font-size: 12px;
  line-height: 1.5;
  resize: vertical;
  outline: none;
}

.curl-textarea:focus {
  border-color: var(--border-focus);
}

.curl-error {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger-text);
  font-size: 12px;
}

.curl-hint {
  font-size: 11.5px;
  color: var(--text-muted);
}

.curl-hint code {
  padding: 1px 4px;
  border-radius: 3px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
}
</style>
