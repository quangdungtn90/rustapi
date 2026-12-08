<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import {
  ChevronDown,
  ChevronRight,
  Copy,
  ExternalLink,
  FilePlus,
  Folder,
  FolderInput,
  FolderOpen,
  FolderPlus,
  Pencil,
  Play,
  ShieldCheck,
  Terminal,
  Trash2,
} from "@lucide/vue";
import type { RunnerTarget } from "@/components/collections/CollectionRunnerModal.vue";
import type { MoveTargetDescriptor } from "@/components/collections/MoveNodeModal.vue";
import type { NodeAuthTarget } from "@/components/collections/NodeAuthModal.vue";
import AppContextMenu, { type ContextMenuAction } from "@/components/common/AppContextMenu.vue";
import MethodBadge from "@/components/common/MethodBadge.vue";
import { buildCurlCommand } from "@/composables/useCurlExport";
import { toast } from "@/composables/useToast";
import { getSavedRequest } from "@/services/collectionService";
import { useCollectionsStore } from "@/stores/useCollectionsStore";
import { useTabsStore } from "@/stores/useTabsStore";
import type { FolderTreeNode, SavedRequestSummary } from "@/types/collection";

const props = defineProps<{
  node: FolderTreeNode;
  depth: number;
}>();

const emit = defineEmits<{
  move: [descriptor: MoveTargetDescriptor];
  "edit-auth": [target: NodeAuthTarget];
  "run-folder": [target: RunnerTarget];
}>();

const collectionsStore = useCollectionsStore();
const tabsStore = useTabsStore();

const renamingFolder = ref(false);
const folderNameDraft = ref("");
const creatingSubfolder = ref(false);
const subfolderDraft = ref("");
const confirmDeleteFolder = ref(false);

const renamingReqId = ref<string | null>(null);
const reqNameDraft = ref("");
const confirmDeleteReqId = ref<string | null>(null);

const expanded = computed(() => collectionsStore.isExpanded(props.node.folder.id));
const activeRequestId = computed(() => tabsStore.activeTab.requestId);

function startRenameFolder(): void {
  folderNameDraft.value = props.node.folder.name;
  renamingFolder.value = true;
}

async function commitRenameFolder(): Promise<void> {
  if (!renamingFolder.value) return;
  renamingFolder.value = false;
  const next = folderNameDraft.value.trim();
  if (!next || next === props.node.folder.name) return;
  await collectionsStore.renameFolder(props.node.folder.id, next);
}

function startCreateSubfolder(): void {
  collectionsStore.expandNode(props.node.folder.id);
  subfolderDraft.value = "";
  creatingSubfolder.value = true;
}

async function commitCreateSubfolder(): Promise<void> {
  if (!creatingSubfolder.value) return;
  creatingSubfolder.value = false;
  const next = subfolderDraft.value.trim();
  subfolderDraft.value = "";
  if (!next) return;
  await collectionsStore.createFolder(
    props.node.folder.collectionId,
    props.node.folder.id,
    next,
  );
}

let folderDeleteTimer: ReturnType<typeof setTimeout> | null = null;
let reqDeleteTimer: ReturnType<typeof setTimeout> | null = null;

onBeforeUnmount(() => {
  if (folderDeleteTimer !== null) {
    clearTimeout(folderDeleteTimer);
    folderDeleteTimer = null;
  }
  if (reqDeleteTimer !== null) {
    clearTimeout(reqDeleteTimer);
    reqDeleteTimer = null;
  }
});

async function handleDeleteFolder(): Promise<void> {
  if (!confirmDeleteFolder.value) {
    confirmDeleteFolder.value = true;
    if (folderDeleteTimer !== null) clearTimeout(folderDeleteTimer);
    folderDeleteTimer = setTimeout(() => {
      folderDeleteTimer = null;
      confirmDeleteFolder.value = false;
    }, 3000);
    return;
  }
  if (folderDeleteTimer !== null) {
    clearTimeout(folderDeleteTimer);
    folderDeleteTimer = null;
  }
  confirmDeleteFolder.value = false;
  await collectionsStore.removeFolder(props.node.folder.id);
}

function startRenameRequest(req: SavedRequestSummary): void {
  renamingReqId.value = req.id;
  reqNameDraft.value = req.name;
}

async function commitRenameRequest(req: SavedRequestSummary): Promise<void> {
  if (renamingReqId.value !== req.id) return;
  renamingReqId.value = null;
  const next = reqNameDraft.value.trim();
  if (!next || next === req.name) return;
  await collectionsStore.renameSavedRequest(req.id, next);
}

async function handleDeleteRequest(id: string): Promise<void> {
  if (confirmDeleteReqId.value !== id) {
    confirmDeleteReqId.value = id;
    if (reqDeleteTimer !== null) clearTimeout(reqDeleteTimer);
    reqDeleteTimer = setTimeout(() => {
      reqDeleteTimer = null;
      if (confirmDeleteReqId.value === id) {
        confirmDeleteReqId.value = null;
      }
    }, 3000);
    return;
  }
  if (reqDeleteTimer !== null) {
    clearTimeout(reqDeleteTimer);
    reqDeleteTimer = null;
  }
  confirmDeleteReqId.value = null;
  await collectionsStore.removeSavedRequest(id);
}

async function copySavedRequestAsCurl(req: SavedRequestSummary): Promise<void> {
  try {
    const full = await getSavedRequest(req.id);
    await navigator.clipboard.writeText(buildCurlCommand(full));
    toast.success("Copied as cURL", req.name);
  } catch (err) {
    toast.error("Failed to copy cURL", err instanceof Error ? err.message : String(err));
  }
}

const folderContextItems = computed<ContextMenuAction[]>(() => [
  {
    id: "new-req",
    label: "New Request",
    icon: FilePlus,
    onSelect: () => {
      void collectionsStore.createNewRequestIn(props.node.folder.collectionId, props.node.folder.id);
    },
  },
  {
    id: "new-sub",
    label: "New Subfolder",
    icon: FolderPlus,
    onSelect: startCreateSubfolder,
  },
  { type: "separator", id: "sep-1" },
  {
    id: "run-folder",
    label: "Run Folder...",
    icon: Play,
    onSelect: () => {
      emit("run-folder", {
        collectionId: props.node.folder.collectionId,
        folderId: props.node.folder.id,
        name: props.node.folder.name,
      });
    },
  },
  {
    id: "edit-auth",
    label: "Edit Auth...",
    icon: ShieldCheck,
    onSelect: () => {
      emit("edit-auth", {
        kind: "folder",
        id: props.node.folder.id,
        name: props.node.folder.name,
        auth: props.node.folder.auth,
      });
    },
  },
  {
    id: "rename",
    label: "Rename Folder",
    icon: Pencil,
    onSelect: startRenameFolder,
  },
  {
    id: "move",
    label: "Move Folder...",
    icon: FolderInput,
    onSelect: () => {
      emit("move", {
        kind: "folder",
        id: props.node.folder.id,
        name: props.node.folder.name,
        currentCollectionId: props.node.folder.collectionId,
        currentFolderId: props.node.folder.parentFolderId,
      });
    },
  },
  { type: "separator", id: "sep-2" },
  {
    id: "delete",
    label: "Delete Folder",
    icon: Trash2,
    danger: true,
    onSelect: () => {
      void collectionsStore.removeFolder(props.node.folder.id).then(() => {
        toast.info("Folder deleted", props.node.folder.name);
      });
    },
  },
]);

function getRequestContextItems(req: SavedRequestSummary): ContextMenuAction[] {
  return [
    {
      id: "open",
      label: "Open Request",
      icon: ExternalLink,
      onSelect: () => {
        void collectionsStore.openRequest(req.id);
      },
    },
    {
      id: "copy-curl",
      label: "Copy as cURL",
      icon: Terminal,
      onSelect: () => {
        void copySavedRequestAsCurl(req);
      },
    },
    { type: "separator", id: "sep-1" },
    {
      id: "rename",
      label: "Rename",
      icon: Pencil,
      onSelect: () => startRenameRequest(req),
    },
    {
      id: "duplicate",
      label: "Duplicate",
      icon: Copy,
      onSelect: () => {
        void collectionsStore.duplicateSavedRequest(req.id).then(() => {
          toast.success("Request duplicated", req.name);
        });
      },
    },
    {
      id: "move",
      label: "Move...",
      icon: FolderInput,
      onSelect: () => {
        emit("move", {
          kind: "request",
          id: req.id,
          name: req.name,
          currentCollectionId: req.collectionId,
          currentFolderId: req.folderId,
        });
      },
    },
    { type: "separator", id: "sep-2" },
    {
      id: "delete",
      label: "Delete Request",
      icon: Trash2,
      danger: true,
      onSelect: () => {
        void collectionsStore.removeSavedRequest(req.id).then(() => {
          toast.info("Request deleted", req.name);
        });
      },
    },
  ];
}
</script>

<template>
  <div class="folder-branch">
    <AppContextMenu :items="folderContextItems">
      <div
        class="tree-row folder-row"
        :style="{ paddingLeft: `${8 + depth * 14}px` }"
        @click="collectionsStore.toggleExpand(node.folder.id)"
      >
      <span class="chevron">
        <ChevronDown v-if="expanded" :size="13" />
        <ChevronRight v-else :size="13" />
      </span>
      <FolderOpen v-if="expanded" :size="13" class="folder-icon" />
      <Folder v-else :size="13" class="folder-icon" />

      <input
        v-if="renamingFolder"
        v-model="folderNameDraft"
        type="text"
        class="inline-rename-input"
        autofocus
        @click.stop
        @keydown.enter.prevent="commitRenameFolder"
        @keydown.esc="renamingFolder = false"
        @blur="commitRenameFolder"
      />
      <span v-else class="row-label truncate" :title="node.folder.name">
        {{ node.folder.name }}
      </span>

      <div v-if="!renamingFolder" class="row-actions" @click.stop>
        <button
          type="button"
          class="mini-btn"
          title="New Request in Folder"
          @click="collectionsStore.createNewRequestIn(node.folder.collectionId, node.folder.id)"
        >
          <FilePlus :size="11" />
        </button>
        <button
          type="button"
          class="mini-btn"
          title="New Subfolder"
          @click="startCreateSubfolder"
        >
          <FolderPlus :size="11" />
        </button>
        <button
          type="button"
          class="mini-btn"
          title="Rename Folder"
          @click="startRenameFolder"
        >
          <Pencil :size="11" />
        </button>
        <button
          type="button"
          class="mini-btn"
          title="Move Folder"
          @click="
            emit('move', {
              kind: 'folder',
              id: node.folder.id,
              name: node.folder.name,
              currentCollectionId: node.folder.collectionId,
              currentFolderId: node.folder.parentFolderId,
            })
          "
        >
          <FolderInput :size="11" />
        </button>
        <button
          type="button"
          class="mini-btn danger-hover"
          :class="{ confirming: confirmDeleteFolder }"
          :title="confirmDeleteFolder ? 'Click again to delete folder & contents' : 'Delete Folder'"
          @click="handleDeleteFolder"
        >
          <Trash2 :size="11" />
        </button>
      </div>
    </div>
    </AppContextMenu>

    <div v-if="expanded" class="folder-children">
      <div
        v-if="creatingSubfolder"
        class="inline-create-row"
        :style="{ paddingLeft: `${22 + depth * 14}px` }"
      >
        <Folder :size="13" class="folder-icon" />
        <input
          v-model="subfolderDraft"
          type="text"
          class="inline-rename-input"
          placeholder="Subfolder name..."
          autofocus
          @keydown.enter.prevent="commitCreateSubfolder"
          @keydown.esc="creatingSubfolder = false"
          @blur="commitCreateSubfolder"
        />
      </div>

      <CollectionTreeNode
        v-for="child in node.folders"
        :key="child.folder.id"
        :node="child"
        :depth="depth + 1"
        @move="emit('move', $event)"
        @edit-auth="emit('edit-auth', $event)"
        @run-folder="emit('run-folder', $event)"
      />

      <AppContextMenu
        v-for="req in node.requests"
        :key="req.id"
        :items="getRequestContextItems(req)"
      >
        <div
          class="tree-row request-row"
          :class="{ active: activeRequestId === req.id }"
          :style="{ paddingLeft: `${22 + depth * 14}px` }"
          :title="req.url || req.name"
          @click="collectionsStore.openRequest(req.id)"
        >
        <MethodBadge :method="req.method" compact />

        <input
          v-if="renamingReqId === req.id"
          v-model="reqNameDraft"
          type="text"
          class="inline-rename-input"
          autofocus
          @click.stop
          @keydown.enter.prevent="commitRenameRequest(req)"
          @keydown.esc="renamingReqId = null"
          @blur="commitRenameRequest(req)"
        />
        <span v-else class="row-label truncate">{{ req.name }}</span>

        <div v-if="renamingReqId !== req.id" class="row-actions" @click.stop>
          <button
            type="button"
            class="mini-btn"
            title="Rename Request"
            @click="startRenameRequest(req)"
          >
            <Pencil :size="11" />
          </button>
          <button
            type="button"
            class="mini-btn"
            title="Duplicate Request"
            @click="collectionsStore.duplicateSavedRequest(req.id)"
          >
            <Copy :size="11" />
          </button>
          <button
            type="button"
            class="mini-btn"
            title="Move Request"
            @click="
              emit('move', {
                kind: 'request',
                id: req.id,
                name: req.name,
                currentCollectionId: req.collectionId,
                currentFolderId: req.folderId,
              })
            "
          >
            <FolderInput :size="11" />
          </button>
          <button
            type="button"
            class="mini-btn danger-hover"
            :class="{ confirming: confirmDeleteReqId === req.id }"
            :title="confirmDeleteReqId === req.id ? 'Click again to delete' : 'Delete Request'"
            @click="handleDeleteRequest(req.id)"
          >
            <Trash2 :size="11" />
          </button>
        </div>
        </div>
      </AppContextMenu>
    </div>
  </div>
</template>

<style scoped>
.tree-row {
  display: flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding-right: 6px;
  cursor: pointer;
  user-select: none;
  color: var(--text-primary);
  font-size: 12px;
}

.tree-row:hover {
  background: var(--bg-hover);
}

.request-row.active {
  background: var(--bg-active);
}

.chevron {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 14px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.folder-icon {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.row-label {
  flex: 1;
  min-width: 0;
}

.inline-create-row {
  display: flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding-right: 8px;
}

.inline-rename-input {
  flex: 1;
  min-width: 0;
  height: 22px;
  padding: 0 5px;
  background: var(--bg-input);
  border: 1px solid var(--border-focus);
  border-radius: 3px;
  font-size: 12px;
  color: var(--text-primary);
  outline: none;
}

.row-actions {
  display: none;
  align-items: center;
  gap: 1px;
  flex-shrink: 0;
}

.tree-row:hover .row-actions {
  display: flex;
}

.mini-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: none;
  border-radius: 3px;
  background: transparent;
  color: var(--text-secondary);
}

.mini-btn:hover {
  background: var(--bg-active);
  color: var(--text-primary);
}

.danger-hover:hover,
.mini-btn.confirming {
  color: var(--danger-text);
  background: var(--danger-bg);
}
</style>
