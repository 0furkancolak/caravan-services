//! The commands of the menus and their shortcuts, in one table.

use gpui::{Action, KeyBinding};

use super::chooser;
use super::update_bar::{CHECKS_LABEL, ChangeUpdateChecks, LOOK_LABEL, LookForUpdate};
use super::window::{
    ChangeTheme, ChooseFile, CloseWindow, Copy, Find, GrowLog, JumpToError, KEY_CONTEXT, Leave, NextLog,
    OpenPage, Quit, ReloadConfig, RestartSelected, RestartWithDependents, SelectDependency, SelectDependent,
    SelectNext, SelectPrevious, ShrinkLog, StartAll, StopAll, StopOrStartSelected, ToggleDetails, ToggleLog,
};

/// Cmd on macOS, Ctrl elsewhere.
macro_rules! shortcut {
    ($key:literal) => {
        if cfg!(target_os = "macos") { concat!("cmd-", $key) } else { concat!("ctrl-", $key) }
    };
}

pub struct MenuEntry {
    pub label: &'static str,
    pub action: Box<dyn Action>,
    /// None for commands that are rarely needed.
    binding: Option<KeyBinding>,
}

fn entry(label: &'static str, shortcut: &'static str, action: impl Action) -> MenuEntry {
    let boxed = action.boxed_clone();
    MenuEntry { label, action: boxed, binding: Some(KeyBinding::new(shortcut, action, Some(KEY_CONTEXT))) }
}

fn without_shortcut(label: &'static str, action: impl Action) -> MenuEntry {
    MenuEntry { label, action: Box::new(action), binding: None }
}

pub fn update_menu() -> Vec<MenuEntry> {
    vec![without_shortcut(LOOK_LABEL, LookForUpdate), without_shortcut(CHECKS_LABEL, ChangeUpdateChecks)]
}

pub fn service_menu() -> Vec<MenuEntry> {
    vec![
        entry("Start or stop", shortcut!("s"), StopOrStartSelected),
        entry("Restart", shortcut!("r"), RestartSelected),
        entry("Restart with everything that needs it", shortcut!("d"), RestartWithDependents),
        entry("Open the page in the browser", shortcut!("o"), OpenPage),
        entry("Start all", shortcut!("shift-s"), StartAll),
        entry("Stop all", shortcut!("shift-x"), StopAll),
        entry("Read the settings file again", shortcut!("shift-r"), ReloadConfig),
    ]
}

pub fn view_menu() -> Vec<MenuEntry> {
    vec![
        entry("Filter the log", shortcut!("f"), Find),
        entry("Go to the previous error", shortcut!("e"), JumpToError),
        entry("Copy the lines of the log", shortcut!("c"), Copy),
        entry("Show or hide the log", shortcut!("j"), ToggleLog),
        entry("Show or hide the details", shortcut!("i"), ToggleDetails),
        entry("Change the appearance", shortcut!("t"), ChangeTheme),
    ]
}

/// The keys of the menus come first, because the menu bar shows the first keys of a command.
pub fn bindings() -> Vec<KeyBinding> {
    let context = Some(KEY_CONTEXT);
    let others = [
        KeyBinding::new("up", SelectPrevious, context),
        KeyBinding::new("down", SelectNext, context),
        KeyBinding::new("left", SelectDependency, context),
        KeyBinding::new("right", SelectDependent, context),
        KeyBinding::new("enter", ToggleDetails, context),
        KeyBinding::new("ctrl-tab", NextLog, context),
        KeyBinding::new("alt-up", GrowLog, context),
        KeyBinding::new("alt-down", ShrinkLog, context),
        KeyBinding::new("escape", Leave, context),
        KeyBinding::new(shortcut!("o"), ChooseFile, Some(chooser::KEY_CONTEXT)),
        KeyBinding::new(shortcut!("q"), Quit, None),
        KeyBinding::new(shortcut!("w"), CloseWindow, None),
    ];
    service_menu().into_iter().chain(view_menu()).filter_map(|entry| entry.binding).chain(others).collect()
}
