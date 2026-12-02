use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex};

use crate::error::{AppError, AppResult};

/// Service namespace used in OS Credential Manager for RustAPI environment secrets.
pub const KEYRING_SERVICE: &str = "com.rustapi.app";

/// Generates a stable, opaque key reference for an environment variable secret.
pub fn build_secret_ref(environment_id: &str, variable_id: &str) -> String {
    format!("env:{environment_id}:var:{variable_id}")
}

/// Generates a stable, opaque key reference for a proxy profile password.
pub fn build_proxy_secret_ref(proxy_id: &str) -> String {
    format!("proxy:{proxy_id}:password")
}

/// Abstraction over OS secret storage (Windows Credential Manager in production,
/// isolated in-memory store in unit/integration tests).
pub trait SecretStore: Send + Sync + Debug {
    fn set_secret(&self, secret_ref: &str, value: &str) -> AppResult<()>;
    fn get_secret(&self, secret_ref: &str) -> AppResult<Option<String>>;
    fn delete_secret(&self, secret_ref: &str) -> AppResult<()>;
}

/// Runs `set_secret` off the Tokio async executor via `spawn_blocking`.
pub async fn set_secret_async(
    store: Arc<dyn SecretStore>,
    secret_ref: String,
    value: String,
) -> AppResult<()> {
    tokio::task::spawn_blocking(move || store.set_secret(&secret_ref, &value))
        .await
        .map_err(|e| AppError::Internal(format!("Secret store worker panicked: {e}")))?
}

/// Runs `get_secret` off the Tokio async executor via `spawn_blocking`.
pub async fn get_secret_async(
    store: Arc<dyn SecretStore>,
    secret_ref: String,
) -> AppResult<Option<String>> {
    tokio::task::spawn_blocking(move || store.get_secret(&secret_ref))
        .await
        .map_err(|e| AppError::Internal(format!("Secret store worker panicked: {e}")))?
}

/// Runs `delete_secret` off the Tokio async executor via `spawn_blocking`.
pub async fn delete_secret_async(
    store: Arc<dyn SecretStore>,
    secret_ref: String,
) -> AppResult<()> {
    tokio::task::spawn_blocking(move || store.delete_secret(&secret_ref))
        .await
        .map_err(|e| AppError::Internal(format!("Secret store worker panicked: {e}")))?
}

/// Thread-safe in-memory secret store for tests (never touches real Windows Credential Manager).
#[derive(Debug, Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn set_secret(&self, secret_ref: &str, value: &str) -> AppResult<()> {
        let mut map = self
            .entries
            .lock()
            .map_err(|_| AppError::Internal("Memory secret store lock poisoned".to_string()))?;
        map.insert(secret_ref.to_string(), value.to_string());
        Ok(())
    }

    fn get_secret(&self, secret_ref: &str) -> AppResult<Option<String>> {
        let map = self
            .entries
            .lock()
            .map_err(|_| AppError::Internal("Memory secret store lock poisoned".to_string()))?;
        Ok(map.get(secret_ref).cloned())
    }

    fn delete_secret(&self, secret_ref: &str) -> AppResult<()> {
        let mut map = self
            .entries
            .lock()
            .map_err(|_| AppError::Internal("Memory secret store lock poisoned".to_string()))?;
        map.remove(secret_ref);
        Ok(())
    }
}

/// Native Windows Credential Manager store backed by `windows-native-keyring-store`.
/// Serializes operations through an internal mutex because Windows CredManager does not
/// guarantee operation ordering across concurrent threads targeting the same entry.
#[cfg(windows)]
pub struct WindowsSecretStore {
    store: Arc<windows_native_keyring_store::Store>,
    op_lock: Mutex<()>,
}

#[cfg(windows)]
impl Debug for WindowsSecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowsSecretStore")
            .field("service", &KEYRING_SERVICE)
            .finish()
    }
}

#[cfg(windows)]
impl WindowsSecretStore {
    pub fn new() -> AppResult<Self> {
        let store = windows_native_keyring_store::Store::new().map_err(|e| {
            AppError::Internal(format!(
                "Failed to initialize Windows Credential Manager store: {e}"
            ))
        })?;
        Ok(Self {
            store,
            op_lock: Mutex::new(()),
        })
    }
}

#[cfg(windows)]
impl SecretStore for WindowsSecretStore {
    fn set_secret(&self, secret_ref: &str, value: &str) -> AppResult<()> {
        use keyring_core::api::CredentialStoreApi;

        let _guard = self
            .op_lock
            .lock()
            .map_err(|_| AppError::Internal("Windows secret store lock poisoned".to_string()))?;
        let entry = self
            .store
            .build(KEYRING_SERVICE, secret_ref, None)
            .map_err(|e| AppError::Io(format!("Credential Manager entry error: {e}")))?;
        entry
            .set_password(value)
            .map_err(|e| AppError::Io(format!("Failed to write secret to Credential Manager: {e}")))
    }

    fn get_secret(&self, secret_ref: &str) -> AppResult<Option<String>> {
        use keyring_core::api::CredentialStoreApi;

        let _guard = self
            .op_lock
            .lock()
            .map_err(|_| AppError::Internal("Windows secret store lock poisoned".to_string()))?;
        let entry = self
            .store
            .build(KEYRING_SERVICE, secret_ref, None)
            .map_err(|e| AppError::Io(format!("Credential Manager entry error: {e}")))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::Io(format!(
                "Failed to read secret from Credential Manager: {e}"
            ))),
        }
    }

    fn delete_secret(&self, secret_ref: &str) -> AppResult<()> {
        use keyring_core::api::CredentialStoreApi;

        let _guard = self
            .op_lock
            .lock()
            .map_err(|_| AppError::Internal("Windows secret store lock poisoned".to_string()))?;
        let entry = self
            .store
            .build(KEYRING_SERVICE, secret_ref, None)
            .map_err(|e| AppError::Io(format!("Credential Manager entry error: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Io(format!(
                "Failed to delete secret from Credential Manager: {e}"
            ))),
        }
    }
}

/// Native macOS Login Keychain store backed by `apple-native-keyring-store`.
/// Serializes operations through an internal mutex for predictable concurrent access.
#[cfg(target_os = "macos")]
pub struct MacOsSecretStore {
    store: Arc<apple_native_keyring_store::keychain::Store>,
    op_lock: Mutex<()>,
}

#[cfg(target_os = "macos")]
impl Debug for MacOsSecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacOsSecretStore")
            .field("service", &KEYRING_SERVICE)
            .finish()
    }
}

#[cfg(target_os = "macos")]
impl MacOsSecretStore {
    pub fn new() -> AppResult<Self> {
        let store = apple_native_keyring_store::keychain::Store::new().map_err(|e| {
            AppError::Internal(format!("Failed to initialize macOS Keychain store: {e}"))
        })?;
        Ok(Self {
            store,
            op_lock: Mutex::new(()),
        })
    }
}

#[cfg(target_os = "macos")]
impl SecretStore for MacOsSecretStore {
    fn set_secret(&self, secret_ref: &str, value: &str) -> AppResult<()> {
        use keyring_core::api::CredentialStoreApi;

        let _guard = self
            .op_lock
            .lock()
            .map_err(|_| AppError::Internal("macOS secret store lock poisoned".to_string()))?;
        let entry = self
            .store
            .build(KEYRING_SERVICE, secret_ref, None)
            .map_err(|e| AppError::Io(format!("macOS Keychain entry error: {e}")))?;
        entry
            .set_password(value)
            .map_err(|e| AppError::Io(format!("Failed to write secret to macOS Keychain: {e}")))
    }

    fn get_secret(&self, secret_ref: &str) -> AppResult<Option<String>> {
        use keyring_core::api::CredentialStoreApi;

        let _guard = self
            .op_lock
            .lock()
            .map_err(|_| AppError::Internal("macOS secret store lock poisoned".to_string()))?;
        let entry = self
            .store
            .build(KEYRING_SERVICE, secret_ref, None)
            .map_err(|e| AppError::Io(format!("macOS Keychain entry error: {e}")))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::Io(format!(
                "Failed to read secret from macOS Keychain: {e}"
            ))),
        }
    }

    fn delete_secret(&self, secret_ref: &str) -> AppResult<()> {
        use keyring_core::api::CredentialStoreApi;

        let _guard = self
            .op_lock
            .lock()
            .map_err(|_| AppError::Internal("macOS secret store lock poisoned".to_string()))?;
        let entry = self
            .store
            .build(KEYRING_SERVICE, secret_ref, None)
            .map_err(|e| AppError::Io(format!("macOS Keychain entry error: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Io(format!(
                "Failed to delete secret from macOS Keychain: {e}"
            ))),
        }
    }
}

/// Creates the platform-native `SecretStore` (Windows Credential Manager on Windows,
/// macOS Login Keychain on macOS).
pub fn create_platform_secret_store() -> AppResult<Arc<dyn SecretStore>> {
    #[cfg(windows)]
    {
        let store = WindowsSecretStore::new()?;
        Ok(Arc::new(store))
    }
    #[cfg(target_os = "macos")]
    {
        let store = MacOsSecretStore::new()?;
        Ok(Arc::new(store))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Ok(Arc::new(MemorySecretStore::default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_secret_store_roundtrips_and_deletes() {
        let store: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());
        let key = build_secret_ref("env-1", "var-1");
        assert_eq!(key, "env:env-1:var:var-1");

        assert_eq!(
            get_secret_async(Arc::clone(&store), key.clone())
                .await
                .expect("get missing"),
            None
        );

        set_secret_async(Arc::clone(&store), key.clone(), "s3cr3t".to_string())
            .await
            .expect("set secret");
        assert_eq!(
            get_secret_async(Arc::clone(&store), key.clone())
                .await
                .expect("get stored"),
            Some("s3cr3t".to_string())
        );

        delete_secret_async(Arc::clone(&store), key.clone())
            .await
            .expect("delete secret");
        assert_eq!(
            get_secret_async(Arc::clone(&store), key)
                .await
                .expect("get deleted"),
            None
        );
    }
}
