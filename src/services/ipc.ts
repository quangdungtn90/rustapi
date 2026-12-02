import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  isAppError,
  type AppError,
  type AppInfo,
  type RuntimeDiagnostics,
} from "@/types/ipc";

export class IpcError extends Error {
  public readonly code: string;
  public readonly details?: string | null;

  constructor(err: AppError) {
    super(err.message);
    this.name = "IpcError";
    this.code = err.code;
    this.details = err.details;
  }
}

export function isTauriRuntime(): boolean {
  return isTauri();
}

export async function invokeCommand<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (!isTauri()) {
    throw new IpcError({
      code: "TAURI_RUNTIME_UNAVAILABLE",
      message:
        "RustAPI backend is only available inside the native Tauri Desktop window — please use the RustAPI desktop window instead of opening http://localhost:1420 in a browser.",
    });
  }

  try {
    return await invoke<T>(command, args);
  } catch (rawError: unknown) {
    if (isAppError(rawError)) {
      throw new IpcError(rawError);
    }
    if (typeof rawError === "string") {
      throw new IpcError({ code: "IPC_ERROR", message: rawError });
    }
    throw new IpcError({
      code: "UNKNOWN_ERROR",
      message: rawError instanceof Error ? rawError.message : "Unknown IPC failure",
    });
  }
}

export function getAppInfo(): Promise<AppInfo> {
  return invokeCommand<AppInfo>("get_app_info");
}

export function getRuntimeDiagnostics(): Promise<RuntimeDiagnostics> {
  return invokeCommand<RuntimeDiagnostics>("get_runtime_diagnostics");
}
