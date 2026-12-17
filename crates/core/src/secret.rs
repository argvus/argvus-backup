//! Repository passwords, kept in the Secret Service (GNOME Keyring, KWallet,
//! KeePassXC…).
//!
//! A password is never written to a preset, the configuration, the history,
//! a log or a process argument. restic receives it in its environment only
//! (`RESTIC_PASSWORD`), which other users cannot read.
//!
//! Items are found by the attributes `application = argvus-backup` and
//! `repository = <location>`, so presets that share a repository share its
//! password.

use crate::{Error, Result};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, PoisonError};

const APPLICATION_ATTRIBUTE: &str = "argvus-backup";

/// A repository password. `Debug` and `Display` never show it.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
  pub fn new(text: impl Into<String>) -> Self {
    Self(text.into())
  }

  /// The password itself, for the child environment only.
  pub fn expose(&self) -> &str {
    &self.0
  }

  pub fn is_empty(&self) -> bool {
    self.0.is_empty()
  }
}

impl fmt::Debug for Password {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str("Password(***)")
  }
}

/// Where passwords are kept.
pub trait SecretStore: Send + Sync {
  fn get(&self, repository: &str) -> Result<Option<Password>>;
  /// Whether a password is stored, without unlocking the keyring or reading
  /// the secret: interfaces call it on every refresh.
  fn contains(&self, repository: &str) -> Result<bool> {
    Ok(self.get(repository)?.is_some())
  }
  fn set(&self, repository: &str, label: &str, password: &Password) -> Result<()>;
  fn delete(&self, repository: &str) -> Result<()>;
}

/// The desktop's Secret Service, over D-Bus.
#[derive(Debug, Default, Clone, Copy)]
pub struct SecretService;

fn service_error(error: impl fmt::Display) -> Error {
  Error::SecretService(error.to_string())
}

impl SecretService {
  fn attributes(repository: &str) -> HashMap<&str, &str> {
    HashMap::from([
      ("application", APPLICATION_ATTRIBUTE),
      ("repository", repository),
    ])
  }
}

impl SecretStore for SecretService {
  fn get(&self, repository: &str) -> Result<Option<Password>> {
    use secret_service::EncryptionType;
    use secret_service::blocking::SecretService as Service;
    let service = Service::connect(EncryptionType::Dh).map_err(service_error)?;
    let found = service
      .search_items(Self::attributes(repository))
      .map_err(service_error)?;
    let item = match (found.unlocked.first(), found.locked.first()) {
      (Some(item), _) => item,
      (None, Some(item)) => {
        // The keyring asks the user to unlock it, as for any other application.
        item.unlock().map_err(service_error)?;
        item
      }
      (None, None) => return Ok(None),
    };
    let secret = item.get_secret().map_err(service_error)?;
    let text = String::from_utf8(secret)
      .map_err(|_| Error::SecretService("the stored password is not valid UTF-8".to_owned()))?;
    Ok(Some(Password(text)))
  }

  fn contains(&self, repository: &str) -> Result<bool> {
    use secret_service::EncryptionType;
    use secret_service::blocking::SecretService as Service;
    let service = Service::connect(EncryptionType::Plain).map_err(service_error)?;
    let found = service
      .search_items(Self::attributes(repository))
      .map_err(service_error)?;
    Ok(!found.unlocked.is_empty() || !found.locked.is_empty())
  }

  fn set(&self, repository: &str, label: &str, password: &Password) -> Result<()> {
    use secret_service::EncryptionType;
    use secret_service::blocking::SecretService as Service;
    let service = Service::connect(EncryptionType::Dh).map_err(service_error)?;
    let collection = service.get_default_collection().map_err(service_error)?;
    collection.ensure_unlocked().map_err(service_error)?;
    collection
      .create_item(
        label,
        Self::attributes(repository),
        password.expose().as_bytes(),
        // Replace the item of the same repository instead of adding another.
        true,
        "text/plain",
      )
      .map_err(service_error)?;
    Ok(())
  }

  fn delete(&self, repository: &str) -> Result<()> {
    use secret_service::EncryptionType;
    use secret_service::blocking::SecretService as Service;
    let service = Service::connect(EncryptionType::Dh).map_err(service_error)?;
    let found = service
      .search_items(Self::attributes(repository))
      .map_err(service_error)?;
    for item in found.unlocked.iter().chain(found.locked.iter()) {
      item.delete().map_err(service_error)?;
    }
    Ok(())
  }
}

/// Passwords in memory, for tests and the sandboxed E2E runs.
#[derive(Debug, Default)]
pub struct MemorySecrets {
  passwords: Mutex<HashMap<String, Password>>,
}

impl MemorySecrets {
  pub fn with(repository: &str, password: &str) -> Self {
    let secrets = Self::default();
    secrets
      .passwords
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .insert(repository.to_owned(), Password::new(password));
    secrets
  }
}

impl SecretStore for MemorySecrets {
  fn get(&self, repository: &str) -> Result<Option<Password>> {
    Ok(
      self
        .passwords
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(repository)
        .cloned(),
    )
  }

  fn set(&self, repository: &str, _label: &str, password: &Password) -> Result<()> {
    self
      .passwords
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .insert(repository.to_owned(), password.clone());
    Ok(())
  }

  fn delete(&self, repository: &str) -> Result<()> {
    self
      .passwords
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .remove(repository);
    Ok(())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn passwords_are_masked() {
    let password = Password::new("correct horse");
    assert_eq!(format!("{password:?}"), "Password(***)");
    assert_eq!(password.expose(), "correct horse");
  }

  #[test]
  fn memory_store_round_trip() {
    let store = MemorySecrets::default();
    assert_eq!(store.get("/repo").expect("get"), None);
    store
      .set("/repo", "label", &Password::new("pw"))
      .expect("set");
    assert_eq!(store.get("/repo").expect("get"), Some(Password::new("pw")));
    store.delete("/repo").expect("delete");
    assert_eq!(store.get("/repo").expect("get"), None);
  }
}
