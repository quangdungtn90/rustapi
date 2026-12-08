import type {
  AuthConfig,
  HttpMethod,
  KeyValueItem,
  PostResponseConfig,
  RequestBody,
  RequestSettings,
} from "@/types/http";

export interface Collection {
  id: string;
  name: string;
  description: string;
  auth?: AuthConfig;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface Folder {
  id: string;
  collectionId: string;
  parentFolderId: string | null;
  name: string;
  auth?: AuthConfig;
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
  postResponse?: PostResponseConfig;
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
  auth?: AuthConfig;
}

export interface CreateFolderInput {
  collectionId: string;
  parentFolderId?: string | null;
  name: string;
}

export interface UpdateFolderInput {
  id: string;
  name: string;
  auth?: AuthConfig;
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
  postResponse?: PostResponseConfig;
}

export interface MoveRequestInput {
  id: string;
  targetCollectionId: string;
  targetFolderId?: string | null;
  sortOrder?: number | null;
}
