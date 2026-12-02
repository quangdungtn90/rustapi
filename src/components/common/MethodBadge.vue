<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{
  method: string;
  compact?: boolean;
}>();

const normalized = computed(() => props.method.toUpperCase());

const colorVar = computed(() => {
  switch (normalized.value) {
    case "GET":
      return "var(--method-get)";
    case "POST":
      return "var(--method-post)";
    case "PUT":
      return "var(--method-put)";
    case "PATCH":
      return "var(--method-patch)";
    case "DELETE":
      return "var(--method-delete)";
    case "HEAD":
      return "var(--method-head)";
    case "OPTIONS":
      return "var(--method-options)";
    default:
      return "var(--text-secondary)";
  }
});

const label = computed(() => {
  if (!props.compact) return normalized.value;
  if (normalized.value === "DELETE") return "DEL";
  if (normalized.value === "OPTIONS") return "OPT";
  if (normalized.value === "PATCH") return "PAT";
  return normalized.value;
});
</script>

<template>
  <span class="method-badge mono" :style="{ color: colorVar }">
    {{ label }}
  </span>
</template>

<style scoped>
.method-badge {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.02em;
  flex-shrink: 0;
}
</style>
