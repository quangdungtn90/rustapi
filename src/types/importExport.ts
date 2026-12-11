export interface ImportCollectionReport {
  collectionId: string;
  collectionName: string;
  foldersImported: number;
  requestsImported: number;
  warnings: string[];
}

export interface ImportOpenApiReport {
  collectionId: string;
  collectionName: string;
  specVersion: string;
  foldersImported: number;
  requestsImported: number;
  environmentId: string | null;
  environmentName: string | null;
  warnings: string[];
}

export interface ImportHarReport {
  collectionId: string;
  collectionName: string;
  foldersImported: number;
  requestsImported: number;
  totalEntries: number;
  filteredOutCount: number;
  duplicatesSkipped: number;
  warnings: string[];
}

export interface ExportCollectionReport {
  filePath: string;
  collectionName: string;
  folderCount: number;
  requestCount: number;
}

export interface ImportEnvironmentReport {
  environmentId: string;
  environmentName: string;
  variablesImported: number;
  secretVariablesImported: number;
  warnings: string[];
}

export interface ExportEnvironmentReport {
  filePath: string;
  environmentName: string;
  variableCount: number;
  omittedSecretCount: number;
}

export interface BackupResult {
  filePath: string;
  bytesWritten: number;
  createdAt: string;
}

export interface RestoreResult {
  restoredFrom: string;
  safetyBackupPath: string;
  restoredAt: string;
}
