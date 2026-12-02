import { defineStore } from "pinia";
import { computed, markRaw, ref } from "vue";
import {
  applyParamsToUrl,
  createKeyValueRow,
  deriveTabTitle,
  parseQueryParamsFromUrl,
  stripQueryFromUrl,
  type KeyValueRow,
} from "@/composables/useQuerySync";
import { toast } from "@/composables/useToast";
import { saveRequest } from "@/services/collectionService";
import { cancelHttpRequest, executeHttpRequest } from "@/services/httpService";
import { IpcError } from "@/services/ipc";
import { useSettingsStore } from "@/stores/useSettingsStore";
import type { SavedRequest, SaveRequestInput } from "@/types/collection";
import type { HistorySummary } from "@/types/history";
import type {
  AuthConfig,
  FormDataItem,
  HttpMethod,
  HttpRequestInput,
  HttpResponseOutput,
  RequestBody,
  RequestSettings,
} from "@/types/http";

export type BodyMode = "none" | "json" | "text" | "urlEncoded" | "formData" | "binary";
export type RequestSubTab = "params" | "headers" | "body" | "auth" | "settings";

export interface FormDataRow {
  id: string;
  kind: "text" | "file";
  key: string;
  value: string;
  filePath: string;
  enabled: boolean;
}

export interface RequestErrorState {
  code: string;
  message: string;
}

export interface HttpTransferProgressState {
  phase: "connecting" | "uploading" | "headers" | "downloading";
  bytesTransferred: number;
  totalBytes: number | null;
  previewCapBytes: number | null;
  statusCode: number | null;
  ttfbMs: number | null;
}

export interface RequestTab {
  id: string;
  customTitle: string | null;
  requestId: string | null;
  collectionId: string | null;
  folderId: string | null;
  method: HttpMethod;
  url: string;
  queryParams: KeyValueRow[];
  headers: KeyValueRow[];
  auth: AuthConfig;
  bodyMode: BodyMode;
  jsonBody: string;
  textBody: string;
  textContentType: string;
  urlEncodedItems: KeyValueRow[];
  formDataItems: FormDataRow[];
  binaryFilePath: string;
  binaryContentType: string;
  settings: RequestSettings;
  activeSubTab: RequestSubTab;
  isLoading: boolean;
  activeExecutionId: string | null;
  transferProgress: HttpTransferProgressState | null;
  response: HttpResponseOutput | null;
  unresolvedVariables: string[];
  error: RequestErrorState | null;
  dirty: boolean;
  isSaving: boolean;
  lastSavedAt: string | null;
}

let tabCounter = 1;
let formRowCounter = 1;

export function createFormDataRow(
  kind: "text" | "file" = "text",
  key = "",
  value = "",
  filePath = "",
  enabled = true,
): FormDataRow {
  formRowCounter += 1;
  return {
    id: `fd-${formRowCounter}`,
    kind,
    key,
    value,
    filePath,
    enabled,
  };
}

function createEmptyTab(): RequestTab {
  const id = `tab-${tabCounter++}`;
  return {
    id,
    customTitle: null,
    requestId: null,
    collectionId: null,
    folderId: null,
    method: "GET",
    url: "",
    queryParams: [createKeyValueRow()],
    headers: [createKeyValueRow("Accept", "application/json", true), createKeyValueRow()],
    auth: { type: "none" },
    bodyMode: "none",
    jsonBody: "{\n  \n}",
    textBody: "",
    textContentType: "text/plain; charset=utf-8",
    urlEncodedItems: [createKeyValueRow()],
    formDataItems: [createFormDataRow()],
    binaryFilePath: "",
    binaryContentType: "application/octet-stream",
    settings: {
      timeoutMs: null,
      followRedirects: true,
      maxRedirects: null,
      verifyTls: null,
      maxPreviewBytes: null,
      proxyMode: "inherit",
      proxyProfileId: null,
      proxyUrl: null,
    },
    activeSubTab: "params",
    isLoading: false,
    activeExecutionId: null,
    transferProgress: null,
    response: null,
    unresolvedVariables: [],
    error: null,
    dirty: false,
    isSaving: false,
    lastSavedAt: null,
  };
}

function buildRequestBody(tab: RequestTab): RequestBody {
  switch (tab.bodyMode) {
    case "none":
      return { type: "none" };
    case "json":
      return { type: "json", content: tab.jsonBody };
    case "text":
      return {
        type: "text",
        content: tab.textBody,
        contentType: tab.textContentType || "text/plain; charset=utf-8",
      };
    case "urlEncoded":
      return {
        type: "urlEncoded",
        items: tab.urlEncodedItems
          .filter((r) => r.key.trim() !== "")
          .map(({ key, value, enabled }) => ({ key, value, enabled })),
      };
    case "formData": {
      const items: FormDataItem[] = tab.formDataItems
        .filter((r) => r.key.trim() !== "")
        .map((r) =>
          r.kind === "file"
            ? { kind: "file", key: r.key, filePath: r.filePath, enabled: r.enabled }
            : { kind: "text", key: r.key, value: r.value, enabled: r.enabled },
        );
      return { type: "formData", items };
    }
    case "binary":
      return {
        type: "binary",
        filePath: tab.binaryFilePath,
        contentType: tab.binaryContentType || "application/octet-stream",
      };
  }
}

function applyBodyToTab(tab: RequestTab, body: RequestBody): void {
  switch (body.type) {
    case "none":
      tab.bodyMode = "none";
      break;
    case "json":
      tab.bodyMode = "json";
      tab.jsonBody = body.content;
      break;
    case "text":
      tab.bodyMode = "text";
      tab.textBody = body.content;
      tab.textContentType = body.contentType ?? "text/plain; charset=utf-8";
      break;
    case "urlEncoded":
      tab.bodyMode = "urlEncoded";
      tab.urlEncodedItems = [
        ...body.items.map((i) => createKeyValueRow(i.key, i.value, i.enabled)),
        createKeyValueRow(),
      ];
      break;
    case "formData":
      tab.bodyMode = "formData";
      tab.formDataItems = [
        ...body.items.map((item) =>
          item.kind === "file"
            ? createFormDataRow("file", item.key, "", item.filePath, item.enabled)
            : createFormDataRow("text", item.key, item.value, "", item.enabled),
        ),
        createFormDataRow(),
      ];
      break;
    case "binary":
      tab.bodyMode = "binary";
      tab.binaryFilePath = body.filePath;
      tab.binaryContentType = body.contentType ?? "application/octet-stream";
      break;
  }
}

function isPristineEmptyTab(tab: RequestTab): boolean {
  return (
    tab.requestId === null &&
    tab.customTitle === null &&
    !tab.dirty &&
    tab.url.trim() === "" &&
    tab.bodyMode === "none" &&
    tab.response === null &&
    !tab.isLoading
  );
}

const AUTO_SAVE_DEBOUNCE_MS = 1500;

export const useTabsStore = defineStore("tabs", () => {
  const initialTab = createEmptyTab();
  const tabs = ref<RequestTab[]>([initialTab]);
  const activeTabId = ref<string>(initialTab.id);
  const saveModalTabId = ref<string | null>(null);

  const historyListeners = new Set<(entry: HistorySummary) => void>();
  const savedListeners = new Set<(saved: SavedRequest) => void>();
  const autoSaveTimers = new Map<string, ReturnType<typeof setTimeout>>();

  function onHistoryRecorded(listener: (entry: HistorySummary) => void): () => void {
    historyListeners.add(listener);
    return () => {
      historyListeners.delete(listener);
    };
  }

  function onRequestSaved(listener: (saved: SavedRequest) => void): () => void {
    savedListeners.add(listener);
    return () => {
      savedListeners.delete(listener);
    };
  }

  function clearAutoSaveTimer(tabId: string): void {
    const existing = autoSaveTimers.get(tabId);
    if (existing) {
      clearTimeout(existing);
      autoSaveTimers.delete(tabId);
    }
  }

  const activeTab = computed<RequestTab>(() => {
    return tabs.value.find((t) => t.id === activeTabId.value) ?? tabs.value[0]!;
  });

  function getTabDisplayTitle(tab: RequestTab): string {
    return tab.customTitle?.trim() || deriveTabTitle(tab.url);
  }

  function createTab(): RequestTab {
    const tab = createEmptyTab();
    tabs.value.push(tab);
    activeTabId.value = tab.id;
    return tab;
  }

  function setActiveTab(id: string): void {
    if (tabs.value.some((t) => t.id === id)) {
      activeTabId.value = id;
    }
  }

  function closeTab(id: string): void {
    const idx = tabs.value.findIndex((t) => t.id === id);
    if (idx < 0) return;

    clearAutoSaveTimer(id);
    if (saveModalTabId.value === id) {
      saveModalTabId.value = null;
    }

    const target = tabs.value[idx];
    if (target) {
      if (target.isLoading && target.activeExecutionId) {
        void cancelHttpRequest(target.activeExecutionId).catch(() => {});
      }
      // Explicitly release potentially large response payloads for immediate GC
      target.response = null;
      target.transferProgress = null;
    }

    if (tabs.value.length === 1) {
      const replacement = createEmptyTab();
      tabs.value = [replacement];
      activeTabId.value = replacement.id;
      return;
    }

    tabs.value.splice(idx, 1);
    if (activeTabId.value === id) {
      const next = tabs.value[Math.min(idx, tabs.value.length - 1)]!;
      activeTabId.value = next.id;
    }
  }

  function duplicateTab(id: string): RequestTab | null {
    const source = tabs.value.find((t) => t.id === id);
    if (!source) return null;

    const clone: RequestTab = {
      ...createEmptyTab(),
      customTitle: source.customTitle ? `${source.customTitle} (Copy)` : null,
      method: source.method,
      url: source.url,
      queryParams: source.queryParams.map((r) => createKeyValueRow(r.key, r.value, r.enabled)),
      headers: source.headers.map((r) => createKeyValueRow(r.key, r.value, r.enabled)),
      auth: JSON.parse(JSON.stringify(source.auth)),
      bodyMode: source.bodyMode,
      jsonBody: source.jsonBody,
      textBody: source.textBody,
      textContentType: source.textContentType,
      urlEncodedItems: source.urlEncodedItems.map((r) =>
        createKeyValueRow(r.key, r.value, r.enabled),
      ),
      formDataItems: source.formDataItems.map((r) => ({
        ...r,
        id: crypto.randomUUID(),
      })),
      binaryFilePath: source.binaryFilePath,
      settings: { ...source.settings },
      activeSubTab: source.activeSubTab,
      dirty: true,
    };

    const idx = tabs.value.findIndex((t) => t.id === id);
    tabs.value.splice(idx + 1, 0, clone);
    activeTabId.value = clone.id;
    return clone;
  }

  function closeOtherTabs(keepId: string): void {
    const toClose = tabs.value.filter((t) => t.id !== keepId).map((t) => t.id);
    for (const id of toClose) {
      closeTab(id);
    }
    activeTabId.value = keepId;
  }

  function closeTabsToRight(id: string): void {
    const idx = tabs.value.findIndex((t) => t.id === id);
    if (idx < 0) return;
    const toClose = tabs.value.slice(idx + 1).map((t) => t.id);
    for (const targetId of toClose) {
      closeTab(targetId);
    }
  }

  function markDirty(tabId: string): void {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (!tab) return;
    tab.dirty = true;

    const settingsStore = useSettingsStore();
    if (
      tab.requestId &&
      tab.collectionId &&
      settingsStore.settings.autoSaveRequests
    ) {
      clearAutoSaveTimer(tabId);
      const timer = setTimeout(() => {
        autoSaveTimers.delete(tabId);
        void saveTab(tabId, { silent: true });
      }, AUTO_SAVE_DEBOUNCE_MS);
      autoSaveTimers.set(tabId, timer);
    }
  }

  function updateUrl(tabId: string, nextUrl: string): void {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (!tab) return;
    tab.url = nextUrl;
    tab.queryParams = parseQueryParamsFromUrl(nextUrl, tab.queryParams);
    markDirty(tabId);
  }

  function updateQueryParams(tabId: string, rows: KeyValueRow[]): void {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (!tab) return;
    tab.queryParams = rows;
    tab.url = applyParamsToUrl(tab.url, rows);
    markDirty(tabId);
  }

  function updateHeaders(tabId: string, rows: KeyValueRow[]): void {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (!tab) return;
    tab.headers = rows;
    markDirty(tabId);
  }

  function buildRequestInput(tab: RequestTab, executionId?: string): HttpRequestInput {
    return {
      executionId: executionId ?? null,
      requestId: tab.requestId,
      method: tab.method,
      url: stripQueryFromUrl(tab.url),
      queryParams: tab.queryParams
        .filter((r) => r.key.trim() !== "")
        .map(({ key, value, enabled }) => ({ key, value, enabled })),
      headers: tab.headers
        .filter((r) => r.key.trim() !== "")
        .map(({ key, value, enabled }) => ({ key, value, enabled })),
      auth: tab.auth,
      body: buildRequestBody(tab),
      settings: { ...tab.settings },
    };
  }

  function buildSavePayload(
    tab: RequestTab,
    name: string,
    collectionId: string,
    folderId: string | null,
    existingId: string | null,
  ): SaveRequestInput {
    const req = buildRequestInput(tab);
    return {
      id: existingId,
      collectionId,
      folderId,
      name: name.trim() || deriveTabTitle(tab.url),
      method: req.method,
      url: req.url,
      queryParams: req.queryParams,
      headers: req.headers,
      auth: req.auth ?? { type: "none" },
      body: req.body,
      settings: req.settings,
    };
  }

  async function saveTab(
    tabId?: string,
    options?: { silent?: boolean },
  ): Promise<SavedRequest | null> {
    const tab = tabId ? tabs.value.find((t) => t.id === tabId) : activeTab.value;
    if (!tab) return null;

    if (!tab.requestId || !tab.collectionId) {
      if (!options?.silent) {
        saveModalTabId.value = tab.id;
      }
      return null;
    }

    if (tab.isSaving) return null;
    clearAutoSaveTimer(tab.id);
    tab.isSaving = true;

    try {
      const payload = buildSavePayload(
        tab,
        tab.customTitle ?? deriveTabTitle(tab.url),
        tab.collectionId,
        tab.folderId,
        tab.requestId,
      );
      const saved = await saveRequest(payload);
      tab.customTitle = saved.name;
      tab.collectionId = saved.collectionId;
      tab.folderId = saved.folderId;
      tab.dirty = false;
      tab.lastSavedAt = saved.updatedAt;

      for (const listener of savedListeners) {
        listener(saved);
      }
      if (!options?.silent) {
        toast.success("Request saved", saved.name);
      }
      return saved;
    } catch (err) {
      if (!options?.silent) {
        tab.error = {
          code: err instanceof IpcError ? err.code : "SAVE_ERROR",
          message: err instanceof Error ? err.message : String(err),
        };
      }
      return null;
    } finally {
      tab.isSaving = false;
    }
  }

  async function saveTabAs(
    tabId: string,
    target: { name: string; collectionId: string; folderId: string | null },
  ): Promise<SavedRequest> {
    const tab = tabs.value.find((t) => t.id === tabId);
    if (!tab) {
      throw new Error("Target tab not found");
    }

    clearAutoSaveTimer(tab.id);
    tab.isSaving = true;
    try {
      const payload = buildSavePayload(
        tab,
        target.name,
        target.collectionId,
        target.folderId,
        null,
      );
      const saved = await saveRequest(payload);
      tab.requestId = saved.id;
      tab.collectionId = saved.collectionId;
      tab.folderId = saved.folderId;
      tab.customTitle = saved.name;
      tab.dirty = false;
      tab.lastSavedAt = saved.updatedAt;
      if (saveModalTabId.value === tab.id) {
        saveModalTabId.value = null;
      }

      for (const listener of savedListeners) {
        listener(saved);
      }
      return saved;
    } finally {
      tab.isSaving = false;
    }
  }

  function closeSaveModal(): void {
    saveModalTabId.value = null;
  }

  function openSavedRequest(saved: SavedRequest): RequestTab {
    const existing = tabs.value.find((t) => t.requestId === saved.id);
    if (existing) {
      activeTabId.value = existing.id;
      return existing;
    }

    const current = activeTab.value;
    const tab = isPristineEmptyTab(current) ? current : createTab();
    tab.requestId = saved.id;
    tab.collectionId = saved.collectionId;
    tab.folderId = saved.folderId;
    tab.customTitle = saved.name;
    tab.method = saved.method;
    tab.queryParams = [
      ...saved.queryParams.map((p) => createKeyValueRow(p.key, p.value, p.enabled)),
      createKeyValueRow(),
    ];
    tab.url = applyParamsToUrl(saved.url, tab.queryParams);
    tab.headers = [
      ...saved.headers.map((h) => createKeyValueRow(h.key, h.value, h.enabled)),
      createKeyValueRow(),
    ];
    tab.auth = saved.auth ?? { type: "none" };
    tab.settings = { ...tab.settings, ...saved.settings };
    applyBodyToTab(tab, saved.body);
    tab.response = null;
    tab.unresolvedVariables = [];
    tab.error = null;
    tab.dirty = false;
    tab.lastSavedAt = saved.updatedAt;
    activeTabId.value = tab.id;
    return tab;
  }

  function syncSavedRequestMeta(saved: {
    id: string;
    name: string;
    collectionId: string;
    folderId: string | null;
  }): void {
    for (const tab of tabs.value) {
      if (tab.requestId === saved.id) {
        tab.customTitle = saved.name;
        tab.collectionId = saved.collectionId;
        tab.folderId = saved.folderId;
      }
    }
  }

  function detachMissingRequests(existingIds: Set<string>): void {
    for (const tab of tabs.value) {
      if (tab.requestId && !existingIds.has(tab.requestId)) {
        clearAutoSaveTimer(tab.id);
        tab.requestId = null;
        tab.collectionId = null;
        tab.folderId = null;
        tab.dirty = true;
      }
    }
  }

  async function sendRequest(tabId?: string): Promise<void> {
    const tab = tabId ? tabs.value.find((t) => t.id === tabId) : activeTab.value;
    if (!tab) return;

    if (tab.isLoading) {
      await cancelRequest(tab.id);
      return;
    }

    const trimmedUrl = tab.url.trim();
    if (!trimmedUrl) {
      tab.error = { code: "VALIDATION_ERROR", message: "Please enter a request URL." };
      return;
    }

    const executionId = crypto.randomUUID();
    tab.isLoading = true;
    tab.activeExecutionId = executionId;
    tab.transferProgress = {
      phase: "connecting",
      bytesTransferred: 0,
      totalBytes: null,
      previewCapBytes: null,
      statusCode: null,
      ttfbMs: null,
    };
    tab.error = null;

    const input = buildRequestInput(tab, executionId);

    try {
      const result = await executeHttpRequest(input, (event) => {
        if (tab.activeExecutionId !== executionId) return;
        switch (event.type) {
          case "connecting":
            tab.transferProgress = {
              phase: "connecting",
              bytesTransferred: 0,
              totalBytes: null,
              previewCapBytes: null,
              statusCode: null,
              ttfbMs: null,
            };
            break;
          case "uploadingBody":
            tab.transferProgress = {
              phase: "uploading",
              bytesTransferred: event.bytesSent,
              totalBytes: event.totalBytes,
              previewCapBytes: null,
              statusCode: null,
              ttfbMs: null,
            };
            break;
          case "headersReceived":
            tab.transferProgress = {
              phase: "headers",
              bytesTransferred: 0,
              totalBytes: event.contentLength,
              previewCapBytes: null,
              statusCode: event.statusCode,
              ttfbMs: event.ttfbMs,
            };
            break;
          case "receivingBody":
            tab.transferProgress = {
              phase: "downloading",
              bytesTransferred: event.bytesReceived,
              totalBytes: event.totalBytes,
              previewCapBytes: event.previewCapBytes,
              statusCode: tab.transferProgress?.statusCode ?? null,
              ttfbMs: tab.transferProgress?.ttfbMs ?? null,
            };
            break;
        }
      });
      // Avoid deep Vue Proxy wrapping on potentially large response payloads
      tab.response = markRaw(result.response);
      tab.unresolvedVariables = result.unresolvedVariables ?? [];
      tab.error = null;

      if (result.historyEntry) {
        for (const listener of historyListeners) {
          listener(result.historyEntry);
        }
      }
    } catch (err: unknown) {
      if (err instanceof IpcError) {
        tab.error = { code: err.code, message: err.message };
      } else {
        tab.error = {
          code: "UNKNOWN_ERROR",
          message: err instanceof Error ? err.message : String(err),
        };
      }
    } finally {
      if (tab.activeExecutionId === executionId) {
        tab.isLoading = false;
        tab.activeExecutionId = null;
        tab.transferProgress = null;
      }
    }
  }

  async function cancelRequest(tabId?: string): Promise<void> {
    const tab = tabId ? tabs.value.find((t) => t.id === tabId) : activeTab.value;
    if (!tab?.activeExecutionId) return;
    try {
      await cancelHttpRequest(tab.activeExecutionId);
    } catch (err) {
      console.warn("Cancel request failed:", err);
    }
  }

  function openRequestInNewTab(snapshot: HttpRequestInput, title?: string): RequestTab {
    const tab = createTab();
    tab.customTitle = title ?? null;
    tab.requestId = null;
    tab.collectionId = null;
    tab.folderId = null;
    tab.method = snapshot.method;
    tab.queryParams = [
      ...snapshot.queryParams.map((p) => createKeyValueRow(p.key, p.value, p.enabled)),
      createKeyValueRow(),
    ];
    tab.url = applyParamsToUrl(snapshot.url, tab.queryParams);
    tab.headers = [
      ...snapshot.headers.map((h) => createKeyValueRow(h.key, h.value, h.enabled)),
      createKeyValueRow(),
    ];
    tab.auth = snapshot.auth ?? { type: "none" };
    tab.settings = { ...tab.settings, ...snapshot.settings };
    applyBodyToTab(tab, snapshot.body);

    tab.dirty = false;
    return tab;
  }

  return {
    tabs,
    activeTabId,
    activeTab,
    saveModalTabId,
    getTabDisplayTitle,
    createTab,
    setActiveTab,
    closeTab,
    duplicateTab,
    closeOtherTabs,
    closeTabsToRight,
    markDirty,
    updateUrl,
    updateQueryParams,
    updateHeaders,
    buildRequestInput,
    saveTab,
    saveTabAs,
    closeSaveModal,
    openSavedRequest,
    syncSavedRequestMeta,
    detachMissingRequests,
    sendRequest,
    cancelRequest,
    openRequestInNewTab,
    onHistoryRecorded,
    onRequestSaved,
  };
});
