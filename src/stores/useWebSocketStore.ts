import { defineStore } from "pinia";
import { computed, markRaw, ref } from "vue";
import {
  applyParamsToUrl,
  createKeyValueRow,
  parseQueryParamsFromUrl,
  stripQueryFromUrl,
  type KeyValueRow,
} from "@/composables/useQuerySync";
import { IpcError } from "@/services/ipc";
import { wsConnect, wsDisconnect, wsSend } from "@/services/websocketService";
import type { AuthConfig, ResponseHeader } from "@/types/http";
import type { WsPreset } from "@/types/network";
import type {
  WsConnectionStatus,
  WsEvent,
  WsLogItem,
  WsPayloadKind,
} from "@/types/websocket";

export type WsSubTab = "message" | "params" | "headers" | "auth" | "handshake";
export type WsFilterMode = "all" | "incoming" | "outgoing" | "system";

export interface WsSession {
  id: string;
  name: string;
  url: string;
  queryParams: KeyValueRow[];
  headers: KeyValueRow[];
  auth: AuthConfig;
  subprotocolsText: string;
  verifyTls: boolean | null;
  timeoutMs: number | null;
  status: WsConnectionStatus;
  finalUrl: string | null;
  negotiatedProtocol: string | null;
  handshakeHeaders: ResponseHeader[];
  isInsecureWs: boolean;
  securityWarning: string | null;
  unresolvedVariables: string[];
  errorMessage: string | null;
  connectedAt: string | null;
  activeSubTab: WsSubTab;
  payloadKind: WsPayloadKind;
  composerText: string;
  composerFormat: "json" | "text";
  messages: WsLogItem[];
  selectedMessageId: string | null;
  filterMode: WsFilterMode;
  searchQuery: string;
  autoScroll: boolean;
  sentCount: number;
  receivedCount: number;
  totalBytes: number;
}

const MAX_LOG_ITEMS_PER_SESSION = 2_000;
let sessionSeq = 1;
let sysMsgSeq = 1;

function deriveWsName(url: string, fallbackIndex: number): string {
  const trimmed = url.trim();
  if (!trimmed) return `Socket #${fallbackIndex}`;
  try {
    const parsed = new URL(trimmed);
    const suffix = parsed.pathname && parsed.pathname !== "/" ? parsed.pathname : "";
    return `${parsed.host}${suffix}`;
  } catch {
    return trimmed.slice(0, 36);
  }
}

function createEmptySession(): WsSession {
  const idx = sessionSeq++;
  return {
    id: `ws-${crypto.randomUUID()}`,
    name: `Socket #${idx}`,
    url: "",
    queryParams: [createKeyValueRow()],
    headers: [createKeyValueRow()],
    auth: { type: "none" },
    subprotocolsText: "",
    verifyTls: null,
    timeoutMs: null,
    status: "disconnected",
    finalUrl: null,
    negotiatedProtocol: null,
    handshakeHeaders: [],
    isInsecureWs: false,
    securityWarning: null,
    unresolvedVariables: [],
    errorMessage: null,
    connectedAt: null,
    activeSubTab: "message",
    payloadKind: "text",
    composerText: '{\n  "type": "ping",\n  "message": "hello"\n}',
    composerFormat: "json",
    messages: [],
    selectedMessageId: null,
    filterMode: "all",
    searchQuery: "",
    autoScroll: true,
    sentCount: 0,
    receivedCount: 0,
    totalBytes: 0,
  };
}

function appendLog(session: WsSession, item: WsLogItem): void {
  session.messages.push(markRaw(item));
  if (session.messages.length > MAX_LOG_ITEMS_PER_SESSION) {
    const excess = session.messages.length - MAX_LOG_ITEMS_PER_SESSION;
    session.messages.splice(0, excess);
  }
}

export const useWebSocketStore = defineStore("websocket", () => {
  const initial = createEmptySession();
  const sessions = ref<WsSession[]>([initial]);
  const activeSessionId = ref<string>(initial.id);

  const activeSession = computed<WsSession>(() => {
    return sessions.value.find((s) => s.id === activeSessionId.value) ?? sessions.value[0]!;
  });

  const connectedCount = computed<number>(() => {
    return sessions.value.filter((s) => s.status === "connected" || s.status === "connecting")
      .length;
  });

  function getDisplayTitle(session: WsSession): string {
    const trimmed = session.url.trim();
    if (!trimmed) return session.name;
    return deriveWsName(trimmed, 1);
  }

  function createSession(): WsSession {
    const next = createEmptySession();
    sessions.value.push(next);
    activeSessionId.value = next.id;
    return next;
  }

  function openPreset(preset: WsPreset): WsSession {
    const current = activeSession.value;
    const reuseCurrent =
      current.url.trim() === "" &&
      current.status === "disconnected" &&
      current.messages.length === 0;
    const target = reuseCurrent ? current : createSession();
    target.name = preset.name;
    target.queryParams = [
      ...preset.queryParams.map((p) => createKeyValueRow(p.key, p.value, p.enabled)),
      createKeyValueRow(),
    ];
    target.url = applyParamsToUrl(preset.url, target.queryParams);
    target.headers = [
      ...preset.headers.map((h) => createKeyValueRow(h.key, h.value, h.enabled)),
      createKeyValueRow(),
    ];
    target.auth = preset.auth ?? { type: "none" };
    target.subprotocolsText = preset.subprotocols.join(", ");
    target.verifyTls = preset.verifyTls;
    target.errorMessage = null;
    activeSessionId.value = target.id;
    return target;
  }

  function selectSession(id: string): void {
    if (sessions.value.some((s) => s.id === id)) {
      activeSessionId.value = id;
    }
  }

  async function closeSession(id: string): Promise<void> {
    const idx = sessions.value.findIndex((s) => s.id === id);
    if (idx < 0) return;

    const target = sessions.value[idx]!;
    if (target.status === "connected" || target.status === "connecting") {
      try {
        await wsDisconnect(target.id, 1000, "Session tab closed");
      } catch {
        // Ignore teardown errors when closing tab
      }
    }
    // Explicitly release buffered message payloads for immediate GC
    target.messages = [];
    target.selectedMessageId = null;

    if (sessions.value.length === 1) {
      const fresh = createEmptySession();
      sessions.value = [fresh];
      activeSessionId.value = fresh.id;
      return;
    }

    sessions.value.splice(idx, 1);
    if (activeSessionId.value === id) {
      activeSessionId.value = sessions.value[Math.min(idx, sessions.value.length - 1)]!.id;
    }
  }

  function updateUrl(sessionId: string, nextUrl: string): void {
    const session = sessions.value.find((s) => s.id === sessionId);
    if (!session) return;
    session.url = nextUrl;
    session.queryParams = parseQueryParamsFromUrl(nextUrl, session.queryParams);
  }

  function updateQueryParams(sessionId: string, rows: KeyValueRow[]): void {
    const session = sessions.value.find((s) => s.id === sessionId);
    if (!session) return;
    session.queryParams = rows;
    session.url = applyParamsToUrl(session.url, rows);
  }

  function updateHeaders(sessionId: string, rows: KeyValueRow[]): void {
    const session = sessions.value.find((s) => s.id === sessionId);
    if (!session) return;
    session.headers = rows;
  }

  function handleWsEvent(event: WsEvent): void {
    const session = sessions.value.find((s) => s.id === event.sessionId);
    if (!session) return;

    switch (event.type) {
      case "connecting": {
        session.status = "connecting";
        session.errorMessage = null;
        appendLog(session, {
          id: `sys-${sysMsgSeq++}`,
          entryType: "system",
          text: `Connecting to ${event.url}...`,
          sizeBytes: 0,
          isTruncated: false,
          timestamp: event.timestamp,
        });
        break;
      }
      case "connected": {
        session.status = "connected";
        session.finalUrl = event.finalUrl;
        session.negotiatedProtocol = event.protocol;
        session.handshakeHeaders = event.responseHeaders;
        session.isInsecureWs = event.isInsecureWs;
        session.securityWarning = event.securityWarning;
        session.unresolvedVariables = event.unresolvedVariables;
        session.connectedAt = event.timestamp;
        session.errorMessage = null;
        const protoSuffix = event.protocol ? ` (protocol: ${event.protocol})` : "";
        appendLog(session, {
          id: `sys-${sysMsgSeq++}`,
          entryType: "system",
          text: `Connected to ${event.finalUrl}${protoSuffix}`,
          sizeBytes: 0,
          isTruncated: false,
          timestamp: event.timestamp,
        });
        break;
      }
      case "message": {
        if (event.direction === "outgoing") {
          session.sentCount += 1;
        } else {
          session.receivedCount += 1;
        }
        session.totalBytes += event.sizeBytes;
        appendLog(session, {
          id: event.id,
          entryType: "message",
          direction: event.direction,
          kind: event.kind,
          text: event.textPreview,
          sizeBytes: event.sizeBytes,
          isTruncated: event.isTruncated,
          timestamp: event.timestamp,
        });
        break;
      }
      case "closed": {
        session.status = "disconnected";
        const codePart = event.code !== null ? ` (code ${event.code})` : "";
        const reasonPart = event.reason ? `: ${event.reason}` : "";
        appendLog(session, {
          id: `sys-${sysMsgSeq++}`,
          entryType: "system",
          text: `Disconnected [${event.initiatedBy}]${codePart}${reasonPart}`,
          sizeBytes: 0,
          isTruncated: false,
          timestamp: event.timestamp,
        });
        break;
      }
      case "error": {
        session.errorMessage = event.message;
        if (session.status === "connecting") {
          session.status = "error";
        }
        appendLog(session, {
          id: `sys-${sysMsgSeq++}`,
          entryType: "system",
          text: `[${event.code}] ${event.message}`,
          sizeBytes: 0,
          isTruncated: false,
          timestamp: event.timestamp,
          isError: true,
        });
        break;
      }
    }
  }

  async function connect(sessionId?: string): Promise<void> {
    const session = sessionId
      ? sessions.value.find((s) => s.id === sessionId)
      : activeSession.value;
    if (!session) return;

    const trimmedUrl = session.url.trim();
    if (!trimmedUrl) {
      session.errorMessage = "Please enter a WebSocket URL (ws:// or wss://).";
      session.status = "error";
      return;
    }

    session.errorMessage = null;
    session.status = "connecting";
    session.handshakeHeaders = [];
    session.negotiatedProtocol = null;
    session.unresolvedVariables = [];

    const subprotocols = session.subprotocolsText
      .split(",")
      .map((p) => p.trim())
      .filter((p) => p.length > 0);

    try {
      await wsConnect(
        {
          sessionId: session.id,
          url: stripQueryFromUrl(trimmedUrl),
          queryParams: session.queryParams
            .filter((r) => r.key.trim() !== "")
            .map(({ key, value, enabled }) => ({ key, value, enabled })),
          headers: session.headers
            .filter((r) => r.key.trim() !== "")
            .map(({ key, value, enabled }) => ({ key, value, enabled })),
          auth: session.auth,
          subprotocols,
          verifyTls: session.verifyTls,
          timeoutMs: session.timeoutMs,
        },
        handleWsEvent,
      );
    } catch (err: unknown) {
      session.status = "error";
      const message =
        err instanceof IpcError
          ? err.message
          : err instanceof Error
            ? err.message
            : String(err);
      session.errorMessage = message;
      // Avoid duplicating if WsEvent::Error already appended this exact failure
      const last = session.messages[session.messages.length - 1];
      if (!last || !last.isError || !last.text.includes(message)) {
        appendLog(session, {
          id: `sys-${sysMsgSeq++}`,
          entryType: "system",
          text: message,
          sizeBytes: 0,
          isTruncated: false,
          timestamp: new Date().toISOString(),
          isError: true,
        });
      }
    }
  }

  async function disconnect(sessionId?: string): Promise<void> {
    const session = sessionId
      ? sessions.value.find((s) => s.id === sessionId)
      : activeSession.value;
    if (!session) return;

    try {
      await wsDisconnect(session.id, 1000, "Closed by user");
    } catch (err) {
      console.warn("WebSocket disconnect failed:", err);
    } finally {
      if (session.status !== "disconnected") {
        session.status = "disconnected";
      }
    }
  }

  async function toggleConnection(sessionId?: string): Promise<void> {
    const session = sessionId
      ? sessions.value.find((s) => s.id === sessionId)
      : activeSession.value;
    if (!session) return;

    if (session.status === "connected" || session.status === "connecting") {
      await disconnect(session.id);
    } else {
      await connect(session.id);
    }
  }

  async function sendPayload(
    sessionId?: string,
    overrideKind?: WsPayloadKind,
    overridePayload?: string,
  ): Promise<void> {
    const session = sessionId
      ? sessions.value.find((s) => s.id === sessionId)
      : activeSession.value;
    if (!session) return;

    if (session.status !== "connected") {
      session.errorMessage = "Connect to a WebSocket server before sending frames.";
      return;
    }

    const kind = overrideKind ?? session.payloadKind;
    const payload = overridePayload ?? session.composerText;
    session.errorMessage = null;

    try {
      await wsSend({
        sessionId: session.id,
        kind,
        payload,
      });
    } catch (err: unknown) {
      const message =
        err instanceof IpcError
          ? err.message
          : err instanceof Error
            ? err.message
            : String(err);
      session.errorMessage = message;
      appendLog(session, {
        id: `sys-${sysMsgSeq++}`,
        entryType: "system",
        text: `Send failed: ${message}`,
        sizeBytes: 0,
        isTruncated: false,
        timestamp: new Date().toISOString(),
        isError: true,
      });
    }
  }

  function clearMessages(sessionId?: string): void {
    const session = sessionId
      ? sessions.value.find((s) => s.id === sessionId)
      : activeSession.value;
    if (!session) return;
    session.messages = [];
    session.selectedMessageId = null;
    session.sentCount = 0;
    session.receivedCount = 0;
    session.totalBytes = 0;
  }

  return {
    sessions,
    activeSessionId,
    activeSession,
    connectedCount,
    getDisplayTitle,
    createSession,
    openPreset,
    selectSession,
    closeSession,
    updateUrl,
    updateQueryParams,
    updateHeaders,
    connect,
    disconnect,
    toggleConnection,
    sendPayload,
    clearMessages,
  };
});
