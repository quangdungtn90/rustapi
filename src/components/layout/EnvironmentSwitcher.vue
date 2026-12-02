<script setup lang="ts">
import { computed } from "vue";
import { Globe } from "@lucide/vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import { useEnvironmentStore } from "@/stores/useEnvironmentStore";

const envStore = useEnvironmentStore();

const emit = defineEmits<{
  manage: [];
}>();

const envOptions = computed<SelectOption[]>(() => [
  { value: "", label: "No Environment" },
  ...envStore.environments.map((env) => ({
    value: env.id,
    label: `${env.name} (${env.variableCount})`,
  })),
]);

function onEnvChange(value: string): void {
  void envStore.setActiveEnvironment(value || null);
}
</script>

<template>
  <div class="env-switcher" title="Active Environment for {{variables}}">
    <span
      class="env-dot"
      :class="{ active: envStore.activeEnvironment !== null }"
    />
    <div class="env-select-wrap">
      <AppSelect
        :model-value="envStore.activeEnvironmentId ?? ''"
        :options="envOptions"
        size="xs"
        align="end"
        :match-trigger-width="false"
        aria-label="Active Environment"
        @update:model-value="onEnvChange"
      />
    </div>
    <button
      type="button"
      class="icon-btn env-manage-btn"
      title="Manage Environments"
      @click="emit('manage')"
    >
      <Globe :size="14" />
    </button>
  </div>
</template>

<style scoped>
.env-switcher {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding-right: 4px;
  margin-right: 2px;
  border-right: 1px solid var(--border-subtle);
}

.env-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-muted);
  flex-shrink: 0;
}

.env-dot.active {
  background: var(--status-2xx);
}

.env-select-wrap {
  width: 146px;
}

.env-manage-btn {
  width: 24px;
  height: 24px;
}
</style>
