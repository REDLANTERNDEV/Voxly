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
    CONNECT_TITLE: "Connect to Voxly", "Voxly’ye bağlan";
    CONNECT: "Connect", "Bağlan";
    HOME_EMPTY: "Add your installation address to get started.",
        "Başlamak için kurulum adresini ekle.";
    SAVED: "Saved installations", "Kayıtlı kurulumlar";
    NAME: "Name (optional)", "Ad (isteğe bağlı)";
    REMEMBER: "Remember installation", "Kurulumu hatırla";
    DEFAULT: "Default", "Varsayılan";
    LAUNCH: "Launch", "Aç";
    LAUNCH_ONE: "Launch {name}", "Aç: {name}";
    MORE_FOR: "More for {name}", "{name} için diğer işlemler";
    RENAME: "Rename", "Yeniden adlandır";
    RENAME_TITLE: "Rename installation", "Kurulumu yeniden adlandır";
    SAVE_NAME: "Save name", "Adı kaydet";
    MAKE_DEFAULT: "Make default", "Varsayılan yap";
    REMOVE_DEFAULT: "Remove default", "Varsayılanı kaldır";
    FORGET: "Forget address", "Adresi unut";
    FORGET_TITLE: "Forget this address?", "Bu adres unutulsun mu?";
    FORGET_HELP: "{name} goes from this list. You stay signed in: when you add the address again, it opens without a new sign-in. To end the sign-in, open it and choose “{button}”.",
        "{name} bu listeden kalkar. Oturumun açık kalır: adresi yeniden eklersen yeni bir giriş gerekmeden açılır. Oturumu sonlandırmak için onu aç ve “{button}” seçeneğini kullan.";
    SIGNED_IN_AS: "Signed in to {name} as {nickname}",
        "{name} kurulumunda {nickname} olarak giriş yaptın";
    IN_BROWSER: "In your browser", "Tarayıcında";
    MOUSE: "Mouse", "Fare";
    SHORTCUTS_UNHEARD: "Your shortcuts do not work now. With push to talk or push to mute nobody hears you; open mic needs no shortcut.",
        "Kısayolların şu anda çalışmıyor. Bas konuş veya bas sustur seçiliyken seni kimse duymaz; açık mikrofon kısayol gerektirmez.";
    MODE_NEEDS_SHORTCUT: "First choose a shortcut for “{action}”.",
        "Önce “{action}” için bir kısayol seç.";
    // From Sunday and from January, as calendars count them.
    DAYS: "Sun Mon Tue Wed Thu Fri Sat", "Paz Pzt Sal Çar Per Cum Cmt";
    HALVES: "AM PM", "ÖÖ ÖS";
    MONTHS: "January February March April May June July August September October November December",
        "Ocak Şubat Mart Nisan Mayıs Haziran Temmuz Ağustos Eylül Ekim Kasım Aralık";
    SIGN_OUT_HELP: "You are signed in to {name} as {nickname}. This ends that on this computer, and your call if you are in one. To return you have to sign in again.",
        "{name} kurulumunda {nickname} olarak giriş yaptın. Bu, bu bilgisayardaki oturumunu ve varsa görüşmeni sonlandırır. Geri dönmek için yeniden giriş yapman gerekir.";
    ADDRESS_STAYS: "The address stays in Home.", "Adres Ana sayfada kalır.";
    SIGN_OUT_FAILED: "The installation could not be reached, so you are still signed in. Try again.",
        "Kuruluma ulaşılamadı, bu yüzden oturumun hâlâ açık. Yeniden dene.";
    STATUS_FAILED: "Your Status could not be changed. Try again.",
        "Durumun değiştirilemedi. Yeniden dene.";
    UNSAVED_HELP: "The nicknames you wrote in {name} are not saved. Going on discards them.",
        "{name} için yazdığın takma adlar kaydedilmedi. Devam edersen silinirler.";
    UNSAVED_CONFIRM: "Discard changes", "Değişiklikleri sil";
    NOT_KEPT: "This computer cannot store your sign-in safely, so it was not saved. You will have to sign in again after you close Voxly Preview.",
        "Bu bilgisayar girişini güvenle saklayamıyor, bu yüzden kaydedilmedi. Voxly Preview’i kapattıktan sonra yeniden giriş yapman gerekecek.";
    OPENING: "Opening your installation…", "Kurulumun açılıyor…";
    UNREACHABLE: "Could not connect to {name}", "{name} ile bağlantı kurulamadı";
    UNREACHABLE_HELP: "Check the address and your connection, then retry. If you were signed in there, you still are.",
        "Adresi ve bağlantını kontrol edip yeniden dene. Orada oturumun açıksa açık kalır.";
    CHOOSE_ANOTHER: "Choose another installation", "Başka bir kurulum seç";
    BACK_TO: "Back to {name}", "Geri dön: {name}";
    LINK_TITLE: "Open this address?", "Bu adres açılsın mı?";
    LINK_LEAVES: "A link asked Voxly to open {address}. You stay signed in where you are now, and leave it once you are in there.",
        "Bir bağlantı Voxly’den {address} adresini açmasını istedi. Şu anki kurulumda oturumun açık kalır, oraya girince buradan ayrılırsın.";
    LET_IN_TITLE: "Sign in as {name}?", "{name} olarak giriş yapılsın mı?";
    LET_IN_HELP: "A link asked to sign you in to {address} as {name}, and it was approved in a browser. Go on only if you opened that link yourself and this is your account.",
        "Bir bağlantı {address} adresine {name} olarak giriş yapmanı istedi ve bu bir tarayıcıda onaylandı. Yalnızca o bağlantıyı kendin açtıysan ve bu senin hesabınsa devam et.";
    LET_IN: "Sign in", "Giriş yap";
    LINK_HELP: "A link asked Voxly to open {address}, which you have not saved. Open it only if you just chose to open Voxly from that site.",
        "Bir bağlantı Voxly’den kaydetmediğin {address} adresini açmasını istedi. Yalnızca o siteden Voxly’yi açmayı az önce seçtiysen aç.";
    OPEN: "Open", "Aç";
    CALL_TITLE: "End the current call?", "Mevcut görüşme sonlandırılsın mı?";
    CALL_HELP: "Opening another installation ends your call, camera and screen sharing here. You stay signed in to {name}.",
        "Başka bir kurulum açmak buradaki görüşmeni, kameranı ve ekran paylaşımını sonlandırır. {name} kurulumundaki oturumun açık kalır.";
    CALL_CONFIRM: "End the call", "Görüşmeyi sonlandır";
    BAD_ADDRESS: "That is not an address Voxly can open. Enter one such as chat.example.com.",
        "Voxly bu adresi açamaz. chat.example.com gibi bir adres gir.";
    NEEDS_HTTPS: "Use HTTPS. HTTP is allowed only for localhost, 127.0.0.1, or [::1].",
        "HTTPS kullan. HTTP yalnızca localhost, 127.0.0.1 veya [::1] için kabul edilir.";
    BAD_NAME: "Use a name of up to 80 characters without control characters.",
        "Kontrol karakteri içermeyen, en fazla 80 karakterlik bir ad kullan.";
    TOO_MANY: "You can remember up to 32 installations.", "En fazla 32 kurulum hatırlanabilir.";
    TOO_OFTEN: "Too many attempts. Wait a minute, then try again.",
        "Çok fazla deneme oldu. Bir dakika bekleyip yeniden dene.";
    NO_CODES: "This installation asks for a check that only a browser can do, so a Link code cannot be used here.",
        "Bu kurulum yalnızca bir tarayıcının yapabildiği bir doğrulama istiyor, bu yüzden burada bağlama kodu kullanılamaz.";
    BAD_LINK: "That link does not start a sign-in. Open the app from a browser where you are signed in.",
        "Bu bağlantı bir giriş başlatmıyor. Uygulamayı oturumunun açık olduğu bir tarayıcıdan aç.";
    LINK_ELSEWHERE: "Your browser opened another Voxly address. Start again from this one.",
        "Tarayıcın başka bir Voxly adresini açtı. Bu adresten yeniden başla.";
    LINK_IS_INVITE: "That link carries an Invite. Accept it in your browser first, and then open the app from there.",
        "Bu bağlantı bir davet taşıyor. Önce daveti tarayıcında kabul et, sonra uygulamayı oradan aç.";
    SHOW_WINDOW: "Show Voxly", "Voxly’yi aç";
    CHECK_FOR_UPDATES: "Check for updates", "Güncellemeleri kontrol et";
    NO_UPDATES_YET: "Voxly Preview cannot update itself yet. Get the newest version from where you got this one.",
        "Voxly Preview henüz kendini güncelleyemiyor. En yeni sürümü bunu aldığın yerden edin.";
    STARTING: "Starting Voxly Preview", "Voxly Preview başlatılıyor";
    CHECKING: "Checking for updates…", "Güncellemeler denetleniyor…";
    UPDATING: "Updating Voxly Preview", "Voxly Preview güncelleniyor";
    DOWNLOADING: "Downloading {version}…", "{version} indiriliyor…";
    INSTALLING: "Installing {version}. Voxly Preview reopens by itself.",
        "{version} kuruluyor. Voxly Preview kendiliğinden yeniden açılır.";
    NOT_INSTALLED: "Update not installed", "Güncelleme kurulamadı";
    REOPENING: "Reopening your current version.", "Mevcut sürümün yeniden açılıyor.";
    UPDATE_PROGRESS: "Update progress", "Güncellemenin ilerlemesi";
    UPDATES: "Desktop updates", "Masaüstü güncellemeleri";
    THIS_VERSION: "You have version {version}.", "Sende {version} sürümü var.";
    UPDATE_IDLE: "Voxly Preview looks for updates when it starts, and every hour.",
        "Voxly Preview güncellemeleri başlarken ve her saat denetler.";
    UPDATE_CURRENT: "Voxly Preview is up to date.", "Voxly Preview güncel.";
    UPDATE_AVAILABLE: "Version {version} is available.", "{version} sürümü mevcut.";
    UPDATE_READY: "Version {version} is verified and ready to install.",
        "{version} sürümü doğrulandı ve kurulmaya hazır.";
    UPDATE_STARTING: "Starting the installer. Windows asks for your permission.",
        "Yükleyici başlatılıyor. Windows iznini ister.";
    UPDATE_UNREACHABLE: "The update service cannot be reached. Voxly Preview works as before. Try again later.",
        "Güncelleme hizmetine ulaşılamıyor. Voxly Preview eskisi gibi çalışır. Daha sonra yeniden dene.";
    UPDATE_NOT_GENUINE: "The update could not be verified, so nothing was installed. Try again, or get the newest version from where you got this one.",
        "Güncelleme doğrulanamadı, bu yüzden hiçbir şey kurulmadı. Yeniden dene veya en yeni sürümü bunu aldığın yerden edin.";
    UPDATE_NOT_FOR_THIS: "The update that is offered does not fit this program, so nothing was installed.",
        "Sunulan güncelleme bu programa uymuyor, bu yüzden hiçbir şey kurulmadı.";
    UPDATE_FAILED: "The update could not be installed, and you still have the version from before. Try again, or get the newest version from where you got this one.",
        "Güncelleme kurulamadı, önceki sürümün duruyor. Yeniden dene veya en yeni sürümü bunu aldığın yerden edin.";
    UPDATE_DOWNLOAD: "Download update", "Güncellemeyi indir";
    UPDATE_STOP: "Cancel download", "İndirmeyi iptal et";
    UPDATE_INSTALL: "Install and restart", "Kur ve yeniden başlat";
    UPDATE_DISCARD: "Discard update", "Güncellemeyi sil";
    UPDATE_TITLE: "Install version {version}?", "{version} sürümü kurulsun mu?";
    UPDATE_HELP: "Voxly Preview closes, installs it and opens again. Windows asks for your permission first. Your sign-in, addresses and settings stay.",
        "Voxly Preview kapanır, güncellemeyi kurar ve yeniden açılır. Windows önce iznini ister. Oturumun, adreslerin ve ayarların kalır.";
    UPDATE_ENDS: "This ends your call, camera and screen sharing here.",
        "Bu, buradaki görüşmeni, kameranı ve ekran paylaşımını sonlandırır.";
    MICROPHONE_LOST: "Your microphone was disconnected. You are still in the call, and it goes on by itself once it is connected again.",
        "Mikrofonunun bağlantısı kesildi. Hâlâ görüşmedesin; yeniden bağlandığında kendiliğinden devam eder.";
    NO_SPEAKERS: "No speaker was found, so you cannot hear anyone. Connect one, and the sound comes back by itself.",
        "Hoparlör bulunamadı, bu yüzden kimseyi duyamazsın. Bir tane bağladığında ses kendiliğinden geri gelir.";
    QUIT: "Quit…", "Çık…";
    QUIT_TITLE: "Quit Voxly Preview?", "Voxly Preview’den çıkılsın mı?";
    QUIT_HELP: "Quitting ends your call, camera and screen sharing here, and closes Voxly Preview.",
        "Çıkmak buradaki görüşmeni, kameranı ve ekran paylaşımını sonlandırır ve Voxly Preview’i kapatır.";
    QUIT_IN_CALL: "You are in a voice channel, even if you are muted or only listening.",
        "Sesin kapalı olsa veya yalnızca dinlesen de bir ses kanalındasın.";
    QUIT_JOINING: "You are joining a voice channel.", "Bir ses kanalına katılıyorsun.";
    QUIT_SHARING: "You are sharing your screen.", "Ekranını paylaşıyorsun.";
    QUIT_TESTING: "You are listening to your own microphone.", "Kendi mikrofonunu dinliyorsun.";
    NOISE_SUPPRESSION_HINT: "Optional extra filtering by Voxly, on top of what Windows already does. Turning it off keeps the filter of Windows on.",
        "Windows’un zaten yaptığına ek, isteğe bağlı Voxly süzmesi. Kapatmak Windows’unkini açık bırakır.";
    QUIT_UNSAVED: "The nicknames you wrote are not saved.", "Yazdığın takma adlar kaydedilmedi.";
    QUIT_CONFIRM: "Quit", "Çık";
    BROWSER_UNSUPPORTED: "Signing in with your browser works only on Windows for now.",
        "Tarayıcıyla giriş şimdilik yalnızca Windows’ta çalışıyor.";
    BROWSER_TAKEN: "Another program already opens Voxly links for you, so your browser cannot return here.",
        "Voxly bağlantılarını senin için zaten başka bir program açıyor, bu yüzden tarayıcın buraya dönemez.";
    BROWSER_LATE: "Your browser did not come back in time. Start again.",
        "Tarayıcın zamanında geri dönmedi. Yeniden başla.";
    UNREADABLE: "This computer could not open your saved sign-in. Sign in again.",
        "Bu bilgisayar kayıtlı girişini açamadı. Yeniden giriş yap.";
    JOIN: "New here? Use your Invite in your browser", "Yeni misin? Davetini tarayıcında kullan";
    RETURN_BROWSER: "Finish this in your browser. When you are signed in there, open Settings, then “{place}”, and press “{button}”.",
        "Bunu tarayıcında tamamla. Orada oturumun açılınca Ayarlar’ı, ardından “{place}” bölümünü açıp “{button}” düğmesine bas.";
    ALLOW_BROWSER: "In your browser, press “{button}” and allow it.",
        "Tarayıcında “{button}” düğmesine bas ve izin ver.";
    SIGNED_OUT: "You signed out on this computer.", "Bu bilgisayarda oturumunu kapattın.";
    LISTS_LATE: "Your channels are taking a while. Voxly keeps trying.",
        "Kanalların gelmesi uzun sürüyor. Voxly denemeye devam ediyor.";
    NO_SERVERS_HELP: "Use an Invite in your browser, and the server appears here.",
        "Tarayıcında bir davet kullan; sunucu burada görünür.";
    NO_CHANNELS: "There is no channel to open here yet.", "Burada açılacak bir kanal henüz yok.";
    MESSAGES_LATER: "Voxly Preview cannot show messages yet. Read and write them in your browser.",
        "Voxly Preview henüz mesajları gösteremiyor. Mesajları tarayıcında oku ve yaz.";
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

    /// What comes before a file's own tests, with one kind of line ending: Git on Windows
    /// checks files out with the other.
    fn without_tests(source: &str) -> String {
        let source = source.replace("\r\n", "\n");
        let code = source.split("#[cfg(test)]\nmod tests").next();
        code.unwrap().to_string()
    }

    /// Every source file outside `web/`.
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
                    sources.push((name, std::fs::read_to_string(&path).unwrap()));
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

    /// What that file has of its own and should have from the web client.
    ///
    /// One word in small letters looks like an ID, so only the pictures and a reader find
    /// that kind.
    fn typed_by_hand(file: &str, source: &str) -> Vec<String> {
        let source = without_tests(source);
        let lines: Vec<&str> = source.lines().collect();
        let mut found = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let at = format!("{file}:{}: {}", index + 1, line.trim());
            if looks_like_a_colour(line) {
                found.push(format!("a colour in {at}"));
            }
            if looks_like_an_icon(line) {
                found.push(format!("an icon in {at}"));
            }
        }
        // Their words have two languages, or no member reads them.
        if matches!(file, "words.rs" | "gallery.rs") {
            return found;
        }
        for (start, text) in quoted(&source) {
            let line = lines[start - 1];
            let for_members = !line.contains("log::")
                && !line.contains(".expect(")
                && !line.contains(".SystemUIFont")
                && !text.contains("ms/frame");
            if for_members && looks_like_words(&text) {
                found.push(format!("words in {file}:{start}: {text}"));
            }
        }
        found
    }

    #[test]
    fn the_search_finds_the_same_with_both_line_endings() {
        let source = [
            "const RED: Hsla = rgb(0xd22d3d);",
            "// \"A remark\" is nothing.",
            "let icon = img(\"mic.svg\");",
            "let text = \"leave",
            "    the call\";",
            "let last = \"Leave the call\";",
            "#[cfg(test)]",
            "mod tests {",
            "    const BLUE: Hsla = rgb(0x2d3dd2);",
            "    const TEXT: &str = \"Only a test has this\";",
            "}",
        ];
        for ending in ["\n", "\r\n"] {
            assert_eq!(
                typed_by_hand("rail.rs", &source.join(ending)),
                [
                    "a colour in rail.rs:1: const RED: Hsla = rgb(0xd22d3d);",
                    "an icon in rail.rs:3: let icon = img(\"mic.svg\");",
                    "words in rail.rs:4: leave\n    the call",
                    "words in rail.rs:6: Leave the call",
                ],
                "{ending:?}"
            );
        }
    }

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
        let found = sources()
            .into_iter()
            .flat_map(|(file, source)| typed_by_hand(&file, &source));
        assert_eq!(found.collect::<Vec<_>>(), [""; 0]);
    }
}
