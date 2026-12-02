import { defineStore } from "pinia";
import { ref } from "vue";
import { getSettings, updateSettings } from "@/services/settingsService";
import type { AppSettings, SplitOrientation, ThemeMode } from "@/types/settings";

const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  splitOrientation: "vertical",
  sidebarWidth: 260,
  defaultTimeoutMs: 30_000,
  maxRedirects: 10,
  verifyTls: true,
  maxPreviewBytes: 2 * 1024 * 1024,
  maxHistoryItems: 500,
  warnInsecureHttp: true,
  autoSaveRequests: true,
};

export const useSettingsStore = defineStore("settings", () => {
  const settings = ref<AppSettings>({ ...DEFAULT_SETTINGS });
  const loaded = ref(false);
  let sidebarSaveTimer: ReturnType<typeof setTimeout> | null = null;

  function applyThemeToDom(theme: ThemeMode): void {
    document.documentElement.setAttribute("data-theme", theme);
  }

  async function load(): Promise<void> {
    try {
      const remote = await getSettings();
      settings.value = remote;
      applyThemeToDom(remote.theme);
    } catch (err) {
      console.warn("Using default settings (IPC unavailable):", err);
      applyThemeToDom(settings.value.theme);
    } finally {
      loaded.value = true;
    }
  }

  async function save(patch: Partial<AppSettings>): Promise<void> {
    const next: AppSettings = { ...settings.value, ...patch };
    settings.value = next;
    applyThemeToDom(next.theme);
    try {
      const saved = await updateSettings(next);
      settings.value = saved;
    } catch (err) {
      console.warn("Failed to persist app settings:", err);
    }
  }

  async function toggleTheme(): Promise<void> {
    const nextTheme: ThemeMode = settings.value.theme === "dark" ? "light" : "dark";
    await save({ theme: nextTheme });
  }

  async function toggleSplitOrientation(): Promise<void> {
    const nextOrientation: SplitOrientation =
      settings.value.splitOrientation === "vertical" ? "horizontal" : "vertical";
    await save({ splitOrientation: nextOrientation });
  }

  function setSidebarWidth(width: number): void {
    const clamped = Math.max(180, Math.min(600, Math.round(width)));
    settings.value.sidebarWidth = clamped;

    if (sidebarSaveTimer) {
      clearTimeout(sidebarSaveTimer);
    }
    sidebarSaveTimer = setTimeout(() => {
      void updateSettings(settings.value).catch((err) => {
        console.warn("Failed to persist sidebar width:", err);
      });
    }, 300);
  }

  return {
    settings,
    loaded,
    load,
    save,
    toggleTheme,
    toggleSplitOrientation,
    setSidebarWidth,
  };
});
