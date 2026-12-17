//! GTK 4 interface of ARGVUS Backup.
//!
//! The main window is a regular application window (it can be moved, resized
//! and sent to another workspace) themed with the shared ARGVUS picker frame.
//! The quick overlay is a layer-shell surface. Both only call
//! `argvus-backup-core`; this crate builds widgets and maps keys.

mod dialogs;
mod quick;
mod widgets;
mod window;

use argvus_backup_core::{APPLICATION_ID, Engine};
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

/// Application ID of the quick overlay; separate from the window's, so both
/// can be open at the same time.
const QUICK_ID: &str = "org.argvus.Backup.Quick";

/// Opens the window and returns when it closes. A second launch raises the
/// open window.
pub fn run(engine: Engine) -> ExitCode {
  let application = gtk::Application::builder()
    .application_id(APPLICATION_ID)
    .build();
  // The window's handlers hold weak references; this keeps it alive for as
  // long as the application runs.
  let open = Rc::new(RefCell::new(None));
  application.connect_activate(move |application| {
    if let Some(window) = application.active_window() {
      window.present();
      return;
    }
    set_direction(&engine);
    let ui = window::Ui::build(application, engine.clone());
    ui.present();
    *open.borrow_mut() = Some(ui);
  });
  exit_code(application.run_with_args::<&str>(&[]))
}

/// Opens the quick overlay and returns when it closes.
pub fn run_quick(engine: Engine) -> ExitCode {
  let application = gtk::Application::builder().application_id(QUICK_ID).build();
  let open = Rc::new(RefCell::new(None));
  application.connect_activate(move |application| {
    if let Some(window) = application.active_window() {
      window.present();
      return;
    }
    set_direction(&engine);
    *open.borrow_mut() = Some(quick::build(application, engine.clone()));
  });
  exit_code(application.run_with_args::<&str>(&[]))
}

fn set_direction(engine: &Engine) {
  if engine.texts().is_right_to_left() {
    gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
  }
}

fn exit_code(code: glib::ExitCode) -> ExitCode {
  if code == glib::ExitCode::SUCCESS {
    ExitCode::SUCCESS
  } else {
    ExitCode::FAILURE
  }
}
