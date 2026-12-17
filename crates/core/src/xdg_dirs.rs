//! The user's well-known folders from `user-dirs.dirs`.
//!
//! The names of Documents, Pictures and the others depend on the language the
//! account was created in (`~/Documentos`, `~/Documents`, …), so presets store
//! the folder kind and this module finds the real folder when a backup runs.
//! A kind missing from the file, or pointing at HOME itself (the
//! specification's way to disable a folder), has no folder.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A folder kind of the XDG user directories specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserDir {
  Desktop,
  Documents,
  Downloads,
  Music,
  Pictures,
  Public,
  Templates,
  Videos,
}

impl UserDir {
  pub const ALL: [Self; 8] = [
    Self::Desktop,
    Self::Documents,
    Self::Downloads,
    Self::Music,
    Self::Pictures,
    Self::Public,
    Self::Templates,
    Self::Videos,
  ];

  /// The variable that names the folder in `user-dirs.dirs`.
  fn variable(self) -> &'static str {
    match self {
      Self::Desktop => "XDG_DESKTOP_DIR",
      Self::Documents => "XDG_DOCUMENTS_DIR",
      Self::Downloads => "XDG_DOWNLOAD_DIR",
      Self::Music => "XDG_MUSIC_DIR",
      Self::Pictures => "XDG_PICTURES_DIR",
      Self::Public => "XDG_PUBLICSHARE_DIR",
      Self::Templates => "XDG_TEMPLATES_DIR",
      Self::Videos => "XDG_VIDEOS_DIR",
    }
  }

  /// The lowercase name used in preset files, such as `documents`.
  pub fn name(self) -> &'static str {
    match self {
      Self::Desktop => "desktop",
      Self::Documents => "documents",
      Self::Downloads => "downloads",
      Self::Music => "music",
      Self::Pictures => "pictures",
      Self::Public => "public",
      Self::Templates => "templates",
      Self::Videos => "videos",
    }
  }

  pub fn from_name(name: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|kind| kind.name() == name)
  }
}

/// The folders found in `user-dirs.dirs`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserDirs {
  folders: HashMap<UserDir, PathBuf>,
}

impl UserDirs {
  /// Reads `file`; a missing or unreadable file gives no folders.
  pub fn load(file: &Path, home: &Path) -> Self {
    match std::fs::read_to_string(file) {
      Ok(text) => Self::parse(&text, home),
      Err(error) => {
        if error.kind() != std::io::ErrorKind::NotFound {
          log::warn!("cannot read {}: {error}", file.display());
        }
        Self::default()
      }
    }
  }

  /// Parses the shell-like `XDG_<KIND>_DIR="$HOME/<name>"` lines. Only the two
  /// forms the specification allows are accepted: `"$HOME/…"` and an absolute
  /// path.
  pub fn parse(text: &str, home: &Path) -> Self {
    let mut folders = HashMap::new();
    for line in text.lines().map(str::trim) {
      let Some((name, value)) = line.split_once('=') else {
        continue;
      };
      let Some(kind) = UserDir::ALL
        .into_iter()
        .find(|kind| kind.variable() == name.trim())
      else {
        continue;
      };
      let value = value.trim().trim_matches('"');
      let path = if let Some(rest) = value.strip_prefix("$HOME") {
        home.join(rest.trim_start_matches('/'))
      } else if value.starts_with('/') {
        PathBuf::from(value)
      } else {
        continue;
      };
      if path != home {
        folders.insert(kind, path);
      }
    }
    Self { folders }
  }

  pub fn get(&self, kind: UserDir) -> Option<&Path> {
    self.folders.get(&kind).map(PathBuf::as_path)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const FILE: &str = r#"
# This file is written by xdg-user-dirs-update
XDG_DESKTOP_DIR="$HOME/Área de trabalho"
XDG_DOCUMENTS_DIR="$HOME/Documentos"
XDG_PICTURES_DIR="/data/Imagens"
XDG_MUSIC_DIR="$HOME/"
XDG_VIDEOS_DIR="relative"
"#;

  #[test]
  fn finds_folders_in_any_language() {
    let home = Path::new("/home/user");
    let dirs = UserDirs::parse(FILE, home);
    assert_eq!(
      dirs.get(UserDir::Documents),
      Some(Path::new("/home/user/Documentos"))
    );
    assert_eq!(
      dirs.get(UserDir::Desktop),
      Some(Path::new("/home/user/Área de trabalho"))
    );
    assert_eq!(
      dirs.get(UserDir::Pictures),
      Some(Path::new("/data/Imagens"))
    );
  }

  #[test]
  fn disabled_missing_and_relative_folders_are_absent() {
    let dirs = UserDirs::parse(FILE, Path::new("/home/user"));
    assert_eq!(dirs.get(UserDir::Music), None, "points at HOME: disabled");
    assert_eq!(
      dirs.get(UserDir::Videos),
      None,
      "relative values are invalid"
    );
    assert_eq!(dirs.get(UserDir::Downloads), None, "not in the file");
  }

  #[test]
  fn names_round_trip() {
    for kind in UserDir::ALL {
      assert_eq!(UserDir::from_name(kind.name()), Some(kind));
    }
  }
}
