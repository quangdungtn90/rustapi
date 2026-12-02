import { computed, onBeforeUnmount, ref, watch, type Ref } from "vue";

export interface VirtualListOptions {
  itemHeight: number;
  overscan?: number;
}

/**
 * Lightweight zero-dependency fixed-row virtual scroller using ResizeObserver
 * and passive scroll tracking to keep DOM node count constant regardless of list size.
 */
export function useVirtualList<T>(
  items: Ref<readonly T[]>,
  containerRef: Ref<HTMLElement | null>,
  options: VirtualListOptions,
) {
  const itemHeight = options.itemHeight;
  const overscan = options.overscan ?? 8;

  const scrollTop = ref(0);
  const viewportHeight = ref(360);

  let resizeObserver: ResizeObserver | null = null;
  let boundEl: HTMLElement | null = null;

  function onScroll(): void {
    if (boundEl) {
      scrollTop.value = boundEl.scrollTop;
    }
  }

  function detach(): void {
    if (boundEl) {
      boundEl.removeEventListener("scroll", onScroll);
      boundEl = null;
    }
    if (resizeObserver) {
      resizeObserver.disconnect();
      resizeObserver = null;
    }
  }

  watch(
    containerRef,
    (el) => {
      detach();
      if (!el) return;
      boundEl = el;
      scrollTop.value = el.scrollTop;
      viewportHeight.value = el.clientHeight || 360;
      el.addEventListener("scroll", onScroll, { passive: true });

      if (typeof ResizeObserver !== "undefined") {
        resizeObserver = new ResizeObserver((entries) => {
          const h = entries[0]?.contentRect.height;
          if (h && h > 0) {
            viewportHeight.value = h;
          }
        });
        resizeObserver.observe(el);
      }
    },
    { immediate: true },
  );

  onBeforeUnmount(detach);

  const totalHeight = computed(() => items.value.length * itemHeight);

  const visibleRange = computed(() => {
    const count = items.value.length;
    if (count === 0) {
      return { start: 0, end: 0 };
    }
    const rawStart = Math.floor(scrollTop.value / itemHeight) - overscan;
    const start = Math.max(0, rawStart);
    const visibleCount = Math.ceil(viewportHeight.value / itemHeight) + overscan * 2;
    const end = Math.min(count, start + visibleCount);
    return { start, end };
  });

  const visibleItems = computed(() => {
    const { start, end } = visibleRange.value;
    return items.value.slice(start, end);
  });

  const offsetTop = computed(() => visibleRange.value.start * itemHeight);

  function scrollToBottom(): void {
    const el = containerRef.value;
    if (!el) return;
    el.scrollTop = totalHeight.value;
    scrollTop.value = el.scrollTop;
  }

  return {
    visibleItems,
    totalHeight,
    offsetTop,
    scrollToBottom,
  };
}
