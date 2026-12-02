import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  deleteCaCertificate,
  deleteProxyProfile,
  deleteWsPreset,
  importCaCertificate,
  listCaCertificates,
  listProxyProfiles,
  listWsPresets,
  saveProxyProfile,
  saveWsPreset,
  setDefaultProxyProfile,
  toggleCaCertificate,
} from "@/services/networkService";
import type {
  CaCertificateSummary,
  ProxyProfile,
  SaveProxyProfileInput,
  SaveWsPresetInput,
  WsPreset,
} from "@/types/network";

export const useNetworkStore = defineStore("network", () => {
  const proxyProfiles = ref<ProxyProfile[]>([]);
  const caCertificates = ref<CaCertificateSummary[]>([]);
  const wsPresets = ref<WsPreset[]>([]);
  const loading = ref(false);
  const error = ref<string | null>(null);

  const defaultProxyProfile = computed<ProxyProfile | null>(() => {
    return proxyProfiles.value.find((p) => p.isDefault && p.enabled) ?? null;
  });

  const enabledCaCount = computed<number>(() => {
    return caCertificates.value.filter((c) => c.enabled).length;
  });

  async function load(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      const [proxies, certs, presets] = await Promise.all([
        listProxyProfiles(),
        listCaCertificates(),
        listWsPresets(),
      ]);
      proxyProfiles.value = proxies;
      caCertificates.value = certs;
      wsPresets.value = presets;
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    } finally {
      loading.value = false;
    }
  }

  async function saveProxy(input: SaveProxyProfileInput): Promise<ProxyProfile> {
    const saved = await saveProxyProfile(input);
    proxyProfiles.value = await listProxyProfiles();
    return saved;
  }

  async function setGlobalDefaultProxy(id: string | null): Promise<void> {
    await setDefaultProxyProfile(id);
    proxyProfiles.value = await listProxyProfiles();
  }

  async function removeProxy(id: string): Promise<void> {
    await deleteProxyProfile(id);
    proxyProfiles.value = proxyProfiles.value.filter((p) => p.id !== id);
  }

  async function importCa(filePath: string, name?: string): Promise<CaCertificateSummary> {
    const imported = await importCaCertificate(filePath, name ?? null);
    caCertificates.value = await listCaCertificates();
    return imported;
  }

  async function setCaEnabled(id: string, enabled: boolean): Promise<void> {
    const updated = await toggleCaCertificate(id, enabled);
    caCertificates.value = caCertificates.value.map((c) => (c.id === id ? updated : c));
  }

  async function removeCa(id: string): Promise<void> {
    await deleteCaCertificate(id);
    caCertificates.value = caCertificates.value.filter((c) => c.id !== id);
  }

  async function savePreset(input: SaveWsPresetInput): Promise<WsPreset> {
    const saved = await saveWsPreset(input);
    wsPresets.value = await listWsPresets();
    return saved;
  }

  async function removePreset(id: string): Promise<void> {
    await deleteWsPreset(id);
    wsPresets.value = wsPresets.value.filter((p) => p.id !== id);
  }

  return {
    proxyProfiles,
    caCertificates,
    wsPresets,
    loading,
    error,
    defaultProxyProfile,
    enabledCaCount,
    load,
    saveProxy,
    setGlobalDefaultProxy,
    removeProxy,
    importCa,
    setCaEnabled,
    removeCa,
    savePreset,
    removePreset,
  };
});
