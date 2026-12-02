<script setup lang="ts">
import { onBeforeUnmount, ref } from "vue";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  FileKey2,
  Globe,
  Lock,
  Pencil,
  Plus,
  ShieldCheck,
  Star,
  Trash2,
} from "@lucide/vue";
import AppNumberInput from "@/components/common/AppNumberInput.vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import AppSwitch from "@/components/common/AppSwitch.vue";
import { osVaultName } from "@/composables/usePlatform";
import { useNetworkStore } from "@/stores/useNetworkStore";
import type { ProxyProfile, ProxyScheme } from "@/types/network";

const PROXY_SCHEME_OPTIONS: SelectOption[] = [
  { value: "http", label: "http" },
  { value: "https", label: "https" },
  { value: "socks5", label: "socks5", description: "Local DNS resolution" },
  { value: "socks5h", label: "socks5h", description: "Remote DNS via proxy" },
];

const emit = defineEmits<{
  status: [message: string];
  error: [message: string];
}>();

const networkStore = useNetworkStore();

const editingProxy = ref(false);
const editingProxyId = ref<string | null>(null);
const proxyName = ref("");
const proxyScheme = ref<ProxyScheme>("http");
const proxyHost = ref("");
const proxyPort = ref(8080);
const proxyUsername = ref("");
const proxyPassword = ref("");
const proxyHasExistingPass = ref(false);
const proxyClearPassword = ref(false);
const proxyNoProxy = ref("localhost,127.0.0.1");
const proxyIsDefault = ref(false);
const proxyBusy = ref(false);

const confirmDeleteProxyId = ref<string | null>(null);
const confirmDeleteCaId = ref<string | null>(null);
const caBusy = ref(false);
let proxyConfirmTimer: ReturnType<typeof setTimeout> | null = null;
let caConfirmTimer: ReturnType<typeof setTimeout> | null = null;

onBeforeUnmount(() => {
  if (proxyConfirmTimer !== null) {
    clearTimeout(proxyConfirmTimer);
    proxyConfirmTimer = null;
  }
  if (caConfirmTimer !== null) {
    clearTimeout(caConfirmTimer);
    caConfirmTimer = null;
  }
});

function startNewProxy(): void {
  editingProxy.value = true;
  editingProxyId.value = null;
  proxyName.value = "";
  proxyScheme.value = "http";
  proxyHost.value = "127.0.0.1";
  proxyPort.value = 8080;
  proxyUsername.value = "";
  proxyPassword.value = "";
  proxyHasExistingPass.value = false;
  proxyClearPassword.value = false;
  proxyNoProxy.value = "localhost,127.0.0.1";
  proxyIsDefault.value = networkStore.proxyProfiles.length === 0;
}

function startEditProxy(p: ProxyProfile): void {
  editingProxy.value = true;
  editingProxyId.value = p.id;
  proxyName.value = p.name;
  proxyScheme.value = p.scheme;
  proxyHost.value = p.host;
  proxyPort.value = p.port;
  proxyUsername.value = p.username;
  proxyPassword.value = "";
  proxyHasExistingPass.value = p.hasPassword;
  proxyClearPassword.value = false;
  proxyNoProxy.value = p.noProxy;
  proxyIsDefault.value = p.isDefault;
}

function cancelProxyForm(): void {
  editingProxy.value = false;
  editingProxyId.value = null;
  proxyPassword.value = "";
}

async function submitProxyForm(): Promise<void> {
  proxyBusy.value = true;
  try {
    const saved = await networkStore.saveProxy({
      id: editingProxyId.value,
      name: proxyName.value,
      scheme: proxyScheme.value,
      host: proxyHost.value,
      port: Number(proxyPort.value),
      username: proxyUsername.value,
      password: proxyPassword.value ? proxyPassword.value : null,
      clearPassword: proxyClearPassword.value,
      noProxy: proxyNoProxy.value,
      isDefault: proxyIsDefault.value,
      enabled: true,
    });
    editingProxy.value = false;
    proxyPassword.value = "";
    emit("status", `Saved proxy profile "${saved.name}".`);
  } catch (err) {
    emit("error", err instanceof Error ? err.message : String(err));
  } finally {
    proxyBusy.value = false;
  }
}

async function toggleDefaultProxy(profile: ProxyProfile): Promise<void> {
  try {
    const nextId = profile.isDefault ? null : profile.id;
    await networkStore.setGlobalDefaultProxy(nextId);
    emit(
      "status",
      nextId
        ? `Global default proxy set to "${profile.name}".`
        : "Global default reset to Direct connection.",
    );
  } catch (err) {
    emit("error", err instanceof Error ? err.message : String(err));
  }
}

async function handleDeleteProxy(id: string): Promise<void> {
  if (confirmDeleteProxyId.value !== id) {
    confirmDeleteProxyId.value = id;
    if (proxyConfirmTimer !== null) clearTimeout(proxyConfirmTimer);
    proxyConfirmTimer = setTimeout(() => {
      proxyConfirmTimer = null;
      if (confirmDeleteProxyId.value === id) confirmDeleteProxyId.value = null;
    }, 3000);
    return;
  }
  if (proxyConfirmTimer !== null) {
    clearTimeout(proxyConfirmTimer);
    proxyConfirmTimer = null;
  }
  confirmDeleteProxyId.value = null;
  try {
    await networkStore.removeProxy(id);
    emit("status", "Proxy profile deleted (Credential Manager entry removed).");
  } catch (err) {
    emit("error", err instanceof Error ? err.message : String(err));
  }
}

async function handleImportCa(): Promise<void> {
  try {
    const selected = await openDialog({
      title: "Import Custom Root / Intermediate CA Certificate (PEM)",
      multiple: false,
      directory: false,
      filters: [{ name: "PEM Certificates", extensions: ["pem", "crt", "cer"] }],
    });
    if (typeof selected !== "string" || !selected) return;

    caBusy.value = true;
    const imported = await networkStore.importCa(selected);
    emit(
      "status",
      `Imported CA "${imported.name}" (${imported.certCount} cert${imported.certCount === 1 ? "" : "s"}).`,
    );
  } catch (err) {
    emit("error", err instanceof Error ? err.message : String(err));
  } finally {
    caBusy.value = false;
  }
}

async function handleToggleCa(id: string, enabled: boolean): Promise<void> {
  try {
    await networkStore.setCaEnabled(id, enabled);
    emit("status", enabled ? "CA certificate enabled." : "CA certificate disabled.");
  } catch (err) {
    emit("error", err instanceof Error ? err.message : String(err));
  }
}

async function handleDeleteCa(id: string): Promise<void> {
  if (confirmDeleteCaId.value !== id) {
    confirmDeleteCaId.value = id;
    if (caConfirmTimer !== null) clearTimeout(caConfirmTimer);
    caConfirmTimer = setTimeout(() => {
      caConfirmTimer = null;
      if (confirmDeleteCaId.value === id) confirmDeleteCaId.value = null;
    }, 3000);
    return;
  }
  if (caConfirmTimer !== null) {
    clearTimeout(caConfirmTimer);
    caConfirmTimer = null;
  }
  confirmDeleteCaId.value = null;
  try {
    await networkStore.removeCa(id);
    emit("status", "Custom CA certificate removed.");
  } catch (err) {
    emit("error", err instanceof Error ? err.message : String(err));
  }
}

function shortFingerprint(fp: string): string {
  if (fp.length <= 29) return fp;
  return `${fp.slice(0, 17)}…${fp.slice(-11)}`;
}
</script>

<template>
  <div class="net-tab">
    <!-- Proxy Profiles -->
    <section class="section">
      <div class="section-head">
        <h3 class="section-title">
          <Globe :size="14" />
          <span>Proxy Profiles</span>
        </h3>
        <button
          v-if="!editingProxy"
          type="button"
          class="btn small-btn"
          @click="startNewProxy"
        >
          <Plus :size="13" />
          <span>Add Proxy</span>
        </button>
      </div>

      <div class="sec-note">
        <Lock :size="13" class="sec-icon" />
        <span>
          Supports <code>http</code>, <code>https</code>, <code>socks5</code>, and
          <code>socks5h</code>. Proxy passwords are stored exclusively in
          <strong>Windows Credential Manager</strong> and never written to SQLite or backups.
        </span>
      </div>

      <!-- Proxy Add/Edit Form -->
      <form v-if="editingProxy" class="proxy-form" @submit.prevent="submitProxyForm">
        <div class="form-grid">
          <label class="field">
            <span class="f-label">Profile Name</span>
            <input
              v-model="proxyName"
              type="text"
              class="input"
              placeholder="e.g. Corporate Proxy"
              required
            />
          </label>
          <div class="field">
            <label class="f-label" for="proxy-scheme-select">Protocol</label>
            <AppSelect
              id="proxy-scheme-select"
              :model-value="proxyScheme"
              :options="PROXY_SCHEME_OPTIONS"
              mono
              @update:model-value="proxyScheme = $event as ProxyScheme"
            />
          </div>
          <label class="field">
            <span class="f-label">Host</span>
            <input
              v-model="proxyHost"
              type="text"
              class="input mono"
              placeholder="127.0.0.1"
              required
            />
          </label>
          <div class="field">
            <label class="f-label" for="proxy-port-input">Port</label>
            <AppNumberInput
              id="proxy-port-input"
              :model-value="proxyPort"
              :min="1"
              :max="65535"
              :step="1"
              placeholder="8080"
              @update:model-value="proxyPort = $event ?? 8080"
            />
          </div>
          <label class="field">
            <span class="f-label">Username (Optional)</span>
            <input
              v-model="proxyUsername"
              type="text"
              class="input mono"
              placeholder="proxy_user"
              autocomplete="off"
            />
          </label>
          <label class="field">
            <span class="f-label">
              Password
              <span v-if="proxyHasExistingPass && !proxyClearPassword" class="saved-tag">
                (Saved in OS Vault)
              </span>
            </span>
            <input
              v-model="proxyPassword"
              type="password"
              class="input mono"
              :disabled="proxyClearPassword"
              :placeholder="
                proxyHasExistingPass ? 'Leave blank to keep stored password' : 'Optional'
              "
              autocomplete="new-password"
            />
          </label>
        </div>

        <label class="field">
          <span class="f-label">Bypass / No Proxy (comma-separated)</span>
          <input
            v-model="proxyNoProxy"
            type="text"
            class="input mono"
            placeholder="localhost,127.0.0.1,.internal.local"
          />
        </label>

        <div class="form-checks">
          <div class="check-row">
            <AppSwitch
              v-model="proxyIsDefault"
              size="sm"
              aria-label="Set as Global Default Proxy"
            />
            <span>Set as Global Default Proxy</span>
          </div>
          <div v-if="proxyHasExistingPass" class="check-row">
            <AppSwitch
              v-model="proxyClearPassword"
              size="sm"
              aria-label="Remove stored password"
            />
            <span>Remove stored password</span>
          </div>
        </div>

        <div class="form-actions">
          <button type="button" class="btn small-btn" :disabled="proxyBusy" @click="cancelProxyForm">
            Cancel
          </button>
          <button type="submit" class="btn btn-primary small-btn" :disabled="proxyBusy">
            {{ proxyBusy ? "Saving..." : editingProxyId ? "Update Profile" : "Save Profile" }}
          </button>
        </div>
      </form>

      <!-- Proxy List -->
      <div v-if="networkStore.proxyProfiles.length === 0 && !editingProxy" class="empty-box">
        No proxy profiles configured — all requests use Direct connection by default.
      </div>

      <div v-else class="item-list">
        <div v-for="p in networkStore.proxyProfiles" :key="p.id" class="item-row">
          <div class="item-main">
            <div class="item-top">
              <span class="item-name">{{ p.name }}</span>
              <span v-if="p.isDefault" class="badge badge-default">Global Default</span>
              <span v-if="p.hasPassword" class="badge badge-vault" :title="`Password stored in ${osVaultName}`">
                <Lock :size="10" />
                Vault Auth
              </span>
            </div>
            <div class="item-sub mono">
              {{ p.scheme }}://{{ p.host }}:{{ p.port }}
              <template v-if="p.username"> · user: {{ p.username }}</template>
              <template v-if="p.noProxy"> · bypass: {{ p.noProxy }}</template>
            </div>
          </div>

          <div class="item-actions">
            <button
              type="button"
              class="icon-btn"
              :class="{ 'star-active': p.isDefault }"
              :title="p.isDefault ? 'Unset Global Default (use Direct)' : 'Set as Global Default'"
              @click="toggleDefaultProxy(p)"
            >
              <Star :size="13" />
            </button>
            <button type="button" class="icon-btn" title="Edit Profile" @click="startEditProxy(p)">
              <Pencil :size="13" />
            </button>
            <button
              type="button"
              class="icon-btn danger-hover"
              :class="{ confirming: confirmDeleteProxyId === p.id }"
              :title="confirmDeleteProxyId === p.id ? 'Click again to delete' : 'Delete Profile'"
              @click="handleDeleteProxy(p.id)"
            >
              <Trash2 :size="13" />
            </button>
          </div>
        </div>
      </div>
    </section>

    <!-- Custom CA Certificates -->
    <section class="section">
      <div class="section-head">
        <h3 class="section-title">
          <FileKey2 :size="14" />
          <span>Custom CA Certificates (HTTP &amp; WSS)</span>
        </h3>
        <button
          type="button"
          class="btn small-btn"
          :disabled="caBusy"
          @click="handleImportCa"
        >
          <Plus :size="13" />
          <span>{{ caBusy ? "Importing..." : "Import PEM / CRT" }}</span>
        </button>
      </div>

      <div class="sec-note">
        <ShieldCheck :size="13" class="sec-icon" />
        <span>
          Enabled Custom CA certificates are <strong>merged</strong> with the Windows system root
          trust store for both HTTPS and WSS connections so you never have to disable TLS
          verification. Private key files are strictly rejected.
        </span>
      </div>

      <div v-if="networkStore.caCertificates.length === 0" class="empty-box">
        No custom CA certificates imported.
      </div>

      <div v-else class="item-list">
        <div v-for="cert in networkStore.caCertificates" :key="cert.id" class="item-row">
          <AppSwitch
            :model-value="cert.enabled"
            size="sm"
            aria-label="Enable or disable this CA certificate"
            @update:model-value="handleToggleCa(cert.id, $event)"
          />
          <div class="item-main">
            <div class="item-top">
              <span class="item-name" :class="{ muted: !cert.enabled }">{{ cert.name }}</span>
              <span class="badge mono">{{ cert.certCount }} cert{{ cert.certCount === 1 ? "" : "s" }}</span>
            </div>
            <div class="item-sub mono" :title="cert.fingerprintSha256">
              SHA-256: {{ shortFingerprint(cert.fingerprintSha256) }}
            </div>
          </div>
          <div class="item-actions">
            <button
              type="button"
              class="icon-btn danger-hover"
              :class="{ confirming: confirmDeleteCaId === cert.id }"
              :title="confirmDeleteCaId === cert.id ? 'Click again to remove CA' : 'Remove CA'"
              @click="handleDeleteCa(cert.id)"
            >
              <Trash2 :size="13" />
            </button>
          </div>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.net-tab {
  display: flex;
  flex-direction: column;
  gap: 16px;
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

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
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

.small-btn {
  height: 25px;
  padding: 0 9px;
  font-size: 11.5px;
}

.sec-note {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-app);
  border: 1px solid var(--border-subtle);
  font-size: 11.5px;
  color: var(--text-secondary);
  line-height: 1.4;
}

.sec-icon {
  color: var(--status-2xx);
  flex-shrink: 0;
  margin-top: 2px;
}

.proxy-form {
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-app);
  border: 1px solid var(--border-default);
}

.form-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.f-label {
  font-size: 11px;
  font-weight: 600;
  color: var(--text-secondary);
}

.saved-tag {
  font-weight: 500;
  color: var(--status-2xx);
}

.form-checks {
  display: flex;
  flex-wrap: wrap;
  gap: 14px;
}

.check-row {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 11.5px;
  color: var(--text-primary);
  cursor: pointer;
}

.form-actions {
  display: flex;
  justify-content: flex-end;
  gap: 6px;
}

.empty-box {
  padding: 12px;
  border-radius: var(--radius-sm);
  border: 1px dashed var(--border-subtle);
  text-align: center;
  font-size: 11.5px;
  color: var(--text-muted);
}

.item-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.item-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-app);
  border: 1px solid var(--border-subtle);
}

.item-main {
  flex: 1;
  min-width: 0;
}

.item-top {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}

.item-name {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.item-name.muted {
  color: var(--text-muted);
  text-decoration: line-through;
}

.item-sub {
  font-size: 11px;
  color: var(--text-muted);
  margin-top: 2px;
  word-break: break-all;
}

.badge {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 10px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
}

.badge-default {
  background: rgba(88, 166, 255, 0.16);
  color: var(--accent-primary);
}

.badge-vault {
  background: rgba(63, 185, 80, 0.14);
  color: var(--status-2xx);
}

.item-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  flex-shrink: 0;
}

.star-active {
  color: var(--status-3xx);
}

.danger-hover:hover,
.confirming {
  color: var(--danger-text);
  background: var(--danger-bg);
}
</style>
