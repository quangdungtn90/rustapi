export const isMacOs: boolean =
  typeof navigator !== "undefined" && /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent);

export const osVaultName: string = isMacOs ? "macOS Keychain" : "Windows Credential Manager";

export function formatShortcut(key: string): string {
  if (isMacOs) {
    const normalized = key.toLowerCase() === "enter" ? "↵" : key.toUpperCase();
    return `⌘${normalized}`;
  }
  return `Ctrl+${key}`;
}
