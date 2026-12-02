<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{
  statusCode: number | null;
  statusText?: string | null;
}>();

const toneClass = computed(() => {
  const code = props.statusCode;
  if (code === null) return "status-err";
  if (code >= 200 && code < 300) return "status-2xx";
  if (code >= 300 && code < 400) return "status-3xx";
  if (code >= 400 && code < 500) return "status-4xx";
  return "status-5xx";
});
</script>

<template>
  <span class="status-badge mono" :class="toneClass">
    <template v-if="statusCode !== null">
      {{ statusCode }}<template v-if="statusText"> {{ statusText }}</template>
    </template>
    <template v-else>ERR</template>
  </span>
</template>

<style scoped>
.status-badge {
  display: inline-flex;
  align-items: center;
  padding: 2px 7px;
  border-radius: var(--radius-sm);
  font-size: 11px;
  font-weight: 700;
  line-height: 1.3;
  white-space: nowrap;
}

.status-2xx {
  color: var(--status-2xx);
  background: rgba(63, 185, 80, 0.14);
}

.status-3xx {
  color: var(--status-3xx);
  background: rgba(88, 166, 255, 0.14);
}

.status-4xx {
  color: var(--status-4xx);
  background: rgba(210, 153, 34, 0.14);
}

.status-5xx,
.status-err {
  color: var(--status-5xx);
  background: rgba(248, 81, 73, 0.14);
}
</style>
