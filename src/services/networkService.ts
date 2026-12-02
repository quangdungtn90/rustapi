import { invokeCommand } from "@/services/ipc";
import type {
  CaCertificateSummary,
  ProxyProfile,
  SaveProxyProfileInput,
  SaveWsPresetInput,
  WsPreset,
} from "@/types/network";

export function listProxyProfiles(): Promise<ProxyProfile[]> {
  return invokeCommand<ProxyProfile[]>("list_proxy_profiles");
}

export function saveProxyProfile(input: SaveProxyProfileInput): Promise<ProxyProfile> {
  return invokeCommand<ProxyProfile>("save_proxy_profile", { input });
}

export function setDefaultProxyProfile(id: string | null): Promise<void> {
  return invokeCommand<void>("set_default_proxy_profile", { id });
}

export function deleteProxyProfile(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_proxy_profile", { id });
}

export function listCaCertificates(): Promise<CaCertificateSummary[]> {
  return invokeCommand<CaCertificateSummary[]>("list_ca_certificates");
}

export function importCaCertificate(
  filePath: string,
  name?: string | null,
): Promise<CaCertificateSummary> {
  return invokeCommand<CaCertificateSummary>("import_ca_certificate", {
    filePath,
    name: name ?? null,
  });
}

export function toggleCaCertificate(
  id: string,
  enabled: boolean,
): Promise<CaCertificateSummary> {
  return invokeCommand<CaCertificateSummary>("toggle_ca_certificate", { id, enabled });
}

export function deleteCaCertificate(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_ca_certificate", { id });
}

export function listWsPresets(): Promise<WsPreset[]> {
  return invokeCommand<WsPreset[]>("list_ws_presets");
}

export function saveWsPreset(input: SaveWsPresetInput): Promise<WsPreset> {
  return invokeCommand<WsPreset>("save_ws_preset", { input });
}

export function deleteWsPreset(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_ws_preset", { id });
}
