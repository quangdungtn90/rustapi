<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { save as saveFileDialog } from "@tauri-apps/plugin-dialog";
import {
  CheckCircle2,
  Download,
  Play,
  Square,
  XCircle,
} from "@lucide/vue";
import AppDialog from "@/components/common/AppDialog.vue";
import AppNumberInput from "@/components/common/AppNumberInput.vue";
import AppSwitch from "@/components/common/AppSwitch.vue";
import { formatDuration } from "@/composables/useFormatters";
import { toast } from "@/composables/useToast";
import {
  cancelCollectionRun,
  runCollectionBatch,
  type RunnerStepResult,
  type RunnerSummary,
} from "@/services/collectionService";
import { saveResponseBody } from "@/services/httpService";
import { useEnvironmentStore } from "@/stores/useEnvironmentStore";
import { useHistoryStore } from "@/stores/useHistoryStore";

export interface RunnerTarget {
  collectionId: string;
  folderId: string | null;
  name: string;
}

const props = defineProps<{
  target: RunnerTarget | null;
}>();

const emit = defineEmits<{
  close: [];
}>();

const envStore = useEnvironmentStore();
const historyStore = useHistoryStore();

const iterations = ref<number>(1);
const delayMs = ref<number>(0);
const stopOnFailure = ref(false);

const running = ref(false);
const activeRunId = ref<string | null>(null);
const totalSteps = ref(0);
const steps = ref<RunnerStepResult[]>([]);
const summary = ref<RunnerSummary | null>(null);
const errorText = ref<string | null>(null);

watch(
  () => props.target,
  () => {
    steps.value = [];
    summary.value = null;
    errorText.value = null;
    totalSteps.value = 0;
  },
);

const progressPercent = computed(() => {
  if (totalSteps.value <= 0) return 0;
  return Math.min(100, Math.round((steps.value.length / totalSteps.value) * 100));
});

async function startRun(): Promise<void> {
  if (!props.target || running.value) return;
  const runId = crypto.randomUUID();
  activeRunId.value = runId;
  running.value = true;
  steps.value = [];
  summary.value = null;
  errorText.value = null;
  totalSteps.value = 0;

  try {
    const out = await runCollectionBatch(
      {
        runId,
        collectionId: props.target.collectionId,
        folderId: props.target.folderId,
        iterations: Math.max(1, Math.round(iterations.value || 1)),
        delayMs: Math.max(0, Math.round(delayMs.value || 0)),
        stopOnFailure: stopOnFailure.value,
      },
      (event) => {
        if (activeRunId.value !== runId) return;
        switch (event.type) {
          case "started":
            totalSteps.value = event.totalSteps;
            break;
          case "stepCompleted":
            steps.value.push(event.step);
            break;
        }
      },
    );
    summary.value = out;
    void envStore.load();
    void historyStore.load();
    if (out.cancelled) {
      toast.info("Collection run cancelled", `${out.steps.length}/${out.totalSteps} completed`);
    } else if (out.failedSteps === 0) {
      toast.success(
        `Run passed (${out.passedSteps}/${out.totalSteps})`,
        formatDuration(out.totalMs),
      );
    } else {
      toast.error(
        `Run finished with ${out.failedSteps} failure(s)`,
        `${out.passedSteps} passed · ${formatDuration(out.totalMs)}`,
      );
    }
  } catch (err) {
    errorText.value = err instanceof Error ? err.message : String(err);
    toast.error("Collection run failed", errorText.value);
  } finally {
    running.value = false;
    activeRunId.value = null;
  }
}

async function stopRun(): Promise<void> {
  if (!activeRunId.value) return;
  try {
    await cancelCollectionRun(activeRunId.value);
  } catch (err) {
    console.warn("Cancel run failed:", err);
  }
}

async function exportReport(): Promise<void> {
  if (!summary.value || !props.target) return;
  const safeName = props.target.name.replace(/[^a-zA-Z0-9._-]/g, "_");
  const chosen = await saveFileDialog({
    defaultPath: `${safeName}_run_report.json`,
    filters: [{ name: "JSON Report", extensions: ["json"] }],
  });
  if (!chosen) return;
  try {
    await saveResponseBody(chosen, JSON.stringify(summary.value, null, 2));
    toast.success("Report exported", chosen);
  } catch (err) {
    toast.error("Export failed", err instanceof Error ? err.message : String(err));
  }
}
</script>

<template>
  <AppDialog
    :open="Boolean(target)"
    :title="target ? `Collection Runner — ${target.name}` : 'Collection Runner'"
    description="Executes saved requests sequentially, automatically chaining Cookies, Inherited Auth, and Post-Response Extractors/Assertions."
    max-width="720px"
    @close="!running && emit('close')"
  >
    <div v-if="target" class="runner-body">
      <!-- Controls -->
      <div class="runner-config">
        <div class="cfg-field">
          <label class="cfg-label">Iterations</label>
          <AppNumberInput
            :model-value="iterations"
            :min="1"
            :max="100"
            :step="1"
            :disabled="running"
            aria-label="Iterations"
            @update:model-value="iterations = $event ?? 1"
          />
        </div>

        <div class="cfg-field">
          <label class="cfg-label">Delay (ms)</label>
          <AppNumberInput
            :model-value="delayMs"
            :min="0"
            :max="60000"
            :step="100"
            suffix="ms"
            :disabled="running"
            aria-label="Delay between requests"
            @update:model-value="delayMs = $event ?? 0"
          />
        </div>

        <div class="cfg-toggle">
          <AppSwitch
            :model-value="stopOnFailure"
            :disabled="running"
            aria-label="Stop on first failure"
            @update:model-value="stopOnFailure = $event"
          />
          <span>Stop on failure</span>
        </div>

        <div class="cfg-actions">
          <button
            v-if="!running"
            type="button"
            class="btn btn-primary"
            @click="startRun"
          >
            <Play :size="13" />
            <span>Run</span>
          </button>
          <button
            v-else
            type="button"
            class="btn btn-danger"
            @click="stopRun"
          >
            <Square :size="12" />
            <span>Stop</span>
          </button>
        </div>
      </div>

      <!-- Progress Bar -->
      <div v-if="running || summary" class="runner-progress-wrap">
        <div class="progress-meta mono">
          <span>{{ steps.length }} / {{ totalSteps }} requests</span>
          <span v-if="summary">
            Pass {{ summary.passedSteps }} · Fail {{ summary.failedSteps }} ·
            {{ formatDuration(summary.totalMs) }}
          </span>
          <span v-else>{{ progressPercent }}%</span>
        </div>
        <div class="progress-track">
          <div class="progress-fill" :style="{ width: `${progressPercent}%` }" />
        </div>
      </div>

      <div v-if="errorText" class="runner-error mono">{{ errorText }}</div>

      <!-- Results List -->
      <div class="runner-steps">
        <div v-if="steps.length === 0 && !running" class="empty-steps">
          Configure iterations or delay above and click <strong>Run</strong> to execute all requests in order.
        </div>

        <div
          v-for="s in steps"
          :key="`${s.iteration}-${s.index}`"
          class="step-row"
          :class="s.passed ? 'step-pass' : 'step-fail'"
        >
          <CheckCircle2 v-if="s.passed" :size="14" class="ico-pass" />
          <XCircle v-else :size="14" class="ico-fail" />

          <div class="step-main">
            <div class="step-top">
              <span class="step-idx mono">#{{ s.index }}</span>
              <span class="step-method mono">{{ s.method }}</span>
              <span class="step-name">{{ s.requestName }}</span>
              <span v-if="s.statusCode" class="step-status mono">{{ s.statusCode }}</span>
              <span class="step-dur mono">{{ formatDuration(s.durationMs) }}</span>
            </div>
            <div class="step-sub mono">
              <span class="truncate">{{ s.url }}</span>
              <span v-if="s.assertionsTotal > 0" class="step-badge">
                Tests {{ s.assertionsPassed }}/{{ s.assertionsTotal }}
              </span>
              <span v-if="s.extractedCount > 0" class="step-badge">
                Extracted {{ s.extractedCount }}
              </span>
            </div>
            <div v-if="s.error" class="step-err mono">{{ s.error }}</div>
          </div>
        </div>
      </div>
    </div>

    <template #footer>
      <button
        v-if="summary"
        type="button"
        class="btn"
        @click="exportReport"
      >
        <Download :size="13" />
        <span>Export Report (JSON)</span>
      </button>
      <button
        type="button"
        class="btn"
        :disabled="running"
        @click="emit('close')"
      >
        Close
      </button>
    </template>
  </AppDialog>
</template>

<style scoped>
.runner-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.runner-config {
  display: flex;
  align-items: flex-end;
  gap: 10px;
  flex-wrap: wrap;
  padding: 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-surface);
}

.cfg-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  width: 120px;
}

.cfg-label {
  font-size: 11px;
  font-weight: 600;
  color: var(--text-secondary);
}

.cfg-toggle {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  font-size: 12px;
  color: var(--text-secondary);
}

.cfg-actions {
  margin-left: auto;
}

.runner-progress-wrap {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.progress-meta {
  display: flex;
  justify-content: space-between;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.progress-track {
  height: 5px;
  border-radius: 999px;
  background: var(--bg-elevated);
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  background: var(--accent-primary);
  transition: width 150ms ease;
}

.runner-error {
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger-text);
  font-size: 12px;
}

.runner-steps {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 340px;
  overflow: auto;
}

.empty-steps {
  padding: 24px;
  text-align: center;
  color: var(--text-muted);
  font-size: 12.5px;
}

.step-row {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-surface);
}

.step-fail {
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

.step-main {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  flex: 1;
}

.step-top {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 12px;
}

.step-idx {
  color: var(--text-muted);
  font-size: 11px;
}

.step-method {
  font-weight: 700;
  font-size: 11px;
  color: var(--accent-primary);
}

.step-name {
  font-weight: 600;
  color: var(--text-primary);
}

.step-status {
  margin-left: auto;
  font-weight: 600;
  font-size: 11.5px;
}

.step-dur {
  font-size: 11px;
  color: var(--text-muted);
}

.step-sub {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 11px;
  color: var(--text-muted);
}

.step-badge {
  padding: 1px 5px;
  border-radius: 3px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
  flex-shrink: 0;
}

.step-err {
  font-size: 11.5px;
  color: var(--danger-text);
}
</style>
