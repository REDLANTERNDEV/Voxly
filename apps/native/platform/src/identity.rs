//! What tells Voxly Preview apart from an installed Voxly, so both can be open.
//!
//! Every name another program or Windows itself could find comes from here. The link
//! is the one thing they share, because Installations only open `voxly:`; `links`
//! borrows it and gives it back.

/// The name members read.
pub const NAME: &str = "Voxly Preview";
/// Windows groups taskbar buttons, shortcuts and notifications by this.
pub const ID: &str = "app.voxly.preview";
/// The folder under a Windows user's application data.
pub const DATA_FOLDER: &str = ID;
/// Names the hidden window through which a second copy tells the first to show itself.
pub const INSTANCE: &str = "app.voxly.preview.instance";
/// Names the hidden window that has the icon beside the clock.
pub const TRAY: &str = "app.voxly.preview.tray";
/// In the folder for temporary files.
pub const LOG_FILE: &str = "voxly-preview.log";

#[cfg(test)]
mod tests {
    use super::*;

    /// Read from the installed Voxly's own configuration, not repeated here.
    #[test]
    fn nothing_is_named_like_the_installed_voxly() {
        let installed: serde_json::Value =
            serde_json::from_str(include_str!("../../../desktop/src-tauri/tauri.conf.json"))
                .unwrap();
        let name = installed["productName"].as_str().unwrap();
        let id = installed["identifier"].as_str().unwrap();
        for own in [NAME, ID, DATA_FOLDER, INSTANCE, TRAY, LOG_FILE] {
            // Its plugins add endings to the identifier, for its lock and its window.
            assert!(!own.to_lowercase().starts_with(&id.to_lowercase()), "{own}");
            assert!(!own.eq_ignore_ascii_case(name), "{own}");
        }
    }
}
