//! Translated texts of the `backup` i18n domain.
//!
//! Wraps `argvus-i18n` for the two cases ARGVUS Backup has to handle:
//!
//! - when `$XDG_CONFIG_HOME/locale.conf` exists (ARGVUS writes it when the user
//!   picks a language), the language comes from it, like every other desktop
//!   component;
//! - otherwise it comes from `LC_ALL`, `LC_MESSAGES` or `LANG`.
//!
//! A missing catalog (a development build run outside `cargo`) is logged and
//! shows the keys instead of aborting.

use argvus_i18n::{I18n, SYSTEM_CATALOG_DIR, TextDirection};
use std::env;
use std::path::PathBuf;

const CATALOG_DIR_VARIABLE: &str = "ARGVUS_I18N_DIR";
const LOCALE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];
const DEFAULT_LOCALE: &str = "en_US.UTF-8";

pub struct Texts {
  catalog: Option<I18n>,
}

impl Texts {
  pub fn load() -> Self {
    Self::for_locale(&user_locale())
  }

  /// Texts of an explicit locale, such as `pt-BR`.
  pub fn for_locale(locale: &str) -> Self {
    let root = env::var_os(CATALOG_DIR_VARIABLE)
      .filter(|value| !value.is_empty())
      .map_or_else(|| PathBuf::from(SYSTEM_CATALOG_DIR), PathBuf::from);
    match I18n::from_locale(&root, locale, crate::I18N_DOMAIN) {
      Ok(catalog) => Self {
        catalog: Some(catalog),
      },
      Err(error) => {
        log::warn!(
          "the {} catalogs are missing under {}: {error}",
          crate::I18N_DOMAIN,
          root.display()
        );
        Self { catalog: None }
      }
    }
  }

  pub fn tr(&self, key: &str) -> String {
    self
      .catalog
      .as_ref()
      .map_or_else(|| key.to_owned(), |catalog| catalog.tr(key))
  }

  /// Translation with `{name}` placeholders replaced.
  pub fn tr_args<'a>(
    &self,
    key: &str,
    args: impl IntoIterator<Item = (&'a str, String)>,
  ) -> String {
    match &self.catalog {
      Some(catalog) => catalog.tr_args(key, args),
      None => key.to_owned(),
    }
  }

  /// BCP 47 tag of the loaded catalog, such as `pt-BR`.
  pub fn locale(&self) -> String {
    self.catalog.as_ref().map_or_else(
      || argvus_i18n::FALLBACK_LOCALE.to_owned(),
      |catalog| catalog.locale().to_owned(),
    )
  }

  /// The direction comes from `<locale>/locale.json`, which the ARGVUS
  /// desktop installs. Without the desktop only `backup.json` exists, so the
  /// language subtag decides.
  pub fn is_right_to_left(&self) -> bool {
    self.catalog.as_ref().is_some_and(|catalog| {
      catalog.direction() == TextDirection::RightToLeft
        || is_right_to_left_language(catalog.locale())
    })
  }

  pub fn direction(&self) -> TextDirection {
    if self.is_right_to_left() {
      TextDirection::RightToLeft
    } else {
      TextDirection::LeftToRight
    }
  }

  /// The message of a core error, followed by its details on the next line.
  pub fn error(&self, error: &crate::Error) -> String {
    format!("{}\n{error}", self.tr(error.message_key()))
  }
}

/// Languages written right to left, by their primary subtag.
const RIGHT_TO_LEFT_LANGUAGES: &[&str] =
  &["ar", "ckb", "dv", "fa", "he", "ps", "sd", "ug", "ur", "yi"];

fn is_right_to_left_language(locale: &str) -> bool {
  let language = locale.split(['-', '_']).next().unwrap_or_default();
  RIGHT_TO_LEFT_LANGUAGES.contains(&language)
}

/// The language of the user's `locale.conf`, or the POSIX locale without one.
fn user_locale() -> String {
  if argvus_i18n::config_path().is_some_and(|path| path.exists()) {
    return argvus_i18n::user_locale();
  }
  LOCALE_VARIABLES
    .iter()
    .filter_map(|name| env::var(name).ok())
    .find(|value| !value.is_empty() && value != "C" && value != "POSIX" && !value.starts_with("C."))
    .unwrap_or_else(|| DEFAULT_LOCALE.to_owned())
}

#[cfg(test)]
mod tests {
  use super::is_right_to_left_language;

  #[test]
  fn arabic_and_urdu_are_right_to_left_without_the_desktop_metadata() {
    assert!(is_right_to_left_language("ar"));
    assert!(is_right_to_left_language("ur-PK"));
    assert!(!is_right_to_left_language("pt-BR"));
    assert!(!is_right_to_left_language("en-US"));
  }
}
