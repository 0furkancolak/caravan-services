//! Tells a start with a double click from one in a terminal.

#[cfg(all(windows, feature = "gui"))]
use std::io::IsTerminal;
use std::path::Path;

#[cfg(test)]
mod tests;

const BUNDLE_ENDING: &str = "app";
/// Where a macOS application keeps its program.
const PROGRAM_FOLDERS: &str = "Contents/MacOS";

/// Such a start gives no arguments and no useful directory. On Windows it opens a console that belongs
/// to this program alone.
pub fn is_double_click() -> bool {
    #[cfg(all(windows, feature = "gui"))]
    if std::io::stdout().is_terminal() && crate::console::is_ours_alone() {
        return true;
    }
    is_in_app_bundle()
}

/// Whether the program is a part of `caravan-services.app`.
pub fn is_in_app_bundle() -> bool {
    std::env::current_exe().is_ok_and(|program| lies_in_bundle(&program))
}

fn lies_in_bundle(program: &Path) -> bool {
    let Some(folder) = program.parent() else { return false };
    folder.ends_with(PROGRAM_FOLDERS)
        && folder.ancestors().nth(2).and_then(Path::extension).is_some_and(|ending| ending == BUNDLE_ENDING)
}
