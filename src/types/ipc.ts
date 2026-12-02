export interface AppError {
  code: string;
  message: string;
  details?: string | null;
}

export interface AppInfo {
  name: string;
  version: string;
  platform: string;
  arch: string;
}

export interface StartupMetrics {
  dbInitMs: number;
  httpInitMs: number;
  secretStoreInitMs: number;
  totalBackendInitMs: number;
}

export interface ProcessMemoryMetrics {
  workingSetBytes: number;
  privateBytes: number;
  peakWorkingSetBytes: number;
}

export interface RuntimeDiagnostics {
  startup: StartupMetrics;
  memory: ProcessMemoryMetrics;
  activeWsSessions: number;
  cachedHttpClients: number;
  activeHttpRequests: number;
}

export function isAppError(err: unknown): err is AppError {
  return (
    typeof err === "object" &&
    err !== null &&
    "code" in err &&
    "message" in err &&
    typeof (err as AppError).code === "string" &&
    typeof (err as AppError).message === "string"
  );
}
