//! The address of one Installation: an origin, and nothing after it.

use url::Url;

use crate::trouble::Trouble;

/// HTTPS only, with loopback HTTP for development, as today's desktop app requires.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Address(Url);

impl Address {
    /// What a member typed or pasted. `https://` may be missing, and a page's path goes.
    pub fn typed(text: &str) -> Result<Self, Trouble> {
        let text = text.trim();
        if text.is_empty()
            || text.len() > 2048
            || text.contains('\\')
            || text.chars().any(char::is_control)
        {
            return Err(Trouble::BadAddress);
        }
        let text = if text.contains("://") {
            text.to_owned()
        } else {
            format!("https://{text}")
        };
        let url = Url::parse(&text).map_err(|_| Trouble::BadAddress)?;
        if !url.username().is_empty() || url.password().is_some() || url.host_str().is_none() {
            return Err(Trouble::BadAddress);
        }
        let loopback = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        match url.scheme() {
            "https" => {}
            "http" if loopback => {}
            _ => return Err(Trouble::NeedsHttps),
        }
        Url::parse(&url.origin().ascii_serialization())
            .map(Self)
            .map_err(|_| Trouble::BadAddress)
    }

    /// Only an origin exactly as this app and Installations write it.
    pub fn exact(text: &str) -> Option<Self> {
        Self::typed(text)
            .ok()
            .filter(|address| address.origin() == text)
    }

    pub fn origin(&self) -> String {
        self.0.origin().ascii_serialization()
    }

    /// Without the scheme, for the window.
    pub fn short(&self) -> String {
        let origin = self.origin();
        origin
            .split_once("://")
            .map_or(origin.as_str(), |(_, rest)| rest)
            .to_owned()
    }

    pub fn url(&self) -> &Url {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_is_for_this_computer_only() {
        for typed in [
            "http://127.0.0.1:3000",
            "http://localhost:5173",
            "http://[::1]:3000",
        ] {
            assert_eq!(Address::typed(typed).unwrap().origin(), typed);
        }
        for typed in [
            "http://chat.example.test",
            "http://127.0.0.1.example.test",
            "http://localhost.example.test",
            "http://192.168.1.4",
            "http://127.0.0.2",
            "ftp://chat.example.test",
            "file:///tmp/voxly",
            "ws://127.0.0.1:3000",
        ] {
            assert!(Address::typed(typed).is_err(), "{typed}");
        }
        assert_eq!(
            Address::typed("http://chat.example.test"),
            Err(Trouble::NeedsHttps)
        );
    }

    #[test]
    fn what_is_no_address_is_refused() {
        for typed in [
            "",
            "   ",
            "https://",
            "https://me:secret@chat.example.test",
            "https://me@chat.example.test",
            "https:\\\\chat.example.test",
            "chat.example.test\u{7}",
            "two words",
        ] {
            assert_eq!(Address::typed(typed), Err(Trouble::BadAddress), "{typed:?}");
        }
    }

    #[test]
    fn an_address_is_reduced_to_its_origin() {
        for typed in [
            " chat.example.test ",
            "https://CHAT.example.test:443/app?x=1#y",
            "chat.example.test/",
        ] {
            let address = Address::typed(typed).unwrap();
            assert_eq!(address.origin(), "https://chat.example.test");
            assert_eq!(address.short(), "chat.example.test");
        }
        assert!(Address::exact("https://chat.example.test").is_some());
        assert!(Address::exact("https://chat.example.test/").is_none());
        assert!(Address::exact("chat.example.test").is_none());
    }
}
