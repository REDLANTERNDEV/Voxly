//! What Voxly asks of the operating system. Windows code stays behind this crate, so
//! macOS and Linux can follow.

pub mod appearance;
pub mod capture;
pub mod identity;
pub mod links;

/// The languages the member chose for their computer, such as `tr-TR`, the preferred first.
pub fn languages() -> Vec<String> {
    sys_locale::get_locales().collect()
}

/// Where this program keeps its own files for the member. It may not exist yet.
pub fn data_folder() -> Option<std::path::PathBuf> {
    let variable = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let base = if cfg!(windows) {
        variable("APPDATA")?.into()
    } else {
        let home = std::path::PathBuf::from(variable("HOME")?);
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support")
        } else {
            home.join(".config")
        }
    };
    Some(base.join(identity::DATA_FOLDER))
}
