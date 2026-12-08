import { invokeCommand } from "@/services/ipc";
import type { AppSettings } from "@/types/settings";

export function getSettings(): Promise<AppSettings> {
  return invokeCommand<AppSettings>("get_settings");
}

export function updateSettings(settings: AppSettings): Promise<AppSettings> {
  return invokeCommand<AppSettings>("update_settings", { settings });
}

export function getWorkspaceSession(): Promise<string | null> {
  return invokeCommand<string | null>("get_workspace_session");
}

export function saveWorkspaceSession(sessionJson: string): Promise<void> {
  return invokeCommand<void>("save_workspace_session", { sessionJson });
}
