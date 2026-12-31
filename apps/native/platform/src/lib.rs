//! What Voxly asks of the operating system. Windows code stays behind this crate, so
//! macOS and Linux can follow.

use std::path::PathBuf;

pub mod activity;
pub mod appearance;
pub mod capture;
pub mod files;
#[cfg(windows)]
mod hidden;
pub mod identity;
pub mod instance;
pub mod links;
pub mod locker;
pub mod microphone;
pub mod placement;
pub mod setup;
pub mod shortcuts;
pub mod tray;
pub mod window;

/// The languages the member chose for their computer, such as `tr-TR`, the preferred first.
pub fn languages() -> Vec<String> {
    sys_locale::get_locales().collect()
}

/// Where this program keeps the member's choices. A Windows domain may carry them to
/// the member's other computers. It may not exist yet.
pub fn data_folder() -> Option<PathBuf> {
    folder("APPDATA")
}

/// Where this program keeps what belongs to this computer alone. It may not exist yet.
pub fn local_folder() -> Option<PathBuf> {
    folder("LOCALAPPDATA")
}

fn folder(on_windows: &str) -> Option<PathBuf> {
    let variable = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let base = if cfg!(windows) {
        variable(on_windows)?.into()
    } else {
        let home = PathBuf::from(variable("HOME")?);
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support")
        } else {
            home.join(".config")
        }
    };
    Some(base.join(identity::DATA_FOLDER))
}
