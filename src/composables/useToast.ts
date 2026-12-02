import { ref } from "vue";

export type ToastVariant = "success" | "info" | "warning" | "error";

export interface ToastItem {
  id: number;
  variant: ToastVariant;
  title: string;
  description?: string;
  durationMs: number;
}

const MAX_TOASTS = 4;
let nextToastId = 1;
const toasts = ref<ToastItem[]>([]);
const timers = new Map<number, ReturnType<typeof setTimeout>>();

function dismissToast(id: number): void {
  const timer = timers.get(id);
  if (timer) {
    clearTimeout(timer);
    timers.delete(id);
  }
  const idx = toasts.value.findIndex((t) => t.id === id);
  if (idx >= 0) {
    toasts.value.splice(idx, 1);
  }
}

function scheduleDismiss(item: ToastItem): void {
  if (item.durationMs <= 0) return;
  const existing = timers.get(item.id);
  if (existing) clearTimeout(existing);
  const handle = setTimeout(() => {
    dismissToast(item.id);
  }, item.durationMs);
  timers.set(item.id, handle);
}

function pauseToast(id: number): void {
  const existing = timers.get(id);
  if (existing) {
    clearTimeout(existing);
    timers.delete(id);
  }
}

function resumeToast(id: number): void {
  const item = toasts.value.find((t) => t.id === id);
  if (item && item.durationMs > 0) {
    scheduleDismiss({ ...item, durationMs: Math.min(item.durationMs, 1800) });
  }
}

function pushToast(
  variant: ToastVariant,
  title: string,
  description?: string,
  durationMs = 2800,
): number {
  const id = nextToastId++;
  const item: ToastItem = { id, variant, title, description, durationMs };
  toasts.value.push(item);

  while (toasts.value.length > MAX_TOASTS) {
    const oldest = toasts.value[0];
    if (oldest) dismissToast(oldest.id);
  }

  scheduleDismiss(item);
  return id;
}

function clearAllToasts(): void {
  for (const timer of timers.values()) {
    clearTimeout(timer);
  }
  timers.clear();
  toasts.value = [];
}

export const toast = {
  success: (title: string, description?: string, durationMs = 2400) =>
    pushToast("success", title, description, durationMs),
  info: (title: string, description?: string, durationMs = 2600) =>
    pushToast("info", title, description, durationMs),
  warning: (title: string, description?: string, durationMs = 3400) =>
    pushToast("warning", title, description, durationMs),
  error: (title: string, description?: string, durationMs = 4500) =>
    pushToast("error", title, description, durationMs),
  dismiss: dismissToast,
  clearAll: clearAllToasts,
};

export function useToasts() {
  return {
    toasts,
    dismissToast,
    pauseToast,
    resumeToast,
    clearAllToasts,
  };
}
