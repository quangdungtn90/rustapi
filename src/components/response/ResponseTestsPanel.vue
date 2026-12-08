<script setup lang="ts">
import { computed } from "vue";
import { CheckCircle2, Lock, Sparkles, XCircle } from "@lucide/vue";
import type { AssertionResult, ExtractedVariableResult } from "@/types/http";

const props = defineProps<{
  assertions: AssertionResult[];
  extracted: ExtractedVariableResult[];
}>();

const passedCount = computed(() => props.assertions.filter((a) => a.passed).length);
</script>

<template>
  <div class="tests-panel">
    <div
      v-if="assertions.length === 0 && extracted.length === 0"
      class="empty-tests"
    >
      No post-response assertions or extractors ran for this request. Configure them under the
      <strong>Post-Response</strong> tab.
    </div>

    <template v-else>
      <!-- Assertions summary -->
      <section v-if="assertions.length > 0" class="results-section">
        <div class="section-header">
          <span class="section-title">Assertions</span>
          <span
            class="summary-pill mono"
            :class="passedCount === assertions.length ? 'pill-pass' : 'pill-fail'"
          >
            {{ passedCount }} / {{ assertions.length }} Passed
          </span>
        </div>

        <div class="result-list">
          <div
            v-for="item in assertions"
            :key="item.assertionId"
            class="result-row"
            :class="item.passed ? 'row-pass' : 'row-fail'"
          >
            <CheckCircle2 v-if="item.passed" :size="14" class="ico-pass" />
            <XCircle v-else :size="14" class="ico-fail" />
            <div class="row-body">
              <div class="row-title mono">
                <span>{{ item.target }}</span>
                <span v-if="item.expression" class="expr">{{ item.expression }}</span>
                <span class="op">{{ item.operator }}</span>
                <span v-if="item.operator !== 'exists'" class="exp">{{ item.expected }}</span>
              </div>
              <div class="row-msg">{{ item.message }}</div>
            </div>
          </div>
        </div>
      </section>

      <!-- Extracted variables -->
      <section v-if="extracted.length > 0" class="results-section">
        <div class="section-header">
          <span class="section-title">
            <Sparkles :size="13" />
            Extracted Variables
          </span>
        </div>

        <div class="result-list">
          <div
            v-for="ext in extracted"
            :key="ext.extractorId"
            class="result-row"
            :class="ext.success ? 'row-pass' : 'row-fail'"
          >
            <CheckCircle2 v-if="ext.success" :size="14" class="ico-pass" />
            <XCircle v-else :size="14" class="ico-fail" />
            <div class="row-body">
              <div class="row-title mono">
                <span class="var-name">{{ ext.variableName }}</span>
                <Lock v-if="ext.isSecret" :size="11" class="lock-ico" title="Saved in OS Secret Vault" />
                <span v-if="ext.success" class="val-preview">= {{ ext.valuePreview }}</span>
                <span v-if="ext.updatedEnvName" class="env-pill">{{ ext.updatedEnvName }}</span>
              </div>
              <div v-if="ext.message" class="row-msg">{{ ext.message }}</div>
            </div>
          </div>
        </div>
      </section>
    </template>
  </div>
</template>

<style scoped>
.tests-panel {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 12px;
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.empty-tests {
  padding: 20px;
  text-align: center;
  color: var(--text-muted);
  font-size: 12.5px;
}

.results-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.section-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.section-title {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-primary);
}

.summary-pill {
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
}

.pill-pass {
  background: var(--success-bg, rgba(34, 197, 94, 0.14));
  color: var(--status-2xx, #22c55e);
}

.pill-fail {
  background: var(--danger-bg);
  color: var(--danger-text);
}

.result-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.result-row {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-surface);
}

.row-fail {
  border-color: var(--danger-border);
}

.ico-pass {
  color: var(--status-2xx, #22c55e);
  margin-top: 2px;
  flex-shrink: 0;
}

.ico-fail {
  color: var(--danger-text);
  margin-top: 2px;
  flex-shrink: 0;
}

.row-body {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.row-title {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 12px;
  color: var(--text-primary);
}

.expr {
  color: var(--accent-primary);
}

.op {
  color: var(--text-muted);
}

.var-name {
  font-weight: 600;
  color: var(--accent-primary);
}

.lock-ico {
  color: var(--warning-text);
}

.val-preview {
  color: var(--text-secondary);
}

.env-pill {
  padding: 1px 6px;
  border-radius: 3px;
  font-size: 10.5px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  color: var(--text-muted);
}

.row-msg {
  font-size: 11.5px;
  color: var(--text-secondary);
}
</style>
