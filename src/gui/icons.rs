//! Lucide icons, built into the program. Their license is in `assets/icons/LICENSE`.

use gpui_component::Icon;

macro_rules! icon_bytes {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/icons/", $name, ".svg")).as_slice()
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIcon {
    Logo,
    RestartWithDependents,
    OpenPage,
    Copy,
    Collapse,
    Expand,
    History,
    Errors,
    Start,
    Stop,
    Restart,
    Reload,
    Search,
    Close,
    LightTheme,
    DarkTheme,
    SystemTheme,
    Running,
    Stopped,
    Finished,
    Failed,
    Busy,
    Waiting,
    Warning,
    Information,
    NewestLines,
    Output,
}

impl AppIcon {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Logo => icon_bytes!("route"),
            Self::RestartWithDependents => icon_bytes!("workflow"),
            Self::OpenPage => icon_bytes!("globe"),
            Self::Copy => icon_bytes!("copy"),
            Self::Collapse => icon_bytes!("chevron-down"),
            Self::Expand => icon_bytes!("chevron-up"),
            Self::History => icon_bytes!("clock"),
            Self::Errors => icon_bytes!("bug"),
            Self::Start => icon_bytes!("play"),
            Self::Stop => icon_bytes!("square"),
            Self::Restart => icon_bytes!("rotate-cw"),
            Self::Reload => icon_bytes!("refresh-cw"),
            Self::Search => icon_bytes!("search"),
            Self::Close => icon_bytes!("x"),
            Self::LightTheme => icon_bytes!("sun"),
            Self::DarkTheme => icon_bytes!("moon"),
            Self::SystemTheme => icon_bytes!("monitor"),
            Self::Running => icon_bytes!("circle-play"),
            Self::Stopped => icon_bytes!("circle-stop"),
            Self::Finished => icon_bytes!("circle-check"),
            Self::Failed => icon_bytes!("circle-x"),
            Self::Busy => icon_bytes!("loader-circle"),
            Self::Waiting => icon_bytes!("hourglass"),
            Self::Warning => icon_bytes!("triangle-alert"),
            Self::Information => icon_bytes!("info"),
            Self::NewestLines => icon_bytes!("arrow-down"),
            Self::Output => icon_bytes!("terminal"),
        }
    }
}

impl From<AppIcon> for Icon {
    fn from(icon: AppIcon) -> Self {
        Self::empty().data(icon.bytes())
    }
}
