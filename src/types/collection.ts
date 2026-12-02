import type {
  AuthConfig,
  HttpMethod,
  KeyValueItem,
  RequestBody,
  RequestSettings,
} from "@/types/http";

export interface Collection {
  id: string;
  name: string;
  description: string;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface Folder {
  id: string;
  collectionId: string;
  parentFolderId: string | null;
  name: string;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface SavedRequestSummary {
  id: string;
  collectionId: string;
  folderId: string | null;
  name: string;
  method: HttpMethod;
  url: string;
  sortOrder: number;
  updatedAt: string;
}

export interface SavedRequest {
  id: string;
  collectionId: string;
  folderId: string | null;
  name: string;
  method: HttpMethod;
  url: string;
  headers: KeyValueItem[];
  queryParams: KeyValueItem[];
  auth: AuthConfig;
  body: RequestBody;
  settings: RequestSettings;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface FolderTreeNode {
  folder: Folder;
  folders: FolderTreeNode[];
  requests: SavedRequestSummary[];
}

export interface CollectionTree {
  collection: Collection;
  folders: FolderTreeNode[];
  requests: SavedRequestSummary[];
}

export interface CreateCollectionInput {
  name: string;
  description?: string;
}

export interface UpdateCollectionInput {
  id: string;
  name: string;
  description?: string;
}

export interface CreateFolderInput {
  collectionId: string;
  parentFolderId?: string | null;
  name: string;
}

export interface UpdateFolderInput {
  id: string;
  name: string;
}

export interface MoveFolderInput {
  id: string;
  targetCollectionId: string;
  targetParentFolderId?: string | null;
  sortOrder?: number | null;
}

export interface SaveRequestInput {
  id?: string | null;
  collectionId: string;
  folderId?: string | null;
  name: string;
  method: HttpMethod;
  url: string;
  queryParams: KeyValueItem[];
  headers: KeyValueItem[];
  auth: AuthConfig;
  body: RequestBody;
  settings: RequestSettings;
}

export interface MoveRequestInput {
  id: string;
  targetCollectionId: string;
  targetFolderId?: string | null;
  sortOrder?: number | null;
}
