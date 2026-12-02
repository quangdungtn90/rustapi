<script setup lang="ts">
import {
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
} from "reka-ui";

withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    description?: string;
    width?: string;
    maxHeight?: string;
    hideTitle?: boolean;
  }>(),
  {
    description: undefined,
    width: "440px",
    maxHeight: "88vh",
    hideTitle: true,
  },
);

const emit = defineEmits<{
  "update:open": [value: boolean];
  close: [];
}>();

function onOpenChange(next: boolean): void {
  emit("update:open", next);
  if (!next) {
    emit("close");
  }
}
</script>

<template>
  <DialogRoot :open="open" @update:open="onOpenChange">
    <DialogPortal>
      <DialogOverlay class="app-dialog-overlay" />
      <DialogContent
        class="app-dialog-content"
        :style="{ width, maxHeight }"
        :aria-describedby="description ? undefined : undefined"
      >
        <DialogTitle v-if="hideTitle" class="sr-only">{{ title }}</DialogTitle>
        <DialogDescription v-if="description" class="sr-only">
          {{ description }}
        </DialogDescription>
        <slot />
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>

<style>
.app-dialog-overlay {
  position: fixed;
  inset: 0;
  z-index: 1400;
  background: rgba(0, 0, 0, 0.56);
  backdrop-filter: blur(2px);
  animation: appDialogOverlayIn 0.13s ease-out;
}

.app-dialog-content {
  position: fixed;
  top: 50%;
  left: 50%;
  z-index: 1450;
  transform: translate(-50%, -50%);
  max-width: calc(100vw - 28px);
  display: flex;
  flex-direction: column;
  background: var(--bg-surface);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  box-shadow:
    0 20px 56px rgba(0, 0, 0, 0.52),
    0 4px 16px rgba(0, 0, 0, 0.25);
  overflow: hidden;
  outline: none;
  animation: appDialogContentIn 0.14s cubic-bezier(0.16, 1, 0.3, 1);
}

.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

@keyframes appDialogOverlayIn {
  from {
    opacity: 0;
  }
  to {
    opacity: 1;
  }
}

@keyframes appDialogContentIn {
  from {
    opacity: 0;
    transform: translate(-50%, -48%) scale(0.975);
  }
  to {
    opacity: 1;
    transform: translate(-50%, -50%) scale(1);
  }
}
</style>
