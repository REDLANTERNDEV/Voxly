//! The language and theme: what the member chose, or else what the computer uses.

use std::{fs, path::PathBuf, rc::Rc};

use gpui::{App, Global, SharedString, Window, WindowAppearance};
use serde_json::Value;
use voxly_platform::{
    appearance::{self, TitleBar},
    files,
};

use crate::{
    look::{Fonts, Look},
    web::{
        look::{DARK, LIGHT},
        words,
    },
    words::{Language, Word},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Light, Self::Dark];

    fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn of(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.code() == code)
    }

    pub fn word(self) -> Word {
        match self {
            Self::Auto => words::COMMON_AUTO,
            Self::Light => words::COMMON_LIGHT,
            Self::Dark => words::COMMON_DARK,
        }
    }
}

/// What the member chose. Nothing is chosen for them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub language: Option<Language>,
    pub theme: Theme,
    /// Instead of hiding the window, where there is an icon to bring it back with.
    pub quit_on_close: bool,
}

impl Choices {
    /// A file that cannot be read, or a value from a newer version, chooses nothing.
    fn read(saved: &Value) -> Self {
        let chosen = |name: &str| saved.get(name).and_then(Value::as_str);
        let language = chosen("language");
        let theme = chosen("theme");
        Self {
            language: Language::ALL
                .into_iter()
                .find(|known| language == Some(known.code())),
            theme: theme.and_then(Theme::of).unwrap_or_default(),
            quit_on_close: saved.get("quit-on-close") == Some(&Value::Bool(true)),
        }
    }

    /// Changes only its own values, so a newer version's others survive.
    fn write(self, saved: &mut Value) {
        if !saved.is_object() {
            *saved = Value::Object(Default::default());
        }
        saved["language"] = self.language.map(Language::code).into();
        saved["theme"] = self.theme.code().into();
        saved["quit-on-close"] = self.quit_on_close.into();
    }
}

struct Settings {
    choices: Choices,
    file: Option<PathBuf>,
    computer: Language,
    dark: bool,
    fonts: Fonts,
}

impl Global for Settings {}

/// Before the first window. Without a file, choices last until the program ends.
pub fn start<'a>(
    file: Option<PathBuf>,
    languages: impl IntoIterator<Item = &'a str>,
    cx: &mut App,
) {
    let choices = Choices::read(&saved(file.as_ref()));
    let fonts = Fonts::among(&cx.text_system().all_font_names());
    cx.set_global(Settings {
        choices,
        file,
        computer: Language::of(languages),
        dark: false,
        fonts,
    });
    apply(cx);
    follow_motion(cx);
}

fn saved(file: Option<&PathBuf>) -> Value {
    file.and_then(|file| fs::read(file).ok())
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

pub fn choices(cx: &App) -> Choices {
    cx.global::<Settings>().choices
}

/// By its code, for a script that drives the window.
pub fn choose_by_code(code: &str, cx: &mut App) {
    let now = choices(cx);
    let language = Language::ALL.into_iter().find(|it| it.code() == code);
    let choices = Choices {
        language: language.or(now.language),
        theme: Theme::of(code).unwrap_or(now.theme),
        ..now
    };
    choose(choices, cx);
}

pub fn choose(choices: Choices, cx: &mut App) {
    let settings = cx.global_mut::<Settings>();
    settings.choices = choices;
    if let Some(file) = &settings.file {
        let mut all = saved(Some(file));
        choices.write(&mut all);
        if let Err(error) = files::replace(file, all.to_string().as_bytes()) {
            log::warn!("the settings could not be saved: {error}");
        }
    }
    apply(cx);
}

fn apply(cx: &mut App) {
    let theme = choices(cx).theme;
    // macOS then draws its own parts to match. Elsewhere this does nothing.
    cx.set_window_appearance(match theme {
        Theme::Auto => None,
        Theme::Light => Some(WindowAppearance::Light),
        Theme::Dark => Some(WindowAppearance::Dark),
    });
    let dark = match theme {
        Theme::Auto => is_dark(cx.window_appearance()),
        Theme::Light => false,
        Theme::Dark => true,
    };
    cx.global_mut::<Settings>().dark = dark;
    cx.refresh_windows();
}

fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

fn follow_motion(cx: &mut App) {
    if let Some(less) = appearance::less_motion() {
        cx.set_reduce_motion(less);
    }
}

/// Keeps a window in step with the settings here and those of the computer.
pub fn follow(window: &mut Window, cx: &mut App) {
    dress(window, cx);
    window
        .observe_global::<Settings>(cx, |window, cx| dress(window, cx))
        .detach();
    window
        .observe_window_appearance(|window, cx| {
            let dark = is_dark(window.appearance());
            if choices(cx).theme == Theme::Auto {
                cx.global_mut::<Settings>().dark = dark;
                cx.refresh_windows();
            }
            // Windows has just put its own colours back.
            dress(window, cx);
        })
        .detach();
}

/// Calls `changed` whenever the member chooses something else.
pub fn observe(window: &mut Window, cx: &mut App, changed: impl Fn(&mut App) + 'static) {
    window
        .observe_global::<Settings>(cx, move |_, cx| changed(cx))
        .detach();
}

/// Windows says nothing when animations are turned off, so ask as the member comes back.
pub fn came_back(window: &Window, cx: &mut App) {
    if window.is_window_active() {
        follow_motion(cx);
    }
}

fn dress(window: &Window, cx: &App) {
    let look = look(cx);
    let bar = TitleBar {
        dark: cx.global::<Settings>().dark,
        fill: look.bg.rgb(),
        text: look.fg.rgb(),
        border: look.border.rgb(),
    };
    if let Err(error) = appearance::dress_title_bar(window, bar) {
        log::warn!("the title bar keeps its colours: {error:#}");
    }
}

pub fn look(cx: &App) -> &'static Look {
    if cx.global::<Settings>().dark {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn fonts(cx: &App) -> &Fonts {
    &cx.global::<Settings>().fonts
}

pub fn language(cx: &App) -> Language {
    let settings = cx.global::<Settings>();
    settings.choices.language.unwrap_or(settings.computer)
}

pub fn say(word: Word, cx: &App) -> &'static str {
    word.to(language(cx))
}

/// For what stays open: asked for again at every frame, so it follows the language too. A
/// word, or a function that fills one in.
#[derive(Clone)]
pub struct Said(Rc<dyn Fn(&App) -> SharedString>);

impl Said {
    pub fn now(&self, cx: &App) -> SharedString {
        (self.0)(cx)
    }
}

impl From<Word> for Said {
    fn from(word: Word) -> Self {
        Self(Rc::new(move |cx| say(word, cx).into()))
    }
}

impl<F: Fn(&App) -> SharedString + 'static> From<F> for Said {
    fn from(said: F) -> Self {
        Self(Rc::new(said))
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use serde_json::json;

    use super::*;
    use crate::web::words::COMMON_CANCEL;

    #[test]
    fn a_damaged_or_newer_file_chooses_nothing() {
        for saved in [
            json!(null),
            json!([1]),
            json!({ "theme": "sepia", "language": "de" }),
            json!({ "theme": 1, "language": null }),
            json!({ "quit-on-close": "yes" }),
        ] {
            assert_eq!(Choices::read(&saved), Choices::default(), "{saved}");
        }
    }

    #[gpui::test]
    fn a_choice_wins_over_the_computer_and_is_there_next_time(cx: &mut TestAppContext) {
        let folder = std::env::temp_dir().join(format!("voxly-settings-{}", std::process::id()));
        let file = folder.join("settings.json");
        fs::create_dir_all(&folder).unwrap();
        fs::write(&file, r#"{"later":1}"#).unwrap();
        cx.update(|cx| {
            start(Some(file.clone()), Some("tr-TR"), cx);
            assert_eq!(say(COMMON_CANCEL, cx), COMMON_CANCEL.tr);
            choose(
                Choices {
                    language: Some(Language::English),
                    theme: Theme::Dark,
                    quit_on_close: true,
                },
                cx,
            );
            assert_eq!(say(COMMON_CANCEL, cx), COMMON_CANCEL.en);
            assert_eq!(look(cx).bg, DARK.bg);

            start(Some(file.clone()), Some("tr-TR"), cx);
            assert_eq!(say(COMMON_CANCEL, cx), COMMON_CANCEL.en);
            assert_eq!(look(cx).bg, DARK.bg);
            assert!(choices(cx).quit_on_close);
            choose(Choices::default(), cx);
            assert_eq!(say(COMMON_CANCEL, cx), COMMON_CANCEL.tr);
            assert_eq!(look(cx).bg, LIGHT.bg);
        });
        assert_eq!(saved(Some(&file))["later"], 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
