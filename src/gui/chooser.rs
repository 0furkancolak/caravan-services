//! The first view after a double click: asks for a config file and shows what is in it.
//! Nothing runs until the user has seen the services and pressed the start button.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, PathPromptOptions, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::button::ButtonVariants;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme, Disableable, Icon, Sizable, Theme};

use super::icons::AppIcon;
use super::theme::{NODE_RADIUS, SMALL_SIZE, surface};
use super::window::labeled_button;
use crate::app;
use crate::check;
use crate::cli::RunOptions;
use crate::config::{self, Config, ServiceSpec};
use crate::session::Session;

#[cfg(test)]
mod tests;

const TITLE: &str = "Choose a config file";
const EXPLANATION: &str =
    "A TOML file that lists the services of a project, usually named caravan-services.toml.";
const WARNING: &str =
    "The commands in this file run with your rights. Start only files that you know. Nothing runs yet.";
const HOME: &str = "~/";

/// The user has confirmed these services. Taken once by the window.
pub struct Confirmed(RefCell<Option<Session>>);

impl Confirmed {
    pub fn take(&self) -> Option<Session> {
        self.0.take()
    }
}

pub struct Chooser {
    options: RunOptions,
    path: Entity<InputState>,
    choice: Choice,
    /// Reads the file or waits for the file dialog. Dropping it forgets the result.
    work: Task<()>,
    _subscription: Subscription,
}

enum Choice {
    Nothing,
    Reading,
    Problem(String),
    /// Exactly what was read is started, even if the file changes in between.
    Ready(Config),
}

impl EventEmitter<Confirmed> for Chooser {}

impl Chooser {
    pub fn new(options: RunOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = cx.new(|cx| InputState::new(window, cx).placeholder("Path of the file"));
        path.update(cx, |path, cx| path.focus(window, cx));
        let subscription = cx.subscribe_in(&path, window, Self::path_changed);
        Self { options, path, choice: Choice::Nothing, work: Task::ready(()), _subscription: subscription }
    }

    fn path_changed(
        &mut self,
        path: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            // The services on the screen no longer belong to the path above them.
            InputEvent::Change => self.show(Choice::Nothing, cx),
            InputEvent::PressEnter { secondary: false, .. } => {
                let text = path.read(cx).value();
                self.read(&text, cx);
            }
            InputEvent::PressEnter { .. } => self.confirm(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    fn show(&mut self, choice: Choice, cx: &mut Context<Self>) {
        self.choice = choice;
        self.work = Task::ready(());
        cx.notify();
    }

    fn read(&mut self, text: &str, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            return;
        }
        let path = expand_home(text.trim(), std::env::home_dir());
        let selection = self.options.selection.clone();
        self.show(Choice::Reading, cx);
        let reading = cx.background_spawn(async move { read_config(&path, selection) });
        self.work = cx.spawn(async move |this, cx| {
            let result = reading.await;
            let _ = this.update(cx, |this, cx| {
                this.choice = result.map_or_else(Choice::Problem, Choice::Ready);
                cx.notify();
            });
        });
    }

    fn browse(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        self.show(Choice::Nothing, cx);
        self.work = cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = answer.await else { return };
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(Some(paths)) => this.take_path(paths, window, cx),
                Ok(None) => {}
                Err(_) => {
                    let text = "this system offers no file dialog, type the path instead".to_string();
                    this.show(Choice::Problem(text), cx);
                }
            });
        });
    }

    fn take_path(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = paths.first() else { return };
        let Some(text) = path.to_str().map(str::to_string) else {
            return self.show(Choice::Problem("the path is not valid UTF-8".to_string()), cx);
        };
        self.path.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
        self.read(&text, cx);
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.choice, Choice::Ready(_)) {
            return;
        }
        let Choice::Ready(config) = std::mem::replace(&mut self.choice, Choice::Nothing) else { return };
        match app::open_session(config, self.options.log_directory.clone()) {
            Ok(mut session) => {
                session.measure_usage();
                cx.emit(Confirmed(RefCell::new(Some(session))));
            }
            Err(problem) => self.show(Choice::Problem(problem), cx),
        }
    }

    fn render_path(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let browse = labeled_button("browse", AppIcon::Search, "Browse").on_click(cx.listener(Self::browse));
        let is_empty = self.path.read(cx).value().trim().is_empty();
        let check = labeled_button("check", AppIcon::Finished, "Check").disabled(is_empty).on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| {
                let text = this.path.read(cx).value();
                this.read(&text, cx);
            }),
        );
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w_0().child(Input::new(&self.path).small()))
            .child(check)
            .child(browse)
    }

    fn render_choice(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        match &self.choice {
            Choice::Nothing => div().text_color(theme.muted_foreground).child(EXPLANATION).into_any_element(),
            Choice::Reading => div().text_color(theme.muted_foreground).child("Reading…").into_any_element(),
            Choice::Problem(text) => {
                div().text_color(theme.danger).child(SharedString::from(text.clone())).into_any_element()
            }
            Choice::Ready(config) => {
                let start = labeled_button("start-chosen", AppIcon::Start, start_label(&config.services))
                    .primary()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.confirm(cx)));
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .gap(px(12.))
                    .child(render_services(&config.services, theme))
                    .child(div().flex_none().text_color(theme.warning).child(WARNING))
                    .child(div().flex().flex_none().justify_end().child(start))
                    .into_any_element()
            }
        }
    }
}

impl Render for Chooser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(TITLE);
        let logo = Icon::from(AppIcon::Logo).size(px(28.)).text_color(cx.theme().primary);
        div().relative().flex().flex_col().size_full().items_center().justify_center().p(px(24.)).child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(600.))
                .max_h_full()
                .gap(px(16.))
                .child(div().flex().flex_none().items_center().gap(px(12.)).child(logo).child(title))
                .child(self.render_path(cx))
                .child(self.render_choice(cx)),
        )
    }
}

/// Like the command `check`: the order and the facts, but no commands, which may hold secrets.
fn render_services(services: &[ServiceSpec], theme: &Theme) -> impl IntoElement {
    let rows = services.iter().enumerate().map(|(index, spec)| render_service(index, spec, theme));
    div()
        .id("chosen-services")
        .flex()
        .flex_col()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(12.))
        .gap(px(8.))
        .rounded(NODE_RADIUS)
        .border_1()
        .border_color(theme.border)
        .bg(surface(theme))
        .children(rows)
}

fn render_service(index: usize, spec: &ServiceSpec, theme: &Theme) -> Div {
    let facts = check::describe(spec);
    let number = div().w(px(20.)).flex_none().text_color(theme.muted_foreground);
    let about = div().flex_1().min_w_0().text_size(SMALL_SIZE).text_color(theme.muted_foreground);
    div()
        .flex()
        .flex_none()
        .items_start()
        .gap(px(8.))
        .child(number.child(format!("{}.", index + 1)))
        .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(spec.name.clone()))
        .when(!facts.is_empty(), |row| row.child(about.child(facts)))
}

fn start_label(services: &[ServiceSpec]) -> String {
    match services.len() {
        1 => "Start 1 service".to_string(),
        count => format!("Start {count} services"),
    }
}

/// A pipe would keep the reader waiting, and a directory cannot be read at all.
fn read_config(path: &Path, selection: config::Selection) -> Result<Config, String> {
    if path.exists() && !path.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    config::load(path, selection)
}

fn expand_home(text: &str, home: Option<PathBuf>) -> PathBuf {
    match (text.strip_prefix(HOME), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    }
}
