<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { FolderInput, X } from "@lucide/vue";
import AppDialog from "@/components/common/AppDialog.vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import { toast } from "@/composables/useToast";
import { useCollectionsStore } from "@/stores/useCollectionsStore";

export interface MoveTargetDescriptor {
  kind: "folder" | "request";
  id: string;
  name: string;
  currentCollectionId: string;
  currentFolderId: string | null;
}

const props = defineProps<{
  item: MoveTargetDescriptor | null;
}>();

const emit = defineEmits<{
  close: [];
}>();

const collectionsStore = useCollectionsStore();
const targetCollectionId = ref("");
const targetFolderId = ref("");
const submitting = ref(false);
const errorMsg = ref<string | null>(null);

watch(
  () => props.item,
  (item) => {
    if (!item) return;
    errorMsg.value = null;
    targetCollectionId.value = item.currentCollectionId;
    targetFolderId.value = item.currentFolderId ?? "";
  },
  { immediate: true },
);

watch(targetCollectionId, (next, prev) => {
  if (prev && next !== prev) {
    targetFolderId.value = "";
  }
});

const folderOptions = computed(() => {
  if (!targetCollectionId.value || !props.item) return [];
  const excludeId = props.item.kind === "folder" ? props.item.id : null;
  return collectionsStore.getFolderOptions(targetCollectionId.value, excludeId);
});

const collectionSelectOptions = computed<SelectOption[]>(() =>
  collectionsStore.trees.map((tree) => ({
    value: tree.collection.id,
    label: tree.collection.name,
  })),
);

const folderSelectOptions = computed<SelectOption[]>(() => [
  { value: "", label: "/ (Collection Root)" },
  ...folderOptions.value.map((opt) => ({
    value: opt.id,
    label: opt.label,
  })),
]);

async function handleSubmit(): Promise<void> {
  if (!props.item || !targetCollectionId.value) return;
  submitting.value = true;
  errorMsg.value = null;
  try {
    if (props.item.kind === "folder") {
      await collectionsStore.moveFolder(
        props.item.id,
        targetCollectionId.value,
        targetFolderId.value || null,
      );
    } else {
      await collectionsStore.moveSavedRequest(
        props.item.id,
        targetCollectionId.value,
        targetFolderId.value || null,
      );
    }
    toast.success(`Moved "${props.item.name}"`);
    emit("close");
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err);
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <AppDialog
    :open="item !== null"
    :title="item ? `Move ${item.kind === 'folder' ? 'Folder' : 'Request'}` : 'Move Item'"
    width="390px"
    @close="emit('close')"
  >
    <div v-if="item" class="modal-card">
      <div class="modal-header">
        <div class="modal-title">
          <FolderInput :size="15" />
          <span>Move {{ item.kind === "folder" ? "Folder" : "Request" }}</span>
        </div>
        <button type="button" class="icon-btn" title="Close (Esc)" @click="emit('close')">
          <X :size="14" />
        </button>
      </div>

        <form class="modal-body" @submit.prevent="handleSubmit">
          <div class="item-summary">
            Moving <strong>{{ item.name }}</strong>
          </div>

          <div class="field">
            <label class="field-label" for="move-col">Target Collection</label>
            <AppSelect
              id="move-col"
              v-model="targetCollectionId"
              :options="collectionSelectOptions"
              aria-label="Target Collection"
            />
          </div>

          <div class="field">
            <label class="field-label" for="move-folder">Target Folder</label>
            <AppSelect
              id="move-folder"
              v-model="targetFolderId"
              :options="folderSelectOptions"
              aria-label="Target Folder"
            />
          </div>

          <div v-if="errorMsg" class="error-box">{{ errorMsg }}</div>

          <div class="modal-footer">
            <button type="button" class="btn" @click="emit('close')">Cancel</button>
            <button type="submit" class="btn btn-primary" :disabled="submitting">
              {{ submitting ? "Moving..." : "Move" }}
            </button>
          </div>
        </form>
      </div>
  </AppDialog>
</template>

<style scoped>
.modal-card {
  width: 100%;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.modal-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 12px 10px 14px;
  border-bottom: 1px solid var(--border-subtle);
}

.modal-title {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.modal-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 14px;
}

.item-summary {
  font-size: 12px;
  color: var(--text-secondary);
}

.item-summary strong {
  color: var(--text-primary);
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.field-label {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
}

.error-box {
  padding: 7px 9px;
  font-size: 12px;
  color: var(--danger-text);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-sm);
}

.modal-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 4px;
}
</style>
