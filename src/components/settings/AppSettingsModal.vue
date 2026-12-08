<script setup lang="ts">
import { ref, watch } from "vue";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  Cookie,
  DatabaseBackup,
  Globe,
  HardDriveDownload,
  HardDriveUpload,
  RefreshCw,
  Settings,
  ShieldCheck,
  X,
} from "@lucide/vue";
import AppDialog from "@/components/common/AppDialog.vue";
import AppNumberInput from "@/components/common/AppNumberInput.vue";
import AppSwitch from "@/components/common/AppSwitch.vue";
import CookieManagerTab from "@/components/settings/CookieManagerTab.vue";
import NetworkSettingsTab from "@/components/settings/NetworkSettingsTab.vue";
import { formatBytes } from "@/composables/useFormatters";
import { osVaultName } from "@/composables/usePlatform";
import { toast } from "@/composables/useToast";
import { backupDatabase, restoreDatabase } from "@/services/importExportService";
import { getRuntimeDiagnostics, isTauriRuntime } from "@/services/ipc";
import { useCollectionsStore } from "@/stores/useCollectionsStore";
import { useEnvironmentStore } from "@/stores/useEnvironmentStore";
import { useHistoryStore } from "@/stores/useHistoryStore";
import { useNetworkStore } from "@/stores/useNetworkStore";
import { useSettingsStore } from "@/stores/useSettingsStore";
import type { RuntimeDiagnostics } from "@/types/ipc";
import type { AppSettings } from "@/types/settings";

type SettingsModalTab = "general" | "network" | "cookies" | "backup";

const props = defineProps<{
  open: boolean;
}>();

const emit = defineEmits<{
  close: [];
}>();

const settingsStore = useSettingsStore();
const collectionsStore = useCollectionsStore();
const envStore = useEnvironmentStore();
const historyStore = useHistoryStore();
const networkStore = useNetworkStore();

const activeTab = ref<SettingsModalTab>("general");
const draft = ref<AppSettings>({ ...settingsStore.settings });
const previewMb = ref<number>(2);
const saving = ref(false);
const dbBusy = ref(false);
const pendingRestorePath = ref<string | null>(null);
const statusNotice = ref<string | null>(null);
const errorNotice = ref<string | null>(null);
const diagnostics = ref<RuntimeDiagnostics | null>(null);

async function refreshDiagnostics(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    diagnostics.value = await getRuntimeDiagnostics();
  } catch {
    // Non-critical diagnostic telemetry
  }
}

watch(
  () => props.open,
  (isOpen) => {
    if (!isOpen) return;
    draft.value = { ...settingsStore.settings };
    previewMb.value = Number(
      (settingsStore.settings.maxPreviewBytes / (1024 * 1024)).toFixed(2),
    );
    pendingRestorePath.value = null;
    statusNotice.value = null;
    errorNotice.value = null;
    void refreshDiagnostics();
  },
  { immediate: true },
);

async function saveGeneralSettings(): Promise<void> {
  saving.value = true;
  errorNotice.value = null;
  statusNotice.value = null;
  try {
    const mbNum = previewMb.value;
    const maxPreviewBytes =
      Number.isFinite(mbNum) && mbNum > 0
        ? Math.round(mbNum * 1024 * 1024)
        : settingsStore.settings.maxPreviewBytes;

    await settingsStore.save({
      ...draft.value,
      maxPreviewBytes,
    });
    draft.value = { ...settingsStore.settings };
    statusNotice.value = "Settings saved.";
    toast.success("Settings saved");
  } catch (err) {
    errorNotice.value = err instanceof Error ? err.message : String(err);
    toast.error("Failed to save settings", errorNotice.value);
  } finally {
    saving.value = false;
  }
}

async function handleBackup(): Promise<void> {
  errorNotice.value = null;
  statusNotice.value = null;
  try {
    const stamp = new Date().toISOString().slice(0, 10);
    const dest = await saveDialog({
      title: "Backup RustAPI SQLite Database",
      defaultPath: `rustapi-backup-${stamp}.db`,
      filters: [{ name: "SQLite Database", extensions: ["db", "sqlite"] }],
    });
    if (!dest) return;

    dbBusy.value = true;
    const res = await backupDatabase(dest);
    statusNotice.value = `Backup saved (${formatBytes(res.bytesWritten)}) to ${res.filePath}`;
  } catch (err) {
    errorNotice.value = err instanceof Error ? err.message : String(err);
  } finally {
    dbBusy.value = false;
  }
}

async function pickRestoreFile(): Promise<void> {
  errorNotice.value = null;
  statusNotice.value = null;
  try {
    const selected = await openDialog({
      title: "Select RustAPI SQLite Backup to Restore",
      multiple: false,
      directory: false,
      filters: [{ name: "SQLite Database", extensions: ["db", "sqlite"] }],
    });
    if (typeof selected === "string" && selected) {
      pendingRestorePath.value = selected;
    }
  } catch (err) {
    errorNotice.value = err instanceof Error ? err.message : String(err);
  }
}

async function confirmRestore(): Promise<void> {
  if (!pendingRestorePath.value) return;
  dbBusy.value = true;
  errorNotice.value = null;
  statusNotice.value = null;
  try {
    const res = await restoreDatabase(pendingRestorePath.value);
    pendingRestorePath.value = null;

    // Reload all stores immediately from the newly restored SQLite database
    await Promise.all([
      settingsStore.load(),
      collectionsStore.load(),
      envStore.load(),
      historyStore.load(),
      networkStore.load(),
    ]);
    draft.value = { ...settingsStore.settings };
    previewMb.value = Number(
      (settingsStore.settings.maxPreviewBytes / (1024 * 1024)).toFixed(2),
    );
    statusNotice.value = `Database restored cleanly. Automatic safety backup saved at: ${res.safetyBackupPath}`;
    toast.success("Database restored", "Safety backup saved automatically");
  } catch (err) {
    errorNotice.value = err instanceof Error ? err.message : String(err);
    toast.error("Database restore failed", errorNotice.value);
  } finally {
    dbBusy.value = false;
  }
}
</script>

<template>
  <AppDialog
    :open="open"
    title="Settings, Network & Data"
    width="660px"
    max-height="88vh"
    @close="emit('close')"
  >
    <div class="modal-card">
      <div class="modal-header">
        <div class="modal-title">
          <Settings :size="15" />
          <span>Settings, Network &amp; Data</span>
        </div>
        <button type="button" class="icon-btn" title="Close (Esc)" @click="emit('close')">
          <X :size="14" />
        </button>
      </div>

        <div class="modal-tabs" role="tablist">
          <button
            type="button"
            role="tab"
            class="mtab-btn"
            :class="{ active: activeTab === 'general' }"
            @click="activeTab = 'general'"
          >
            <Settings :size="13" />
            <span>General</span>
          </button>
          <button
            type="button"
            role="tab"
            class="mtab-btn"
            :class="{ active: activeTab === 'network' }"
            @click="activeTab = 'network'"
          >
            <Globe :size="13" />
            <span>Network &amp; TLS</span>
            <span
              v-if="networkStore.proxyProfiles.length + networkStore.enabledCaCount > 0"
              class="mtab-pill mono"
            >
              {{ networkStore.proxyProfiles.length + networkStore.enabledCaCount }}
            </span>
          </button>
          <button
            type="button"
            role="tab"
            class="mtab-btn"
            :class="{ active: activeTab === 'cookies' }"
            @click="activeTab = 'cookies'"
          >
            <Cookie :size="13" />
            <span>Cookies</span>
          </button>
          <button
            type="button"
            role="tab"
            class="mtab-btn"
            :class="{ active: activeTab === 'backup' }"
            @click="activeTab = 'backup'"
          >
            <DatabaseBackup :size="13" />
            <span>Backup &amp; Restore</span>
          </button>
        </div>

        <div class="modal-scroll">
          <div v-if="statusNotice" class="banner banner-ok">
            <CheckCircle2 :size="14" />
            <span>{{ statusNotice }}</span>
          </div>
          <div v-if="errorNotice" class="banner banner-err mono">
            <AlertTriangle :size="14" />
            <span>{{ errorNotice }}</span>
          </div>

          <!-- HTTP & Workspace Defaults -->
          <section v-if="activeTab === 'general'" class="section">
            <h3 class="section-title">Workspace &amp; HTTP Defaults</h3>

            <div class="setting-row">
              <div>
                <div class="label">Smart Auto-Save Saved Requests</div>
                <div class="desc">
                  Automatically persist edits to saved collection requests after 1.5s idle.
                </div>
              </div>
              <div class="toggle">
                <AppSwitch
                  v-model="draft.autoSaveRequests"
                  aria-label="Smart Auto-Save Saved Requests"
                />
                <span>{{ draft.autoSaveRequests ? "On" : "Off" }}</span>
              </div>
            </div>

            <div class="setting-row">
              <div>
                <div class="label">Verify TLS Certificates by Default</div>
                <div class="desc">Recommended ON for all HTTPS requests.</div>
              </div>
              <div class="toggle">
                <AppSwitch
                  v-model="draft.verifyTls"
                  aria-label="Verify TLS Certificates by Default"
                />
                <span>{{ draft.verifyTls ? "Verified" : "Disabled" }}</span>
              </div>
            </div>

            <div class="setting-row">
              <div>
                <div class="label">Warn on Remote Plaintext HTTP</div>
                <div class="desc">Show security badge for non-localhost http:// URLs.</div>
              </div>
              <div class="toggle">
                <AppSwitch
                  v-model="draft.warnInsecureHttp"
                  aria-label="Warn on Remote Plaintext HTTP"
                />
                <span>{{ draft.warnInsecureHttp ? "On" : "Off" }}</span>
              </div>
            </div>

            <div class="setting-grid">
              <div class="num-field">
                <label class="label" for="gs-timeout">Default Timeout</label>
                <AppNumberInput
                  id="gs-timeout"
                  :model-value="draft.defaultTimeoutMs"
                  :min="100"
                  :max="300000"
                  :step="500"
                  suffix="ms"
                  @update:model-value="draft.defaultTimeoutMs = $event ?? 30000"
                />
              </div>

              <div class="num-field">
                <label class="label" for="gs-redirects">Max Redirects</label>
                <AppNumberInput
                  id="gs-redirects"
                  :model-value="draft.maxRedirects"
                  :min="0"
                  :max="50"
                  :step="1"
                  suffix="hops"
                  @update:model-value="draft.maxRedirects = $event ?? 10"
                />
              </div>

              <div class="num-field">
                <label class="label" for="gs-preview">Max Preview</label>
                <AppNumberInput
                  id="gs-preview"
                  :model-value="previewMb"
                  :step="0.5"
                  :min="0.1"
                  :max="20"
                  suffix="MiB"
                  @update:model-value="previewMb = $event ?? 2"
                />
              </div>

              <div class="num-field">
                <label class="label" for="gs-history">History Retention Limit</label>
                <AppNumberInput
                  id="gs-history"
                  :model-value="draft.maxHistoryItems"
                  :min="10"
                  :max="10000"
                  :step="50"
                  suffix="items"
                  @update:model-value="draft.maxHistoryItems = $event ?? 500"
                />
              </div>
            </div>

            <div class="section-actions">
              <button
                type="button"
                class="btn btn-primary"
                :disabled="saving"
                @click="saveGeneralSettings"
              >
                {{ saving ? "Saving..." : "Save Settings" }}
              </button>
            </div>

            <!-- Lightweight Runtime Diagnostics (Backend Cold Start & Process RAM) -->
            <div v-if="diagnostics" class="diag-card">
              <div class="diag-head">
                <span class="diag-title">
                  <Activity :size="13" />
                  <span>Runtime Diagnostics (Rust Host)</span>
                </span>
                <button
                  type="button"
                  class="icon-btn"
                  title="Refresh memory & pool stats"
                  @click="refreshDiagnostics"
                >
                  <RefreshCw :size="12" />
                </button>
              </div>
              <div class="diag-grid mono">
                <div>
                  <span class="diag-k">Backend Cold Init:</span>
                  <strong>{{ diagnostics.startup.totalBackendInitMs }} ms</strong>
                  <span class="diag-sub">
                    (DB {{ diagnostics.startup.dbInitMs }} · HTTP
                    {{ diagnostics.startup.httpInitMs }} · Vault
                    {{ diagnostics.startup.secretStoreInitMs }})
                  </span>
                </div>
                <div>
                  <span class="diag-k">Rust Working Set:</span>
                  <strong>{{ formatBytes(diagnostics.memory.workingSetBytes) }}</strong>
                  <span class="diag-sub">
                    (Private {{ formatBytes(diagnostics.memory.privateBytes) }} · Peak
                    {{ formatBytes(diagnostics.memory.peakWorkingSetBytes) }})
                  </span>
                </div>
                <div>
                  <span class="diag-k">Active Sockets / HTTP:</span>
                  <strong>
                    {{ diagnostics.activeWsSessions }} WS ·
                    {{ diagnostics.activeHttpRequests }} In-Flight ·
                    {{ diagnostics.cachedHttpClients }} Custom Pools
                  </strong>
                </div>
              </div>
            </div>
          </section>

          <!-- Network & TLS (Proxy Profiles & Custom CA Certs) -->
          <NetworkSettingsTab
            v-else-if="activeTab === 'network'"
            @status="
              errorNotice = null;
              statusNotice = $event;
              toast.success($event);
            "
            @error="
              statusNotice = null;
              errorNotice = $event;
              toast.error('Network & TLS error', $event);
            "
          />

          <!-- Cookie Jar Manager -->
          <CookieManagerTab v-else-if="activeTab === 'cookies'" />

          <!-- Database Backup & Restore -->
          <section v-else class="section">
            <h3 class="section-title">
              <DatabaseBackup :size="14" />
              <span>SQLite Database Backup &amp; Restore</span>
            </h3>

            <div class="security-note">
              <ShieldCheck :size="14" class="sec-icon" />
              <span>
                Backups use WAL-safe <code>VACUUM INTO</code> and include Collections, Folders,
                Requests, Environments, History, and Settings. Secret environment values stay
                exclusively in <strong>{{ osVaultName }}</strong> and are never written to
                <code>.db</code> backups.
              </span>
            </div>

            <div class="backup-actions">
              <button type="button" class="btn" :disabled="dbBusy" @click="handleBackup">
                <HardDriveDownload :size="14" />
                <span>Backup Database (.db)</span>
              </button>

              <button type="button" class="btn" :disabled="dbBusy" @click="pickRestoreFile">
                <HardDriveUpload :size="14" />
                <span>Restore Database (.db)</span>
              </button>
            </div>

            <div v-if="pendingRestorePath" class="restore-confirm">
              <div class="restore-warn">
                <AlertTriangle :size="14" />
                <span>
                  Replace current local database with:
                  <code class="mono">{{ pendingRestorePath }}</code>?
                  An automatic <code>.bak.db</code> safety backup will be created first.
                </span>
              </div>
              <div class="restore-btns">
                <button
                  type="button"
                  class="btn"
                  :disabled="dbBusy"
                  @click="pendingRestorePath = null"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  class="btn btn-danger"
                  :disabled="dbBusy"
                  @click="confirmRestore"
                >
                  {{ dbBusy ? "Restoring..." : "Confirm Restore" }}
                </button>
              </div>
            </div>
          </section>
        </div>
      </div>
  </AppDialog>
</template>

<style scoped>
.modal-card {
  width: 100%;
  max-height: 88vh;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.modal-tabs {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 36px;
  padding: 0 12px;
  background: var(--bg-app);
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.mtab-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 100%;
  padding: 0 10px;
  border: none;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--text-secondary);
  font-size: 12px;
  font-weight: 500;
}

.mtab-btn:hover {
  color: var(--text-primary);
}

.mtab-btn.active {
  color: var(--text-primary);
  border-bottom-color: var(--accent-primary);
}

.mtab-pill {
  font-size: 10px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--bg-elevated);
  color: var(--text-primary);
}

.modal-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 12px 10px 16px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.modal-title {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.modal-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 14px 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.banner {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  line-height: 1.4;
  word-break: break-word;
}

.banner-ok {
  background: rgba(63, 185, 80, 0.12);
  border: 1px solid rgba(63, 185, 80, 0.35);
  color: var(--status-2xx);
}

.banner-err {
  background: var(--danger-bg);
  border: 1px solid var(--danger-border);
  color: var(--danger-text);
}

.section {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding-bottom: 14px;
  border-bottom: 1px solid var(--border-subtle);
}

.section:last-child {
  border-bottom: none;
  padding-bottom: 0;
}

.section-title {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin: 0;
  font-size: 12px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--text-secondary);
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.label {
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-primary);
}

.desc {
  font-size: 11.5px;
  color: var(--text-muted);
}

.toggle {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-primary);
  cursor: pointer;
  white-space: nowrap;
}

.setting-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
  margin-top: 2px;
}

.num-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.section-actions {
  display: flex;
  justify-content: flex-end;
  margin-top: 2px;
}

.diag-card {
  margin-top: 6px;
  padding: 9px 11px;
  border-radius: var(--radius-sm);
  background: var(--bg-app);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.diag-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.diag-title {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 11px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--text-secondary);
}

.diag-grid {
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: 11px;
  color: var(--text-primary);
}

.diag-k {
  color: var(--text-secondary);
  margin-right: 5px;
}

.diag-sub {
  color: var(--text-muted);
  margin-left: 4px;
}

.security-note {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-app);
  border: 1px solid var(--border-subtle);
  font-size: 11.5px;
  color: var(--text-secondary);
  line-height: 1.45;
}

.sec-icon {
  color: var(--status-2xx);
  flex-shrink: 0;
  margin-top: 2px;
}

.backup-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.restore-confirm {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  color: var(--warning-text);
  font-size: 12px;
}

.restore-warn {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  line-height: 1.4;
  word-break: break-all;
}

.restore-btns {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
