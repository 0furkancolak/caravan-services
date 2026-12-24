use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};

use super::App;
use super::log_view::LogLine;
use crate::supervisor::{LogSource, Service, ServiceState, Supervisor};

/// Quitting comes first, so it stays visible when the line is cut.
const KEYS: &str = " q quit  r restart  ↑/↓ select  PgUp/PgDn/←/→/End scroll";
const KEYS_WHILE_STOPPING: &str = " q again to kill now  Stopping the services...";
const SCROLLED: &str = "(scrolled) ";
const BORDERS: usize = 2;
const TITLE_SPACES: usize = 2;
/// Fits the longest label of `state_label` and a space.
const STATE_WIDTH: usize = 9;

pub fn draw(frame: &mut Frame, supervisor: &Supervisor, app: &mut App) {
    let [main_area, keys_area] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(frame.area());
    let [list_area, log_area] = Layout::horizontal([
        Constraint::Length(list_width(supervisor.services(), main_area)),
        Constraint::Fill(1),
    ])
    .areas(main_area);

    draw_services(frame, list_area, supervisor.services(), app.selected);
    draw_log(frame, log_area, &supervisor.services()[app.selected], app);
    let keys = if supervisor.is_shutting_down() { KEYS_WHILE_STOPPING } else { KEYS };
    frame.render_widget(Paragraph::new(keys).style(Style::new().fg(Color::DarkGray)), keys_area);
}

/// Wide enough for every name, but at most half of the screen.
fn list_width(services: &[Service], area: Rect) -> u16 {
    let longest_name = services.iter().map(|service| service.name().len()).max().unwrap_or_default();
    let wanted = longest_name + STATE_WIDTH + BORDERS;
    u16::try_from(wanted).unwrap_or(u16::MAX).min(area.width / 2)
}

/// Names are ASCII, so one byte is one column.
fn shorten(name: &str, width: usize) -> String {
    if name.len() <= width {
        return name.to_string();
    }
    let kept: String = name.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}…")
}

fn draw_services(frame: &mut Frame, area: Rect, services: &[Service], selected: usize) {
    let name_width = usize::from(area.width).saturating_sub(STATE_WIDTH + BORDERS);
    let items = services.iter().map(|service| {
        let (label, color) = state_label(service.state());
        let state = Span::styled(format!("{label:STATE_WIDTH$}"), color);
        ListItem::new(Line::from(vec![state, Span::raw(shorten(service.name(), name_width))]))
    });
    let list = List::new(items)
        .block(Block::bordered().title(" Services "))
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(Some(selected));
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_log(frame: &mut Frame, area: Rect, service: &Service, app: &mut App) {
    let log = &mut app.logs[app.selected];
    let inner = Block::bordered().inner(area);
    log.set_height(inner.height.into());
    let longest = log.visible().map(|line| styled_line(line).width()).max().unwrap_or_default();
    log.limit_column(u16::try_from(longest).unwrap_or(u16::MAX).saturating_sub(inner.width));

    let marker = if log.is_scrolled() { SCROLLED } else { "" };
    let name_width = usize::from(inner.width).saturating_sub(marker.len() + TITLE_SPACES);
    let title = format!(" {} {marker}", shorten(service.name(), name_width));
    let lines: Vec<Line> = log.visible().map(styled_line).collect();
    let text = Paragraph::new(lines).block(Block::bordered().title(title)).scroll((0, log.column()));
    frame.render_widget(text, area);
}

fn styled_line(line: &LogLine) -> Line<'_> {
    match line.source {
        LogSource::Service => Line::raw(&line.text),
        LogSource::Supervisor => Line::styled(format!("-- {}", line.text), Color::Cyan),
    }
}

fn state_label(state: &ServiceState) -> (&'static str, Color) {
    match state {
        ServiceState::Waiting => ("waiting", Color::DarkGray),
        ServiceState::Starting { .. } => ("starting", Color::Yellow),
        ServiceState::Running => ("running", Color::Green),
        ServiceState::Stopping(_) => ("stopping", Color::Yellow),
        ServiceState::Exited => ("exited", Color::Blue),
        ServiceState::Failed(_) => ("failed", Color::Red),
        ServiceState::Stopped => ("stopped", Color::DarkGray),
    }
}
