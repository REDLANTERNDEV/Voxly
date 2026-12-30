//! What the program was started with.

use voxly_platform::instance::Message;

/// It holds an address and what may be a link, so it cannot be logged.
#[derive(Default, PartialEq, Eq)]
pub struct Arguments {
    pub address: Option<String>,
    /// A `voxly:` link, not read yet.
    pub link: Option<String>,
    pub synthetic: bool,
    pub lab: bool,
    pub gallery: bool,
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
        }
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
