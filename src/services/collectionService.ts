import { Channel } from "@tauri-apps/api/core";
import { invokeCommand } from "@/services/ipc";
import type {
  Collection,
  CollectionTree,
  CreateCollectionInput,
  CreateFolderInput,
  Folder,
  MoveFolderInput,
  MoveRequestInput,
  SavedRequest,
  SaveRequestInput,
  UpdateCollectionInput,
  UpdateFolderInput,
} from "@/types/collection";

export function getCollectionsTree(): Promise<CollectionTree[]> {
  return invokeCommand<CollectionTree[]>("get_collections_tree");
}

export function createCollection(input: CreateCollectionInput): Promise<Collection> {
  return invokeCommand<Collection>("create_collection", { input });
}

export function updateCollection(input: UpdateCollectionInput): Promise<Collection> {
  return invokeCommand<Collection>("update_collection", { input });
}

export function deleteCollection(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_collection", { id });
}

export function createFolder(input: CreateFolderInput): Promise<Folder> {
  return invokeCommand<Folder>("create_folder", { input });
}

export function updateFolder(input: UpdateFolderInput): Promise<Folder> {
  return invokeCommand<Folder>("update_folder", { input });
}

export function moveFolder(input: MoveFolderInput): Promise<Folder> {
  return invokeCommand<Folder>("move_folder", { input });
}

export function deleteFolder(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_folder", { id });
}

export function getSavedRequest(id: string): Promise<SavedRequest> {
  return invokeCommand<SavedRequest>("get_saved_request", { id });
}

export function saveRequest(input: SaveRequestInput): Promise<SavedRequest> {
  return invokeCommand<SavedRequest>("save_request", { input });
}

export function moveRequest(input: MoveRequestInput): Promise<SavedRequest> {
  return invokeCommand<SavedRequest>("move_request", { input });
}

export function duplicateRequest(id: string): Promise<SavedRequest> {
  return invokeCommand<SavedRequest>("duplicate_request", { id });
}

export function deleteSavedRequest(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_saved_request", { id });
}

export interface RunCollectionInput {
  runId?: string | null;
  collectionId: string;
  folderId?: string | null;
  iterations?: number;
  delayMs?: number;
  stopOnFailure?: boolean;
}

export interface RunnerStepResult {
  iteration: number;
  index: number;
  totalSteps: number;
  requestId: string;
  requestName: string;
  method: string;
  url: string;
  statusCode: number | null;
  durationMs: number;
  assertionsPassed: number;
  assertionsTotal: number;
  extractedCount: number;
  passed: boolean;
  error: string | null;
}

export interface RunnerSummary {
  runId: string;
  totalSteps: number;
  passedSteps: number;
  failedSteps: number;
  totalAssertions: number;
  passedAssertions: number;
  totalMs: number;
  cancelled: boolean;
  steps: RunnerStepResult[];
}

export type RunnerProgressEvent =
  | { type: "started"; runId: string; totalSteps: number; iterations: number }
  | { type: "stepCompleted"; runId: string; step: RunnerStepResult }
  | { type: "completed"; runId: string; summary: RunnerSummary }
  | { type: "cancelled"; runId: string; completedSteps: number };

export function runCollectionBatch(
  input: RunCollectionInput,
  onEvent?: (event: RunnerProgressEvent) => void,
): Promise<RunnerSummary> {
  const channel = new Channel<RunnerProgressEvent>();
  channel.onmessage = onEvent ?? (() => {});
  return invokeCommand<RunnerSummary>("run_collection_batch", {
    input,
    onEvent: channel,
  });
}

export function cancelCollectionRun(runId: string): Promise<boolean> {
  return invokeCommand<boolean>("cancel_collection_run", { runId });
}
