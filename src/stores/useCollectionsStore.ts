import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  createCollection as createCollectionApi,
  createFolder as createFolderApi,
  deleteCollection as deleteCollectionApi,
  deleteFolder as deleteFolderApi,
  deleteSavedRequest as deleteSavedRequestApi,
  duplicateRequest as duplicateRequestApi,
  getCollectionsTree,
  getSavedRequest,
  moveFolder as moveFolderApi,
  moveRequest as moveRequestApi,
  saveRequest as saveRequestApi,
  updateCollection as updateCollectionApi,
  updateFolder as updateFolderApi,
} from "@/services/collectionService";
import { useTabsStore } from "@/stores/useTabsStore";
import type {
  Collection,
  CollectionTree,
  Folder,
  FolderTreeNode,
  SavedRequest,
} from "@/types/collection";

export interface FolderOption {
  id: string;
  label: string;
  depth: number;
}

function collectAllRequestIds(trees: CollectionTree[]): Set<string> {
  const ids = new Set<string>();
  const visitFolder = (node: FolderTreeNode): void => {
    for (const r of node.requests) ids.add(r.id);
    for (const f of node.folders) visitFolder(f);
  };
  for (const tree of trees) {
    for (const r of tree.requests) ids.add(r.id);
    for (const f of tree.folders) visitFolder(f);
  }
  return ids;
}

function collectDescendantFolderIds(
  nodes: FolderTreeNode[],
  targetId: string,
): Set<string> {
  const result = new Set<string>();
  const collectSubtree = (node: FolderTreeNode): void => {
    result.add(node.folder.id);
    for (const child of node.folders) {
      collectSubtree(child);
    }
  };
  const search = (list: FolderTreeNode[]): boolean => {
    for (const node of list) {
      if (node.folder.id === targetId) {
        collectSubtree(node);
        return true;
      }
      if (search(node.folders)) return true;
    }
    return false;
  };
  search(nodes);
  return result;
}

function filterFolderNode(node: FolderTreeNode, needle: string): FolderTreeNode | null {
  const folderMatches = node.folder.name.toLowerCase().includes(needle);
  if (folderMatches) {
    return node;
  }
  const matchedFolders = node.folders
    .map((child) => filterFolderNode(child, needle))
    .filter((n): n is FolderTreeNode => n !== null);
  const matchedRequests = node.requests.filter(
    (r) =>
      r.name.toLowerCase().includes(needle) ||
      r.url.toLowerCase().includes(needle) ||
      r.method.toLowerCase().includes(needle),
  );
  if (matchedFolders.length === 0 && matchedRequests.length === 0) {
    return null;
  }
  return {
    folder: node.folder,
    folders: matchedFolders,
    requests: matchedRequests,
  };
}

export const useCollectionsStore = defineStore("collections", () => {
  const trees = ref<CollectionTree[]>([]);
  const loading = ref(false);
  const error = ref<string | null>(null);
  const searchQuery = ref("");
  const expandedIds = ref<Set<string>>(new Set());

  let subscribed = false;

  function ensureSubscribed(): void {
    if (subscribed) return;
    subscribed = true;
    const tabsStore = useTabsStore();
    tabsStore.onRequestSaved((saved) => {
      expandedIds.value = new Set([
        ...expandedIds.value,
        saved.collectionId,
        ...(saved.folderId ? [saved.folderId] : []),
      ]);
      void load();
    });
  }

  const filteredTrees = computed<CollectionTree[]>(() => {
    const needle = searchQuery.value.trim().toLowerCase();
    if (!needle) {
      return trees.value;
    }

    const result: CollectionTree[] = [];
    for (const tree of trees.value) {
      const colMatches = tree.collection.name.toLowerCase().includes(needle);
      if (colMatches) {
        result.push(tree);
        continue;
      }
      const matchedFolders = tree.folders
        .map((f) => filterFolderNode(f, needle))
        .filter((f): f is FolderTreeNode => f !== null);
      const matchedRequests = tree.requests.filter(
        (r) =>
          r.name.toLowerCase().includes(needle) ||
          r.url.toLowerCase().includes(needle) ||
          r.method.toLowerCase().includes(needle),
      );
      if (matchedFolders.length > 0 || matchedRequests.length > 0) {
        result.push({
          collection: tree.collection,
          folders: matchedFolders,
          requests: matchedRequests,
        });
      }
    }
    return result;
  });

  function isExpanded(id: string): boolean {
    if (searchQuery.value.trim() !== "") {
      return true;
    }
    return expandedIds.value.has(id);
  }

  function toggleExpand(id: string): void {
    const next = new Set(expandedIds.value);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    expandedIds.value = next;
  }

  function expandNode(id: string): void {
    if (!expandedIds.value.has(id)) {
      const next = new Set(expandedIds.value);
      next.add(id);
      expandedIds.value = next;
    }
  }

  async function load(): Promise<void> {
    ensureSubscribed();
    loading.value = true;
    error.value = null;
    try {
      const loaded = await getCollectionsTree();
      trees.value = loaded;

      // Auto-expand root collections on first load when small enough
      if (expandedIds.value.size === 0 && loaded.length > 0 && loaded.length <= 5) {
        expandedIds.value = new Set(loaded.map((t) => t.collection.id));
      }

      const tabsStore = useTabsStore();
      tabsStore.detachMissingRequests(collectAllRequestIds(loaded));
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    } finally {
      loading.value = false;
    }
  }

  async function createCollection(name: string, description = ""): Promise<Collection> {
    error.value = null;
    const created = await createCollectionApi({ name, description });
    expandNode(created.id);
    await load();
    return created;
  }

  async function renameCollection(id: string, name: string, description = ""): Promise<void> {
    error.value = null;
    await updateCollectionApi({ id, name, description });
    await load();
  }

  async function removeCollection(id: string): Promise<void> {
    error.value = null;
    await deleteCollectionApi(id);
    await load();
  }

  async function createFolder(
    collectionId: string,
    parentFolderId: string | null,
    name: string,
  ): Promise<Folder> {
    error.value = null;
    const created = await createFolderApi({ collectionId, parentFolderId, name });
    expandNode(collectionId);
    if (parentFolderId) {
      expandNode(parentFolderId);
    }
    expandNode(created.id);
    await load();
    return created;
  }

  async function renameFolder(id: string, name: string): Promise<void> {
    error.value = null;
    await updateFolderApi({ id, name });
    await load();
  }

  async function moveFolder(
    id: string,
    targetCollectionId: string,
    targetParentFolderId: string | null,
  ): Promise<void> {
    error.value = null;
    await moveFolderApi({ id, targetCollectionId, targetParentFolderId });
    expandNode(targetCollectionId);
    if (targetParentFolderId) expandNode(targetParentFolderId);
    await load();
  }

  async function removeFolder(id: string): Promise<void> {
    error.value = null;
    await deleteFolderApi(id);
    await load();
  }

  async function openRequest(id: string): Promise<void> {
    error.value = null;
    try {
      const saved = await getSavedRequest(id);
      const tabsStore = useTabsStore();
      tabsStore.openSavedRequest(saved);
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    }
  }

  async function createNewRequestIn(
    collectionId: string,
    folderId: string | null,
    name = "New Request",
  ): Promise<SavedRequest> {
    error.value = null;
    const saved = await saveRequestApi({
      id: null,
      collectionId,
      folderId,
      name,
      method: "GET",
      url: "",
      queryParams: [],
      headers: [{ key: "Accept", value: "application/json", enabled: true }],
      auth: { type: "none" },
      body: { type: "none" },
      settings: {
        timeoutMs: null,
        followRedirects: true,
        maxRedirects: null,
        verifyTls: null,
        maxPreviewBytes: null,
        proxyUrl: null,
      },
    });
    expandNode(collectionId);
    if (folderId) expandNode(folderId);
    await load();
    const tabsStore = useTabsStore();
    tabsStore.openSavedRequest(saved);
    return saved;
  }

  async function renameSavedRequest(id: string, newName: string): Promise<void> {
    error.value = null;
    const current = await getSavedRequest(id);
    const updated = await saveRequestApi({
      id: current.id,
      collectionId: current.collectionId,
      folderId: current.folderId,
      name: newName,
      method: current.method,
      url: current.url,
      queryParams: current.queryParams,
      headers: current.headers,
      auth: current.auth,
      body: current.body,
      settings: current.settings,
    });
    const tabsStore = useTabsStore();
    tabsStore.syncSavedRequestMeta(updated);
    await load();
  }

  async function duplicateSavedRequest(id: string): Promise<void> {
    error.value = null;
    const dup = await duplicateRequestApi(id);
    await load();
    const tabsStore = useTabsStore();
    tabsStore.openSavedRequest(dup);
  }

  async function moveSavedRequest(
    id: string,
    targetCollectionId: string,
    targetFolderId: string | null,
  ): Promise<void> {
    error.value = null;
    const moved = await moveRequestApi({ id, targetCollectionId, targetFolderId });
    const tabsStore = useTabsStore();
    tabsStore.syncSavedRequestMeta(moved);
    expandNode(targetCollectionId);
    if (targetFolderId) expandNode(targetFolderId);
    await load();
  }

  async function removeSavedRequest(id: string): Promise<void> {
    error.value = null;
    await deleteSavedRequestApi(id);
    await load();
  }

  function getFolderOptions(
    collectionId: string,
    excludeFolderId?: string | null,
  ): FolderOption[] {
    const tree = trees.value.find((t) => t.collection.id === collectionId);
    if (!tree) return [];

    const excluded = excludeFolderId
      ? collectDescendantFolderIds(tree.folders, excludeFolderId)
      : new Set<string>();

    const options: FolderOption[] = [];
    const walk = (nodes: FolderTreeNode[], prefix: string, depth: number): void => {
      for (const node of nodes) {
        if (excluded.has(node.folder.id)) continue;
        const label = prefix ? `${prefix} / ${node.folder.name}` : node.folder.name;
        options.push({ id: node.folder.id, label, depth });
        walk(node.folders, label, depth + 1);
      }
    };
    walk(tree.folders, "", 0);
    return options;
  }

  return {
    trees,
    filteredTrees,
    loading,
    error,
    searchQuery,
    expandedIds,
    isExpanded,
    toggleExpand,
    expandNode,
    load,
    createCollection,
    renameCollection,
    removeCollection,
    createFolder,
    renameFolder,
    moveFolder,
    removeFolder,
    openRequest,
    createNewRequestIn,
    renameSavedRequest,
    duplicateSavedRequest,
    moveSavedRequest,
    removeSavedRequest,
    getFolderOptions,
  };
});
