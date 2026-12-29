//! What the window says in English and Turkish. So far only that a version does not fit;
//! the rest of the window is still English.

use voxly_contract::version::Outdated;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Turkish,
}

impl Language {
    /// English for every language Voxly does not have, as on the web.
    pub fn of(locale: Option<&str>) -> Self {
        let language = locale.and_then(|locale| locale.split(['-', '_']).next());
        if language.is_some_and(|language| language.eq_ignore_ascii_case("tr")) {
            Self::Turkish
        } else {
            Self::English
        }
    }
}

/// The page of an Installation this app cannot work with.
pub struct OutdatedWords {
    pub title: &'static str,
    pub what_to_do: &'static str,
    pub browser: &'static str,
    pub back: &'static str,
}

pub fn outdated(which: Outdated, language: Language) -> OutdatedWords {
    let (title, what_to_do) = match (which, language) {
        (Outdated::App, Language::English) => (
            "Update the app",
            "This version of Voxly Preview is too old for this Voxly installation. Get the newest \
             version of the app. Until then you can use Voxly in your browser.",
        ),
        (Outdated::App, Language::Turkish) => (
            "Uygulamayı güncelle",
            "Voxly Preview'in bu sürümü bu Voxly kurulumu için çok eski. Uygulamanın en yeni \
             sürümünü edin. O zamana kadar Voxly'yi tarayıcında kullanabilirsin.",
        ),
        (Outdated::Server, Language::English) => (
            "This Voxly installation needs an update",
            "It is too old for this version of the app. Ask the person who \
             runs it to update it. Until then you can use Voxly in your browser.",
        ),
        (Outdated::Server, Language::Turkish) => (
            "Bu Voxly kurulumunun güncellenmesi gerekiyor",
            "Kurulum, uygulamanın bu sürümü için çok eski. Kurulumu yöneten kişiden onu \
             güncellemesini iste. O zamana kadar Voxly'yi tarayıcında kullanabilirsin.",
        ),
    };
    let (browser, back) = match language {
        Language::English => ("Open in your browser", "Back"),
        Language::Turkish => ("Tarayıcında aç", "Geri"),
    };
    OutdatedWords {
        title,
        what_to_do,
        browser,
        back,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn each_side_and_language_has_words_of_its_own() {
        let both = [Language::English, Language::Turkish];
        let pages: Vec<_> = both
            .into_iter()
            .flat_map(|language| {
                [Outdated::App, Outdated::Server].map(|which| outdated(which, language))
            })
            .collect();
        let titles: HashSet<_> = pages.iter().map(|page| page.title).collect();
        let texts: HashSet<_> = pages.iter().map(|page| page.what_to_do).collect();
        assert_eq!((titles.len(), texts.len()), (4, 4));
        assert!(
            outdated(Outdated::App, Language::English)
                .title
                .contains("app")
        );
        assert!(
            outdated(Outdated::App, Language::Turkish)
                .title
                .contains("Uygulama")
        );
        assert!(
            outdated(Outdated::Server, Language::English)
                .title
                .contains("installation")
        );
        assert!(
            outdated(Outdated::Server, Language::Turkish)
                .title
                .contains("kurulum")
        );
        assert!(
            pages[..2]
                .iter()
                .all(|page| page.browser.contains("browser"))
        );
        assert!(
            pages[2..]
                .iter()
                .all(|page| page.browser.contains("Tarayıcı"))
        );
    }

    #[test]
    fn the_computers_language_decides() {
        for turkish in ["tr", "tr-TR", "tr_CY", "TR"] {
            assert_eq!(Language::of(Some(turkish)), Language::Turkish);
        }
        for other in [None, Some("en-US"), Some("de"), Some("trv-TW"), Some("")] {
            assert_eq!(Language::of(other), Language::English);
        }
    }
}
