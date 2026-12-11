<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  ChevronDown,
  ChevronRight,
  Copy,
  Download,
  ExternalLink,
  FileCode2,
  FileJson,
  FilePlus,
  Folder,
  FolderClosed,
  FolderInput,
  FolderPlus,
  Globe,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Search,
  ShieldCheck,
  Terminal,
  Trash2,
  Upload,
  X,
} from "@lucide/vue";
import { PopoverContent, PopoverPortal, PopoverRoot, PopoverTrigger } from "reka-ui";
import CollectionRunnerModal, {
  type RunnerTarget,
} from "@/components/collections/CollectionRunnerModal.vue";
import MoveNodeModal, {
  type MoveTargetDescriptor,
} from "@/components/collections/MoveNodeModal.vue";
import NodeAuthModal, {
  type NodeAuthTarget,
} from "@/components/collections/NodeAuthModal.vue";
import AppCheckbox from "@/components/common/AppCheckbox.vue";
import AppContextMenu, { type ContextMenuAction } from "@/components/common/AppContextMenu.vue";
import AppTooltip from "@/components/common/AppTooltip.vue";
import ImportCurlModal from "@/components/common/ImportCurlModal.vue";
import MethodBadge from "@/components/common/MethodBadge.vue";
import CollectionTreeNode from "@/components/sidebar/CollectionTreeNode.vue";
import { buildCurlCommand } from "@/composables/useCurlExport";
import { toast } from "@/composables/useToast";
import { getSavedRequest } from "@/services/collectionService";
import {
  exportPostmanCollection,
  importHarFile,
  importOpenApiSpec,
  importPostmanCollection,
} from "@/services/importExportService";
import { useCollectionsStore } from "@/stores/useCollectionsStore";
import { useEnvironmentStore } from "@/stores/useEnvironmentStore";
import { useTabsStore } from "@/stores/useTabsStore";
import type { Collection, SavedRequestSummary } from "@/types/collection";

const collectionsStore = useCollectionsStore();
const envStore = useEnvironmentStore();
const tabsStore = useTabsStore();

const creatingCollection = ref(false);
const newCollectionName = ref("");

const renamingColId = ref<string | null>(null);
const colNameDraft = ref("");
const confirmDeleteColId = ref<string | null>(null);

const creatingFolderColId = ref<string | null>(null);
const newFolderName = ref("");

const renamingReqId = ref<string | null>(null);
const reqNameDraft = ref("");
const confirmDeleteReqId = ref<string | null>(null);

const moveTarget = ref<MoveTargetDescriptor | null>(null);
const authTarget = ref<NodeAuthTarget | null>(null);
const runnerTarget = ref<RunnerTarget | null>(null);
const ioNotice = ref<string | null>(null);
const importMenuOpen = ref(false);
const importCurlOpen = ref(false);
const createOpenApiEnv = ref(true);
const harApiOnly = ref(true);

function openImportCurl(): void {
  importMenuOpen.value = false;
  importCurlOpen.value = true;
}

const activeRequestId = computed(() => tabsStore.activeTab.requestId);

async function handleImportPostman(): Promise<void> {
  importMenuOpen.value = false;
  ioNotice.value = null;
  collectionsStore.error = null;
  try {
    const selected = await openDialog({
      title: "Import Postman Collection v2.1 (JSON)",
      multiple: false,
      directory: false,
      filters: [{ name: "Postman Collection JSON", extensions: ["json"] }],
    });
    if (typeof selected !== "string" || !selected) return;

    const report = await importPostmanCollection(selected);
    collectionsStore.expandNode(report.collectionId);
    await collectionsStore.load();

    const warnSuffix =
      report.warnings.length > 0 ? ` (${report.warnings.length} warning(s))` : "";
    ioNotice.value = `Imported "${report.collectionName}": ${report.foldersImported} folder(s), ${report.requestsImported} request(s)${warnSuffix}.`;
    toast.success("Postman collection imported", ioNotice.value);
  } catch (err) {
    collectionsStore.error = err instanceof Error ? err.message : String(err);
    toast.error("Postman import failed", collectionsStore.error);
  }
}

async function handleImportOpenApi(): Promise<void> {
  importMenuOpen.value = false;
  ioNotice.value = null;
  collectionsStore.error = null;
  try {
    const selected = await openDialog({
      title: "Import OpenAPI 3.x / Swagger 2.0 Specification",
      multiple: false,
      directory: false,
      filters: [
        { name: "OpenAPI / Swagger (JSON, YAML)", extensions: ["json", "yaml", "yml"] },
      ],
    });
    if (typeof selected !== "string" || !selected) return;

    const report = await importOpenApiSpec(selected, createOpenApiEnv.value);
    collectionsStore.expandNode(report.collectionId);
    await collectionsStore.load();
    if (report.environmentId) {
      await envStore.load();
    }

    const envSuffix = report.environmentName
      ? ` + env "${report.environmentName}"`
      : "";
    const warnSuffix =
      report.warnings.length > 0 ? ` (${report.warnings.length} warning(s))` : "";
    ioNotice.value = `Imported "${report.collectionName}" (${report.specVersion}): ${report.foldersImported} folder(s), ${report.requestsImported} request(s)${envSuffix}${warnSuffix}.`;
    toast.success(`OpenAPI ${report.specVersion} imported`, ioNotice.value);
  } catch (err) {
    collectionsStore.error = err instanceof Error ? err.message : String(err);
    toast.error("OpenAPI import failed", collectionsStore.error);
  }
}

async function handleImportHar(): Promise<void> {
  importMenuOpen.value = false;
  ioNotice.value = null;
  collectionsStore.error = null;
  try {
    const selected = await openDialog({
      title: "Import HAR Recording (Chrome / Edge / Firefox DevTools)",
      multiple: false,
      directory: false,
      filters: [{ name: "HAR Recording (.har)", extensions: ["har", "json"] }],
    });
    if (typeof selected !== "string" || !selected) return;

    const report = await importHarFile(selected, harApiOnly.value);
    collectionsStore.expandNode(report.collectionId);
    await collectionsStore.load();

    const details: string[] = [];
    if (report.filteredOutCount > 0) {
      details.push(`${report.filteredOutCount} filtered`);
    }
    if (report.duplicatesSkipped > 0) {
      details.push(`${report.duplicatesSkipped} duplicate(s) skipped`);
    }
    const detailSuffix = details.length > 0 ? ` (${details.join(", ")})` : "";
    const folderPart =
      report.foldersImported > 0 ? `${report.foldersImported} folder(s), ` : "";
    ioNotice.value = `Imported "${report.collectionName}" (HAR): ${folderPart}${report.requestsImported} request(s)${detailSuffix}.`;
    toast.success("HAR recording imported", ioNotice.value);
    if (report.warnings.length > 0) {
      toast.info("HAR security reminder", report.warnings[0]);
    }
  } catch (err) {
    collectionsStore.error = err instanceof Error ? err.message : String(err);
    toast.error("HAR import failed", collectionsStore.error);
  }
}

async function handleExportPostman(col: Collection): Promise<void> {
  ioNotice.value = null;
  collectionsStore.error = null;
  try {
    const safeName = col.name.replace(/[<>:"/\\|?*]+/g, "_").trim() || "collection";
    const dest = await saveDialog({
      title: `Export "${col.name}" (Postman v2.1)`,
      defaultPath: `${safeName}.postman_collection.json`,
      filters: [{ name: "Postman Collection JSON", extensions: ["json"] }],
    });
    if (!dest) return;

    const report = await exportPostmanCollection(col.id, dest);
    ioNotice.value = `Exported "${report.collectionName}" (${report.requestCount} requests).`;
    toast.success("Collection exported", ioNotice.value);
  } catch (err) {
    collectionsStore.error = err instanceof Error ? err.message : String(err);
    toast.error("Collection export failed", collectionsStore.error);
  }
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

function getCollectionContextItems(col: Collection): ContextMenuAction[] {
  return [
    {
      id: "new-req",
      label: "New Request",
      icon: FilePlus,
      onSelect: () => {
        void collectionsStore.createNewRequestIn(col.id, null);
      },
    },
    {
      id: "new-folder",
      label: "New Folder",
      icon: FolderPlus,
      onSelect: () => startCreateRootFolder(col.id),
    },
    { type: "separator", id: "sep-1" },
    {
      id: "run-collection",
      label: "Run Collection...",
      icon: Play,
      onSelect: () => {
        runnerTarget.value = {
          collectionId: col.id,
          folderId: null,
          name: col.name,
        };
      },
    },
    {
      id: "edit-auth",
      label: "Edit Auth...",
      icon: ShieldCheck,
      onSelect: () => {
        authTarget.value = {
          kind: "collection",
          id: col.id,
          name: col.name,
          description: col.description,
          auth: col.auth,
        };
      },
    },
    {
      id: "rename",
      label: "Rename Collection",
      icon: Pencil,
      onSelect: () => startRenameCollection(col),
    },
    {
      id: "export",
      label: "Export Postman v2.1",
      icon: Download,
      onSelect: () => {
        void handleExportPostman(col);
      },
    },
    { type: "separator", id: "sep-2" },
    {
      id: "delete",
      label: "Delete Collection",
      icon: Trash2,
      danger: true,
      onSelect: () => {
        void collectionsStore.removeCollection(col.id).then(() => {
          toast.info("Collection deleted", col.name);
        });
      },
    },
  ];
}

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
        moveTarget.value = {
          kind: "request",
          id: req.id,
          name: req.name,
          currentCollectionId: req.collectionId,
          currentFolderId: req.folderId,
        };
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

function startNewCollection(): void {
  newCollectionName.value = "";
  creatingCollection.value = true;
}

async function commitNewCollection(): Promise<void> {
  if (!creatingCollection.value) return;
  creatingCollection.value = false;
  const trimmed = newCollectionName.value.trim();
  newCollectionName.value = "";
  if (!trimmed) return;
  try {
    await collectionsStore.createCollection(trimmed);
  } catch (err) {
    collectionsStore.error = err instanceof Error ? err.message : String(err);
  }
}

function startRenameCollection(col: Collection): void {
  renamingColId.value = col.id;
  colNameDraft.value = col.name;
}

async function commitRenameCollection(col: Collection): Promise<void> {
  if (renamingColId.value !== col.id) return;
  renamingColId.value = null;
  const next = colNameDraft.value.trim();
  if (!next || next === col.name) return;
  await collectionsStore.renameCollection(col.id, next, col.description);
}

let colDeleteTimer: ReturnType<typeof setTimeout> | null = null;
let reqDeleteTimer: ReturnType<typeof setTimeout> | null = null;

onBeforeUnmount(() => {
  if (colDeleteTimer !== null) {
    clearTimeout(colDeleteTimer);
    colDeleteTimer = null;
  }
  if (reqDeleteTimer !== null) {
    clearTimeout(reqDeleteTimer);
    reqDeleteTimer = null;
  }
});

async function handleDeleteCollection(id: string): Promise<void> {
  if (confirmDeleteColId.value !== id) {
    confirmDeleteColId.value = id;
    if (colDeleteTimer !== null) clearTimeout(colDeleteTimer);
    colDeleteTimer = setTimeout(() => {
      colDeleteTimer = null;
      if (confirmDeleteColId.value === id) {
        confirmDeleteColId.value = null;
      }
    }, 3000);
    return;
  }
  if (colDeleteTimer !== null) {
    clearTimeout(colDeleteTimer);
    colDeleteTimer = null;
  }
  confirmDeleteColId.value = null;
  await collectionsStore.removeCollection(id);
}

function startCreateRootFolder(collectionId: string): void {
  collectionsStore.expandNode(collectionId);
  creatingFolderColId.value = collectionId;
  newFolderName.value = "";
}

async function commitCreateRootFolder(collectionId: string): Promise<void> {
  if (creatingFolderColId.value !== collectionId) return;
  creatingFolderColId.value = null;
  const next = newFolderName.value.trim();
  newFolderName.value = "";
  if (!next) return;
  await collectionsStore.createFolder(collectionId, null, next);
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
</script>

<template>
  <div class="collections-panel">
    <div class="panel-header">
      <div class="header-left">
        <span class="panel-title">COLLECTIONS</span>
        <span class="count-badge mono">{{ collectionsStore.trees.length }}</span>
      </div>
      <div class="header-actions">
        <AppTooltip text="New Collection" side="bottom">
          <button
            type="button"
            class="icon-btn"
            aria-label="New Collection"
            @click="startNewCollection"
          >
            <Plus :size="14" />
          </button>
        </AppTooltip>

        <PopoverRoot v-model:open="importMenuOpen">
          <AppTooltip text="Import cURL / Postman / OpenAPI / HAR" side="bottom">
            <PopoverTrigger as-child>
              <button
                type="button"
                class="icon-btn"
                :class="{ active: importMenuOpen }"
                aria-label="Import cURL, Postman v2.1, OpenAPI, or HAR"
              >
                <Upload :size="13" />
              </button>
            </PopoverTrigger>
          </AppTooltip>

          <PopoverPortal>
            <PopoverContent
              class="app-import-popover"
              side="bottom"
              align="end"
              :side-offset="6"
              :collision-padding="8"
            >
              <div class="app-import-heading">Import Requests</div>
              <button type="button" class="app-import-opt" @click="openImportCurl">
                <Terminal :size="14" class="opt-ico" />
                <div class="opt-copy">
                  <span class="opt-title">Import cURL</span>
                  <span class="opt-sub">Paste a cURL command into a new tab</span>
                </div>
              </button>
              <button type="button" class="app-import-opt" @click="handleImportHar">
                <Globe :size="14" class="opt-ico" />
                <div class="opt-copy">
                  <span class="opt-title">HAR Recording (DevTools)</span>
                  <span class="opt-sub">Pull browser session APIs into a Collection (.har)</span>
                </div>
              </button>
              <label class="app-import-sub-check">
                <AppCheckbox
                  v-model="harApiOnly"
                  aria-label="Filter HAR to API requests only"
                />
                <span>API only (skip .js, .css, images, fonts, OPTIONS)</span>
              </label>
              <div class="app-import-sep" />
              <button type="button" class="app-import-opt" @click="handleImportPostman">
                <FileJson :size="14" class="opt-ico" />
                <div class="opt-copy">
                  <span class="opt-title">Postman Collection v2.1</span>
                  <span class="opt-sub">Import folders, requests &amp; auth (.json)</span>
                </div>
              </button>
              <button type="button" class="app-import-opt" @click="handleImportOpenApi">
                <FileCode2 :size="14" class="opt-ico" />
                <div class="opt-copy">
                  <span class="opt-title">OpenAPI 3.x / Swagger 2.0</span>
                  <span class="opt-sub">JSON or YAML with tag folders &amp; examples</span>
                </div>
              </button>
              <label class="app-import-env-check">
                <AppCheckbox
                  v-model="createOpenApiEnv"
                  aria-label="Create companion Environment"
                />
                <span>Create companion Environment (<code>base_url</code>)</span>
              </label>
            </PopoverContent>
          </PopoverPortal>
        </PopoverRoot>

        <AppTooltip text="Refresh Collections" side="bottom">
          <button
            type="button"
            class="icon-btn"
            aria-label="Refresh Collections"
            @click="collectionsStore.load()"
          >
            <RefreshCw :size="13" />
          </button>
        </AppTooltip>
      </div>
    </div>

    <div class="filter-bar">
      <div class="search-box">
        <Search :size="13" class="search-icon" />
        <input
          v-model="collectionsStore.searchQuery"
          type="text"
          class="search-input"
          placeholder="Filter collections..."
          spellcheck="false"
        />
        <button
          v-if="collectionsStore.searchQuery"
          type="button"
          class="clear-search-btn"
          title="Clear filter"
          @click="collectionsStore.searchQuery = ''"
        >
          <X :size="12" />
        </button>
      </div>
    </div>

    <div v-if="collectionsStore.error" class="panel-error mono">
      {{ collectionsStore.error }}
    </div>

    <div v-if="ioNotice" class="panel-notice">
      <span>{{ ioNotice }}</span>
      <button type="button" class="clear-search-btn" title="Dismiss" @click="ioNotice = null">
        <X :size="11" />
      </button>
    </div>

    <div class="tree-scroll">
      <div v-if="creatingCollection" class="inline-create-col">
        <FolderClosed :size="13" class="col-icon" />
        <input
          v-model="newCollectionName"
          type="text"
          class="inline-rename-input"
          placeholder="Collection name..."
          autofocus
          @keydown.enter.prevent="commitNewCollection"
          @keydown.esc="creatingCollection = false"
          @blur="commitNewCollection"
        />
      </div>

      <div
        v-if="!collectionsStore.loading && collectionsStore.filteredTrees.length === 0 && !creatingCollection"
        class="empty-state"
      >
        <p v-if="collectionsStore.trees.length === 0">No collections yet.</p>
        <p v-else>No matching items found.</p>
        <button
          v-if="collectionsStore.trees.length === 0"
          type="button"
          class="btn"
          @click="startNewCollection"
        >
          <Plus :size="13" />
          <span>Create Collection</span>
        </button>
      </div>

      <div
        v-for="tree in collectionsStore.filteredTrees"
        :key="tree.collection.id"
        class="collection-group"
      >
        <AppContextMenu :items="getCollectionContextItems(tree.collection)">
          <div
            class="tree-row collection-row"
            @click="collectionsStore.toggleExpand(tree.collection.id)"
          >
          <span class="chevron">
            <ChevronDown v-if="collectionsStore.isExpanded(tree.collection.id)" :size="13" />
            <ChevronRight v-else :size="13" />
          </span>
          <FolderClosed :size="13" class="col-icon" />

          <input
            v-if="renamingColId === tree.collection.id"
            v-model="colNameDraft"
            type="text"
            class="inline-rename-input"
            autofocus
            @click.stop
            @keydown.enter.prevent="commitRenameCollection(tree.collection)"
            @keydown.esc="renamingColId = null"
            @blur="commitRenameCollection(tree.collection)"
          />
          <span v-else class="col-name truncate" :title="tree.collection.name">
            {{ tree.collection.name }}
          </span>

          <div v-if="renamingColId !== tree.collection.id" class="row-actions" @click.stop>
            <button
              type="button"
              class="mini-btn"
              title="New Request"
              @click="collectionsStore.createNewRequestIn(tree.collection.id, null)"
            >
              <FilePlus :size="11" />
            </button>
            <button
              type="button"
              class="mini-btn"
              title="New Folder"
              @click="startCreateRootFolder(tree.collection.id)"
            >
              <FolderPlus :size="11" />
            </button>
            <button
              type="button"
              class="mini-btn"
              title="Rename Collection"
              @click="startRenameCollection(tree.collection)"
            >
              <Pencil :size="11" />
            </button>
            <button
              type="button"
              class="mini-btn"
              title="Export Postman Collection v2.1"
              @click="handleExportPostman(tree.collection)"
            >
              <Download :size="11" />
            </button>
            <button
              type="button"
              class="mini-btn danger-hover"
              :class="{ confirming: confirmDeleteColId === tree.collection.id }"
              :title="
                confirmDeleteColId === tree.collection.id
                  ? 'Click again to delete collection & all requests'
                  : 'Delete Collection'
              "
              @click="handleDeleteCollection(tree.collection.id)"
            >
              <Trash2 :size="11" />
            </button>
          </div>
        </div>
        </AppContextMenu>

        <div v-if="collectionsStore.isExpanded(tree.collection.id)" class="collection-children">
          <div
            v-if="creatingFolderColId === tree.collection.id"
            class="inline-create-folder"
          >
            <Folder :size="13" class="folder-icon" />
            <input
              v-model="newFolderName"
              type="text"
              class="inline-rename-input"
              placeholder="Folder name..."
              autofocus
              @keydown.enter.prevent="commitCreateRootFolder(tree.collection.id)"
              @keydown.esc="creatingFolderColId = null"
              @blur="commitCreateRootFolder(tree.collection.id)"
            />
          </div>

          <CollectionTreeNode
            v-for="folderNode in tree.folders"
            :key="folderNode.folder.id"
            :node="folderNode"
            :depth="1"
            @move="moveTarget = $event"
            @edit-auth="authTarget = $event"
            @run-folder="runnerTarget = $event"
          />

          <AppContextMenu
            v-for="req in tree.requests"
            :key="req.id"
            :items="getRequestContextItems(req)"
          >
            <div
              class="tree-row request-row"
              :class="{ active: activeRequestId === req.id }"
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
                  moveTarget = {
                    kind: 'request',
                    id: req.id,
                    name: req.name,
                    currentCollectionId: req.collectionId,
                    currentFolderId: req.folderId,
                  }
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

          <div
            v-if="
              tree.folders.length === 0 &&
              tree.requests.length === 0 &&
              creatingFolderColId !== tree.collection.id
            "
            class="empty-collection-hint"
          >
            Empty collection
          </div>
        </div>
      </div>
    </div>

    <MoveNodeModal :item="moveTarget" @close="moveTarget = null" />

    <NodeAuthModal :target="authTarget" @close="authTarget = null" />

    <CollectionRunnerModal :target="runnerTarget" @close="runnerTarget = null" />

    <ImportCurlModal
      :open="importCurlOpen"
      @close="importCurlOpen = false"
    />
  </div>
</template>

<style scoped>
.collections-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  overflow: hidden;
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 36px;
  padding: 0 8px 0 12px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.header-left {
  display: flex;
  align-items: center;
  gap: 6px;
}

.panel-title {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--text-secondary);
}

.count-badge {
  font-size: 10.5px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.filter-bar {
  padding: 6px 8px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.search-box {
  display: flex;
  align-items: center;
  height: 26px;
  padding: 0 6px;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  gap: 5px;
}

.search-box:focus-within {
  border-color: var(--border-focus);
}

.search-icon {
  color: var(--text-muted);
  flex-shrink: 0;
}

.search-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  font-size: 12px;
  color: var(--text-primary);
}

.clear-search-btn {
  display: inline-flex;
  align-items: center;
  border: none;
  background: transparent;
  color: var(--text-muted);
  padding: 0;
}

.panel-error {
  margin: 6px 8px;
  padding: 6px 8px;
  font-size: 11px;
  color: var(--danger-text);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-sm);
}

.panel-notice {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 6px;
  margin: 6px 8px 0;
  padding: 6px 8px;
  font-size: 11px;
  color: var(--status-2xx);
  background: rgba(63, 185, 80, 0.12);
  border: 1px solid rgba(63, 185, 80, 0.35);
  border-radius: var(--radius-sm);
  line-height: 1.35;
}

.tree-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 4px 0;
}

.empty-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 28px 12px;
  text-align: center;
  font-size: 12px;
  color: var(--text-muted);
}

.empty-state p {
  margin: 0;
}

.collection-group {
  margin-bottom: 2px;
}

.tree-row {
  display: flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 6px 0 8px;
  cursor: pointer;
  user-select: none;
  font-size: 12px;
  color: var(--text-primary);
}

.tree-row:hover {
  background: var(--bg-hover);
}

.collection-row {
  font-weight: 600;
}

.request-row {
  padding-left: 22px;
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

.col-icon {
  color: var(--accent-primary);
  flex-shrink: 0;
}

.folder-icon {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.col-name,
.row-label {
  flex: 1;
  min-width: 0;
}

.inline-create-col {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 8px 0 12px;
}

.inline-create-folder {
  display: flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 8px 0 22px;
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

.empty-collection-hint {
  padding: 4px 12px 6px 30px;
  font-size: 11px;
  color: var(--text-muted);
  font-style: italic;
}
</style>

<!-- Portal styles for floating Import Popover -->
<style>
.app-import-popover {
  z-index: 2400;
  width: 276px;
  padding: 6px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: 8px;
  box-shadow:
    0 12px 32px rgba(0, 0, 0, 0.42),
    0 2px 8px rgba(0, 0, 0, 0.22);
  color: var(--text-primary);
  display: flex;
  flex-direction: column;
  gap: 3px;
  animation: appImportPopIn 0.11s cubic-bezier(0.16, 1, 0.3, 1);
  transform-origin: var(--reka-popover-content-transform-origin);
}

.app-import-heading {
  padding: 3px 8px 5px;
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.app-import-opt {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  width: 100%;
  padding: 7px 8px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--text-primary);
  text-align: left;
  cursor: pointer;
  transition: background-color 0.08s ease;
}

.app-import-opt:hover {
  background: var(--bg-active);
}

.app-import-opt .opt-ico {
  color: var(--accent-primary);
  margin-top: 2px;
  flex-shrink: 0;
}

.app-import-opt .opt-copy {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.app-import-opt .opt-title {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-primary);
}

.app-import-opt .opt-sub {
  font-size: 11px;
  color: var(--text-muted);
}

.app-import-sub-check {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 2px 8px 6px 31px;
  font-size: 11px;
  line-height: 1.35;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
}

.app-import-sep {
  height: 1px;
  margin: 2px 4px;
  background: var(--border-subtle);
}

.app-import-env-check {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 8px 4px;
  margin-top: 3px;
  border-top: 1px solid var(--border-subtle);
  font-size: 11px;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
}

@keyframes appImportPopIn {
  from {
    opacity: 0;
    transform: translateY(-3px) scale(0.975);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}
</style>
