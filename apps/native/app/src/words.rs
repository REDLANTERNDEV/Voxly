//! What the window says. The web client's words are exported to `web::words`; the few it
//! does not have are here, each in both languages.

use voxly_contract::version::Outdated;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Turkish,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Turkish];

    /// The first of these that Voxly has, or else English, as on the web.
    pub fn of<'a>(locales: impl IntoIterator<Item = &'a str>) -> Self {
        locales
            .into_iter()
            .find_map(|locale| {
                let language = locale.split(['-', '_']).next()?;
                Self::ALL
                    .into_iter()
                    .find(|known| language.eq_ignore_ascii_case(known.code()))
            })
            .unwrap_or(Self::English)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Turkish => "tr",
        }
    }

    /// Capitals as this language writes them: a Turkish `i` keeps its dot.
    pub fn capitals(self, text: &str) -> String {
        match self {
            Self::English => text.to_uppercase(),
            Self::Turkish => text.replace('i', "İ").to_uppercase(),
        }
    }
}

/// One thing to say, in every language Voxly has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word {
    pub en: &'static str,
    pub tr: &'static str,
}

impl Word {
    pub fn to(self, language: Language) -> &'static str {
        match language {
            Language::English => self.en,
            Language::Turkish => self.tr,
        }
    }
}

/// Puts a value in place of `{name}`.
pub fn fill(text: &str, name: &str, value: &str) -> String {
    text.replace(&format!("{{{name}}}"), value)
}

macro_rules! own {
    ($($name:ident: $en:literal, $tr:literal;)*) => {
        $(pub const $name: Word = Word { en: $en, tr: $tr };)*

        #[cfg(test)]
        const OWN: &[Word] = &[$($name),*];
    };
}

// Only what the web client does not say. A test fails for anything it does.
own! {
    SHOW_TEXT: "Show {name}", "Göster: {name}";
    HIDE_TEXT: "Hide {name}", "Gizle: {name}";
    UNDO: "Undo", "Geri al";
    REDO: "Redo", "Yinele";
    CUT: "Cut", "Kes";
    PASTE: "Paste", "Yapıştır";
    SELECT_ALL: "Select all", "Tümünü seç";
    ADDRESS: "Installation address", "Kurulum adresi";
    CODE_HINT: "From “{place}” on a signed-in device",
        "Girişli bir cihazdaki “{place}” bölümünden";
    ALLOW_BROWSER: "In your browser, press “{button}” and allow it.",
        "Tarayıcında “{button}” düğmesine bas ve izin ver.";
    SIGNED_OUT: "This device was signed out.", "Bu cihazın oturumu kapatıldı.";
    CHOOSE_CHANNEL: "Choose a voice channel to join.", "Katılmak için bir ses kanalı seç.";
    WINDOWS: "Games and windows", "Oyunlar ve pencereler";
    SCREENS: "Whole screens", "Tüm ekranlar";
    SHARE_SOUND: "Share sound", "Sesi paylaş";
    NUMBERS: "Numbers", "Değerler";
    APP_OUTDATED: "Update the app", "Uygulamayı güncelle";
    APP_OUTDATED_HELP: "This version of Voxly Preview is too old for this Voxly installation. Get the newest version of the app. Until then you can use Voxly in your browser.",
        "Voxly Preview'in bu sürümü bu Voxly kurulumu için çok eski. Uygulamanın en yeni sürümünü edin. O zamana kadar Voxly'yi tarayıcında kullanabilirsin.";
    SERVER_OUTDATED: "This Voxly installation needs an update",
        "Bu Voxly kurulumunun güncellenmesi gerekiyor";
    SERVER_OUTDATED_HELP: "It is too old for this version of the app. Ask the person who runs it to update it. Until then you can use Voxly in your browser.",
        "Kurulum, uygulamanın bu sürümü için çok eski. Kurulumu yöneten kişiden onu güncellemesini iste. O zamana kadar Voxly'yi tarayıcında kullanabilirsin.";
    OPEN_BROWSER: "Open in your browser", "Tarayıcında aç";
}

/// The title and the advice for an Installation this app cannot work with.
pub fn outdated(which: Outdated) -> (Word, Word) {
    match which {
        Outdated::App => (APP_OUTDATED, APP_OUTDATED_HELP),
        Outdated::Server => (SERVER_OUTDATED, SERVER_OUTDATED_HELP),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::web::words as web;

    #[test]
    fn the_computers_language_decides() {
        for turkish in ["tr", "tr-TR", "tr_CY", "TR"] {
            assert_eq!(Language::of([turkish]), Language::Turkish);
        }
        for other in [None, Some("en-US"), Some("de"), Some("trv-TW"), Some("")] {
            assert_eq!(Language::of(other), Language::English);
        }
        // The first one Voxly has, not only the very first.
        assert_eq!(Language::of(["de-DE", "tr-TR", "en"]), Language::Turkish);
        assert_eq!(Language::of(["de-DE", "en", "tr-TR"]), Language::English);
    }

    #[test]
    fn capitals_follow_the_language() {
        assert_eq!(Language::Turkish.capitals("Dil, ışık"), "DİL, IŞIK");
        assert_eq!(Language::English.capitals("Light"), "LIGHT");
    }

    #[test]
    fn a_value_takes_the_place_of_its_name() {
        let live = web::VOICE_LIVE_READY.to(Language::Turkish);
        assert_eq!(fill(live, "nickname", "Şule"), "Şule canlı yayında");
    }

    #[test]
    fn own_words_are_in_both_languages() {
        let names = |text: &str| -> BTreeSet<String> {
            let after = text.split('{').skip(1);
            after
                .filter_map(|rest| Some(rest.split_once('}')?.0.to_owned()))
                .collect()
        };
        for word in OWN {
            assert!(!word.en.is_empty() && !word.tr.is_empty() && word.en != word.tr);
            assert_eq!(names(word.en), names(word.tr), "{}", word.en);
        }
    }

    #[test]
    fn own_words_are_ones_the_web_client_lacks() {
        let plain = |text: &str| {
            let text = text.trim_end_matches(['.', '…', '!', ' ']);
            text.to_lowercase()
        };
        for word in OWN {
            let same = web::ALL
                .iter()
                .find(|web| plain(web.en) == plain(word.en) || plain(web.tr) == plain(word.tr));
            assert_eq!(same, None, "Use the web client's word");
        }
    }

    #[test]
    fn each_side_that_is_outdated_has_words_of_its_own() {
        assert_ne!(outdated(Outdated::App), outdated(Outdated::Server));
        assert!(outdated(Outdated::App).0.tr.contains("Uygulama"));
        assert!(outdated(Outdated::Server).0.tr.contains("kurulum"));
    }

    /// Every source file outside `web/`, without its own tests.
    fn sources() -> Vec<(String, String)> {
        let mut folders = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        let mut sources = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap().to_string();
                if path.is_dir() {
                    if name != "web" {
                        folders.push(path);
                    }
                } else if name != "tests.rs" {
                    let source = std::fs::read_to_string(&path).unwrap();
                    let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
                    sources.push((name, code.to_string()));
                }
            }
        }
        assert!(sources.len() > 10);
        sources
    }

    /// Every text in the code, over as many lines as it takes, with the line it starts on.
    fn quoted(source: &str) -> Vec<(usize, String)> {
        let mut texts = Vec::new();
        let mut line = 1;
        let mut rest = source.chars().peekable();
        while let Some(letter) = rest.next() {
            match letter {
                '\n' => line += 1,
                '/' if rest.peek() == Some(&'/') => {
                    while rest.next_if(|it| *it != '\n').is_some() {}
                }
                // A quotation mark as a single letter starts no text.
                '\'' if rest.peek() == Some(&'"') => {
                    rest.next();
                }
                '"' => {
                    let (start, mut text) = (line, String::new());
                    while let Some(letter) = rest.next().filter(|it| *it != '"') {
                        line += usize::from(letter == '\n');
                        text.push(letter);
                        if letter == '\\' {
                            text.extend(rest.next());
                        }
                    }
                    texts.push((start, text));
                }
                _ => {}
            }
        }
        texts
    }

    fn looks_like_words(text: &str) -> bool {
        let letters: Vec<char> = text.chars().collect();
        letters.iter().any(|letter| letter.is_uppercase())
            || letters
                .windows(3)
                .any(|it| it[0].is_alphabetic() && it[1] == ' ' && it[2].is_alphabetic())
    }

    fn looks_like_a_colour(line: &str) -> bool {
        // Turning one kind of colour into another holds none, nor does the sum over an
        // Account's ID that picks the colour of its avatar.
        if line.trim_start().starts_with("impl ")
            || line.contains("-> Hsla {")
            || line.contains("account.encode_utf16().fold(")
            || line.contains(".wrapping_mul(")
        {
            return false;
        }
        let line = line.replace('_', "");
        let digits = |start: &str, sizes: &[usize]| {
            line.split(start).skip(1).any(|rest| {
                let digits = rest.chars().take_while(|it| it.is_ascii_hexdigit());
                sizes.contains(&digits.count())
            })
        };
        let made = ["hsla(", "Hsla {", "Rgba {", "gpui::white", "gpui::black"];
        digits("0x", &[6, 8])
            || digits("\"#", &[3, 4, 6, 8])
            || made.iter().any(|made| line.contains(made))
    }

    fn looks_like_an_icon(line: &str) -> bool {
        ["<svg", "Icon(\"", "svg().path(\"", "img(\""]
            .iter()
            .any(|drawn| line.contains(drawn))
    }

    /// One word in small letters looks like an ID, so only the pictures and a reader find
    /// that kind.
    #[test]
    fn nothing_the_web_client_has_is_typed_by_hand() {
        assert!(looks_like_words("Leave the call") && looks_like_words("leave the call"));
        assert!(!looks_like_words("leave") && !looks_like_words("{id}-close"));
        for colour in ["rgb(0x12161b)", "0x12_16_1b", "\"#12161bff\"", "\"#fff\""] {
            assert!(looks_like_a_colour(colour), "{colour}");
        }
        assert!(looks_like_an_icon("svg().path(\"mic\")"));
        assert_eq!(
            quoted("a('\"');\n// \"no\"\nb(\"it \\\"is\\\"\n two\");"),
            [(3, "it \\\"is\\\"\n two".to_string())]
        );
        for (file, source) in sources() {
            let lines: Vec<&str> = source.lines().collect();
            for (index, line) in lines.iter().enumerate() {
                let at = format!("{file}:{}: {}", index + 1, line.trim());
                assert!(!looks_like_a_colour(line), "a colour in {at}");
                assert!(!looks_like_an_icon(line), "an icon in {at}");
            }
            // Their words have two languages, or no member reads them.
            if matches!(file.as_str(), "words.rs" | "gallery.rs") {
                continue;
            }
            for (start, text) in quoted(&source) {
                let line = lines[start - 1];
                let for_members = !line.contains("log::")
                    && !line.contains(".expect(")
                    && !line.contains(".SystemUIFont")
                    && !text.contains("ms/frame");
                assert!(
                    !for_members || !looks_like_words(&text),
                    "words in {file}:{start}: {text}"
                );
            }
        }
    }
}
