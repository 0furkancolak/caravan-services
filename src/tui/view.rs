use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};

use super::App;
use super::log_view::LogLine;
use crate::supervisor::{LogSource, Service, ServiceState, Supervisor};

const KEYS: &str = " ↑/↓ select   r restart   PgUp/PgDn/←/→ scroll   End follow   q quit";
const KEYS_WHILE_STOPPING: &str = " Stopping the services...   q again to kill them now";
const LIST_WIDTH_PERCENT: u16 = 30;
/// Fits the longest label of `state_label`.
const STATE_WIDTH: usize = 8;

pub fn draw(frame: &mut Frame, supervisor: &Supervisor, app: &mut App) {
    let [main_area, keys_area] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(frame.area());
    let [list_area, log_area] =
        Layout::horizontal([Constraint::Percentage(LIST_WIDTH_PERCENT), Constraint::Fill(1)])
            .areas(main_area);

    draw_services(frame, list_area, supervisor.services(), app.selected);
    draw_log(frame, log_area, &supervisor.services()[app.selected], app);
    let keys = if supervisor.is_shutting_down() { KEYS_WHILE_STOPPING } else { KEYS };
    frame.render_widget(Paragraph::new(keys).style(Style::new().fg(Color::DarkGray)), keys_area);
}

fn draw_services(frame: &mut Frame, area: Rect, services: &[Service], selected: usize) {
    let items = services.iter().map(|service| {
        let (label, color) = state_label(service.state());
        let state = Span::styled(format!("{label:STATE_WIDTH$} "), color);
        ListItem::new(Line::from(vec![state, Span::raw(service.name())]))
    });
    let list = List::new(items)
        .block(Block::bordered().title(" Services "))
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(Some(selected));
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_log(frame: &mut Frame, area: Rect, service: &Service, app: &mut App) {
    let log = &mut app.logs[app.selected];
    log.set_height(Block::bordered().inner(area).height.into());
    let lines: Vec<Line> = log.visible().map(styled_line).collect();
    let position = if log.is_following() { "" } else { "(scrolled) " };
    let block = Block::bordered().title(format!(" {} {position}", service.name()));
    frame.render_widget(Paragraph::new(lines).block(block).scroll((0, log.column())), area);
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
