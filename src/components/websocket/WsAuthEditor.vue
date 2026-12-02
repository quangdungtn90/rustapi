<script setup lang="ts">
import { ref, watch } from "vue";
import { Eye, EyeOff, ShieldCheck } from "@lucide/vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import KeyValueTable from "@/components/request/KeyValueTable.vue";
import { createKeyValueRow, type KeyValueRow } from "@/composables/useQuerySync";
import type { ApiKeyLocation, AuthConfig } from "@/types/http";

type AuthType = AuthConfig["type"];

const props = defineProps<{
  sessionKey: string;
  modelValue: AuthConfig;
}>();

const emit = defineEmits<{
  "update:modelValue": [value: AuthConfig];
}>();

const showSecret = ref(false);
const customRows = ref<KeyValueRow[]>([createKeyValueRow()]);
let syncingRows = false;

watch(
  () => [props.sessionKey, props.modelValue.type],
  () => {
    if (syncingRows) return;
    showSecret.value = false;
    if (props.modelValue.type === "customHeaders") {
      customRows.value = [
        ...props.modelValue.headers.map((h) => createKeyValueRow(h.key, h.value, h.enabled)),
        createKeyValueRow(),
      ];
    } else {
      customRows.value = [createKeyValueRow()];
    }
  },
  { immediate: true },
);

const AUTH_OPTIONS: SelectOption[] = [
  { value: "none", label: "No Auth" },
  { value: "bearer", label: "Bearer Token" },
  { value: "basic", label: "Basic Auth" },
  { value: "apiKey", label: "API Key" },
  { value: "customHeaders", label: "Custom Headers" },
];

const WS_API_KEY_LOC_OPTIONS: SelectOption[] = [
  { value: "header", label: "Handshake Header" },
  { value: "query", label: "Query Param" },
];

function setAuthType(nextType: AuthType): void {
  if (props.modelValue.type === nextType) return;
  showSecret.value = false;
  switch (nextType) {
    case "none":
      emit("update:modelValue", { type: "none" });
      break;
    case "bearer":
      emit("update:modelValue", { type: "bearer", token: "" });
      break;
    case "basic":
      emit("update:modelValue", { type: "basic", username: "", password: "" });
      break;
    case "apiKey":
      emit("update:modelValue", {
        type: "apiKey",
        key: "X-API-Key",
        value: "",
        addTo: "header",
      });
      break;
    case "customHeaders":
      customRows.value = [createKeyValueRow()];
      emit("update:modelValue", { type: "customHeaders", headers: [] });
      break;
  }
}

function updateCustomHeaders(rows: KeyValueRow[]): void {
  syncingRows = true;
  customRows.value = rows;
  emit("update:modelValue", {
    type: "customHeaders",
    headers: rows
      .filter((r) => r.key.trim() !== "")
      .map(({ key, value, enabled }) => ({ key, value, enabled })),
  });
  syncingRows = false;
}
</script>

<template>
  <div class="ws-auth">
    <div class="ws-auth-bar">
      <label class="type-label" for="ws-auth-type">Handshake Auth</label>
      <div class="type-select">
        <AppSelect
          id="ws-auth-type"
          :model-value="modelValue.type"
          :options="AUTH_OPTIONS"
          @update:model-value="setAuthType($event as AuthType)"
        />
      </div>
    </div>

    <div v-if="modelValue.type === 'none'" class="empty-auth">
      No handshake authentication configured.
    </div>

    <div v-else-if="modelValue.type === 'customHeaders'" class="custom-wrap">
      <KeyValueTable
        :rows="customRows"
        key-placeholder="Auth Header"
        value-placeholder="Value or {{secret_var}}"
        @update:rows="updateCustomHeaders"
      />
    </div>

    <div v-else class="auth-form">
      <div class="hint">
        <ShieldCheck :size="13" class="sec-icon" />
        <span>
          Injected during the Rust WebSocket Upgrade handshake. Supports
          <code v-pre>{{variables}}</code> from the active Environment.
        </span>
      </div>

      <template v-if="modelValue.type === 'bearer'">
        <div class="field-row">
          <label class="field-label">Token</label>
          <div class="secret-wrap">
            <input
              :type="showSecret ? 'text' : 'password'"
              class="input mono flex-1"
              :value="modelValue.token"
              placeholder="{{ws_token}}"
              spellcheck="false"
              @input="
                emit('update:modelValue', {
                  type: 'bearer',
                  token: ($event.target as HTMLInputElement).value,
                })
              "
            />
            <button type="button" class="icon-btn" @click="showSecret = !showSecret">
              <EyeOff v-if="showSecret" :size="14" />
              <Eye v-else :size="14" />
            </button>
          </div>
        </div>
      </template>

      <template v-else-if="modelValue.type === 'basic'">
        <div class="field-row">
          <label class="field-label">Username</label>
          <input
            type="text"
            class="input mono"
            :value="modelValue.username"
            placeholder="username"
            spellcheck="false"
            @input="
              emit('update:modelValue', {
                type: 'basic',
                username: ($event.target as HTMLInputElement).value,
                password: modelValue.password,
              })
            "
          />
        </div>
        <div class="field-row">
          <label class="field-label">Password</label>
          <div class="secret-wrap">
            <input
              :type="showSecret ? 'text' : 'password'"
              class="input mono flex-1"
              :value="modelValue.password"
              placeholder="password or {{ws_password}}"
              spellcheck="false"
              @input="
                emit('update:modelValue', {
                  type: 'basic',
                  username: modelValue.username,
                  password: ($event.target as HTMLInputElement).value,
                })
              "
            />
            <button type="button" class="icon-btn" @click="showSecret = !showSecret">
              <EyeOff v-if="showSecret" :size="14" />
              <Eye v-else :size="14" />
            </button>
          </div>
        </div>
      </template>

      <template v-else-if="modelValue.type === 'apiKey'">
        <div class="field-row">
          <label class="field-label">Key Name</label>
          <input
            type="text"
            class="input mono"
            :value="modelValue.key"
            placeholder="X-API-Key"
            spellcheck="false"
            @input="
              emit('update:modelValue', {
                ...modelValue,
                key: ($event.target as HTMLInputElement).value,
              })
            "
          />
        </div>
        <div class="field-row">
          <label class="field-label">Value</label>
          <div class="secret-wrap">
            <input
              :type="showSecret ? 'text' : 'password'"
              class="input mono flex-1"
              :value="modelValue.value"
              placeholder="{{api_key}}"
              spellcheck="false"
              @input="
                emit('update:modelValue', {
                  ...modelValue,
                  value: ($event.target as HTMLInputElement).value,
                })
              "
            />
            <button type="button" class="icon-btn" @click="showSecret = !showSecret">
              <EyeOff v-if="showSecret" :size="14" />
              <Eye v-else :size="14" />
            </button>
          </div>
        </div>
        <div class="field-row">
          <label class="field-label">Add To</label>
          <div class="loc-select">
            <AppSelect
              :model-value="modelValue.addTo"
              :options="WS_API_KEY_LOC_OPTIONS"
              @update:model-value="
                emit('update:modelValue', {
                  ...modelValue,
                  addTo: $event as ApiKeyLocation,
                })
              "
            />
          </div>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.ws-auth {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.ws-auth-bar {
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
}

.type-select {
  height: 26px;
  min-width: 150px;
}

.empty-auth {
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 1;
  font-size: 12.5px;
  color: var(--text-muted);
}

.custom-wrap {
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
  gap: 10px;
  max-width: 560px;
}

.hint {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  padding: 7px 10px;
  font-size: 11.5px;
  color: var(--text-secondary);
  background: var(--bg-surface);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
}

.sec-icon {
  color: var(--status-2xx);
  flex-shrink: 0;
  margin-top: 1px;
}

.field-row {
  display: grid;
  grid-template-columns: 100px 1fr;
  align-items: center;
  gap: 10px;
}

.field-label {
  font-size: 12px;
  color: var(--text-secondary);
}

.secret-wrap {
  display: flex;
  align-items: center;
  gap: 4px;
}

.flex-1 {
  flex: 1;
  min-width: 0;
}

.loc-select {
  width: 170px;
}
</style>
