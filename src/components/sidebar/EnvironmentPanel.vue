<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  Check,
  Download,
  Eye,
  EyeOff,
  Lock,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  ShieldCheck,
  Trash2,
  Unlock,
  Upload,
  X,
} from "@lucide/vue";
import AppCheckbox from "@/components/common/AppCheckbox.vue";
import { osVaultName } from "@/composables/usePlatform";
import { toast } from "@/composables/useToast";
import {
  exportPostmanEnvironment,
  importPostmanEnvironment,
} from "@/services/importExportService";
import { useEnvironmentStore } from "@/stores/useEnvironmentStore";
import type { EnvironmentSummary, UpsertVariableInput } from "@/types/environment";

interface EditableVarRow {
  localId: string;
  persistedId: string | null;
  key: string;
  value: string;
  isSecret: boolean;
  hasSecret: boolean;
  valueModified: boolean;
  enabled: boolean;
}

const envStore = useEnvironmentStore();

let localCounter = 1;
function createEmptyRow(): EditableVarRow {
  localCounter += 1;
  return {
    localId: `ev-${localCounter}`,
    persistedId: null,
    key: "",
    value: "",
    isSecret: false,
    hasSecret: false,
    valueModified: false,
    enabled: true,
  };
}

const rows = ref<EditableVarRow[]>([createEmptyRow()]);
const dirty = ref(false);
const localError = ref<string | null>(null);
const ioNotice = ref<string | null>(null);
const savedNotice = ref(false);

// Transient revealed secret cache (never persisted to Pinia or storage; cleared on unmount/switch)
const revealedValues = ref<Record<string, string>>({});

const creatingEnv = ref(false);
const newEnvName = ref("");
const renamingEnvId = ref<string | null>(null);
const renameDraft = ref("");
const confirmDeleteEnvId = ref<string | null>(null);

function clearRevealedSecrets(): void {
  revealedValues.value = {};
}

function syncRowsFromDetail(): void {
  clearRevealedSecrets();
  localError.value = null;
  savedNotice.value = false;
  const detail = envStore.selectedDetail;
  if (!detail) {
    rows.value = [createEmptyRow()];
    dirty.value = false;
    return;
  }
  rows.value = [
    ...detail.variables.map((v) => {
      localCounter += 1;
      return {
        localId: `ev-${localCounter}`,
        persistedId: v.id,
        key: v.key,
        value: v.isSecret ? "" : v.value,
        isSecret: v.isSecret,
        hasSecret: v.hasSecret,
        valueModified: false,
        enabled: v.enabled,
      };
    }),
    createEmptyRow(),
  ];
  dirty.value = false;
}

let savedNoticeTimer: ReturnType<typeof setTimeout> | null = null;
let envDeleteTimer: ReturnType<typeof setTimeout> | null = null;

watch(() => envStore.selectedDetail, syncRowsFromDetail, { immediate: true });
onBeforeUnmount(() => {
  clearRevealedSecrets();
  if (savedNoticeTimer !== null) {
    clearTimeout(savedNoticeTimer);
    savedNoticeTimer = null;
  }
  if (envDeleteTimer !== null) {
    clearTimeout(envDeleteTimer);
    envDeleteTimer = null;
  }
});

function ensureTrailingRow(): void {
  const last = rows.value[rows.value.length - 1];
  if (!last || last.key !== "" || last.value !== "") {
    rows.value.push(createEmptyRow());
  }
}

function onRowInput(row: EditableVarRow, field: "key" | "value", val: string): void {
  if (field === "key") {
    row.key = val;
  } else {
    row.value = val;
    row.valueModified = true;
    // If the user started typing a replacement secret while revealed, drop stale reveal
    if (row.localId in revealedValues.value) {
      const next = { ...revealedValues.value };
      delete next[row.localId];
      revealedValues.value = next;
    }
  }
  dirty.value = true;
  savedNotice.value = false;
  ensureTrailingRow();
}

function toggleSecret(row: EditableVarRow): void {
  row.isSecret = !row.isSecret;
  if (!row.isSecret && row.localId in revealedValues.value) {
    row.value = revealedValues.value[row.localId] ?? row.value;
    row.valueModified = true;
  }
  const next = { ...revealedValues.value };
  delete next[row.localId];
  revealedValues.value = next;
  dirty.value = true;
  savedNotice.value = false;
}

async function toggleReveal(row: EditableVarRow): Promise<void> {
  if (row.localId in revealedValues.value) {
    const next = { ...revealedValues.value };
    delete next[row.localId];
    revealedValues.value = next;
    return;
  }
  if (!row.persistedId || row.valueModified) {
    revealedValues.value = { ...revealedValues.value, [row.localId]: row.value };
    return;
  }
  try {
    const secret = await envStore.revealSecret(row.persistedId);
    revealedValues.value = { ...revealedValues.value, [row.localId]: secret };
  } catch (err) {
    localError.value = err instanceof Error ? err.message : String(err);
  }
}

function removeRow(index: number): void {
  const target = rows.value[index];
  if (target && target.localId in revealedValues.value) {
    const next = { ...revealedValues.value };
    delete next[target.localId];
    revealedValues.value = next;
  }
  rows.value.splice(index, 1);
  ensureTrailingRow();
  dirty.value = true;
  savedNotice.value = false;
}

async function handleSaveVariables(): Promise<void> {
  if (!envStore.selectedDetail) return;
  localError.value = null;

  const payload: UpsertVariableInput[] = [];
  for (const row of rows.value) {
    const trimmedKey = row.key.trim();
    if (!trimmedKey) continue;
    payload.push({
      id: row.persistedId,
      key: trimmedKey,
      // For secret variables whose value was NOT edited, pass `null` so backend keeps the existing OS secret
      value: row.isSecret && !row.valueModified && row.persistedId ? null : row.value,
      isSecret: row.isSecret,
      enabled: row.enabled,
    });
  }

  try {
    await envStore.saveVariables(envStore.selectedDetail.id, payload);
    savedNotice.value = true;
    toast.success("Environment saved", envStore.selectedDetail.name);
    if (savedNoticeTimer !== null) clearTimeout(savedNoticeTimer);
    savedNoticeTimer = setTimeout(() => {
      savedNoticeTimer = null;
      savedNotice.value = false;
    }, 2000);
  } catch (err) {
    localError.value = err instanceof Error ? err.message : String(err);
  }
}

function startCreateEnv(): void {
  newEnvName.value = "";
  creatingEnv.value = true;
}

async function commitCreateEnv(): Promise<void> {
  if (!creatingEnv.value) return;
  creatingEnv.value = false;
  const trimmed = newEnvName.value.trim();
  newEnvName.value = "";
  if (!trimmed) return;
  localError.value = null;
  try {
    const created = await envStore.createEnvironment(trimmed);
    if (envStore.environments.length === 1) {
      await envStore.setActiveEnvironment(created.id);
    }
  } catch (err) {
    localError.value = err instanceof Error ? err.message : String(err);
  }
}

function startRenameEnv(env: EnvironmentSummary): void {
  renamingEnvId.value = env.id;
  renameDraft.value = env.name;
}

async function commitRenameEnv(env: EnvironmentSummary): Promise<void> {
  if (renamingEnvId.value !== env.id) return;
  renamingEnvId.value = null;
  const next = renameDraft.value.trim();
  if (!next || next === env.name) return;
  try {
    await envStore.renameEnvironment(env.id, next);
  } catch (err) {
    localError.value = err instanceof Error ? err.message : String(err);
  }
}

async function handleDeleteEnv(id: string): Promise<void> {
  if (confirmDeleteEnvId.value !== id) {
    confirmDeleteEnvId.value = id;
    if (envDeleteTimer !== null) clearTimeout(envDeleteTimer);
    envDeleteTimer = setTimeout(() => {
      envDeleteTimer = null;
      if (confirmDeleteEnvId.value === id) confirmDeleteEnvId.value = null;
    }, 3000);
    return;
  }
  if (envDeleteTimer !== null) {
    clearTimeout(envDeleteTimer);
    envDeleteTimer = null;
  }
  confirmDeleteEnvId.value = null;
  await envStore.deleteEnvironment(id);
}

function displayValue(row: EditableVarRow): string {
  if (row.localId in revealedValues.value) {
    return revealedValues.value[row.localId] ?? "";
  }
  return row.value;
}

async function handleImportEnvironment(): Promise<void> {
  ioNotice.value = null;
  localError.value = null;
  try {
    const selected = await openDialog({
      title: "Import Postman Environment (JSON)",
      multiple: false,
      directory: false,
      filters: [{ name: "Postman Environment JSON", extensions: ["json"] }],
    });
    if (typeof selected !== "string" || !selected) return;

    const report = await importPostmanEnvironment(selected);
    await envStore.load();
    await envStore.selectEnvironment(report.environmentId);

    const secretNote =
      report.secretVariablesImported > 0
        ? ` (${report.secretVariablesImported} secret(s) stored in Windows Credential Manager)`
        : "";
    ioNotice.value = `Imported "${report.environmentName}" with ${report.variablesImported} variable(s)${secretNote}.`;
  } catch (err) {
    localError.value = err instanceof Error ? err.message : String(err);
  }
}

async function handleExportEnvironment(env: EnvironmentSummary): Promise<void> {
  ioNotice.value = null;
  localError.value = null;
  try {
    const safeName = env.name.replace(/[<>:"/\\|?*]+/g, "_").trim() || "environment";
    const dest = await saveDialog({
      title: `Export "${env.name}" Environment JSON`,
      defaultPath: `${safeName}.postman_environment.json`,
      filters: [{ name: "Postman Environment JSON", extensions: ["json"] }],
    });
    if (!dest) return;

    const report = await exportPostmanEnvironment(env.id, dest);
    const omitted =
      report.omittedSecretCount > 0
        ? ` (${report.omittedSecretCount} secret value(s) omitted for security)`
        : "";
    ioNotice.value = `Exported "${report.environmentName}"${omitted}.`;
  } catch (err) {
    localError.value = err instanceof Error ? err.message : String(err);
  }
}
</script>

<template>
  <div class="env-panel">
    <div class="panel-header">
      <div class="header-left">
        <span class="panel-title">ENVIRONMENTS</span>
        <span class="count-badge mono">{{ envStore.environments.length }}</span>
      </div>
      <div class="header-actions">
        <button type="button" class="icon-btn" title="New Environment" @click="startCreateEnv">
          <Plus :size="14" />
        </button>
        <button
          type="button"
          class="icon-btn"
          title="Import Postman Environment (JSON)"
          @click="handleImportEnvironment"
        >
          <Upload :size="13" />
        </button>
        <button type="button" class="icon-btn" title="Refresh" @click="envStore.load()">
          <RefreshCw :size="13" />
        </button>
      </div>
    </div>

    <div v-if="localError || envStore.error" class="panel-error mono">
      {{ localError || envStore.error }}
    </div>

    <div v-if="ioNotice" class="panel-notice">
      <span>{{ ioNotice }}</span>
      <button type="button" class="mini-btn" title="Dismiss" @click="ioNotice = null">
        <X :size="11" />
      </button>
    </div>

    <!-- Environment Selector List -->
    <div class="env-list">
      <div v-if="creatingEnv" class="env-create-row">
        <input
          v-model="newEnvName"
          type="text"
          class="inline-input"
          placeholder="e.g. Development, Staging..."
          autofocus
          @keydown.enter.prevent="commitCreateEnv"
          @keydown.esc="creatingEnv = false"
          @blur="commitCreateEnv"
        />
      </div>

      <div
        v-if="!envStore.loading && envStore.environments.length === 0 && !creatingEnv"
        class="empty-env"
      >
        <p>No environments configured.</p>
        <button type="button" class="btn" @click="startCreateEnv">
          <Plus :size="13" />
          <span>New Environment</span>
        </button>
      </div>

      <div
        v-for="env in envStore.environments"
        :key="env.id"
        class="env-item"
        :class="{ selected: envStore.selectedId === env.id }"
        @click="envStore.selectEnvironment(env.id)"
      >
        <button
          type="button"
          class="active-toggle"
          :class="{ active: env.isActive }"
          :title="env.isActive ? 'Active Environment (click to deactivate)' : 'Set as Active Environment'"
          @click.stop="envStore.setActiveEnvironment(env.isActive ? null : env.id)"
        >
          <span class="dot" />
        </button>

        <input
          v-if="renamingEnvId === env.id"
          v-model="renameDraft"
          type="text"
          class="inline-input"
          autofocus
          @click.stop
          @keydown.enter.prevent="commitRenameEnv(env)"
          @keydown.esc="renamingEnvId = null"
          @blur="commitRenameEnv(env)"
        />
        <span v-else class="env-name truncate">{{ env.name }}</span>

        <span v-if="renamingEnvId !== env.id" class="var-count mono">{{ env.variableCount }}</span>

        <div v-if="renamingEnvId !== env.id" class="row-actions" @click.stop>
          <button
            type="button"
            class="mini-btn"
            title="Rename"
            @click="startRenameEnv(env)"
          >
            <Pencil :size="11" />
          </button>
          <button
            type="button"
            class="mini-btn"
            title="Export Environment JSON (secrets omitted)"
            @click="handleExportEnvironment(env)"
          >
            <Download :size="11" />
          </button>
          <button
            type="button"
            class="mini-btn danger-hover"
            :class="{ confirming: confirmDeleteEnvId === env.id }"
            :title="
              confirmDeleteEnvId === env.id
                ? 'Click again to delete environment & its secrets'
                : 'Delete Environment'
            "
            @click="handleDeleteEnv(env.id)"
          >
            <Trash2 :size="11" />
          </button>
        </div>
      </div>
    </div>

    <!-- Selected Environment Variables Editor -->
    <div v-if="envStore.selectedDetail" class="vars-section">
      <div class="vars-header">
        <span class="vars-title truncate">
          {{ envStore.selectedDetail.name }} — Variables
        </span>
        <button
          type="button"
          class="btn save-vars-btn"
          :class="{ 'btn-primary': dirty }"
          :disabled="!dirty || envStore.saving"
          @click="handleSaveVariables"
        >
          <Check v-if="savedNotice" :size="12" />
          <Save v-else :size="12" />
          <span>{{ envStore.saving ? "Saving..." : savedNotice ? "Saved" : "Save" }}</span>
        </button>
      </div>

      <div class="security-note">
        <ShieldCheck :size="13" class="sec-icon" />
        <span>
          Use <code v-pre>{{key}}</code> in requests. Secret values are stored in
          <strong>{{ osVaultName }}</strong>, never in SQLite.
        </span>
      </div>

      <div class="vars-list">
        <div v-for="(row, idx) in rows" :key="row.localId" class="var-card">
          <div class="var-top">
            <AppCheckbox
              :model-value="row.enabled"
              aria-label="Enable or disable variable"
              @update:model-value="
                row.enabled = $event;
                dirty = true;
              "
            />
            <input
              type="text"
              class="var-input mono"
              :value="row.key"
              placeholder="variable_name"
              spellcheck="false"
              @input="onRowInput(row, 'key', ($event.target as HTMLInputElement).value)"
            />
            <button
              type="button"
              class="mini-btn"
              :class="{ 'secret-active': row.isSecret }"
              :title="
                row.isSecret
                  ? 'Secret (Windows Credential Manager) — click to make public'
                  : 'Public variable — click to mark as Secret'
              "
              @click="toggleSecret(row)"
            >
              <Lock v-if="row.isSecret" :size="11" />
              <Unlock v-else :size="11" />
            </button>
            <button
              v-if="idx < rows.length - 1 || row.key !== ''"
              type="button"
              class="mini-btn danger-hover"
              title="Remove variable"
              @click="removeRow(idx)"
            >
              <Trash2 :size="11" />
            </button>
          </div>

          <div class="var-bottom">
            <input
              :type="row.isSecret && !(row.localId in revealedValues) ? 'password' : 'text'"
              class="var-input mono value-input"
              :value="displayValue(row)"
              :placeholder="
                row.isSecret
                  ? row.hasSecret && !row.valueModified
                    ? '•••••••• (stored in Credential Manager)'
                    : 'Enter secret value...'
                  : 'Value'
              "
              spellcheck="false"
              autocomplete="off"
              @input="onRowInput(row, 'value', ($event.target as HTMLInputElement).value)"
            />
            <button
              v-if="row.isSecret && (row.hasSecret || row.value !== '')"
              type="button"
              class="mini-btn"
              :title="row.localId in revealedValues ? 'Hide secret' : 'Reveal secret'"
              @click="toggleReveal(row)"
            >
              <EyeOff v-if="row.localId in revealedValues" :size="11" />
              <Eye v-else :size="11" />
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.env-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  overflow: hidden;
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 36px;
  padding: 0 8px 0 12px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.header-left {
  display: flex;
  align-items: center;
  gap: 6px;
}

.panel-title {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.06em;
  color: var(--text-secondary);
}

.count-badge {
  font-size: 10.5px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.panel-error {
  margin: 6px 8px;
  padding: 6px 8px;
  font-size: 11px;
  color: var(--danger-text);
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-sm);
}

.panel-notice {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 6px;
  margin: 6px 8px 0;
  padding: 6px 8px;
  font-size: 11px;
  color: var(--status-2xx);
  background: rgba(63, 185, 80, 0.12);
  border: 1px solid rgba(63, 185, 80, 0.35);
  border-radius: var(--radius-sm);
  line-height: 1.35;
}

.env-list {
  max-height: 38%;
  overflow-y: auto;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.env-create-row {
  padding: 6px 8px;
}

.empty-env {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 22px 12px;
  font-size: 12px;
  color: var(--text-muted);
}

.empty-env p {
  margin: 0;
}

.env-item {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 8px;
  cursor: pointer;
  user-select: none;
  font-size: 12px;
}

.env-item:hover {
  background: var(--bg-hover);
}

.env-item.selected {
  background: var(--bg-active);
}

.active-toggle {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  padding: 0;
  border: 1px solid var(--border-default);
  border-radius: 50%;
  background: transparent;
  flex-shrink: 0;
}

.active-toggle .dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: transparent;
}

.active-toggle.active {
  border-color: var(--status-2xx);
}

.active-toggle.active .dot {
  background: var(--status-2xx);
}

.env-name {
  flex: 1;
  min-width: 0;
  color: var(--text-primary);
}

.var-count {
  font-size: 10.5px;
  color: var(--text-muted);
}

.inline-input {
  flex: 1;
  width: 100%;
  min-width: 0;
  height: 22px;
  padding: 0 6px;
  background: var(--bg-input);
  border: 1px solid var(--border-focus);
  border-radius: 3px;
  font-size: 12px;
  color: var(--text-primary);
  outline: none;
}

.row-actions {
  display: none;
  align-items: center;
  gap: 1px;
}

.env-item:hover .row-actions {
  display: flex;
}

.vars-section {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.vars-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 6px 8px 6px 10px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.vars-title {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.save-vars-btn {
  height: 24px;
  padding: 0 8px;
  font-size: 11.5px;
}

.security-note {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  padding: 6px 10px;
  font-size: 11px;
  color: var(--text-muted);
  background: var(--bg-elevated);
  border-bottom: 1px solid var(--border-subtle);
  line-height: 1.4;
  flex-shrink: 0;
}

.sec-icon {
  color: var(--status-2xx);
  flex-shrink: 0;
  margin-top: 1px;
}

.vars-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 6px 8px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.var-card {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
  background: var(--bg-app);
}

.var-top,
.var-bottom {
  display: flex;
  align-items: center;
  gap: 4px;
}

.var-input {
  flex: 1;
  min-width: 0;
  height: 24px;
  padding: 0 6px;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: 3px;
  font-size: 11.5px;
  color: var(--text-primary);
  outline: none;
}

.var-input:focus {
  border-color: var(--border-focus);
}

.value-input {
  margin-left: 18px;
}

.mini-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  padding: 0;
  border: none;
  border-radius: 3px;
  background: transparent;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.mini-btn:hover {
  background: var(--bg-active);
  color: var(--text-primary);
}

.mini-btn.secret-active {
  color: var(--warning-text);
  background: var(--warning-bg);
}

.danger-hover:hover,
.mini-btn.confirming {
  color: var(--danger-text);
  background: var(--danger-bg);
}
</style>
