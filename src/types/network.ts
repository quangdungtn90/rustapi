import type { AuthConfig, KeyValueItem } from "@/types/http";

export type ProxyScheme = "http" | "https" | "socks5" | "socks5h";

export interface ProxyProfile {
  id: string;
  name: string;
  scheme: ProxyScheme;
  host: string;
  port: number;
  username: string;
  hasPassword: boolean;
  noProxy: string;
  isDefault: boolean;
  enabled: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface SaveProxyProfileInput {
  id?: string | null;
  name: string;
  scheme: ProxyScheme;
  host: string;
  port: number;
  username: string;
  password?: string | null;
  clearPassword?: boolean;
  noProxy: string;
  isDefault: boolean;
  enabled: boolean;
}

export interface CaCertificateSummary {
  id: string;
  name: string;
  fingerprintSha256: string;
  certCount: number;
  enabled: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface WsPreset {
  id: string;
  name: string;
  url: string;
  queryParams: KeyValueItem[];
  headers: KeyValueItem[];
  auth: AuthConfig;
  subprotocols: string[];
  verifyTls: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface SaveWsPresetInput {
  id?: string | null;
  name: string;
  url: string;
  queryParams: KeyValueItem[];
  headers: KeyValueItem[];
  auth: AuthConfig;
  subprotocols: string[];
  verifyTls: boolean;
}
