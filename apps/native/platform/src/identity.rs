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
/// The file that is started.
pub const PROGRAM: &str = "voxly-preview.exe";
/// Where Windows keeps what is installed for every user of this computer. The installer
/// writes it.
pub const INSTALLED: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\app.voxly.preview";
/// Also on the program's file, its shortcut and its installer.
pub const ICON: &[u8] = include_bytes!("../voxly-preview.ico");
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
        for own in [NAME, ID, DATA_FOLDER, INSTANCE, TRAY, PROGRAM, LOG_FILE] {
            // Its plugins add endings to the identifier, for its lock and its window.
            assert!(!own.to_lowercase().starts_with(&id.to_lowercase()), "{own}");
            assert!(!own.eq_ignore_ascii_case(name), "{own}");
        }
        assert!(INSTALLED.ends_with(ID));
    }

    /// The installer cannot read them from here, so it repeats them.
    #[test]
    fn the_installer_uses_the_same_names() {
        let script = include_str!("../../release/voxly-preview.nsi");
        let defined = |name: &str| {
            let start = format!("!define {name} \"");
            let mut found = script.lines().filter_map(|line| line.strip_prefix(&start));
            let value = found.next().and_then(|rest| rest.strip_suffix('"'));
            assert!(found.next().is_none(), "{name}");
            value.unwrap_or_else(|| panic!("{name}")).to_owned()
        };
        assert_eq!(defined("NAME"), NAME);
        assert_eq!(defined("ID"), ID);
        assert_eq!(defined("ID"), DATA_FOLDER);
        assert_eq!(defined("FILE"), PROGRAM);
        assert_eq!(defined("INSTANCE"), INSTANCE);
        assert_eq!(defined("LOG"), LOG_FILE);
        assert_eq!(defined("INSTALLED").replace("${ID}", ID), INSTALLED);
        // The mark in `links`, by which it knows an entry of this program.
        assert_eq!(
            defined("LINKS").replace("${NAME}", NAME),
            format!("URL:{NAME}")
        );
    }
}
