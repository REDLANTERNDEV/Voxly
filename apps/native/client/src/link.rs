//! The `voxly:` link an Installation opens. Any page can open one, so it is read as
//! strictly as today's desktop app reads it, and it carries no authority of its own.

use url::Url;

use crate::address::Address;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenLink {
    pub address: Address,
    /// Names the sign-in a signed-in browser started. The browser still has to approve.
    pub launch: Option<String>,
}

impl OpenLink {
    pub fn read(text: &str) -> Option<Self> {
        // The text itself as well, since reading it as a URL would hide a path of dots.
        // Browsers may add the slash.
        let starts = ["voxly://open?origin=", "voxly://open/?origin="];
        if text.len() > 4096
            || !starts.iter().any(|start| text.starts_with(start))
            || text.contains('\\')
            || text.chars().any(char::is_control)
        {
            return None;
        }
        let url = Url::parse(text).ok()?;
        if url.host_str() != Some("open")
            || !matches!(url.path(), "" | "/")
            || url.fragment().is_some()
        {
            return None;
        }
        let mut pairs = url.query_pairs();
        let (_, origin) = pairs.next()?;
        let launch = match pairs.next() {
            None => None,
            Some((name, id)) if name == "launch" && is_launch(&id) => Some(id.into_owned()),
            _ => return None,
        };
        if pairs.next().is_some() {
            return None;
        }
        Some(Self {
            address: Address::exact(&origin)?,
            launch,
        })
    }
}

/// A UUID as the server writes it.
fn is_launch(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAUNCH: &str = "12345678-1234-1234-1234-123456789abc";

    fn naming(origin: &str) -> String {
        let origin: String = url::form_urlencoded::byte_serialize(origin.as_bytes()).collect();
        format!("voxly://open?origin={origin}")
    }

    #[test]
    fn a_link_names_an_origin_and_maybe_a_sign_in() {
        for origin in [
            "https://chat.example",
            "http://localhost:3000",
            "http://127.0.0.1:5173",
            "http://[::1]:3000",
        ] {
            let plain = naming(origin);
            for text in [plain.clone(), plain.replace("open?", "open/?")] {
                let link = OpenLink::read(&text).unwrap();
                assert_eq!(link.address.origin(), origin);
                assert_eq!(link.launch, None);
                let link = OpenLink::read(&format!("{text}&launch={LAUNCH}")).unwrap();
                assert_eq!(link.launch.as_deref(), Some(LAUNCH));
            }
        }
    }

    #[test]
    fn anything_but_a_plain_origin_is_refused() {
        for origin in [
            "http://chat.example",
            "file:///tmp/local",
            "https://user:secret@chat.example",
            "https://chat.example/invite/secret",
            "https://chat.example?token=secret",
            "https://chat.example#token=secret",
            "https://chat.example/",
            "https://CHAT.example",
            "chat.example",
            "",
        ] {
            assert_eq!(OpenLink::read(&naming(origin)), None, "{origin}");
        }
    }

    #[test]
    fn anything_but_the_two_known_parts_is_refused() {
        let good = "voxly://open?origin=https://chat.example";
        assert!(OpenLink::read(good).is_some());
        for text in [
            "https://open?origin=https://chat.example",
            "voxly://quit?origin=https://chat.example",
            "voxly://open/path?origin=https://chat.example",
            "voxly://open/path/../?origin=https://chat.example",
            "voxly://open/.?origin=https://chat.example",
            "voxly://open/%2e/?origin=https://chat.example",
            "voxly://open//?origin=https://chat.example",
            "voxly://open:123?origin=https://chat.example",
            "voxly://user@open?origin=https://chat.example",
            "voxly://open?origin=https:\\chat.example",
            "voxly://open?origin=%FF",
            "voxly://open?origin=%",
        ] {
            assert_eq!(OpenLink::read(text), None, "{text}");
        }
        for more in [
            "&origin=https://evil.example".to_owned(),
            "&token=secret".into(),
            "#token=secret".into(),
            "\n".into(),
            "&launch=bad".into(),
            format!("&launch={}", LAUNCH.to_uppercase()),
            format!("&launch={LAUNCH}&launch={LAUNCH}"),
            "a".repeat(4096),
        ] {
            assert_eq!(OpenLink::read(&format!("{good}{more}")), None, "{more}");
        }
    }
}
