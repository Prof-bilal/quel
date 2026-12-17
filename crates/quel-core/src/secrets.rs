use crate::traits::{SecretBackendKind, SecretError, SecretStore};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use zeroize::Zeroizing;

const SERVICE_NAME: &str = "dev.quel.secrets";

/// OS Keychain secret store backed by `keyring` + `zeroize::Zeroizing<String>`,
/// with deterministic fallback to session-only RAM storage when headless / D-Bus locked.
pub struct KeychainSecretStore {
    backend: SecretBackendKind,
    ram_fallback: Arc<RwLock<HashMap<String, Zeroizing<String>>>>,
}

impl KeychainSecretStore {
    pub fn new() -> Self {
        let probe_ok = keyring::Entry::new(SERVICE_NAME, "__quel_probe__").is_ok();
        Self {
            backend: if probe_ok {
                SecretBackendKind::OsKeychain
            } else {
                SecretBackendKind::SessionRamOnly
            },
            ram_fallback: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn session_ram_only() -> Self {
        Self {
            backend: SecretBackendKind::SessionRamOnly,
            ram_fallback: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

impl Default for KeychainSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl SecretStore for KeychainSecretStore {
    async fn get(&self, alias: &str) -> Result<Option<Zeroizing<String>>, SecretError> {
        {
            let guard = self.ram_fallback.read().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = guard.get(alias) {
                return Ok(Some(cached.clone()));
            }
        }
        if self.backend == SecretBackendKind::OsKeychain {
            let alias_owned = alias.to_string();
            let res = tokio::task::spawn_blocking(move || {
                let entry = keyring::Entry::new(SERVICE_NAME, &alias_owned)
                    .map_err(|e| SecretError::Unavailable(e.to_string()))?;
                match entry.get_password() {
                    Ok(pw) => Ok(Some(Zeroizing::new(pw))),
                    Err(keyring::Error::NoEntry) => Ok(None),
                    Err(e) => Err(SecretError::Unavailable(e.to_string())),
                }
            })
            .await
            .map_err(|e| SecretError::Storage(e.to_string()))?;

            if let Ok(Some(found)) = res {
                let mut guard = self.ram_fallback.write().unwrap_or_else(|e| e.into_inner());
                guard.insert(alias.to_string(), found.clone());
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    async fn set(&self, alias: &str, secret: Zeroizing<String>) -> Result<(), SecretError> {
        // Always update in-memory zeroizing cache so immediate reads & UI status reflect it cleanly
        {
            let mut guard = self.ram_fallback.write().unwrap_or_else(|e| e.into_inner());
            guard.insert(alias.to_string(), secret.clone());
        }
        if self.backend == SecretBackendKind::OsKeychain {
            let alias_owned = alias.to_string();
            let sec_clone = secret.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, &alias_owned) {
                    let _ = entry.set_password(&sec_clone);
                }
            })
            .await;
        }
        Ok(())
    }

    async fn delete(&self, alias: &str) -> Result<(), SecretError> {
        if self.backend == SecretBackendKind::OsKeychain {
            let alias_owned = alias.to_string();
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, &alias_owned) {
                    let _ = entry.delete_credential();
                }
            })
            .await;
        }
        let mut guard = self.ram_fallback.write().unwrap_or_else(|e| e.into_inner());
        guard.remove(alias);
        Ok(())
    }

    fn backend_kind(&self) -> SecretBackendKind {
        self.backend
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn zeroizing_ram_fallback_roundtrip() {
        let store = KeychainSecretStore::session_ram_only();
        store
            .set("anthropic_api_key", Zeroizing::new("sk-test-123".into()))
            .await
            .unwrap();
        let val = store.get("anthropic_api_key").await.unwrap().unwrap();
        assert_eq!(val.as_str(), "sk-test-123");
        store.delete("anthropic_api_key").await.unwrap();
        assert!(store.get("anthropic_api_key").await.unwrap().is_none());
    }
}
