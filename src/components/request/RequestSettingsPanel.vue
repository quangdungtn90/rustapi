<script setup lang="ts">
import { computed } from "vue";
import { ShieldAlert, ShieldCheck } from "@lucide/vue";
import AppNumberInput from "@/components/common/AppNumberInput.vue";
import AppSelect, { type SelectOption } from "@/components/common/AppSelect.vue";
import AppSwitch from "@/components/common/AppSwitch.vue";
import { useNetworkStore } from "@/stores/useNetworkStore";
import { useSettingsStore } from "@/stores/useSettingsStore";
import { useTabsStore } from "@/stores/useTabsStore";
import type { ProxyMode } from "@/types/http";

const tabsStore = useTabsStore();
const settingsStore = useSettingsStore();
const networkStore = useNetworkStore();

const tab = computed(() => tabsStore.activeTab);

const effectiveVerifyTls = computed(
  () => tab.value.settings.verifyTls ?? settingsStore.settings.verifyTls,
);

const effectiveProxyMode = computed<ProxyMode>(() => {
  if (tab.value.settings.proxyMode) return tab.value.settings.proxyMode;
  return tab.value.settings.proxyUrl ? "custom" : "inherit";
});

const proxyModeOptions = computed<SelectOption[]>(() => [
  { value: "inherit", label: "Inherit Global Default" },
  { value: "direct", label: "Direct (No Proxy)" },
  {
    value: "profile",
    label: "Saved Profile",
    disabled: networkStore.proxyProfiles.length === 0,
  },
  { value: "custom", label: "Custom URL" },
]);

const proxyProfileOptions = computed<SelectOption[]>(() =>
  networkStore.proxyProfiles.map((p) => ({
    value: p.id,
    label: p.name,
    description: `${p.scheme}://${p.host}:${p.port}`,
  })),
);

function setProxyMode(mode: ProxyMode): void {
  tab.value.settings.proxyMode = mode;
  if (mode === "profile" && !tab.value.settings.proxyProfileId) {
    tab.value.settings.proxyProfileId = networkStore.proxyProfiles[0]?.id ?? null;
  }
  if (mode !== "custom") {
    tab.value.settings.proxyUrl = null;
  }
  tabsStore.markDirty(tab.value.id);
}

function onTimeoutChange(val: number | null): void {
  tab.value.settings.timeoutMs = val === null ? null : Math.round(val);
  tabsStore.markDirty(tab.value.id);
}

function onMaxRedirectsChange(val: number | null): void {
  tab.value.settings.maxRedirects = val === null ? null : Math.round(val);
  tabsStore.markDirty(tab.value.id);
}

function onPreviewMbChange(val: number | null): void {
  tab.value.settings.maxPreviewBytes =
    val === null || val <= 0 ? null : Math.round(val * 1024 * 1024);
  tabsStore.markDirty(tab.value.id);
}

const previewMbValue = computed<number | null>(() => {
  const bytes = tab.value.settings.maxPreviewBytes;
  if (bytes === null || bytes === undefined) return null;
  return Number((bytes / (1024 * 1024)).toFixed(2));
});
</script>

<template>
  <div class="settings-panel">
    <div class="setting-row">
      <div class="setting-meta">
        <div class="setting-title">Request Timeout (ms)</div>
        <div class="setting-desc">
          Default: {{ settingsStore.settings.defaultTimeoutMs }} ms (100 – 300,000 ms)
        </div>
      </div>
      <div class="num-input-wrap">
        <AppNumberInput
          :model-value="tab.settings.timeoutMs ?? null"
          :min="100"
          :max="300000"
          :step="500"
          nullable
          suffix="ms"
          :placeholder="String(settingsStore.settings.defaultTimeoutMs)"
          aria-label="Request Timeout (ms)"
          @update:model-value="onTimeoutChange"
        />
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-meta">
        <div class="setting-title">Automatic Cookie Jar</div>
        <div class="setting-desc">
          Automatically send matching domain cookies and save <code>Set-Cookie</code> headers to SQLite.
        </div>
      </div>
      <div class="toggle-label">
        <AppSwitch
          :model-value="tab.settings.useCookieJar ?? true"
          aria-label="Automatic Cookie Jar"
          @update:model-value="
            tab.settings.useCookieJar = $event;
            tabsStore.markDirty(tab.id);
          "
        />
        <span>{{ (tab.settings.useCookieJar ?? true) ? "Enabled" : "Disabled" }}</span>
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-meta">
        <div class="setting-title">Follow Redirects</div>
        <div class="setting-desc">
          Automatically follows 3xx responses while stripping credentials across origins.
        </div>
      </div>
      <div class="toggle-label">
        <AppSwitch
          :model-value="tab.settings.followRedirects"
          aria-label="Follow Redirects"
          @update:model-value="
            tab.settings.followRedirects = $event;
            tabsStore.markDirty(tab.id);
          "
        />
        <span>{{ tab.settings.followRedirects ? "Enabled" : "Disabled" }}</span>
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-meta">
        <div class="setting-title">Max Redirects</div>
        <div class="setting-desc">
          Default: {{ settingsStore.settings.maxRedirects }} hops (max 50)
        </div>
      </div>
      <div class="num-input-wrap">
        <AppNumberInput
          :model-value="tab.settings.maxRedirects ?? null"
          :min="0"
          :max="50"
          :step="1"
          nullable
          suffix="hops"
          :disabled="!tab.settings.followRedirects"
          :placeholder="String(settingsStore.settings.maxRedirects)"
          aria-label="Max Redirects"
          @update:model-value="onMaxRedirectsChange"
        />
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-meta">
        <div class="setting-title">TLS Certificate Verification</div>
        <div class="setting-desc">
          Enabled by default. Only disable temporarily for self-signed local certificates.
        </div>
      </div>
      <div class="toggle-label">
        <AppSwitch
          :model-value="effectiveVerifyTls"
          aria-label="TLS Certificate Verification"
          @update:model-value="
            tab.settings.verifyTls = $event;
            tabsStore.markDirty(tab.id);
          "
        />
        <span>{{ effectiveVerifyTls ? "Verified (Recommended)" : "Disabled (Insecure)" }}</span>
      </div>
    </div>

    <div v-if="!effectiveVerifyTls" class="tls-warning">
      <ShieldAlert :size="14" />
      <span>
        TLS verification is disabled for this tab. Invalid or untrusted certificates will be accepted.
      </span>
    </div>

    <div v-else-if="networkStore.enabledCaCount > 0" class="ca-info">
      <ShieldCheck :size="14" />
      <span>
        {{ networkStore.enabledCaCount }} enabled Custom CA certificate{{
          networkStore.enabledCaCount === 1 ? "" : "s"
        }}
        merged with Windows system trust store (Settings → Network &amp; TLS).
      </span>
    </div>

    <div class="setting-row">
      <div class="setting-meta">
        <div class="setting-title">Max Response Preview (MiB)</div>
        <div class="setting-desc">
          Protects RAM by capping in-memory preview (default
          {{ (settingsStore.settings.maxPreviewBytes / (1024 * 1024)).toFixed(0) }} MiB).
        </div>
      </div>
      <div class="num-input-wrap">
        <AppNumberInput
          :model-value="previewMbValue"
          :step="0.5"
          :min="0.1"
          :max="20"
          nullable
          suffix="MiB"
          :placeholder="(settingsStore.settings.maxPreviewBytes / (1024 * 1024)).toFixed(0)"
          aria-label="Max Response Preview (MiB)"
          @update:model-value="onPreviewMbChange"
        />
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-meta">
        <div class="setting-title">Proxy Configuration</div>
        <div class="setting-desc">
          <template v-if="effectiveProxyMode === 'inherit'">
            Uses Global Default:
            <strong>
              {{
                networkStore.defaultProxyProfile
                  ? `${networkStore.defaultProxyProfile.name} (${networkStore.defaultProxyProfile.scheme}://${networkStore.defaultProxyProfile.host}:${networkStore.defaultProxyProfile.port})`
                  : "Direct connection"
              }}
            </strong>
          </template>
          <template v-else-if="effectiveProxyMode === 'direct'">
            Bypasses any global default proxy for this request.
          </template>
          <template v-else-if="effectiveProxyMode === 'profile'">
            Select a saved profile from Settings → Network &amp; TLS.
          </template>
          <template v-else>
            Custom URL (e.g. http://127.0.0.1:8888 or socks5h://127.0.0.1:1080)
          </template>
        </div>
      </div>
      <div class="proxy-controls">
        <div class="proxy-mode-select">
          <AppSelect
            :model-value="effectiveProxyMode"
            :options="proxyModeOptions"
            aria-label="Proxy Mode"
            @update:model-value="setProxyMode($event as ProxyMode)"
          />
        </div>

        <div v-if="effectiveProxyMode === 'profile'" class="proxy-input">
          <AppSelect
            :model-value="tab.settings.proxyProfileId ?? ''"
            :options="proxyProfileOptions"
            placeholder="Select proxy profile..."
            aria-label="Saved Proxy Profile"
            @update:model-value="
              tab.settings.proxyProfileId = $event || null;
              tabsStore.markDirty(tab.id);
            "
          />
        </div>

        <input
          v-else-if="effectiveProxyMode === 'custom'"
          type="text"
          class="input proxy-input mono"
          :value="tab.settings.proxyUrl ?? ''"
          placeholder="http://127.0.0.1:8888"
          spellcheck="false"
          @input="
            tab.settings.proxyUrl = ($event.target as HTMLInputElement).value.trim() || null;
            tabsStore.markDirty(tab.id);
          "
        />
      </div>
    </div>
  </div>
</template>

<style scoped>
.settings-panel {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 10px 14px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--border-subtle);
}

.setting-meta {
  min-width: 0;
}

.setting-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.setting-desc {
  font-size: 11.5px;
  color: var(--text-secondary);
}

.num-input-wrap {
  width: 132px;
  flex-shrink: 0;
}

.proxy-controls {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 6px;
}

.proxy-mode-select {
  width: 240px;
}

.proxy-input {
  width: 240px;
}

.ca-info {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  background: rgba(63, 185, 80, 0.1);
  border: 1px solid rgba(63, 185, 80, 0.3);
  color: var(--status-2xx);
  font-size: 11.5px;
}

.toggle-label {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-primary);
  cursor: pointer;
  white-space: nowrap;
}

.tls-warning {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  background: var(--warning-bg);
  border: 1px solid var(--warning-border);
  color: var(--warning-text);
  font-size: 12px;
}
</style>
