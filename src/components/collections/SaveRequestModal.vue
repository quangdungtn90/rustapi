<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { FolderPlus, Save, X } from "@lucide/vue";
import AppDialog from "@/components/common/AppDialog.vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import { deriveTabTitle } from "@/composables/useQuerySync";
import { toast } from "@/composables/useToast";
import { useCollectionsStore } from "@/stores/useCollectionsStore";
import { useTabsStore } from "@/stores/useTabsStore";

const tabsStore = useTabsStore();
const collectionsStore = useCollectionsStore();

const name = ref("");
const selectedCollectionId = ref("");
const selectedFolderId = ref<string>("");
const creatingCollection = ref(false);
const newCollectionName = ref("");
const submitting = ref(false);
const errorMsg = ref<string | null>(null);

const targetTab = computed(() => {
  if (!tabsStore.saveModalTabId) return null;
  return tabsStore.tabs.find((t) => t.id === tabsStore.saveModalTabId) ?? null;
});

const folderOptions = computed(() => {
  if (!selectedCollectionId.value) return [];
  return collectionsStore.getFolderOptions(selectedCollectionId.value);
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

watch(
  () => tabsStore.saveModalTabId,
  async (tabId) => {
    if (!tabId) return;
    errorMsg.value = null;
    creatingCollection.value = false;
    newCollectionName.value = "";

    if (collectionsStore.trees.length === 0) {
      await collectionsStore.load();
    }

    const tab = tabsStore.tabs.find((t) => t.id === tabId);
    name.value = tab?.customTitle?.trim() || deriveTabTitle(tab?.url ?? "");

    const firstCol = collectionsStore.trees[0]?.collection.id ?? "";
    selectedCollectionId.value = tab?.collectionId || firstCol;
    selectedFolderId.value = tab?.folderId ?? "";
    if (!selectedCollectionId.value) {
      creatingCollection.value = true;
    }
  },
);

watch(selectedCollectionId, () => {
  selectedFolderId.value = "";
});

async function handleCreateInlineCollection(): Promise<void> {
  const trimmed = newCollectionName.value.trim();
  if (!trimmed) {
    errorMsg.value = "Collection name cannot be empty.";
    return;
  }
  errorMsg.value = null;
  try {
    const created = await collectionsStore.createCollection(trimmed);
    selectedCollectionId.value = created.id;
    selectedFolderId.value = "";
    newCollectionName.value = "";
    creatingCollection.value = false;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err);
  }
}

async function handleSubmit(): Promise<void> {
  if (!targetTab.value || submitting.value) return;
  const trimmedName = name.value.trim();
  if (!trimmedName) {
    errorMsg.value = "Request name cannot be empty.";
    return;
  }

  let colId = selectedCollectionId.value;
  if (!colId && creatingCollection.value && newCollectionName.value.trim()) {
    await handleCreateInlineCollection();
    colId = selectedCollectionId.value;
  }

  if (!colId) {
    errorMsg.value = "Please select or create a collection first.";
    return;
  }

  submitting.value = true;
  errorMsg.value = null;
  try {
    await tabsStore.saveTabAs(targetTab.value.id, {
      name: trimmedName,
      collectionId: colId,
      folderId: selectedFolderId.value || null,
    });
    toast.success("Request saved", trimmedName);
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err);
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <AppDialog
    :open="targetTab !== null"
    title="Save Request"
    width="430px"
    @close="tabsStore.closeSaveModal()"
  >
    <div v-if="targetTab" class="modal-card">
      <div class="modal-header">
        <div class="modal-title">
          <Save :size="15" />
          <span>Save Request</span>
        </div>
        <button
          type="button"
          class="icon-btn"
          title="Close (Esc)"
          @click="tabsStore.closeSaveModal()"
        >
          <X :size="14" />
        </button>
      </div>

        <form class="modal-body" @submit.prevent="handleSubmit">
          <div class="field">
            <label class="field-label" for="save-req-name">Request Name</label>
            <input
              id="save-req-name"
              v-model="name"
              type="text"
              class="input"
              placeholder="e.g. Get User Profile"
              autofocus
            />
          </div>

          <div class="field">
            <div class="field-label-row">
              <label class="field-label" for="save-req-col">Collection</label>
              <button
                type="button"
                class="link-btn"
                @click="creatingCollection = !creatingCollection"
              >
                <FolderPlus :size="12" />
                <span>{{ creatingCollection ? "Cancel" : "New Collection" }}</span>
              </button>
            </div>

            <div v-if="creatingCollection" class="inline-create">
              <input
                v-model="newCollectionName"
                type="text"
                class="input inline-input"
                placeholder="Collection name..."
                @keydown.enter.prevent="handleCreateInlineCollection"
              />
              <button
                type="button"
                class="btn"
                @click="handleCreateInlineCollection"
              >
                Create
              </button>
            </div>

            <AppSelect
              v-if="collectionsStore.trees.length > 0"
              id="save-req-col"
              v-model="selectedCollectionId"
              :options="collectionSelectOptions"
              aria-label="Collection"
            />
            <div v-else-if="!creatingCollection" class="empty-hint">
              No collections yet. Create one above to save this request.
            </div>
          </div>

          <div v-if="selectedCollectionId" class="field">
            <label class="field-label" for="save-req-folder">Folder (Optional)</label>
            <AppSelect
              id="save-req-folder"
              v-model="selectedFolderId"
              :options="folderSelectOptions"
              aria-label="Folder"
            />
          </div>

          <div v-if="errorMsg" class="error-box">{{ errorMsg }}</div>

          <div class="modal-footer">
            <button type="button" class="btn" @click="tabsStore.closeSaveModal()">
              Cancel
            </button>
            <button type="submit" class="btn btn-primary" :disabled="submitting">
              <Save :size="13" />
              <span>{{ submitting ? "Saving..." : "Save" }}</span>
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

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.field-label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.field-label {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
}

.link-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border: none;
  background: transparent;
  color: var(--accent-primary);
  font-size: 11.5px;
  padding: 0;
}

.link-btn:hover {
  text-decoration: underline;
}

.inline-create {
  display: flex;
  gap: 6px;
}

.inline-input {
  flex: 1;
}

.empty-hint {
  font-size: 12px;
  color: var(--text-muted);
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
