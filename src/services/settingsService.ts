import { invokeCommand } from "@/services/ipc";
import type { AppSettings } from "@/types/settings";

export function getSettings(): Promise<AppSettings> {
  return invokeCommand<AppSettings>("get_settings");
}

export function updateSettings(settings: AppSettings): Promise<AppSettings> {
  return invokeCommand<AppSettings>("update_settings", { settings });
}
