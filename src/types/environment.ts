export interface EnvironmentSummary {
  id: string;
  name: string;
  isActive: boolean;
  variableCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface EnvironmentVariableDto {
  id: string;
  environmentId: string;
  key: string;
  /** Always empty string when `isSecret` is true; real secret lives in Windows Credential Manager. */
  value: string;
  isSecret: boolean;
  hasSecret: boolean;
  enabled: boolean;
}

export interface EnvironmentDetail {
  id: string;
  name: string;
  isActive: boolean;
  variables: EnvironmentVariableDto[];
  createdAt: string;
  updatedAt: string;
}

export interface UpsertVariableInput {
  id?: string | null;
  key: string;
  /** Omit or pass `null` to preserve an existing secret value in Windows Credential Manager. */
  value?: string | null;
  isSecret: boolean;
  enabled: boolean;
}
