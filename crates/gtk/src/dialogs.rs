//! Dialogs of the window. Confirmations always focus **Cancel**: a risky
//! action needs a deliberate choice, never a reflex Enter.

use crate::widgets;
use argvus_backup_core::texts::Texts;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::rc::Rc;

/// Asks to confirm; runs `confirmed` only when the confirm button is chosen.
pub fn confirm(
  parent: &gtk::Window,
  texts: &Texts,
  title: &str,
  message: &str,
  confirm: &str,
  confirmed: impl FnOnce() + 'static,
) {
  choose(
    parent,
    texts,
    title,
    message,
    &[confirm.to_owned()],
    move |_| confirmed(),
  );
}

/// Shows what a choice means before it is made. Cancel has the focus when
/// `risky`; otherwise the confirm button has it.
pub fn review(
  parent: &gtk::Window,
  texts: &Texts,
  title: &str,
  message: &str,
  confirm: &str,
  risky: bool,
  confirmed: impl FnOnce() + 'static,
) {
  let default = (!risky).then_some(0);
  ask(
    parent,
    texts,
    (title, message),
    &[confirm.to_owned()],
    default,
    move |_| confirmed(),
  );
}

/// Asks to pick one of `options`; Cancel is last and has the focus.
/// `chosen` gets the index of the option.
pub fn choose(
  parent: &gtk::Window,
  texts: &Texts,
  title: &str,
  message: &str,
  options: &[String],
  chosen: impl FnOnce(usize) + 'static,
) {
  ask(parent, texts, (title, message), options, None, chosen);
}

/// The dialog behind the others: `default` is the focused option, `None` for
/// Cancel.
fn ask(
  parent: &gtk::Window,
  texts: &Texts,
  (title, message): (&str, &str),
  options: &[String],
  default: Option<i32>,
  chosen: impl FnOnce(usize) + 'static,
) {
  let mut buttons: Vec<String> = options.to_vec();
  buttons.push(texts.tr("confirm.cancel"));
  let cancel = i32::try_from(options.len()).unwrap_or(0);
  let dialog = gtk::AlertDialog::builder()
    .modal(true)
    .message(title)
    .detail(message)
    .buttons(buttons.iter().map(String::as_str).collect::<Vec<_>>())
    .cancel_button(cancel)
    .default_button(default.unwrap_or(cancel))
    .build();
  dialog.choose(Some(parent), gio::Cancellable::NONE, move |result| {
    if let Ok(index) = result
      && index != cancel
      && let Ok(index) = usize::try_from(index)
    {
      chosen(index);
    }
  });
}

/// Shows text the user only reads, such as a run's errors.
pub fn details(parent: &gtk::Window, texts: &Texts, title: &str, text: &str) {
  let dialog = gtk::AlertDialog::builder()
    .modal(true)
    .message(title)
    .detail(text)
    .buttons([texts.tr("hint.close")])
    .build();
  dialog.show(Some(parent));
}

/// A field to fill: the text of the field and whether it is a password.
pub struct Ask<'a> {
  pub title: &'a str,
  pub prompt: &'a str,
  pub initial: &'a str,
  pub password: bool,
}

/// Asks for one line of text in a small modal window. Enter accepts, Esc
/// cancels. `done` gets the text when accepted.
pub fn ask_text(
  parent: &gtk::Window,
  texts: &Texts,
  ask: &Ask<'_>,
  done: impl Fn(String) + 'static,
) {
  let window = gtk::Window::builder()
    .title(ask.title)
    .modal(true)
    .transient_for(parent)
    .default_width(520)
    .resizable(false)
    .build();
  for class in parent.css_classes() {
    window.add_css_class(&class);
  }
  let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
  content.add_css_class("panel");
  content.add_css_class("backup-dialog");
  content.add_css_class("accent-editor");
  content.append(&widgets::label(ask.title, "heading"));
  let entry: gtk::Widget = if ask.password {
    gtk::PasswordEntry::builder()
      .show_peek_icon(true)
      .activates_default(true)
      .hexpand(true)
      .build()
      .upcast()
  } else {
    let entry = gtk::Entry::builder()
      .text(ask.initial)
      .activates_default(true)
      .hexpand(true)
      .build();
    widgets::compose_dead_keys(&entry);
    entry.upcast()
  };
  entry.update_property(&[gtk::accessible::Property::Label(ask.prompt)]);
  let prompt = gtk::Label::builder()
    .label(ask.prompt)
    .xalign(0.0)
    .wrap(true)
    .mnemonic_widget(&entry)
    .css_classes(["detail"])
    .build();
  content.append(&prompt);
  content.append(&entry);
  let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
  buttons.set_halign(gtk::Align::End);
  let cancel = gtk::Button::with_label(&texts.tr("confirm.cancel"));
  let accept = gtk::Button::with_label(&texts.tr("confirm.ok"));
  accept.add_css_class("suggested-action");
  buttons.append(&cancel);
  buttons.append(&accept);
  content.append(&buttons);
  window.set_child(Some(&content));
  window.set_default_widget(Some(&accept));

  let done = Rc::new(done);
  let accept_window = window.downgrade();
  let accept_entry = entry.clone();
  accept.connect_clicked(move |_| {
    let text = accept_entry
      .downcast_ref::<gtk::Editable>()
      .map(|editable| editable.text().to_string())
      .unwrap_or_default();
    if let Some(window) = accept_window.upgrade() {
      window.close();
    }
    done(text);
  });
  let cancel_window = window.downgrade();
  cancel.connect_clicked(move |_| {
    if let Some(window) = cancel_window.upgrade() {
      window.close();
    }
  });
  let keys = gtk::EventControllerKey::new();
  let escape_window = window.downgrade();
  keys.connect_key_pressed(move |_, key, _, _| {
    if key == gdk::Key::Escape {
      if let Some(window) = escape_window.upgrade() {
        window.close();
      }
      return glib::Propagation::Stop;
    }
    glib::Propagation::Proceed
  });
  window.add_controller(keys);
  window.present();
  entry.grab_focus();
}
