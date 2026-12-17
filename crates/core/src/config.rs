//! The user's preferences, in `config.toml`.
//!
//! The file is optional: without it every value has its default. ARGVUS Backup
//! writes it only when the user saves the settings, never at startup. With
//! ARGVUS installed, the interface is the one chosen in the Control Center
//! (see [`crate::desktop`]) and `interface` here is not used.
//!
//! ```toml
//! # Interface opened by `argvus-backup` without --gui or --tui: "gui" or "tui".
//! interface = "gui"
//! # Desktop notifications for failed, incomplete and overdue backups.
//! notifications = true
//! # Preset shown first in the overview and the quick overlay.
//! selected_preset = "home"
//! ```

use crate::{Error, Result, atomic, desktop};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

/// The interface `argvus-backup` opens when no flag chooses one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interface {
  #[default]
  Gui,
  Tui,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
  pub interface: Interface,
  pub notifications: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub selected_preset: Option<String>,
  /// Whether `interface` comes from, and is saved to, the ARGVUS configuration.
  #[serde(skip)]
  shared_interface: bool,
}

impl Default for Config {
  fn default() -> Self {
    Self {
      interface: Interface::default(),
      notifications: true,
      selected_preset: None,
      shared_interface: false,
    }
  }
}

impl Config {
  /// Reads `path`; a missing file gives the defaults.
  pub fn load(path: &Path) -> Result<Self> {
    let text = match std::fs::read_to_string(path) {
      Ok(text) => text,
      Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
      Err(error) => return Err(Error::io("read", path, error)),
    };
    toml::from_str(&text).map_err(|error| Error::Config {
      path: path.to_owned(),
      detail: error.message().to_owned(),
    })
  }

  /// Reads `path`, or logs why it cannot and returns the defaults, so a
  /// broken file never keeps the application from starting.
  pub fn load_or_default(path: &Path) -> Self {
    Self::load(path).unwrap_or_else(|error| {
      log::warn!("{error}; using the default settings");
      Self::default()
    })
  }

  /// Like [`Self::load_or_default`], with the interface chosen in the ARGVUS
  /// Control Center when ARGVUS is installed.
  pub fn load_with_desktop(path: &Path) -> Self {
    let mut config = Self::load_or_default(path);
    if let Some(interface) = desktop::interface() {
      config.interface = interface;
      config.shared_interface = true;
    }
    config
  }

  /// Whether the interface is the ARGVUS preference rather than `config.toml`.
  pub fn shares_interface(&self) -> bool {
    self.shared_interface
  }

  /// Switches between the window and the TUI and saves the choice: in the
  /// ARGVUS configuration when it is shared with ARGVUS, and in `config.toml`.
  /// A failed save keeps the previous choice.
  pub fn toggle_interface(&mut self, path: &Path) -> Result<()> {
    let previous = self.interface;
    self.interface = match previous {
      Interface::Gui => Interface::Tui,
      Interface::Tui => Interface::Gui,
    };
    let saved = if self.shared_interface {
      desktop::set_interface(self.interface).and_then(|()| self.save(path))
    } else {
      self.save(path)
    };
    if saved.is_err() {
      self.interface = previous;
    }
    saved
  }

  pub fn save(&self, path: &Path) -> Result<()> {
    let text = toml::to_string(self).map_err(|error| Error::Config {
      path: path.to_owned(),
      detail: error.to_string(),
    })?;
    atomic::write(path, text.as_bytes()).map_err(|error| Error::io("write", path, error))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_missing_file_gives_the_defaults() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let config = Config::load(&directory.path().join("config.toml")).expect("defaults");
    assert_eq!(config, Config::default());
    assert_eq!(config.interface, Interface::Gui);
    assert!(config.notifications);
  }

  #[test]
  fn saved_settings_load_back() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("config.toml");
    let config = Config {
      interface: Interface::Tui,
      notifications: false,
      ..Config::default()
    };
    config.save(&path).expect("save");
    assert_eq!(Config::load(&path).expect("load"), config);
  }

  #[test]
  fn without_argvus_the_interface_is_toggled_in_the_config_file() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("config.toml");
    let mut config = Config::default();
    assert!(!config.shares_interface());
    config.toggle_interface(&path).expect("toggle");
    assert_eq!(config.interface, Interface::Tui);
    assert_eq!(Config::load(&path).expect("load").interface, Interface::Tui);
    config.toggle_interface(&path).expect("toggle back");
    assert_eq!(Config::load(&path).expect("load").interface, Interface::Gui);
  }

  #[test]
  fn a_failed_toggle_keeps_the_previous_interface() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("missing").join("config.toml");
    std::fs::write(directory.path().join("missing"), "a file, not a folder").expect("write");
    let mut config = Config::default();
    assert!(config.toggle_interface(&path).is_err());
    assert_eq!(config.interface, Interface::Gui);
  }

  #[test]
  fn missing_keys_keep_their_defaults() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("config.toml");
    std::fs::write(&path, "notifications = false\n").expect("write");
    let config = Config::load(&path).expect("load");
    assert_eq!(config.interface, Interface::Gui);
    assert!(!config.notifications);
  }

  #[test]
  fn a_malformed_file_is_reported_and_the_defaults_are_used() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("config.toml");
    std::fs::write(&path, "interface = \"web\"\n").expect("write");
    assert!(matches!(Config::load(&path), Err(Error::Config { .. })));
    assert_eq!(Config::load_or_default(&path), Config::default());
  }
}
