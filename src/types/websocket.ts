import type { AuthConfig, KeyValueItem, ResponseHeader } from "@/types/http";

export type WsPayloadKind = "text" | "binaryBase64" | "ping";
export type WsDirection = "incoming" | "outgoing";
export type WsFrameKind = "text" | "binary" | "ping" | "pong";
export type WsCloseInitiator = "client" | "server" | "error";
export type WsConnectionStatus = "disconnected" | "connecting" | "connected" | "error";

export interface WsConnectInput {
  sessionId: string;
  url: string;
  queryParams: KeyValueItem[];
  headers: KeyValueItem[];
  auth: AuthConfig;
  subprotocols: string[];
  verifyTls?: boolean | null;
  timeoutMs?: number | null;
}

export interface WsSendInput {
  sessionId: string;
  kind: WsPayloadKind;
  payload: string;
}

export interface WsMessageAck {
  id: string;
  sizeBytes: number;
  timestamp: string;
}

export interface WsSessionSummary {
  sessionId: string;
  url: string;
  connectedAt: string;
}

export type WsEvent =
  | {
      type: "connecting";
      sessionId: string;
      url: string;
      timestamp: string;
    }
  | {
      type: "connected";
      sessionId: string;
      finalUrl: string;
      protocol: string | null;
      responseHeaders: ResponseHeader[];
      isInsecureWs: boolean;
      securityWarning: string | null;
      unresolvedVariables: string[];
      timestamp: string;
    }
  | {
      type: "message";
      id: string;
      sessionId: string;
      direction: WsDirection;
      kind: WsFrameKind;
      textPreview: string;
      sizeBytes: number;
      isTruncated: boolean;
      timestamp: string;
    }
  | {
      type: "closed";
      sessionId: string;
      code: number | null;
      reason: string;
      initiatedBy: WsCloseInitiator;
      timestamp: string;
    }
  | {
      type: "error";
      sessionId: string;
      code: string;
      message: string;
      timestamp: string;
    };

export interface WsLogItem {
  id: string;
  entryType: "message" | "system";
  direction?: WsDirection;
  kind?: WsFrameKind;
  text: string;
  sizeBytes: number;
  isTruncated: boolean;
  timestamp: string;
  isError?: boolean;
}
