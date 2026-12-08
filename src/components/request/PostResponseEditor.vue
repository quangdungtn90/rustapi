<script setup lang="ts">
import { computed } from "vue";
import { Lock, Plus, Trash2 } from "@lucide/vue";
import AppCheckbox from "@/components/common/AppCheckbox.vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import { useTabsStore } from "@/stores/useTabsStore";
import type {
  AssertionOperator,
  AssertionTarget,
  ExtractorSource,
} from "@/types/http";

const tabsStore = useTabsStore();
const tab = computed(() => tabsStore.activeTab);

const SOURCE_OPTIONS: SelectOption[] = [
  { value: "jsonPath", label: "JSONPath" },
  { value: "header", label: "Header" },
  { value: "cookie", label: "Cookie" },
];

const TARGET_OPTIONS: SelectOption[] = [
  { value: "status", label: "Status Code" },
  { value: "latencyMs", label: "Latency (ms)" },
  { value: "jsonPath", label: "JSONPath" },
  { value: "header", label: "Header" },
  { value: "body", label: "Body Text" },
];

const OPERATOR_OPTIONS: SelectOption[] = [
  { value: "eq", label: "==" },
  { value: "neq", label: "!=" },
  { value: "contains", label: "contains" },
  { value: "notContains", label: "!contains" },
  { value: "lt", label: "<" },
  { value: "lte", label: "<=" },
  { value: "gt", label: ">" },
  { value: "gte", label: ">=" },
  { value: "exists", label: "exists" },
];

function addExtractor(): void {
  tab.value.postResponse.extractors.push({
    id: crypto.randomUUID(),
    enabled: true,
    source: "jsonPath",
    expression: "$.data.token",
    targetVariable: "",
    isSecret: false,
  });
  tabsStore.markDirty(tab.value.id);
}

function removeExtractor(id: string): void {
  tab.value.postResponse.extractors = tab.value.postResponse.extractors.filter(
    (e) => e.id !== id,
  );
  tabsStore.markDirty(tab.value.id);
}

function addAssertion(): void {
  tab.value.postResponse.assertions.push({
    id: crypto.randomUUID(),
    enabled: true,
    target: "status",
    expression: "",
    operator: "eq",
    expected: "200",
  });
  tabsStore.markDirty(tab.value.id);
}

function removeAssertion(id: string): void {
  tab.value.postResponse.assertions = tab.value.postResponse.assertions.filter(
    (a) => a.id !== id,
  );
  tabsStore.markDirty(tab.value.id);
}

function onSourceChange(id: string, val: string): void {
  const row = tab.value.postResponse.extractors.find((e) => e.id === id);
  if (!row) return;
  row.source = val as ExtractorSource;
  tabsStore.markDirty(tab.value.id);
}

function onTargetChange(id: string, val: string): void {
  const row = tab.value.postResponse.assertions.find((a) => a.id === id);
  if (!row) return;
  row.target = val as AssertionTarget;
  tabsStore.markDirty(tab.value.id);
}

function onOperatorChange(id: string, val: string): void {
  const row = tab.value.postResponse.assertions.find((a) => a.id === id);
  if (!row) return;
  row.operator = val as AssertionOperator;
  tabsStore.markDirty(tab.value.id);
}

function needsExpression(target: AssertionTarget): boolean {
  return target === "jsonPath" || target === "header";
}
</script>

<template>
  <div class="post-response-editor">
    <!-- Extractors Section -->
    <section class="pr-section">
      <div class="pr-section-head">
        <div>
          <h4 class="pr-title">Extract to Active Environment</h4>
          <p class="pr-sub">
            Automatically capture tokens, IDs, or cookies from the response into your active Environment (or OS Secret Vault).
          </p>
        </div>
        <button type="button" class="btn btn-sm" @click="addExtractor">
          <Plus :size="12" />
          <span>Add Extractor</span>
        </button>
      </div>

      <div v-if="tab.postResponse.extractors.length === 0" class="pr-empty">
        No extractors configured. Example: extract <code>$.data.access_token</code> into <code>auth_token</code>.
      </div>

      <div v-else class="pr-list">
        <div
          v-for="ext in tab.postResponse.extractors"
          :key="ext.id"
          class="pr-row"
          :class="{ disabled: !ext.enabled }"
        >
          <AppCheckbox
            :model-value="ext.enabled"
            aria-label="Enable extractor"
            @update:model-value="
              ext.enabled = $event;
              tabsStore.markDirty(tab.id);
            "
          />

          <div class="col-select-sm">
            <AppSelect
              :model-value="ext.source"
              :options="SOURCE_OPTIONS"
              size="sm"
              aria-label="Extractor source"
              @update:model-value="onSourceChange(ext.id, $event)"
            />
          </div>

          <input
            v-model="ext.expression"
            type="text"
            class="pr-input mono"
            :placeholder="
              ext.source === 'jsonPath'
                ? '$.data.access_token'
                : ext.source === 'header'
                  ? 'X-Request-Id'
                  : 'session_id'
            "
            spellcheck="false"
            @input="tabsStore.markDirty(tab.id)"
          />

          <span class="arrow-sep">→</span>

          <input
            v-model="ext.targetVariable"
            type="text"
            class="pr-input mono target-var"
            placeholder="env_variable_name"
            spellcheck="false"
            @input="tabsStore.markDirty(tab.id)"
          />

          <label class="secret-toggle" title="Store extracted value in OS Secret Vault">
            <AppCheckbox
              :model-value="ext.isSecret"
              aria-label="Store as Secret"
              @update:model-value="
                ext.isSecret = $event;
                tabsStore.markDirty(tab.id);
              "
            />
            <Lock :size="11" />
          </label>

          <button
            type="button"
            class="icon-btn-del"
            title="Remove extractor"
            @click="removeExtractor(ext.id)"
          >
            <Trash2 :size="13" />
          </button>
        </div>
      </div>
    </section>

    <!-- Assertions Section -->
    <section class="pr-section">
      <div class="pr-section-head">
        <div>
          <h4 class="pr-title">Assertions (Declarative Tests)</h4>
          <p class="pr-sub">
            Verify status code, latency, headers, or JSON fields immediately after each request — zero JS runtime overhead.
          </p>
        </div>
        <button type="button" class="btn btn-sm" @click="addAssertion">
          <Plus :size="12" />
          <span>Add Assertion</span>
        </button>
      </div>

      <div v-if="tab.postResponse.assertions.length === 0" class="pr-empty">
        No assertions configured. Example: <code>Status Code == 200</code> or <code>Latency (ms) &lt; 500</code>.
      </div>

      <div v-else class="pr-list">
        <div
          v-for="asrt in tab.postResponse.assertions"
          :key="asrt.id"
          class="pr-row"
          :class="{ disabled: !asrt.enabled }"
        >
          <AppCheckbox
            :model-value="asrt.enabled"
            aria-label="Enable assertion"
            @update:model-value="
              asrt.enabled = $event;
              tabsStore.markDirty(tab.id);
            "
          />

          <div class="col-select-md">
            <AppSelect
              :model-value="asrt.target"
              :options="TARGET_OPTIONS"
              size="sm"
              aria-label="Assertion target"
              @update:model-value="onTargetChange(asrt.id, $event)"
            />
          </div>

          <input
            v-if="needsExpression(asrt.target)"
            v-model="asrt.expression"
            type="text"
            class="pr-input mono"
            :placeholder="asrt.target === 'jsonPath' ? '$.ok' : 'Content-Type'"
            spellcheck="false"
            @input="tabsStore.markDirty(tab.id)"
          />

          <div class="col-select-op">
            <AppSelect
              :model-value="asrt.operator"
              :options="OPERATOR_OPTIONS"
              size="sm"
              mono
              aria-label="Assertion operator"
              @update:model-value="onOperatorChange(asrt.id, $event)"
            />
          </div>

          <input
            v-if="asrt.operator !== 'exists'"
            v-model="asrt.expected"
            type="text"
            class="pr-input mono"
            placeholder="Expected value"
            spellcheck="false"
            @input="tabsStore.markDirty(tab.id)"
          />

          <button
            type="button"
            class="icon-btn-del"
            title="Remove assertion"
            @click="removeAssertion(asrt.id)"
          >
            <Trash2 :size="13" />
          </button>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.post-response-editor {
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 12px;
  height: 100%;
  overflow: auto;
}

.pr-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.pr-section-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.pr-title {
  margin: 0;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.pr-sub {
  margin: 2px 0 0;
  font-size: 11.5px;
  color: var(--text-muted);
}

.pr-empty {
  padding: 10px 12px;
  border: 1px dashed var(--border-default);
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-muted);
  background: var(--bg-surface);
}

.pr-empty code {
  padding: 1px 4px;
  border-radius: 3px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
}

.pr-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.pr-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 8px;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
}

.pr-row.disabled {
  opacity: 0.55;
}

.col-select-sm {
  width: 106px;
  flex-shrink: 0;
}

.col-select-md {
  width: 126px;
  flex-shrink: 0;
}

.col-select-op {
  width: 96px;
  flex-shrink: 0;
}

.pr-input {
  flex: 1;
  min-width: 90px;
  height: 28px;
  padding: 0 8px;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  background: var(--bg-input);
  color: var(--text-primary);
  font-size: 12px;
  outline: none;
}

.pr-input:focus {
  border-color: var(--border-focus);
}

.target-var {
  max-width: 180px;
}

.arrow-sep {
  color: var(--text-muted);
  font-size: 12px;
  flex-shrink: 0;
}

.secret-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--text-secondary);
  cursor: pointer;
  flex-shrink: 0;
}

.icon-btn-del {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  flex-shrink: 0;
}

.icon-btn-del:hover {
  background: var(--danger-bg);
  color: var(--danger-text);
}

.btn-sm {
  height: 26px;
  padding: 0 9px;
  font-size: 11.5px;
  flex-shrink: 0;
}
</style>
