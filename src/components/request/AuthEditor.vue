<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Eye, EyeOff, ShieldCheck } from "@lucide/vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import KeyValueTable from "@/components/request/KeyValueTable.vue";
import { createKeyValueRow, type KeyValueRow } from "@/composables/useQuerySync";
import { useTabsStore } from "@/stores/useTabsStore";
import type { ApiKeyLocation, AuthConfig } from "@/types/http";

type AuthType = AuthConfig["type"];

const tabsStore = useTabsStore();
const tab = computed(() => tabsStore.activeTab);

const showSecret = ref(false);
const customRows = ref<KeyValueRow[]>([createKeyValueRow()]);
let syncingLocalCustomRows = false;

watch(
  () => [tab.value.id, tab.value.requestId, tab.value.auth.type],
  () => {
    if (syncingLocalCustomRows) return;
    showSecret.value = false;
    if (tab.value.auth.type === "customHeaders") {
      const existing = tab.value.auth.headers.map((h) =>
        createKeyValueRow(h.key, h.value, h.enabled),
      );
      customRows.value = [...existing, createKeyValueRow()];
    } else {
      customRows.value = [createKeyValueRow()];
    }
  },
  { immediate: true },
);

const AUTH_OPTIONS: SelectOption[] = [
  { value: "none", label: "No Auth" },
  { value: "inherit", label: "Inherit from Parent" },
  { value: "bearer", label: "Bearer Token" },
  { value: "basic", label: "Basic Auth" },
  { value: "apiKey", label: "API Key" },
  { value: "customHeaders", label: "Custom Headers" },
];

const API_KEY_LOC_OPTIONS: SelectOption[] = [
  { value: "header", label: "Header" },
  { value: "query", label: "Query Params" },
];

function setAuthType(nextType: AuthType): void {
  if (tab.value.auth.type === nextType) return;
  showSecret.value = false;
  switch (nextType) {
    case "none":
      tab.value.auth = { type: "none" };
      break;
    case "inherit":
      tab.value.auth = { type: "inherit" };
      break;
    case "bearer":
      tab.value.auth = { type: "bearer", token: "" };
      break;
    case "basic":
      tab.value.auth = { type: "basic", username: "", password: "" };
      break;
    case "apiKey":
      tab.value.auth = { type: "apiKey", key: "X-API-Key", value: "", addTo: "header" };
      break;
    case "customHeaders":
      tab.value.auth = { type: "customHeaders", headers: [] };
      customRows.value = [createKeyValueRow()];
      break;
  }
  tabsStore.markDirty(tab.value.id);
}

function updateBearerToken(token: string): void {
  tab.value.auth = { type: "bearer", token };
  tabsStore.markDirty(tab.value.id);
}

function updateBasic(field: "username" | "password", val: string): void {
  const current =
    tab.value.auth.type === "basic" ? tab.value.auth : { username: "", password: "" };
  tab.value.auth = {
    type: "basic",
    username: field === "username" ? val : current.username,
    password: field === "password" ? val : current.password,
  };
  tabsStore.markDirty(tab.value.id);
}

function updateApiKey(patch: Partial<{ key: string; value: string; addTo: ApiKeyLocation }>): void {
  const current =
    tab.value.auth.type === "apiKey"
      ? tab.value.auth
      : { key: "X-API-Key", value: "", addTo: "header" as ApiKeyLocation };
  tab.value.auth = {
    type: "apiKey",
    key: patch.key ?? current.key,
    value: patch.value ?? current.value,
    addTo: patch.addTo ?? current.addTo,
  };
  tabsStore.markDirty(tab.value.id);
}

function updateCustomHeaders(rows: KeyValueRow[]): void {
  syncingLocalCustomRows = true;
  customRows.value = rows;
  tab.value.auth = {
    type: "customHeaders",
    headers: rows
      .filter((r) => r.key.trim() !== "")
      .map(({ key, value, enabled }) => ({ key, value, enabled })),
  };
  tabsStore.markDirty(tab.value.id);
  syncingLocalCustomRows = false;
}

const previewLine = computed<string | null>(() => {
  const auth = tab.value.auth;
  switch (auth.type) {
    case "none":
      return null;
    case "inherit":
      return "Inherits auth from parent Folder or Collection";
    case "bearer":
      return auth.token.trim()
        ? "Header: Authorization: Bearer ••••••••"
        : "Header: Authorization: Bearer <token>";
    case "basic":
      return `Header: Authorization: Basic Base64(${auth.username || "<username>"}:••••)`;
    case "apiKey": {
      const k = auth.key.trim() || "<key>";
      return auth.addTo === "header"
        ? `Header: ${k}: ••••••••`
        : `Query Param: ?${k}=••••••••`;
    }
    case "customHeaders": {
      const activeCount = auth.headers.filter((h) => h.enabled && h.key.trim() !== "").length;
      return `Injects ${activeCount} custom sensitive header(s)`;
    }
  }
});
</script>

<template>
  <div class="auth-editor">
    <div class="auth-toolbar">
      <label class="type-label" for="auth-type-select">Auth Type</label>
      <div class="type-select">
        <AppSelect
          id="auth-type-select"
          :model-value="tab.auth.type"
          :options="AUTH_OPTIONS"
          @update:model-value="setAuthType($event as AuthType)"
        />
      </div>

      <span v-if="previewLine" class="preview-pill mono truncate" :title="previewLine">
        {{ previewLine }}
      </span>
    </div>

    <div v-if="tab.auth.type === 'none'" class="empty-auth">
      This request does not use an authentication helper.
    </div>

    <div v-else-if="tab.auth.type === 'inherit'" class="empty-auth">
      This request inherits authentication from its parent Folder or Collection when executed.
      Right-click any Collection or Folder in the sidebar → <strong>Edit Auth...</strong> to configure it.
    </div>

    <div v-else-if="tab.auth.type === 'customHeaders'" class="custom-headers-wrap">
      <div class="security-hint">
        <ShieldCheck :size="13" class="sec-icon" />
        <span>
          Supports <code v-pre>{{variables}}</code>. Custom auth headers are redacted from logs &amp;
          history and stripped automatically on cross-origin redirects.
        </span>
      </div>
      <KeyValueTable
        :rows="customRows"
        key-placeholder="Auth Header"
        value-placeholder="Value or {{secret_var}}"
        @update:rows="updateCustomHeaders"
      />
    </div>

    <div v-else class="auth-form">
      <div class="security-hint">
        <ShieldCheck :size="13" class="sec-icon" />
        <span>
          Supports <code v-pre>{{variables}}</code> from the active Environment. Credentials are
          redacted from logs &amp; history and stripped automatically on cross-origin redirects.
        </span>
      </div>

      <!-- Bearer Token -->
      <template v-if="tab.auth.type === 'bearer'">
        <div class="field-row">
          <label class="field-label" for="auth-bearer-token">Token</label>
          <div class="secret-input-wrap">
            <input
              id="auth-bearer-token"
              :type="showSecret ? 'text' : 'password'"
              class="input mono secret-input"
              :value="tab.auth.token"
              placeholder="e.g. {{api_token}}"
              spellcheck="false"
              autocomplete="off"
              @input="updateBearerToken(($event.target as HTMLInputElement).value)"
            />
            <button
              type="button"
              class="icon-btn"
              :title="showSecret ? 'Hide token' : 'Show token'"
              @click="showSecret = !showSecret"
            >
              <EyeOff v-if="showSecret" :size="14" />
              <Eye v-else :size="14" />
            </button>
          </div>
        </div>
      </template>

      <!-- Basic Auth -->
      <template v-else-if="tab.auth.type === 'basic'">
        <div class="field-row">
          <label class="field-label" for="auth-basic-user">Username</label>
          <input
            id="auth-basic-user"
            type="text"
            class="input mono"
            :value="tab.auth.username"
            placeholder="username or {{basic_user}}"
            spellcheck="false"
            autocomplete="off"
            @input="updateBasic('username', ($event.target as HTMLInputElement).value)"
          />
        </div>

        <div class="field-row">
          <label class="field-label" for="auth-basic-pass">Password</label>
          <div class="secret-input-wrap">
            <input
              id="auth-basic-pass"
              :type="showSecret ? 'text' : 'password'"
              class="input mono secret-input"
              :value="tab.auth.password"
              placeholder="password or {{basic_password}}"
              spellcheck="false"
              autocomplete="off"
              @input="updateBasic('password', ($event.target as HTMLInputElement).value)"
            />
            <button
              type="button"
              class="icon-btn"
              :title="showSecret ? 'Hide password' : 'Show password'"
              @click="showSecret = !showSecret"
            >
              <EyeOff v-if="showSecret" :size="14" />
              <Eye v-else :size="14" />
            </button>
          </div>
        </div>
      </template>

      <!-- API Key -->
      <template v-else-if="tab.auth.type === 'apiKey'">
        <div class="field-row">
          <label class="field-label" for="auth-apikey-key">Key Name</label>
          <input
            id="auth-apikey-key"
            type="text"
            class="input mono"
            :value="tab.auth.key"
            placeholder="X-API-Key"
            spellcheck="false"
            @input="updateApiKey({ key: ($event.target as HTMLInputElement).value })"
          />
        </div>

        <div class="field-row">
          <label class="field-label" for="auth-apikey-val">Value</label>
          <div class="secret-input-wrap">
            <input
              id="auth-apikey-val"
              :type="showSecret ? 'text' : 'password'"
              class="input mono secret-input"
              :value="tab.auth.value"
              placeholder="{{api_key}}"
              spellcheck="false"
              autocomplete="off"
              @input="updateApiKey({ value: ($event.target as HTMLInputElement).value })"
            />
            <button
              type="button"
              class="icon-btn"
              :title="showSecret ? 'Hide value' : 'Show value'"
              @click="showSecret = !showSecret"
            >
              <EyeOff v-if="showSecret" :size="14" />
              <Eye v-else :size="14" />
            </button>
          </div>
        </div>

        <div class="field-row">
          <label class="field-label" for="auth-apikey-loc">Add To</label>
          <div class="loc-select">
            <AppSelect
              id="auth-apikey-loc"
              :model-value="tab.auth.addTo"
              :options="API_KEY_LOC_OPTIONS"
              @update:model-value="updateApiKey({ addTo: $event as ApiKeyLocation })"
            />
          </div>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.auth-editor {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.auth-toolbar {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 12px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface);
  flex-shrink: 0;
}

.type-label {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary);
  white-space: nowrap;
}

.type-select {
  height: 26px;
  min-width: 150px;
}

.preview-pill {
  margin-left: auto;
  font-size: 11px;
  color: var(--text-secondary);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
  padding: 2px 8px;
  max-width: 320px;
}

.empty-auth {
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 1;
  color: var(--text-muted);
  font-size: 12.5px;
}

.custom-headers-wrap {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.auth-form {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  max-width: 560px;
}

.security-hint {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  padding: 7px 10px;
  font-size: 11.5px;
  color: var(--text-secondary);
  background: var(--bg-surface);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
  line-height: 1.4;
}

.custom-headers-wrap .security-hint {
  border-radius: 0;
  border-left: none;
  border-right: none;
  border-top: none;
}

.sec-icon {
  color: var(--status-2xx);
  flex-shrink: 0;
  margin-top: 2px;
}

.field-row {
  display: grid;
  grid-template-columns: 110px 1fr;
  align-items: center;
  gap: 10px;
}

.field-label {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
}

.secret-input-wrap {
  display: flex;
  align-items: center;
  gap: 4px;
}

.secret-input {
  flex: 1;
  min-width: 0;
}

.loc-select {
  width: 160px;
}
</style>
