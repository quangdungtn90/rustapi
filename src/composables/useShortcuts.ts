import { onBeforeUnmount, onMounted } from "vue";

export interface ShortcutHandlers {
  onSend?: () => void;
  onSave?: () => void;
  onNewTab?: () => void;
  onCloseTab?: () => void;
  onFocusUrl?: () => void;
  onCommandPalette?: () => void;
}

export function useShortcuts(handlers: ShortcutHandlers): void {
  function handleKeyDown(event: KeyboardEvent): void {
    const mod = event.ctrlKey || event.metaKey;
    if (!mod) {
      return;
    }

    const key = event.key.toLowerCase();

    if (key === "enter" && handlers.onSend) {
      event.preventDefault();
      handlers.onSend();
      return;
    }

    if (key === "s" && !event.shiftKey && handlers.onSave) {
      event.preventDefault();
      handlers.onSave();
      return;
    }

    if (key === "t" && !event.shiftKey && handlers.onNewTab) {
      event.preventDefault();
      handlers.onNewTab();
      return;
    }

    if (key === "w" && !event.shiftKey && handlers.onCloseTab) {
      event.preventDefault();
      handlers.onCloseTab();
      return;
    }

    if (key === "l" && !event.shiftKey && handlers.onFocusUrl) {
      event.preventDefault();
      handlers.onFocusUrl();
      return;
    }

    if (key === "k" && !event.shiftKey && handlers.onCommandPalette) {
      event.preventDefault();
      handlers.onCommandPalette();
    }
  }

  onMounted(() => {
    window.addEventListener("keydown", handleKeyDown);
  });

  onBeforeUnmount(() => {
    window.removeEventListener("keydown", handleKeyDown);
  });
}
