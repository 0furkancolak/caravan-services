//! The first view after a double click: asks for a config file and shows what is in it.
//! Nothing runs until the user has seen the services and pressed the start button.

use std::cell::RefCell;
use std::path::{Path, PathBuf, is_separator};

use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, PathPromptOptions, Render, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Task, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::button::ButtonVariants;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme, Disableable, Sizable, Theme};

use super::APP_NAME;
use super::icons::AppIcon;
use super::theme::{SMALL_SIZE, panel};
use super::window::{ChooseFile, caption, labeled_button, small_icon, title, title_bar};
use crate::app;
use crate::check;
use crate::cli::RunOptions;
use crate::config::{self, Config, ServiceSpec};
use crate::session::Session;

#[cfg(test)]
mod tests;

pub const KEY_CONTEXT: &str = "Chooser";
const TITLE: &str = "Which services do you want to start?";
const PURPOSE: &str = "caravan-services starts the services that a project needs, each one as soon as the \
     services it needs are ready. It shows their state and their logs, and stops all of them when you close \
     the window.";
const FILE: &str = "The services stand in a settings file, usually caravan-services.toml in the folder of \
     the project. Nothing runs before you have seen them.";
const SAMPLE_HEADING: &str = "What the settings file looks like";
const SAMPLE: &str = r#"[services.db]
command = "postgres -D data"
ready_port = 5432

[services.api]
command = "npm run dev"
ready_http = "http://127.0.0.1:3000/health"
restart = "on-failure"
depends_on = ["db"]"#;
const WARNING: &str =
    "The commands in this file run with your rights. Start only files that you know. Nothing runs yet.";
const HOME: char = '~';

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
    /// The file dialog is open. A second one could open above it.
    Browsing,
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

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.choice, Choice::Browsing) {
            return;
        }
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        self.show(Choice::Browsing, cx);
        self.work = cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = answer.await else { return };
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(Some(paths)) => this.take_path(paths, window, cx),
                Ok(None) => this.show(Choice::Nothing, cx),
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

    fn render_path(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let choose = labeled_button("choose", AppIcon::OpenFile, "Choose a file")
            .tooltip_with_action("Choose the settings file", &ChooseFile, Some(KEY_CONTEXT))
            // Once the services are known, starting them is the main action.
            .when(!matches!(self.choice, Choice::Ready(_)), ButtonVariants::primary)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.browse(window, cx)));
        let is_empty = self.path.read(cx).value().trim().is_empty();
        let read = labeled_button("read", AppIcon::Finished, "Read")
            .tooltip("Read the file at this path")
            .disabled(is_empty)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let text = this.path.read(cx).value();
                this.read(&text, cx);
            }));
        let path = Input::new(&self.path).small().h(px(28.)).bg(panel(cx.theme()));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .child(choose)
            .child(div().flex_1().min_w_0().child(path.aria_label("Path of the settings file")))
            .child(read)
    }

    fn render_choice(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        match &self.choice {
            Choice::Nothing | Choice::Browsing => render_sample(theme),
            Choice::Reading => caption("Reading the file", theme),
            Choice::Problem(text) => render_problem(text, theme),
            Choice::Ready(config) => {
                let start = labeled_button("start-chosen", AppIcon::Start, start_label(&config.services))
                    .primary()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.confirm(cx)));
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .gap(px(12.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("In the order of the start"))
                    .child(render_services(&config.services, theme))
                    .child(div().flex_none().text_color(theme.warning).child(WARNING))
                    .child(div().flex().flex_none().child(start))
            }
        }
    }
}

impl Render for Chooser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let explanation = |text| div().text_color(cx.theme().muted_foreground).child(text);
        let column = div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(600.))
            .max_h_full()
            .gap(px(16.))
            .child(title(TITLE).flex_none())
            .when(!matches!(self.choice, Choice::Ready(_)), |column| {
                column.child(explanation(PURPOSE).flex_none()).child(explanation(FILE).flex_none())
            })
            .child(self.render_path(cx))
            .child(self.render_choice(cx));
        div()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &ChooseFile, window, cx| this.browse(window, cx)))
            .flex()
            .flex_col()
            .size_full()
            .child(title_bar(APP_NAME.into(), window, cx.theme()))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .justify_center()
                    .px(px(16.))
                    // The path stays in its place when the text below it changes.
                    .py(px(32.))
                    .bg(panel(cx.theme()))
                    .child(column),
            )
    }
}

fn render_problem(text: &str, theme: &Theme) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(8.))
        .text_color(theme.danger)
        .child(small_icon(AppIcon::Failed, theme.danger).mt(px(2.)))
        .child(div().flex_1().min_w_0().child(SharedString::from(text.to_string())))
}

fn render_sample(theme: &Theme) -> Div {
    let sample = div()
        .p(px(12.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .font_family(theme.mono_font_family.clone())
        .text_size(SMALL_SIZE)
        .children(SAMPLE.lines().map(|line| div().h(px(18.)).child(line)));
    div()
        .flex()
        .flex_col()
        .min_h_0()
        .overflow_hidden()
        .gap(px(8.))
        .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(SAMPLE_HEADING))
        .child(sample)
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
        .border_1()
        .border_color(theme.border)
        .children(rows)
}

fn render_service(index: usize, spec: &ServiceSpec, theme: &Theme) -> Div {
    let facts = check::describe(spec);
    let number = div().w(px(20.)).flex_none().text_color(theme.muted_foreground);
    let about = div().flex_1().min_w_0().text_size(SMALL_SIZE).text_color(theme.muted_foreground);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .min_h(px(28.))
        .px(px(12.))
        .child(number.child(format!("{}.", index + 1)))
        .child(div().flex_none().min_w(px(88.)).font_weight(FontWeight::SEMIBOLD).child(spec.name.clone()))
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
    let below_home = text.strip_prefix(HOME).and_then(|rest| rest.strip_prefix(is_separator));
    match (below_home, home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    }
}
