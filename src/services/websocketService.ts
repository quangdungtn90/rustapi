import { Channel } from "@tauri-apps/api/core";
import { invokeCommand } from "@/services/ipc";
import type {
  WsConnectInput,
  WsEvent,
  WsMessageAck,
  WsSendInput,
  WsSessionSummary,
} from "@/types/websocket";

/**
 * Opens an independent Rust-managed WebSocket session via Tauri IPC + Channel.
 * Never uses browser `new WebSocket()`.
 */
export function wsConnect(
  input: WsConnectInput,
  onEvent: (event: WsEvent) => void,
): Promise<void> {
  const channel = new Channel<WsEvent>();
  channel.onmessage = onEvent;
  return invokeCommand<void>("ws_connect", {
    input,
    onEvent: channel,
  });
}

export function wsSend(input: WsSendInput): Promise<WsMessageAck> {
  return invokeCommand<WsMessageAck>("ws_send", { input });
}

export function wsDisconnect(
  sessionId: string,
  code?: number,
  reason?: string,
): Promise<boolean> {
  return invokeCommand<boolean>("ws_disconnect", {
    sessionId,
    code: code ?? null,
    reason: reason ?? null,
  });
}

export function wsListSessions(): Promise<WsSessionSummary[]> {
  return invokeCommand<WsSessionSummary[]>("ws_list_sessions");
}
