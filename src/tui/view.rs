use std::time::Instant;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};

use super::{App, LogScope};
use crate::log_buffer::LogLine;
use crate::session::{NoticeKind, Session, format_uptime};
use crate::supervisor::{LogSource, Service, ServiceId, Tone};
use crate::usage::UsageHistory;

/// Quitting comes first, so it stays visible when the line is cut.
const SERVICE_KEYS: &str =
    " q quit  r restart  D with dependents  s stop/start  o open  R reload  ↑/↓ select";
const LOG_KEYS: &str = " a all logs  h history  PgUp/PgDn/←/→/End scroll";
const KEYS_WHILE_STOPPING: &str = " q again to kill now  Stopping the services...";
const SCROLLED: &str = "(scrolled) ";
const ALL_SERVICES: &str = "all services";
const HISTORY: &str = "history";
const BORDERS: usize = 2;
const TITLE_SPACES: usize = 2;
/// Fits the longest label of a state and a space.
const STATE_WIDTH: usize = 9;
const MAX_FOOTER_HEIGHT: usize = 4;

pub fn draw(frame: &mut Frame, session: &Session, app: &mut App) {
    let footer = footer(session, frame.area().width);
    let [main_area, footer_area] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(footer.height)]).areas(frame.area());
    let [list_area, log_area] = Layout::horizontal([
        Constraint::Length(list_width(session.services(), main_area)),
        Constraint::Fill(1),
    ])
    .areas(main_area);

    draw_services(frame, list_area, session.services(), app.selected);
    draw_log(frame, log_area, session, app);
    frame.render_widget(footer.text, footer_area);
}

struct Footer {
    text: Paragraph<'static>,
    height: u16,
}

/// The result of a reload, or the keys on as many lines as they need.
fn footer(session: &Session, width: u16) -> Footer {
    let width = usize::from(width.max(1));
    let (lines, color) = if let Some(notice) = session.notice() {
        let color = match notice.kind {
            NoticeKind::Information => Color::Cyan,
            NoticeKind::Error => Color::Red,
        };
        (cut_into_lines(&notice.text, width), color)
    } else if session.is_shutting_down() {
        (vec![KEYS_WHILE_STOPPING.to_string()], Color::DarkGray)
    } else if SERVICE_KEYS.chars().count() + LOG_KEYS.chars().count() <= width {
        (vec![format!("{SERVICE_KEYS}{LOG_KEYS}")], Color::DarkGray)
    } else {
        (vec![SERVICE_KEYS.to_string(), LOG_KEYS.to_string()], Color::DarkGray)
    };
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    let text = Paragraph::new(lines.into_iter().map(Line::from).collect::<Vec<_>>()).style(color);
    Footer { text, height }
}

fn cut_into_lines(text: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars.chunks(width).take(MAX_FOOTER_HEIGHT).map(|line| line.iter().collect()).collect()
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

fn draw_services(frame: &mut Frame, area: Rect, services: &[Service], selected: ServiceId) {
    let name_width = usize::from(area.width).saturating_sub(STATE_WIDTH + BORDERS);
    let items = services.iter().map(|service| {
        let label = service.state().label();
        let color = tone_color(service.state().tone());
        let state = Span::styled(format!("{label:STATE_WIDTH$}"), color);
        ListItem::new(Line::from(vec![state, Span::raw(shorten(service.name(), name_width))]))
    });
    let list = List::new(items)
        .block(Block::bordered().title(" Services "))
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state =
        ListState::default().with_selected(services.iter().position(|service| service.id() == selected));
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_log(frame: &mut Frame, area: Rect, session: &Session, app: &mut App) {
    let choice = app.log_choice();
    let Some(log) = session.log(choice) else { return };
    let view = app.views.entry(choice).or_default();
    let inner = Block::bordered().inner(area);
    view.set_height(inner.height.into());
    let lines: Vec<Line> = view.visible(log).map(|line| styled_line(line, app.scope)).collect();
    let longest = lines.iter().map(Line::width).max().unwrap_or_default();
    view.limit_column(u16::try_from(longest).unwrap_or(u16::MAX).saturating_sub(inner.width));

    let marker = if view.is_scrolled() { SCROLLED } else { "" };
    let title_width = usize::from(inner.width).saturating_sub(marker.len() + TITLE_SPACES);
    let title = format!(" {} {marker}", log_title(session, app.scope, app.selected, title_width));
    let text = Paragraph::new(lines).block(Block::bordered().title(title)).scroll((0, view.column()));
    frame.render_widget(text, area);
}

/// Everything but the name is left out when there is no room for it.
fn log_title(session: &Session, scope: LogScope, selected: ServiceId, width: usize) -> String {
    let service = match scope {
        LogScope::Selected => session.service(selected),
        LogScope::All => return shorten(ALL_SERVICES, width),
        LogScope::History => return shorten(HISTORY, width),
    };
    let Some(service) = service else { return String::new() };
    let port = service.port().map(|port| format!("  port {port}")).unwrap_or_default();
    let uptime = service.uptime(Instant::now()).map(|uptime| format!("  up {}", format_uptime(uptime)));
    let usage = session.usage(selected).and_then(UsageHistory::latest);
    let usage = usage.map(|usage| format!("  {}", usage.describe())).unwrap_or_default();
    let full = format!("{}{port}{}{usage}", service.name(), uptime.unwrap_or_default());
    if full.len() <= width { full } else { shorten(service.name(), width) }
}

fn styled_line(line: &LogLine, scope: LogScope) -> Line<'_> {
    let service = match scope {
        LogScope::Selected => String::new(),
        LogScope::All => format!("{} | ", line.service),
        LogScope::History => format!("{:>7} ago  {} ", format_uptime(line.at.elapsed()), line.service),
    };
    match line.source {
        LogSource::Service => Line::from(vec![Span::raw(service), Span::raw(&*line.text)]),
        LogSource::Supervisor => Line::styled(format!("{service}-- {}", line.text), Color::Cyan),
    }
}

fn tone_color(tone: Tone) -> Color {
    match tone {
        Tone::Good => Color::Green,
        Tone::Busy => Color::Yellow,
        Tone::Done => Color::Blue,
        Tone::Bad => Color::Red,
        Tone::Quiet => Color::DarkGray,
    }
}
