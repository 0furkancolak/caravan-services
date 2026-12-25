//! Tells a start with a double click on `caravan-services.app` from one in a terminal.

use std::path::Path;

#[cfg(test)]
mod tests;

const BUNDLE_ENDING: &str = "app";
/// Where a macOS application keeps its program.
const PROGRAM_FOLDERS: &str = "Contents/MacOS";

pub fn is_in_app_bundle() -> bool {
    std::env::current_exe().is_ok_and(|program| lies_in_bundle(&program))
}

fn lies_in_bundle(program: &Path) -> bool {
    let Some(folder) = program.parent() else { return false };
    folder.ends_with(PROGRAM_FOLDERS)
        && folder.ancestors().nth(2).and_then(Path::extension).is_some_and(|ending| ending == BUNDLE_ENDING)
}
