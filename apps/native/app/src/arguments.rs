//! What the program was started with.

use std::ffi::OsString;

use voxly_client::updates::Waiting;
use voxly_platform::instance::Message;

/// This program starts itself with these.
pub const INSTALL: &str = "--install-update";
pub const UPDATED: &str = "--updated";
pub const UPDATE_FAILED: &str = "--update-failed";

/// The program is started to put a newer version in its place, and for nothing else.
pub fn to_install(all: &[OsString]) -> Option<Waiting> {
    let [option, version, file] = all else {
        return None;
    };
    Some(Waiting {
        version: version
            .to_str()
            .filter(|_| option == INSTALL)?
            .parse()
            .ok()?,
        file: file.into(),
    })
}

/// It holds an address and what may be a link, so it cannot be logged.
#[derive(Default, PartialEq, Eq)]
pub struct Arguments {
    pub address: Option<String>,
    /// A `voxly:` link, not read yet.
    pub link: Option<String>,
    pub synthetic: bool,
    pub lab: bool,
    pub gallery: bool,
    /// Another version was here a moment ago.
    pub updated: bool,
    /// This version is still here, because the next one could not be installed.
    pub update_failed: bool,
}

impl Arguments {
    /// Windows starts the program with a link that any page can write. It counts only alone,
    /// so that nothing in it can pass for an option.
    pub fn read(all: &[String]) -> Self {
        if let [link] = all
            && Message::is_link(link)
        {
            return Self {
                link: Some(link.clone()),
                ..Self::default()
            };
        }
        if all.iter().any(|one| Message::is_link(one)) {
            return Self::default();
        }
        let has = |name: &str| all.iter().any(|one| one == name);
        Self {
            address: all.iter().find(|one| !one.starts_with("--")).cloned(),
            link: None,
            synthetic: has("--synthetic"),
            lab: has("--lab"),
            gallery: has("--gallery"),
            updated: has(UPDATED),
            update_failed: has(UPDATE_FAILED),
        }
    }

    /// The member opened the program, and nothing asks for more than that.
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// What a copy that already runs is told.
    pub fn message(&self) -> Message {
        self.link.clone().map_or(Message::Show, Message::Link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "voxly://open?origin=https%3A%2F%2Fchat.example";

    fn read(all: &[&str]) -> Arguments {
        Arguments::read(&all.iter().map(|&one| one.into()).collect::<Vec<_>>())
    }

    #[test]
    fn options_and_an_address_come_in_any_order() {
        let read = read(&["--lab", "chat.example.com", "--synthetic"]);
        assert_eq!(read.address.as_deref(), Some("chat.example.com"));
        assert!(read.lab && read.synthetic && !read.gallery);
        assert!(read.message() == Message::Show);
    }

    #[test]
    fn only_the_program_itself_starts_an_installer() {
        let to_install = |all: &[&str]| {
            let all: Vec<_> = all.iter().map(OsString::from).collect();
            to_install(&all)
        };
        let waiting = to_install(&[INSTALL, "0.2.0", "C:/setup file.exe"]).unwrap();
        assert_eq!(waiting.version.to_string(), "0.2.0");
        assert_eq!(waiting.file, std::path::Path::new("C:/setup file.exe"));
        for line in [
            &[INSTALL, "0.2.0"][..],
            &[INSTALL, "newest", "setup.exe"],
            &["--lab", "0.2.0", "setup.exe"],
            &[INSTALL, "0.2.0", "setup.exe", "--lab"],
            // Windows hands a link over as one argument, whatever is in it.
            &["voxly://open?a=--install-update 0.2.0 setup.exe"],
        ] {
            assert_eq!(to_install(line), None, "{line:?}");
        }
    }

    #[test]
    fn a_program_that_was_started_again_is_not_simply_started() {
        assert!(read(&[]).is_plain());
        for other in [UPDATED, UPDATE_FAILED, LINK, "chat.example.com", "--lab"] {
            assert!(!read(&[other]).is_plain(), "{other}");
        }
        assert!(read(&[UPDATE_FAILED]).update_failed && read(&[UPDATED]).updated);
    }

    #[test]
    fn a_link_counts_alone_or_the_whole_line_is_refused() {
        let alone = read(&[LINK]);
        assert_eq!(alone.link.as_deref(), Some(LINK));
        assert!(alone.message() == Message::Link(LINK.into()));
        for line in [
            &[LINK, "--lab"][..],
            &["--lab", LINK],
            &["chat.example.com", "VOXLY://open"],
            &[LINK, LINK],
        ] {
            assert!(read(line) == Arguments::default(), "{line:?}");
        }
    }
}
