export type ThemeMode = "dark" | "light";
export type SplitOrientation = "vertical" | "horizontal";

export interface AppSettings {
  theme: ThemeMode;
  splitOrientation: SplitOrientation;
  sidebarWidth: number;
  defaultTimeoutMs: number;
  maxRedirects: number;
  verifyTls: boolean;
  maxPreviewBytes: number;
  maxHistoryItems: number;
  warnInsecureHttp: boolean;
  autoSaveRequests: boolean;
}
