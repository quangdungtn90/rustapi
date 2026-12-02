<script setup lang="ts">
import { onBeforeUnmount, ref } from "vue";
import type { SplitOrientation } from "@/types/settings";

const props = withDefaults(
  defineProps<{
    orientation?: SplitOrientation;
    initialRatio?: number;
    minRatio?: number;
    maxRatio?: number;
  }>(),
  {
    orientation: "vertical",
    initialRatio: 0.48,
    minRatio: 0.2,
    maxRatio: 0.8,
  },
);

const containerRef = ref<HTMLDivElement | null>(null);
const ratio = ref(props.initialRatio);
const dragging = ref(false);
let rafId: number | null = null;

function onPointerMove(event: PointerEvent): void {
  if (!dragging.value || !containerRef.value) return;
  const rect = containerRef.value.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return;

  const rawRatio =
    props.orientation === "vertical"
      ? (event.clientY - rect.top) / rect.height
      : (event.clientX - rect.left) / rect.width;

  const clamped = Math.max(props.minRatio, Math.min(props.maxRatio, rawRatio));

  if (rafId !== null) {
    cancelAnimationFrame(rafId);
  }
  rafId = requestAnimationFrame(() => {
    ratio.value = clamped;
    rafId = null;
  });
}

function stopDrag(): void {
  if (!dragging.value) return;
  dragging.value = false;
  window.removeEventListener("pointermove", onPointerMove);
  window.removeEventListener("pointerup", stopDrag);
  document.body.style.userSelect = "";
  document.body.style.cursor = "";
}

function startDrag(event: PointerEvent): void {
  event.preventDefault();
  dragging.value = true;
  document.body.style.userSelect = "none";
  document.body.style.cursor = props.orientation === "vertical" ? "row-resize" : "col-resize";
  window.addEventListener("pointermove", onPointerMove);
  window.addEventListener("pointerup", stopDrag);
}

function resetRatio(): void {
  ratio.value = 0.5;
}

onBeforeUnmount(() => {
  stopDrag();
  if (rafId !== null) cancelAnimationFrame(rafId);
});
</script>

<template>
  <div
    ref="containerRef"
    class="split-pane"
    :class="orientation === 'vertical' ? 'is-vertical' : 'is-horizontal'"
  >
    <div class="pane pane-first" :style="{ flexBasis: `${(ratio * 100).toFixed(2)}%` }">
      <slot name="first" />
    </div>

    <div
      class="divider"
      :class="{ dragging }"
      title="Drag to resize (double-click to reset)"
      @pointerdown="startDrag"
      @dblclick="resetRatio"
    />

    <div class="pane pane-second">
      <slot name="second" />
    </div>
  </div>
</template>

<style scoped>
.split-pane {
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}

.split-pane.is-vertical {
  flex-direction: column;
}

.split-pane.is-horizontal {
  flex-direction: row;
}

.pane {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}

.pane-first {
  flex-grow: 0;
  flex-shrink: 0;
}

.pane-second {
  flex: 1;
}

.divider {
  flex-shrink: 0;
  background: var(--border-subtle);
  position: relative;
}

.is-vertical > .divider {
  height: 4px;
  cursor: row-resize;
}

.is-horizontal > .divider {
  width: 4px;
  cursor: col-resize;
}

.divider:hover,
.divider.dragging {
  background: var(--accent-primary);
}
</style>
