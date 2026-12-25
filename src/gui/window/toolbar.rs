//! The bar at the top: the name of the project and what concerns all of its services.

use gpui::{
    ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::menu::DropdownMenu;
use gpui_component::{ActiveTheme, Disableable, Theme};

use super::parts::{BAR_HEIGHT, icon_button, labeled_button};
use super::{KEY_CONTEXT, Layout, MainWindow, ReloadConfig, StartAll, StopAll, ToggleDetails};
use crate::gui::icons::AppIcon;
use crate::gui::keys;
use crate::session::Session;

/// For the buttons that macOS draws into the transparent title bar.
const WINDOW_BUTTONS_WIDTH: Pixels = px(84.);
const MENU_WIDTH: Pixels = px(320.);

impl MainWindow {
    pub(super) fn render_toolbar(
        &self,
        layout: Layout,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        title_bar(self.project.name.clone(), window, cx.theme())
            .children(self.render_orders(layout, cx))
            .child(self.render_details_button(layout, cx))
            .child(render_more_button())
    }

    fn render_orders(&self, layout: Layout, cx: &mut Context<Self>) -> [impl IntoElement + use<>; 3] {
        let context = Some(KEY_CONTEXT);
        let is_disabled = !self.model.takes_orders();
        let button = |id, icon, label| match layout {
            Layout::Wide => labeled_button(id, icon, label),
            Layout::Narrow => icon_button(id, icon),
        };
        let start = button("start-all", AppIcon::Start, "Start all")
            .tooltip_with_action("Start every stopped or failed service", &StartAll, context)
            .disabled(is_disabled || !self.model.can_start_all())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::start_all)));
        let stop = button("stop-all", AppIcon::Stop, "Stop all")
            .tooltip_with_action("Stop every service, the ones that need others first", &StopAll, context)
            .disabled(is_disabled || !self.model.can_stop_all())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.change(cx, |session, _| session.stop_all());
            }));
        let reload = icon_button("reload", AppIcon::Reload)
            .tooltip_with_action("Read the settings file again", &ReloadConfig, context)
            .disabled(is_disabled)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::reload)));
        [start, stop, reload]
    }

    fn render_details_button(&self, layout: Layout, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tooltip = if self.details.is_open(layout) { "Hide the details" } else { "Show the details" };
        icon_button("details", AppIcon::Details)
            .tooltip_with_action(tooltip, &ToggleDetails, Some(KEY_CONTEXT))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_details(window, cx)))
    }
}

fn render_more_button() -> impl IntoElement {
    icon_button("more", AppIcon::More).tooltip("More actions").dropdown_menu_with_anchor(
        gpui::Anchor::TopRight,
        |menu, _, _| {
            let menu = menu.min_w(MENU_WIDTH);
            let menu = keys::service_menu()
                .into_iter()
                .fold(menu, |menu, entry| menu.menu(entry.label, entry.binding.action().boxed_clone()));
            keys::view_menu().into_iter().fold(menu.separator(), |menu, entry| {
                menu.menu(entry.label, entry.binding.action().boxed_clone())
            })
        },
    )
}

/// A bar with a title that also moves the window.
pub fn title_bar(title: SharedString, window: &Window, theme: &Theme) -> Div {
    let has_window_buttons = cfg!(target_os = "macos") && !window.is_fullscreen();
    let left = if has_window_buttons { WINDOW_BUTTONS_WIDTH } else { px(12.) };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .h(BAR_HEIGHT)
        .pl(left)
        .pr(px(8.))
        .border_b_1()
        .border_color(theme.border)
        .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(drag_area())
}

/// Free space that moves the window, as a title bar does.
fn drag_area() -> Div {
    div().h_full().flex_1().min_w(px(16.)).when(cfg!(target_os = "macos"), |area| {
        area.on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count > 1 {
                window.titlebar_double_click();
            } else {
                window.start_window_move();
            }
        })
    })
}
