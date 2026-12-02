import { invokeCommand } from "@/services/ipc";
import type { HistoryDetail, HistoryQuery, HistorySummary } from "@/types/history";

export function listHistory(query?: HistoryQuery): Promise<HistorySummary[]> {
  return invokeCommand<HistorySummary[]>("list_history", {
    query: query ?? null,
  });
}

export function getHistoryDetail(id: string): Promise<HistoryDetail> {
  return invokeCommand<HistoryDetail>("get_history_detail", { id });
}

export function deleteHistoryItem(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_history_item", { id });
}

export function clearHistory(): Promise<number> {
  return invokeCommand<number>("clear_history");
}
