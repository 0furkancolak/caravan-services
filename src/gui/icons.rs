//! Lucide icons, built into the program. Their license is in `assets/icons/LICENSE`.

use gpui_component::Icon;

macro_rules! icon_bytes {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/icons/", $name, ".svg")).as_slice()
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIcon {
    OpenPage,
    Copy,
    Collapse,
    Expand,
    Start,
    Stop,
    Restart,
    Reload,
    Search,
    Close,
    Failed,
    Waiting,
    Warning,
    Information,
    NewestLines,
    Details,
    More,
    OpenFile,
    Finished,
}

impl AppIcon {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::OpenPage => icon_bytes!("globe"),
            Self::Copy => icon_bytes!("copy"),
            Self::Collapse => icon_bytes!("chevron-down"),
            Self::Expand => icon_bytes!("chevron-up"),
            Self::Start => icon_bytes!("play"),
            Self::Stop => icon_bytes!("square"),
            Self::Restart => icon_bytes!("rotate-cw"),
            Self::Reload => icon_bytes!("refresh-cw"),
            Self::Search => icon_bytes!("search"),
            Self::Close => icon_bytes!("x"),
            Self::Failed => icon_bytes!("circle-x"),
            Self::Waiting => icon_bytes!("hourglass"),
            Self::Warning => icon_bytes!("triangle-alert"),
            Self::Information => icon_bytes!("info"),
            Self::Details => icon_bytes!("panel-right"),
            Self::More => icon_bytes!("ellipsis"),
            Self::Finished => icon_bytes!("check"),
            Self::OpenFile => icon_bytes!("folder-open"),
            Self::NewestLines => icon_bytes!("arrow-down"),
        }
    }
}

impl From<AppIcon> for Icon {
    fn from(icon: AppIcon) -> Self {
        Self::empty().data(icon.bytes())
    }
}
