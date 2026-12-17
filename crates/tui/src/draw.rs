//! Rendering of the TUI. Reads the `App` state only; no I/O happens here.

use crate::app::{App, Overlay, Page, Row, Tone};
use crate::hints;
use argvus_backup_core::format;
use argvus_theme::Theme;
use argvus_tui::chrome::{centered, draw_help, draw_live_header, draw_too_small};
use argvus_tui::confirm::{ChoiceDialog, ConfirmDialog, draw_choice, draw_confirm};
use argvus_tui::picker;
use argvus_tui::text::display_width;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
  Block, BorderType, Clear, Gauge, List, ListItem, ListState, Paragraph, Wrap,
};

/// Width of the label column of the pages.
const LABEL_WIDTH: usize = 26;

pub fn draw(frame: &mut Frame, app: &App, theme: &Theme) {
  let texts = app.engine.texts();
  let area = frame.area();
  frame.render_widget(Block::new().bg(theme.background).fg(theme.foreground), area);
  if area.width < argvus_tui::MIN_WIDTH || area.height < argvus_tui::MIN_HEIGHT {
    draw_too_small(
      frame,
      area,
      theme,
      &texts.tr("tui.too_small"),
      &texts.tr("tui.minimum"),
      &texts.tr("tui.current"),
    );
    return;
  }
  let inner = area.inner(Margin::new(1, 0));
  let footer_hints = hints::footer(app);
  let footer_labels: Vec<(&str, &str)> = footer_hints
    .iter()
    .map(|(key, label)| (*key, label.as_str()))
    .collect();
  let footer_height = footer_height(&footer_labels, inner.width);
  let status_height = app.status.as_ref().map_or(0, |status| {
    u16::try_from(status.text.lines().count())
      .unwrap_or(1)
      .clamp(1, 3)
  });
  let task_height = if app.running.is_some() { 2 } else { 0 };
  let [header, tabs, body, task_area, status_area, footer_area] = Layout::vertical([
    Constraint::Length(2),
    Constraint::Length(1),
    Constraint::Fill(1),
    Constraint::Length(task_height),
    Constraint::Length(status_height),
    Constraint::Length(footer_height),
  ])
  .areas(inner);

  let summary = header_summary(app);
  draw_live_header(
    frame,
    header,
    theme,
    &texts.tr("app.name"),
    summary.as_deref(),
  );
  draw_tabs(frame, tabs, app, theme);
  draw_rows(frame, body, app, theme);
  draw_task(frame, task_area, app, theme);
  if let Some(status) = &app.status {
    let color = if status.is_error {
      theme.error
    } else {
      theme.success
    };
    frame.render_widget(
      Paragraph::new(status.text.as_str())
        .style(Style::new().fg(color))
        .wrap(Wrap { trim: true }),
      status_area,
    );
  }
  picker::footer(frame, footer_area, theme, &footer_labels);
  draw_overlay(frame, area, app, theme);
}

/// `Docs · Ready` in the header.
fn header_summary(app: &App) -> Option<String> {
  let preset = app.selected_preset()?;
  let last = app
    .overview
    .as_ref()
    .and_then(|status| status.last.as_ref())
    .map(|record| {
      format!(
        "{} {}",
        app.engine.texts().tr(record.outcome.key()),
        format::moment(app.engine.texts(), record.started)
      )
    });
  Some(match last {
    Some(last) => format!("{} · {last}", preset.name),
    None => preset.name.clone(),
  })
}

fn draw_tabs(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
  let texts = app.engine.texts();
  let current = if app.page == Page::Editor {
    Page::Presets
  } else {
    app.page
  };
  let mut spans = Vec::new();
  for (index, page) in Page::TABS.iter().enumerate() {
    let label = format!(" {} {} ", index + 1, texts.tr(page.title_key()));
    let style = if *page == current {
      Style::new()
        .fg(theme.selected_foreground)
        .bg(theme.selected_background)
        .add_modifier(Modifier::BOLD)
    } else {
      Style::new().fg(theme.muted)
    };
    spans.push(Span::styled(label, style));
    spans.push(Span::raw(" "));
  }
  frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn tone_color(tone: Tone, theme: &Theme) -> Color {
  match tone {
    Tone::Normal => theme.foreground,
    Tone::Muted => theme.muted,
    Tone::Success => theme.success,
    Tone::Warning => theme.warning,
    Tone::Error => theme.error,
  }
}

fn draw_rows(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
  let texts = app.engine.texts();
  let title = match (&app.page, &app.editor) {
    (Page::Editor, Some(editor)) => {
      let mut title = format!("{} · {}", texts.tr("page.editor"), editor.preset.name);
      if editor.dirty {
        title.push_str(" ●");
      }
      title
    }
    _ => texts.tr(app.page.title_key()),
  };
  let block = panel(theme, title);
  let inner = block.inner(area);
  frame.render_widget(block, area);

  let rows = app.rows();
  let cursor = app.cursor();
  let mut selected_line = None;
  let mut action_index = 0;
  let width = usize::from(inner.width);
  let items: Vec<ListItem> = rows
    .iter()
    .enumerate()
    .map(|(line, row)| {
      let selected = row.action.is_some() && {
        let is_cursor = action_index == cursor;
        action_index += 1;
        is_cursor
      };
      if selected {
        selected_line = Some(line);
      }
      ListItem::new(row_line(row, selected, width, theme))
    })
    .collect();
  let mut state = ListState::default().with_selected(selected_line);
  frame.render_stateful_widget(List::new(items), inner, &mut state);
}

fn row_line(row: &Row, selected: bool, width: usize, theme: &Theme) -> Line<'static> {
  if row.section {
    return Line::from(Span::styled(
      row.label.clone(),
      Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
    ));
  }
  let marker = if selected { "› " } else { "  " };
  let mark = if row.marked { "[x] " } else { "" };
  let label = format!("{marker}{mark}{}", row.label);
  let padding = LABEL_WIDTH.saturating_sub(display_width(&label)).max(1);
  let value_color = tone_color(row.tone, theme);
  let used = display_width(&label) + padding;
  let value = truncate(&row.value, width.saturating_sub(used));
  let mut line = Line::from(vec![
    Span::raw(label),
    Span::raw(" ".repeat(padding)),
    Span::styled(value, Style::new().fg(value_color)),
  ]);
  if selected {
    line = line.style(
      Style::new()
        .fg(theme.selected_foreground)
        .bg(theme.selected_background),
    );
  } else if row.action.is_none() && row.label.is_empty() {
    line = line.style(Style::new().fg(value_color));
  }
  line
}

/// Cuts `text` to `width` columns, with `…` when cut.
fn truncate(text: &str, width: usize) -> String {
  if display_width(text) <= width {
    return text.to_owned();
  }
  let mut out = String::new();
  for character in text.chars() {
    if display_width(&out) + 2 > width {
      break;
    }
    out.push(character);
  }
  out.push('…');
  out
}

fn draw_task(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
  let Some(running) = &app.running else {
    return;
  };
  if area.height == 0 {
    return;
  }
  let texts = app.engine.texts();
  let [label_area, gauge_area] =
    Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
  let mut label = texts.tr(running.kind.running_key());
  let ratio = running.progress.as_ref().map(|progress| {
    if let Some(current) = &progress.current {
      label = format!("{label} {current}");
    }
    progress.fraction.clamp(0.0, 1.0)
  });
  frame.render_widget(
    Paragraph::new(truncate(&label, usize::from(area.width))).style(Style::new().fg(theme.accent)),
    label_area,
  );
  let detail = running
    .progress
    .as_ref()
    .map_or_else(String::new, |progress| {
      format!(
        "{} · {}",
        format::bytes(progress.bytes_done),
        texts.tr_args("task.files", [("count", progress.files_done.to_string())])
      )
    });
  frame.render_widget(
    Gauge::default()
      .ratio(ratio.unwrap_or(0.0))
      .label(detail)
      .gauge_style(Style::new().fg(theme.accent).bg(theme.surface)),
    gauge_area,
  );
}

fn draw_overlay(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
  let texts = app.engine.texts();
  match &app.overlay {
    Some(Overlay::Edit { editor, .. }) => {
      editor.draw(
        frame,
        area,
        theme,
        &format!(" {} ", texts.tr("tui.editor_hint")),
      );
    }
    Some(Overlay::Confirm {
      title,
      message,
      confirm,
      danger,
      state,
      ..
    }) => draw_confirm(
      frame,
      area,
      theme,
      ConfirmDialog {
        title,
        message,
        confirm,
        cancel: &texts.tr("confirm.cancel"),
        danger: *danger,
        deadline: None,
      },
      state,
    ),
    Some(Overlay::Choice {
      title,
      message,
      options,
      state,
      ..
    }) => {
      let labels: Vec<&str> = options.iter().map(String::as_str).collect();
      draw_choice(
        frame,
        area,
        theme,
        ChoiceDialog {
          title,
          message,
          options: &labels,
          cancel: &texts.tr("confirm.cancel"),
          danger: false,
        },
        state,
      );
    }
    Some(Overlay::Help) => draw_help(
      frame,
      area,
      theme,
      &texts.tr("tui.help_title"),
      &hints::help_lines(texts),
    ),
    Some(Overlay::Details { title, lines }) => {
      let width = area.width.saturating_sub(8).clamp(36, 90);
      let height = (u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2))
      .min(area.height);
      let popup = centered(area, width, height);
      frame.render_widget(Clear, popup);
      frame.render_widget(
        Paragraph::new(lines.join("\n"))
          .wrap(Wrap { trim: false })
          .style(Style::new().fg(theme.foreground).bg(theme.background))
          .block(panel(theme, title.clone())),
        popup,
      );
    }
    None => {}
  }
}

fn footer_height(hints: &[(&str, &str)], width: u16) -> u16 {
  let total: usize = hints
    .iter()
    .map(|(key, label)| display_width(key) + display_width(label) + 5)
    .sum();
  let lines = total.div_ceil(usize::from(width.max(1))).clamp(1, 3);
  u16::try_from(lines).unwrap_or(1) + 1
}

fn panel<'a>(theme: &Theme, title: String) -> Block<'a> {
  let corners = if theme.rounded_corners {
    BorderType::Rounded
  } else {
    BorderType::Plain
  };
  Block::bordered()
    .border_type(corners)
    .border_style(Style::new().fg(theme.border))
    .title(Span::styled(format!(" {title} "), Style::new().bold()))
}
