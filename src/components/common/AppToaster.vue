<script setup lang="ts">
import { onBeforeUnmount } from "vue";
import { AlertTriangle, CheckCircle2, Info, X, XCircle } from "@lucide/vue";
import { useToasts } from "@/composables/useToast";

const { toasts, dismissToast, pauseToast, resumeToast, clearAllToasts } = useToasts();

onBeforeUnmount(() => {
  clearAllToasts();
});
</script>

<template>
  <Teleport to="body">
    <div class="toast-viewport" role="region" aria-label="Notifications" aria-live="polite">
      <TransitionGroup name="toast-slide">
        <div
          v-for="item in toasts"
          :key="item.id"
          class="toast-card"
          :class="`variant-${item.variant}`"
          @mouseenter="pauseToast(item.id)"
          @mouseleave="resumeToast(item.id)"
        >
          <span class="toast-icon">
            <CheckCircle2 v-if="item.variant === 'success'" :size="15" />
            <AlertTriangle v-else-if="item.variant === 'warning'" :size="15" />
            <XCircle v-else-if="item.variant === 'error'" :size="15" />
            <Info v-else :size="15" />
          </span>

          <div class="toast-body">
            <div class="toast-title">{{ item.title }}</div>
            <div v-if="item.description" class="toast-desc">{{ item.description }}</div>
          </div>

          <button
            type="button"
            class="toast-close"
            aria-label="Dismiss notification"
            @click="dismissToast(item.id)"
          >
            <X :size="13" />
          </button>
        </div>
      </TransitionGroup>
    </div>
  </Teleport>
</template>

<style scoped>
.toast-viewport {
  position: fixed;
  right: 16px;
  bottom: 16px;
  z-index: 3000;
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: 320px;
  max-width: calc(100vw - 32px);
  pointer-events: none;
}

.toast-card {
  pointer-events: auto;
  display: flex;
  align-items: flex-start;
  gap: 9px;
  padding: 10px 12px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: 8px;
  box-shadow:
    0 10px 28px rgba(0, 0, 0, 0.38),
    0 2px 8px rgba(0, 0, 0, 0.22);
  color: var(--text-primary);
}

.toast-icon {
  display: inline-flex;
  align-items: center;
  margin-top: 1px;
  flex-shrink: 0;
}

.variant-success .toast-icon {
  color: var(--status-2xx);
}

.variant-info .toast-icon {
  color: var(--accent-primary);
}

.variant-warning .toast-icon {
  color: var(--warning-text);
}

.variant-error .toast-icon {
  color: var(--danger-text);
}

.variant-error {
  border-color: var(--danger-border);
}

.toast-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.toast-title {
  font-size: 12.5px;
  font-weight: 600;
  line-height: 1.3;
  color: var(--text-primary);
  word-break: break-word;
}

.toast-desc {
  font-size: 11.5px;
  line-height: 1.35;
  color: var(--text-secondary);
  word-break: break-word;
}

.toast-close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: none;
  border-radius: 4px;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  flex-shrink: 0;
}

.toast-close:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.toast-slide-enter-active,
.toast-slide-leave-active {
  transition:
    opacity 0.16s ease,
    transform 0.18s cubic-bezier(0.16, 1, 0.3, 1);
}

.toast-slide-enter-from {
  opacity: 0;
  transform: translateY(10px) scale(0.97);
}

.toast-slide-leave-to {
  opacity: 0;
  transform: translateX(18px) scale(0.97);
}
</style>
