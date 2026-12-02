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
