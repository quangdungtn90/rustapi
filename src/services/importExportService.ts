import { invokeCommand } from "@/services/ipc";
import type {
  BackupResult,
  ExportCollectionReport,
  ExportEnvironmentReport,
  ImportCollectionReport,
  ImportEnvironmentReport,
  ImportHarReport,
  ImportOpenApiReport,
  RestoreResult,
} from "@/types/importExport";

export function importPostmanCollection(filePath: string): Promise<ImportCollectionReport> {
  return invokeCommand<ImportCollectionReport>("import_postman_collection", { filePath });
}

export function importOpenApiSpec(
  filePath: string,
  createEnvironment = true,
): Promise<ImportOpenApiReport> {
  return invokeCommand<ImportOpenApiReport>("import_openapi_spec", {
    filePath,
    createEnvironment,
  });
}

export function importHarFile(
  filePath: string,
  apiOnly = true,
): Promise<ImportHarReport> {
  return invokeCommand<ImportHarReport>("import_har_file", {
    filePath,
    apiOnly,
  });
}

export function exportPostmanCollection(
  collectionId: string,
  filePath: string,
): Promise<ExportCollectionReport> {
  return invokeCommand<ExportCollectionReport>("export_postman_collection", {
    collectionId,
    filePath,
  });
}

export function importPostmanEnvironment(filePath: string): Promise<ImportEnvironmentReport> {
  return invokeCommand<ImportEnvironmentReport>("import_postman_environment", { filePath });
}

export function exportPostmanEnvironment(
  environmentId: string,
  filePath: string,
): Promise<ExportEnvironmentReport> {
  return invokeCommand<ExportEnvironmentReport>("export_postman_environment", {
    environmentId,
    filePath,
  });
}

export function backupDatabase(filePath: string): Promise<BackupResult> {
  return invokeCommand<BackupResult>("backup_database", { filePath });
}

export function restoreDatabase(filePath: string): Promise<RestoreResult> {
  return invokeCommand<RestoreResult>("restore_database", { filePath });
}
