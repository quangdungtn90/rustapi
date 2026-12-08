use std::collections::HashMap;

use sqlx::SqlitePool;

use crate::database::repositories::collection_repo;
use crate::error::{AppError, AppResult};
use crate::models::collection::{
    Collection, CollectionTree, CreateCollectionInput, CreateFolderInput, Folder, FolderTreeNode,
    MoveFolderInput, MoveRequestInput, SaveRequestInput, SavedRequest, SavedRequestSummary,
    UpdateCollectionInput, UpdateFolderInput,
};

const MAX_NAME_LEN: usize = 200;

fn validate_name<'a>(raw: &'a str, label: &str) -> AppResult<&'a str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(format!("{label} name cannot be empty")));
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(AppError::Validation(format!(
            "{label} name cannot exceed {MAX_NAME_LEN} characters"
        )));
    }
    Ok(trimmed)
}

async fn validate_collection_and_folder(
    pool: &SqlitePool,
    collection_id: &str,
    folder_id: Option<&str>,
) -> AppResult<()> {
    if !collection_repo::collection_exists(pool, collection_id).await? {
        return Err(AppError::NotFound(format!(
            "Collection '{collection_id}' not found"
        )));
    }
    if let Some(fid) = folder_id {
        let folder = collection_repo::get_folder_by_id(pool, fid).await?;
        if folder.collection_id != collection_id {
            return Err(AppError::Validation(format!(
                "Folder '{fid}' does not belong to collection '{collection_id}'"
            )));
        }
    }
    Ok(())
}

/// Builds the full Collections -> nested Folders -> SavedRequestSummary tree in O(N) using 3 SQL queries.
pub async fn get_collections_tree(pool: &SqlitePool) -> AppResult<Vec<CollectionTree>> {
    let (collections, folders, requests) = collection_repo::list_tree_rows(pool).await?;

    let mut folders_by_parent: HashMap<(String, Option<String>), Vec<Folder>> = HashMap::new();
    for folder in folders {
        folders_by_parent
            .entry((folder.collection_id.clone(), folder.parent_folder_id.clone()))
            .or_default()
            .push(folder);
    }

    let mut requests_by_parent: HashMap<(String, Option<String>), Vec<SavedRequestSummary>> =
        HashMap::new();
    for req in requests {
        requests_by_parent
            .entry((req.collection_id.clone(), req.folder_id.clone()))
            .or_default()
            .push(req);
    }

    fn build_folder_nodes(
        collection_id: &str,
        parent_id: Option<String>,
        folders_by_parent: &mut HashMap<(String, Option<String>), Vec<Folder>>,
        requests_by_parent: &mut HashMap<(String, Option<String>), Vec<SavedRequestSummary>>,
    ) -> Vec<FolderTreeNode> {
        let key = (collection_id.to_string(), parent_id);
        let Some(children) = folders_by_parent.remove(&key) else {
            return Vec::new();
        };

        children
            .into_iter()
            .map(|folder| {
                let fid = folder.id.clone();
                let child_folders = build_folder_nodes(
                    collection_id,
                    Some(fid.clone()),
                    folders_by_parent,
                    requests_by_parent,
                );
                let child_requests = requests_by_parent
                    .remove(&(collection_id.to_string(), Some(fid)))
                    .unwrap_or_default();

                FolderTreeNode {
                    folder,
                    folders: child_folders,
                    requests: child_requests,
                }
            })
            .collect()
    }

    let trees = collections
        .into_iter()
        .map(|collection| {
            let cid = collection.id.clone();
            let root_folders = build_folder_nodes(
                &cid,
                None,
                &mut folders_by_parent,
                &mut requests_by_parent,
            );
            let root_requests = requests_by_parent
                .remove(&(cid, None))
                .unwrap_or_default();

            CollectionTree {
                collection,
                folders: root_folders,
                requests: root_requests,
            }
        })
        .collect();

    Ok(trees)
}

pub async fn create_collection(
    pool: &SqlitePool,
    input: CreateCollectionInput,
) -> AppResult<Collection> {
    let name = validate_name(&input.name, "Collection")?;
    collection_repo::create_collection(pool, name, input.description.trim()).await
}

pub async fn update_collection(
    pool: &SqlitePool,
    input: UpdateCollectionInput,
) -> AppResult<Collection> {
    let name = validate_name(&input.name, "Collection")?;
    collection_repo::update_collection(
        pool,
        &input.id,
        name,
        input.description.trim(),
        input.auth.as_ref(),
    )
    .await
}

pub async fn delete_collection(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    collection_repo::delete_collection(pool, id).await
}

pub async fn create_folder(pool: &SqlitePool, input: CreateFolderInput) -> AppResult<Folder> {
    let name = validate_name(&input.name, "Folder")?;
    let parent_id = input
        .parent_folder_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    validate_collection_and_folder(pool, &input.collection_id, parent_id).await?;
    collection_repo::create_folder(pool, &input.collection_id, parent_id, name).await
}

pub async fn update_folder(pool: &SqlitePool, input: UpdateFolderInput) -> AppResult<Folder> {
    let name = validate_name(&input.name, "Folder")?;
    collection_repo::update_folder(pool, &input.id, name, input.auth.as_ref()).await
}

pub async fn move_folder(pool: &SqlitePool, input: MoveFolderInput) -> AppResult<Folder> {
    // Ensure source folder exists
    let _existing = collection_repo::get_folder_by_id(pool, &input.id).await?;

    let target_parent = input
        .target_parent_folder_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    validate_collection_and_folder(pool, &input.target_collection_id, target_parent).await?;

    // Prevent cycles: folder cannot be moved into itself or any of its descendants
    if let Some(parent_id) = target_parent
        && collection_repo::is_same_or_ancestor_folder(pool, &input.id, parent_id).await?
    {
        return Err(AppError::Validation(
            "Cannot move a folder into itself or one of its subfolders".to_string(),
        ));
    }

    collection_repo::move_folder_subtree(
        pool,
        &input.id,
        &input.target_collection_id,
        target_parent,
        input.sort_order,
    )
    .await
}

pub async fn delete_folder(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    collection_repo::delete_folder(pool, id).await
}

pub async fn get_saved_request(pool: &SqlitePool, id: &str) -> AppResult<SavedRequest> {
    collection_repo::get_request_by_id(pool, id).await
}

pub async fn save_request(pool: &SqlitePool, input: SaveRequestInput) -> AppResult<SavedRequest> {
    let _ = validate_name(&input.name, "Request")?;
    let folder_id = input
        .folder_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    validate_collection_and_folder(pool, &input.collection_id, folder_id).await?;

    let normalized = SaveRequestInput {
        folder_id: folder_id.map(ToOwned::to_owned),
        ..input
    };
    collection_repo::save_request(pool, &normalized).await
}

pub async fn move_request(pool: &SqlitePool, input: MoveRequestInput) -> AppResult<SavedRequest> {
    let target_folder = input
        .target_folder_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    validate_collection_and_folder(pool, &input.target_collection_id, target_folder).await?;
    collection_repo::move_request(
        pool,
        &input.id,
        &input.target_collection_id,
        target_folder,
        input.sort_order,
    )
    .await
}

pub async fn duplicate_request(pool: &SqlitePool, id: &str) -> AppResult<SavedRequest> {
    collection_repo::duplicate_request(pool, id).await
}

pub async fn delete_saved_request(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    collection_repo::delete_request(pool, id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_in_memory_pool;
    use crate::models::http::{
        ApiKeyLocation, AuthConfig, HttpMethod, KeyValueItem, RequestBody, RequestSettings,
    };

    #[tokio::test]
    async fn builds_multi_level_nested_tree_and_roundtrips_saved_request() {
        let pool = init_in_memory_pool().await.expect("pool init");

        let col = create_collection(
            &pool,
            CreateCollectionInput {
                name: "Platform API".to_string(),
                description: "Core services".to_string(),
            },
        )
        .await
        .expect("create collection");

        // Create 4-level deep folder hierarchy: v1 -> users -> admin -> audit
        let f1 = create_folder(
            &pool,
            CreateFolderInput {
                collection_id: col.id.clone(),
                parent_folder_id: None,
                name: "v1".to_string(),
            },
        )
        .await
        .expect("f1");

        let f2 = create_folder(
            &pool,
            CreateFolderInput {
                collection_id: col.id.clone(),
                parent_folder_id: Some(f1.id.clone()),
                name: "users".to_string(),
            },
        )
        .await
        .expect("f2");

        let f3 = create_folder(
            &pool,
            CreateFolderInput {
                collection_id: col.id.clone(),
                parent_folder_id: Some(f2.id.clone()),
                name: "admin".to_string(),
            },
        )
        .await
        .expect("f3");

        let f4 = create_folder(
            &pool,
            CreateFolderInput {
                collection_id: col.id.clone(),
                parent_folder_id: Some(f3.id.clone()),
                name: "audit".to_string(),
            },
        )
        .await
        .expect("f4");

        let saved = save_request(
            &pool,
            SaveRequestInput {
                id: None,
                collection_id: col.id.clone(),
                folder_id: Some(f4.id.clone()),
                name: "List Audit Logs".to_string(),
                method: HttpMethod::Post,
                url: "https://api.example.com/v1/admin/audit".to_string(),
                query_params: vec![KeyValueItem {
                    key: "limit".to_string(),
                    value: "50".to_string(),
                    enabled: true,
                }],
                headers: vec![KeyValueItem {
                    key: "X-Trace".to_string(),
                    value: "abc".to_string(),
                    enabled: true,
                }],
                auth: AuthConfig::ApiKey {
                    key: "X-API-Key".to_string(),
                    value: "{{api_key}}".to_string(),
                    add_to: ApiKeyLocation::Header,
                },
                body: RequestBody::Json {
                    content: r#"{"active":true}"#.to_string(),
                },
                settings: RequestSettings {
                    timeout_ms: Some(12_000),
                    ..RequestSettings::default()
                },
            post_response: Default::default(),
            },
        )
        .await
        .expect("save request");

        // Tree check across all 4 levels
        let tree = get_collections_tree(&pool).await.expect("get tree");
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].collection.name, "Platform API");
        let n1 = &tree[0].folders[0];
        let n2 = &n1.folders[0];
        let n3 = &n2.folders[0];
        let n4 = &n3.folders[0];
        assert_eq!(n4.folder.name, "audit");
        assert_eq!(n4.requests.len(), 1);
        assert_eq!(n4.requests[0].id, saved.id);
        assert_eq!(n4.requests[0].method, "POST");

        // Lazy full detail check
        let loaded = get_saved_request(&pool, &saved.id).await.expect("loaded");
        assert_eq!(loaded.auth, saved.auth);
        assert_eq!(loaded.body, saved.body);
        assert_eq!(loaded.settings.timeout_ms, Some(12_000));

        // Update existing request
        let updated = save_request(
            &pool,
            SaveRequestInput {
                id: Some(saved.id.clone()),
                collection_id: col.id.clone(),
                folder_id: Some(f4.id.clone()),
                name: "List Audit Logs v2".to_string(),
                method: HttpMethod::Get,
                url: loaded.url.clone(),
                query_params: loaded.query_params.clone(),
                headers: loaded.headers.clone(),
                auth: loaded.auth.clone(),
                body: RequestBody::None,
                settings: loaded.settings.clone(),
                post_response: Default::default(),
            },
        )
        .await
        .expect("update request");
        assert_eq!(updated.id, saved.id);
        assert_eq!(updated.name, "List Audit Logs v2");
        assert_eq!(updated.method, HttpMethod::Get);
        assert_eq!(updated.body, RequestBody::None);

        // Duplicate request
        let dup = duplicate_request(&pool, &saved.id).await.expect("duplicate");
        assert_ne!(dup.id, saved.id);
        assert_eq!(dup.name, "List Audit Logs v2 (Copy)");
        assert_eq!(dup.folder_id, Some(f4.id.clone()));
    }

    #[tokio::test]
    async fn prevents_folder_cycles_and_moves_subtrees_across_collections() {
        let pool = init_in_memory_pool().await.expect("pool init");

        let col_a = create_collection(
            &pool,
            CreateCollectionInput {
                name: "Collection A".to_string(),
                description: String::new(),
            },
        )
        .await
        .expect("col_a");

        let col_b = create_collection(
            &pool,
            CreateCollectionInput {
                name: "Collection B".to_string(),
                description: String::new(),
            },
        )
        .await
        .expect("col_b");

        let parent = create_folder(
            &pool,
            CreateFolderInput {
                collection_id: col_a.id.clone(),
                parent_folder_id: None,
                name: "Parent".to_string(),
            },
        )
        .await
        .expect("parent");

        let child = create_folder(
            &pool,
            CreateFolderInput {
                collection_id: col_a.id.clone(),
                parent_folder_id: Some(parent.id.clone()),
                name: "Child".to_string(),
            },
        )
        .await
        .expect("child");

        let req = save_request(
            &pool,
            SaveRequestInput {
                id: None,
                collection_id: col_a.id.clone(),
                folder_id: Some(child.id.clone()),
                name: "Ping".to_string(),
                method: HttpMethod::Get,
                url: "https://example.com/ping".to_string(),
                query_params: vec![],
                headers: vec![],
                auth: AuthConfig::None,
                body: RequestBody::None,
                settings: RequestSettings::default(),
                post_response: Default::default(),
            },
        )
        .await
        .expect("req");

        // Moving parent into itself must fail
        let self_err = move_folder(
            &pool,
            MoveFolderInput {
                id: parent.id.clone(),
                target_collection_id: col_a.id.clone(),
                target_parent_folder_id: Some(parent.id.clone()),
                sort_order: None,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(self_err.code(), "VALIDATION_ERROR");

        // Moving parent into its descendant `child` must fail
        let cycle_err = move_folder(
            &pool,
            MoveFolderInput {
                id: parent.id.clone(),
                target_collection_id: col_a.id.clone(),
                target_parent_folder_id: Some(child.id.clone()),
                sort_order: None,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(cycle_err.code(), "VALIDATION_ERROR");

        // Moving `parent` subtree to `col_b` must update collection_id on parent, child, and req
        let moved = move_folder(
            &pool,
            MoveFolderInput {
                id: parent.id.clone(),
                target_collection_id: col_b.id.clone(),
                target_parent_folder_id: None,
                sort_order: None,
            },
        )
        .await
        .expect("move subtree");
        assert_eq!(moved.collection_id, col_b.id);

        let moved_child = collection_repo::get_folder_by_id(&pool, &child.id)
            .await
            .expect("child");
        assert_eq!(moved_child.collection_id, col_b.id);

        let moved_req = get_saved_request(&pool, &req.id).await.expect("req");
        assert_eq!(moved_req.collection_id, col_b.id);
        assert_eq!(moved_req.folder_id, Some(child.id.clone()));

        // Moving request to root of col_a
        let req_back = move_request(
            &pool,
            MoveRequestInput {
                id: req.id.clone(),
                target_collection_id: col_a.id.clone(),
                target_folder_id: None,
                sort_order: None,
            },
        )
        .await
        .expect("move request");
        assert_eq!(req_back.collection_id, col_a.id);
        assert_eq!(req_back.folder_id, None);

        // Deleting parent in col_b cascades to child folder
        assert!(delete_folder(&pool, &parent.id).await.expect("delete parent"));
        let err = collection_repo::get_folder_by_id(&pool, &child.id)
            .await
            .unwrap_err();
        assert_eq!(err.code(), "NOT_FOUND");
    }
}
