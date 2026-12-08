<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ShieldCheck } from "@lucide/vue";
import AppDialog from "@/components/common/AppDialog.vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import { toast } from "@/composables/useToast";
import { updateCollection, updateFolder } from "@/services/collectionService";
import { useCollectionsStore } from "@/stores/useCollectionsStore";
import type { ApiKeyLocation, AuthConfig } from "@/types/http";

export interface NodeAuthTarget {
  kind: "collection" | "folder";
  id: string;
  name: string;
  description?: string;
  auth?: AuthConfig;
}

const props = defineProps<{
  target: NodeAuthTarget | null;
}>();

const emit = defineEmits<{
  close: [];
}>();

const collectionsStore = useCollectionsStore();
const saving = ref(false);
const draft = ref<AuthConfig>({ type: "none" });

watch(
  () => props.target,
  (t) => {
    if (!t) return;
    draft.value = t.auth ? (JSON.parse(JSON.stringify(t.auth)) as AuthConfig) : { type: "none" };
  },
  { immediate: true },
);

const options = computed<SelectOption[]>(() => {
  const base: SelectOption[] = [
    { value: "none", label: "No Auth" },
    { value: "bearer", label: "Bearer Token" },
    { value: "basic", label: "Basic Auth" },
    { value: "apiKey", label: "API Key" },
  ];
  if (props.target?.kind === "folder") {
    base.splice(1, 0, { value: "inherit", label: "Inherit from Parent" });
  }
  return base;
});

const API_KEY_LOC_OPTIONS: SelectOption[] = [
  { value: "header", label: "Header" },
  { value: "query", label: "Query Params" },
];

function onTypeChange(nextType: string): void {
  switch (nextType) {
    case "none":
      draft.value = { type: "none" };
      break;
    case "inherit":
      draft.value = { type: "inherit" };
      break;
    case "bearer":
      draft.value = { type: "bearer", token: "" };
      break;
    case "basic":
      draft.value = { type: "basic", username: "", password: "" };
      break;
    case "apiKey":
      draft.value = { type: "apiKey", key: "X-API-Key", value: "", addTo: "header" };
      break;
  }
}

async function handleSave(): Promise<void> {
  if (!props.target) return;
  saving.value = true;
  try {
    if (props.target.kind === "collection") {
      await updateCollection({
        id: props.target.id,
        name: props.target.name,
        description: props.target.description ?? "",
        auth: draft.value,
      });
    } else {
      await updateFolder({
        id: props.target.id,
        name: props.target.name,
        auth: draft.value,
      });
    }
    await collectionsStore.load();
    toast.success("Inherited auth updated", props.target.name);
    emit("close");
  } catch (err) {
    toast.error("Failed to update auth", err instanceof Error ? err.message : String(err));
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <AppDialog
    :open="Boolean(target)"
    :title="target ? `Auth — ${target.name}` : 'Edit Auth'"
    description="Requests inside this container set to 'Inherit from Parent' will automatically use this authentication."
    max-width="460px"
    @close="emit('close')"
  >
    <div v-if="target" class="node-auth-body">
      <div class="field-row">
        <label class="field-label">Auth Type</label>
        <AppSelect
          :model-value="draft.type"
          :options="options"
          aria-label="Container Auth Type"
          @update:model-value="onTypeChange"
        />
      </div>

      <div v-if="draft.type === 'bearer'" class="field-row">
        <label class="field-label">Token</label>
        <input
          v-model="draft.token"
          type="text"
          class="input mono"
          placeholder="{{api_token}}"
          spellcheck="false"
        />
      </div>

      <template v-else-if="draft.type === 'basic'">
        <div class="field-row">
          <label class="field-label">Username</label>
          <input v-model="draft.username" type="text" class="input mono" placeholder="{{username}}" />
        </div>
        <div class="field-row">
          <label class="field-label">Password</label>
          <input v-model="draft.password" type="password" class="input mono" placeholder="{{password}}" />
        </div>
      </template>

      <template v-else-if="draft.type === 'apiKey'">
        <div class="field-row">
          <label class="field-label">Key Name</label>
          <input v-model="draft.key" type="text" class="input mono" placeholder="X-API-Key" />
        </div>
        <div class="field-row">
          <label class="field-label">Value</label>
          <input v-model="draft.value" type="text" class="input mono" placeholder="{{api_key}}" />
        </div>
        <div class="field-row">
          <label class="field-label">Add To</label>
          <AppSelect
            :model-value="draft.addTo"
            :options="API_KEY_LOC_OPTIONS"
            aria-label="API Key Location"
            @update:model-value="draft.addTo = $event as ApiKeyLocation"
          />
        </div>
      </template>

      <div class="hint-box">
        <ShieldCheck :size="13" />
        <span>Use <code v-pre>{{variables}}</code> to reference secrets from your OS Vault safely.</span>
      </div>
    </div>

    <template #footer>
      <button type="button" class="btn" @click="emit('close')">Cancel</button>
      <button type="button" class="btn btn-primary" :disabled="saving" @click="handleSave">
        {{ saving ? "Saving..." : "Save Auth" }}
      </button>
    </template>
  </AppDialog>
</template>

<style scoped>
.node-auth-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.field-row {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.field-label {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.hint-box {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  border: 1px solid var(--border-subtle);
  font-size: 11.5px;
  color: var(--text-muted);
}
</style>
