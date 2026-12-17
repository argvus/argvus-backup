//! The interface preference shared with the ARGVUS desktop.
//!
//! When ARGVUS is installed, Control Center > Appearance > Application Style >
//! Application Interfaces keeps the choice between the window and the terminal
//! interface at [`INTERFACE_POINTER`], like it does for the other ARGVUS
//! applications. That value is then the source of truth: `config.toml` keeps
//! the choice only on systems without ARGVUS. ARGVUS Backup reads and writes it
//! through `argvus config`, so it never depends on the layout of the ARGVUS
//! configuration files.

use crate::config::Interface;
use crate::{Error, Result};
use std::process::{Command, Stdio};

/// JSON pointer of the preference in the ARGVUS configuration.
pub const INTERFACE_POINTER: &str = "/appearance/application_interfaces/backup";

/// Pointer of the ARGVUS window mode; `floating` allows no terminal applications.
const WINDOW_MODE_POINTER: &str = "/hyprland/window_mode";

/// The ARGVUS command line, found on `PATH`.
const ARGVUS: &str = "argvus";

/// Whether ARGVUS answers `argvus config`, so the preference is shared.
pub fn is_available() -> bool {
  effective_value(INTERFACE_POINTER).is_some()
}

/// The preference stored by ARGVUS: `None` without ARGVUS, the window when
/// ARGVUS has no value yet (what the Control Center shows too).
pub fn interface() -> Option<Interface> {
  effective_value(INTERFACE_POINTER).map(|value| match value.as_str() {
    "tui" => Interface::Tui,
    _ => Interface::Gui,
  })
}

/// Stores the preference in the ARGVUS configuration.
pub fn set_interface(interface: Interface) -> Result<()> {
  let value = match interface {
    Interface::Gui => "gui",
    Interface::Tui => "tui",
  };
  let output = Command::new(ARGVUS)
    .args(["config", "set", INTERFACE_POINTER, value])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .output()
    .map_err(|error| Error::Desktop {
      detail: error.to_string(),
    })?;
  if output.status.success() {
    return Ok(());
  }
  Err(Error::Desktop {
    detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
  })
}

/// Whether the ARGVUS window mode allows terminal applications. In the
/// floating mode the ARGVUS applications open their window instead.
pub fn allows_terminal_applications() -> bool {
  effective_value(WINDOW_MODE_POINTER).as_deref() != Some("floating")
}

/// The value ARGVUS uses at `pointer` (defaults included), or `None` when
/// ARGVUS is missing or fails. A pointer without a value gives `"null"`.
fn effective_value(pointer: &str) -> Option<String> {
  let output = Command::new(ARGVUS)
    .args(["config", "get", pointer, "--effective", "--raw"])
    .stdin(Stdio::null())
    .stderr(Stdio::null())
    .output()
    .ok()?;
  output
    .status
    .success()
    .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
