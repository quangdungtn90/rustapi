<script setup lang="ts">
import { computed, ref, watch } from "vue";
import AppCheckbox from "@/components/common/AppCheckbox.vue";
import AppDialog from "@/components/common/AppDialog.vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import { tryPrettyJson } from "@/composables/useFormatters";
import { computeLineDiff } from "@/composables/useTextDiff";
import { useTabsStore } from "@/stores/useTabsStore";

const props = defineProps<{
  open: boolean;
  currentText: string;
}>();

const emit = defineEmits<{
  close: [];
}>();

const tabsStore = useTabsStore();
const selectedSource = ref<string>("pinned");
const onlyChanges = ref(false);

const sourceOptions = computed<SelectOption[]>(() => {
  const opts: SelectOption[] = [];
  if (tabsStore.pinnedBaseline) {
    opts.push({
      value: "pinned",
      label: `Pinned: ${tabsStore.pinnedBaseline.label}`,
    });
  }
  for (const t of tabsStore.tabs) {
    if (t.id === tabsStore.activeTabId || !t.response || t.response.isBinary) continue;
    opts.push({
      value: `tab:${t.id}`,
      label: `Tab: ${tabsStore.getTabDisplayTitle(t)} (${t.response.statusCode})`,
    });
  }
  return opts;
});

watch(
  () => [props.open, sourceOptions.value.length] as const,
  ([isOpen]) => {
    if (!isOpen) return;
    if (!sourceOptions.value.some((o) => o.value === selectedSource.value)) {
      selectedSource.value = sourceOptions.value[0]?.value ?? "";
    }
  },
  { immediate: true },
);

const baselineText = computed<string | null>(() => {
  if (!selectedSource.value) return null;
  if (selectedSource.value === "pinned") {
    return tabsStore.pinnedBaseline?.body ?? null;
  }
  if (selectedSource.value.startsWith("tab:")) {
    const id = selectedSource.value.slice(4);
    const t = tabsStore.tabs.find((x) => x.id === id);
    if (!t?.response) return null;
    if (t.response.bodyKind === "json" && !t.response.isTruncated) {
      const pretty = tryPrettyJson(t.response.body);
      return pretty.valid ? pretty.formatted : t.response.body;
    }
    return t.response.body;
  }
  return null;
});

const diffResult = computed(() => {
  if (baselineText.value === null) return null;
  return computeLineDiff(baselineText.value, props.currentText);
});

const visibleLines = computed(() => {
  if (!diffResult.value) return [];
  if (!onlyChanges.value) return diffResult.value.lines;
  return diffResult.value.lines.filter((l) => l.kind !== "same");
});
</script>

<template>
  <AppDialog
    :open="open"
    title="Response Diff"
    description="Compare the active response against a Pinned Baseline or another open Tab's response."
    max-width="820px"
    @close="emit('close')"
  >
    <div class="diff-body">
      <div v-if="sourceOptions.length === 0" class="diff-empty">
        No baseline available yet. Click the <strong>Pin</strong> button on any response (or open a second tab with a response) to compare.
      </div>

      <template v-else>
        <div class="diff-toolbar">
          <div class="source-select">
            <AppSelect
              :model-value="selectedSource"
              :options="sourceOptions"
              aria-label="Baseline source"
              @update:model-value="selectedSource = $event"
            />
          </div>

          <label class="only-changes-check">
            <AppCheckbox v-model="onlyChanges" aria-label="Show only changed lines" />
            <span>Only changes</span>
          </label>

          <div v-if="diffResult" class="diff-stats mono">
            <span class="stat-add">+{{ diffResult.addedCount }}</span>
            <span class="stat-rem">-{{ diffResult.removedCount }}</span>
            <span v-if="diffResult.addedCount === 0 && diffResult.removedCount === 0" class="stat-same">
              Identical
            </span>
          </div>
        </div>

        <div class="diff-scroll mono">
          <div
            v-if="visibleLines.length === 0"
            class="diff-identical"
          >
            No differences found — responses are identical.
          </div>
          <div
            v-for="(line, idx) in visibleLines"
            :key="idx"
            class="diff-line"
            :class="`dl-${line.kind}`"
          >
            <span class="ln">{{ line.leftLine ?? "" }}</span>
            <span class="ln">{{ line.rightLine ?? "" }}</span>
            <span class="sig">
              {{ line.kind === "add" ? "+" : line.kind === "remove" ? "-" : " " }}
            </span>
            <span class="txt">{{ line.text }}</span>
          </div>
        </div>
      </template>
    </div>
  </AppDialog>
</template>

<style scoped>
.diff-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.diff-empty,
.diff-identical {
  padding: 24px;
  text-align: center;
  color: var(--text-muted);
  font-size: 12.5px;
}

.diff-toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.source-select {
  min-width: 260px;
  flex: 1;
}

.only-changes-check {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
}

.diff-stats {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  font-weight: 600;
}

.stat-add {
  color: var(--status-2xx, #22c55e);
}

.stat-rem {
  color: var(--danger-text);
}

.stat-same {
  color: var(--text-muted);
  font-weight: 500;
}

.diff-scroll {
  max-height: 420px;
  overflow: auto;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  background: var(--bg-input);
  font-size: 11.5px;
  line-height: 1.45;
}

.diff-line {
  display: grid;
  grid-template-columns: 42px 42px 18px 1fr;
  padding: 0 8px;
  white-space: pre-wrap;
  word-break: break-word;
}

.dl-add {
  background: rgba(34, 197, 94, 0.14);
}

.dl-remove {
  background: rgba(239, 68, 68, 0.14);
}

.ln {
  color: var(--text-muted);
  user-select: none;
  text-align: right;
  padding-right: 8px;
}

.sig {
  user-select: none;
  font-weight: 700;
}

.dl-add .sig {
  color: var(--status-2xx, #22c55e);
}

.dl-remove .sig {
  color: var(--danger-text);
}
</style>
