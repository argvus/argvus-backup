//! Small widget builders shared by the window and the quick overlay.

use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// CSS for what the shared picker frame does not style. Colors come from the
/// theme (`currentColor`, the picker's accent on selected rows).
const EXTRA_CSS: &str = "
  .argvus-picker .backup-error { color: #e06666; }
  .argvus-picker .backup-warning { color: #e0b050; }
  .argvus-picker .backup-success { color: #5cc97b; }
  .argvus-picker .backup-muted { opacity: .65; }
  .argvus-picker .backup-section { font-size: 18px; font-weight: bold; padding-bottom: 6px; border-bottom: 1px solid alpha(currentColor, .22); }
  .argvus-picker .backup-status { padding: 4px 0 10px; border-bottom: 1px solid alpha(currentColor, .22); }
  .argvus-picker .backup-card { border: 1px solid alpha(currentColor, .3); border-radius: 4px; }
  .argvus-picker .backup-card > row, .argvus-picker .backup-card row { border-bottom-color: alpha(currentColor, .18); }
  .argvus-picker button.backup-action { padding: 10px 14px; border: 1px solid alpha(currentColor, .35); border-radius: 4px; background: transparent; box-shadow: none; color: inherit; }
  .argvus-picker button.backup-action:hover { background: alpha(currentColor, .08); }
  .argvus-picker button.backup-action:focus-visible { outline: 2px solid alpha(currentColor, .8); outline-offset: -2px; }
  .argvus-picker button.backup-primary { background: alpha(currentColor, .10); border-width: 2px; }
  .argvus-picker button.backup-action image { -gtk-icon-size: 28px; }
  .argvus-picker .backup-pages button { padding: 4px 14px; border: 1px solid transparent; border-radius: 4px; background: transparent; box-shadow: none; color: inherit; opacity: .75; }
  .argvus-picker .backup-pages button:checked { opacity: 1; border-color: alpha(currentColor, .6); background: alpha(currentColor, .14); font-weight: bold; }
  .argvus-picker .backup-table-header { font-weight: bold; padding: 6px 12px; border-bottom: 1px solid alpha(currentColor, .3); }
  .argvus-picker .backup-table-row { padding: 6px 12px; border-bottom: 1px solid alpha(currentColor, .12); }
  .argvus-picker progressbar trough { min-height: 10px; border: 1px solid alpha(currentColor, .5); background: transparent; }
  .argvus-picker progressbar progress { min-height: 10px; }
  .argvus-picker .backup-task { border-top: 1px solid alpha(currentColor, .22); padding-top: 8px; }
  .argvus-picker button.backup-small { padding: 2px 10px; border: 1px solid alpha(currentColor, .45); border-radius: 4px; background: transparent; box-shadow: none; color: inherit; }
  .argvus-picker button.backup-small:hover { background: alpha(currentColor, .1); }
  .argvus-picker dropdown > button { padding: 2px 10px; border: 1px solid alpha(currentColor, .45); border-radius: 4px; background: transparent; box-shadow: none; color: inherit; }
  .argvus-picker entry, .argvus-picker spinbutton { border: 1px solid alpha(currentColor, .35); border-radius: 4px; background: transparent; color: inherit; }
  .argvus-picker .backup-dialog { padding: 20px; }
";

pub fn install_css(window: &gtk::Window) {
  let provider = gtk::CssProvider::new();
  provider.load_from_string(EXTRA_CSS);
  gtk::style_context_add_provider_for_display(
    &WidgetExt::display(window),
    &provider,
    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
  );
}

/// Lets dead keys and the compose key build accented letters in a text field
/// when no input method runs (GTK 4.20+ on Wayland leaves them to one).
pub fn compose_dead_keys(widget: &impl IsA<gtk::Widget>) {
  const SIMPLE: Option<&str> = Some("gtk-im-context-simple");
  if let Some(text) = widget
    .upcast_ref::<gtk::Widget>()
    .downcast_ref::<gtk::Editable>()
    .and_then(|editable| editable.delegate())
    .and_downcast::<gtk::Text>()
  {
    text.set_im_module(SIMPLE);
  }
}

/// A left-aligned label with one of the picker's text classes.
pub fn label(text: &str, class: &str) -> gtk::Label {
  let label = gtk::Label::builder()
    .label(text)
    .xalign(0.0)
    .ellipsize(gtk::pango::EllipsizeMode::End)
    .build();
  if !class.is_empty() {
    label.add_css_class(class);
  }
  label
}

/// A section title, such as "Backup" or "Actions".
pub fn section(text: &str) -> gtk::Label {
  let label = label(text, "backup-section");
  label.set_accessible_role(gtk::AccessibleRole::Heading);
  label
}

/// A wrapping notice that screen readers announce.
pub fn notice() -> gtk::Label {
  gtk::Label::builder()
    .xalign(0.0)
    .wrap(true)
    .selectable(true)
    .visible(false)
    .accessible_role(gtk::AccessibleRole::Alert)
    .build()
}

/// Color classes of a notice or a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
  Normal,
  Muted,
  Success,
  Warning,
  Error,
}

impl Tone {
  fn class(self) -> Option<&'static str> {
    match self {
      Self::Normal => None,
      Self::Muted => Some("backup-muted"),
      Self::Success => Some("backup-success"),
      Self::Warning => Some("backup-warning"),
      Self::Error => Some("backup-error"),
    }
  }
}

/// Gives `widget` the color of `tone`, replacing the previous one.
pub fn set_tone(widget: &impl IsA<gtk::Widget>, tone: Tone) {
  for class in [
    "backup-muted",
    "backup-success",
    "backup-warning",
    "backup-error",
  ] {
    widget.remove_css_class(class);
  }
  if let Some(class) = tone.class() {
    widget.add_css_class(class);
  }
}

/// Shows `text` in `label` with `tone`; `None` hides it.
pub fn show_notice(label: &gtk::Label, text: Option<(&str, Tone)>) {
  match text {
    Some((text, tone)) => {
      label.set_text(text);
      set_tone(label, tone);
      label.set_visible(true);
    }
    None => label.set_visible(false),
  }
}

/// A row with an icon, a title, a detail and an optional control at the end.
pub fn row(
  icon: &str,
  title: &str,
  detail: &str,
  suffix: Option<&gtk::Widget>,
) -> (gtk::ListBoxRow, gtk::Label) {
  let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
  if !icon.is_empty() {
    let image = gtk::Image::from_icon_name(icon);
    image.add_css_class("row-icon");
    content.append(&image);
  }
  let labels = gtk::Box::new(gtk::Orientation::Vertical, 3);
  labels.set_hexpand(true);
  let title_label = label(title, "row-title");
  labels.append(&title_label);
  let detail_label = label(detail, "detail");
  detail_label.set_tooltip_text(Some(detail));
  detail_label.set_visible(!detail.is_empty());
  labels.append(&detail_label);
  content.append(&labels);
  if let Some(suffix) = suffix {
    suffix.set_valign(gtk::Align::Center);
    content.append(suffix);
  }
  let row = gtk::ListBoxRow::builder().child(&content).build();
  row.update_property(&[gtk::accessible::Property::Label(title)]);
  (row, detail_label)
}

/// What a row of an [`ActionList`] runs; `None` for a read-only row.
pub type RowAction = Option<Rc<dyn Fn()>>;

/// A list whose rows run an action when activated. Read-only rows are drawn
/// but can be neither selected nor focused, so the keyboard skips them.
pub struct ActionList {
  pub list: gtk::ListBox,
  actions: RefCell<Vec<RowAction>>,
  /// A row had the keyboard focus when the list was cleared.
  had_focus: Cell<bool>,
}

impl ActionList {
  pub fn new(label: &str) -> Rc<Self> {
    let list = gtk::ListBox::builder()
      .selection_mode(gtk::SelectionMode::Single)
      .build();
    list.update_property(&[gtk::accessible::Property::Label(label)]);
    let this = Rc::new(Self {
      list,
      actions: RefCell::new(Vec::new()),
      had_focus: Cell::new(false),
    });
    let weak = Rc::downgrade(&this);
    this.list.connect_row_activated(move |_, row| {
      let Some(this) = weak.upgrade() else { return };
      let action = usize::try_from(row.index())
        .ok()
        .and_then(|index| this.actions.borrow().get(index).cloned().flatten());
      if let Some(action) = action {
        action();
      }
    });
    this
  }

  /// Removes every row. [`Self::select_near`] gives the keyboard focus back
  /// when a row had it; otherwise it would land on the next button.
  pub fn clear(&self) {
    self
      .had_focus
      .set(self.had_focus.get() || self.list.focus_child().is_some());
    self.list.remove_all();
    self.actions.borrow_mut().clear();
  }

  pub fn push(&self, row: &gtk::ListBoxRow, action: RowAction) {
    if action.is_none() {
      row.set_selectable(false);
      row.set_activatable(false);
      row.set_focusable(false);
    }
    self.list.append(row);
    self.actions.borrow_mut().push(action);
  }

  /// A section caption, never selected.
  pub fn push_caption(&self, text: &str) {
    let row = gtk::ListBoxRow::builder()
      .child(&label(text, "backup-section"))
      .build();
    self.push(&row, None);
  }

  /// Selects the first selectable row at or after `index`.
  pub fn select_near(&self, index: i32) {
    let rows: Vec<gtk::ListBoxRow> = (0..)
      .map_while(|position| self.list.row_at_index(position))
      .collect();
    let found = rows
      .iter()
      .skip(usize::try_from(index.max(0)).unwrap_or(0))
      .chain(rows.iter().rev())
      .find(|row| row.is_selectable());
    self.list.select_row(found);
    if self.had_focus.take()
      && let Some(row) = found
    {
      row.grab_focus();
    }
  }

  pub fn selected_index(&self) -> i32 {
    self.list.selected_row().map_or(0, |row| row.index())
  }
}

/// Replaces the footer hints in `holder`.
pub fn set_footer(holder: &gtk::Box, hints: &[(&str, String)]) {
  while let Some(child) = holder.first_child() {
    holder.remove(&child);
  }
  let hints: Vec<(&str, &str)> = hints
    .iter()
    .map(|(key, label)| (*key, label.as_str()))
    .collect();
  argvus_theme_selector::picker::footer(holder, &hints);
}
