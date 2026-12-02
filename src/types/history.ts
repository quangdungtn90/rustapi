export interface HistorySummary {
  id: string;
  requestId: string | null;
  method: string;
  url: string;
  statusCode: number | null;
  statusText: string | null;
  durationMs: number;
  ttfbMs: number | null;
  responseSizeBytes: number;
  errorMessage: string | null;
  executedAt: string;
}

export interface HistoryDetail extends HistorySummary {
  requestSnapshotJson: string;
  responseHeadersJson: string;
}

export interface HistoryQuery {
  search?: string | null;
  method?: string | null;
  limit?: number | null;
  offset?: number | null;
}
