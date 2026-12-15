// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Maps MCP storage policy, pinned stores, and typed failures to credential-free metric dimensions.

use super::EnabledStoreMode;
use super::OAuthKeyringLoadError;
use super::OAuthStoreLockFailure;
use super::ResolvedOAuthCredentialStore;
use super::resolved_store::Backend;
use polyact_config::types::AuthKeyringBackendKind;
use polyact_otel::auth_storage::AuthStorageOriginator;
use polyact_otel::auth_storage::CredentialKind;
use polyact_otel::auth_storage::Operation;
use polyact_otel::auth_storage::StoragePhase;
use polyact_otel::auth_storage::StorageTelemetry;
use polyact_otel::auth_storage::Store;
use polyact_otel::auth_storage::StoreMode;
use std::error::Error;
use std::io::ErrorKind;

/// Preserve aggregate-lock categories even when a transparent load error hides their source.
pub(super) fn record_secure_error(
    observation: &mut StorageTelemetry,
    error: &(dyn Error + 'static),
) {
    let mut cause = Some(error);
    while let Some(current) = cause {
        let lock = match current.downcast_ref::<OAuthKeyringLoadError>() {
            Some(OAuthKeyringLoadError::StoreLock(lock)) => Some(lock),
            Some(OAuthKeyringLoadError::Backend(_)) | None => {
                current.downcast_ref::<OAuthStoreLockFailure>()
            }
        };
        if let Some(OAuthStoreLockFailure::Timeout {
            acquire_timeout, ..
        }) = lock
        {
            let kind = if acquire_timeout.is_zero() {
                ErrorKind::WouldBlock
            } else {
                ErrorKind::TimedOut
            };
            observation.record_secure_error(&std::io::Error::from(kind));
            return;
        }
        cause = current.source();
    }
    observation.record_secure_error(error);
}

pub(super) fn keyring(kind: AuthKeyringBackendKind) -> Store {
    match kind {
        AuthKeyringBackendKind::Direct => Store::DirectKeyring,
        AuthKeyringBackendKind::Secrets => Store::Secrets,
    }
}

pub(super) fn store(store: ResolvedOAuthCredentialStore) -> Store {
    match store.backend {
        Backend::File => Store::File,
        Backend::Keyring(kind) => keyring(kind),
    }
}

pub(super) fn policy(
    mode: EnabledStoreMode,
    kind: AuthKeyringBackendKind,
    operation: Operation,
) -> StorageTelemetry {
    StorageTelemetry::new(
        CredentialKind::Mcp,
        store_mode(mode),
        keyring(kind),
        operation,
        AuthStorageOriginator::current(),
    )
}

pub(super) fn resolved(
    source: ResolvedOAuthCredentialStore,
    operation: Operation,
) -> StorageTelemetry {
    StorageTelemetry::new(
        CredentialKind::Mcp,
        store_mode(source.mode),
        keyring(source.kind),
        operation,
        source.originator,
    )
    .with_phase(StoragePhase::Pinned)
}

fn store_mode(mode: EnabledStoreMode) -> StoreMode {
    match mode {
        EnabledStoreMode::File => StoreMode::File,
        EnabledStoreMode::Auto => StoreMode::Auto,
        EnabledStoreMode::Keyring => StoreMode::Keyring,
    }
}
