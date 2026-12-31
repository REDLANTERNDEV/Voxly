//! How a member wants things to sound: their devices, the levels, which cues they hear, and
//! the shortcuts for it. Kept for each Account on each Installation. It holds names of devices
//! and IDs of members, and nothing that lets anybody in.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use parking_lot::Mutex;
use serde_json::{Map, Value, json};
use voxly_media::devices::{Device, Devices, Picked};
use voxly_platform::shortcuts::{Action, Keys};

use crate::{
    address::Address,
    cues::Cue,
    drawer::{self, Drawer, Unread, object},
    shortcuts::{MODE, Shortcuts},
};

/// The part of the file that holds them.
const NAME: &str = "sound";
/// A level is dragged through many values, and only where it rests is worth the disk.
const REST: Duration = Duration::from_millis(300);

/// Leaves everything as loud as it is.
pub const USUAL: u8 = 100;
/// For microphones, voices and all of the output, in percent.
pub const LOUDEST: u8 = 200;

/// Which cues are heard, and how loud. The general output level does not change them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CueSettings {
    pub on: bool,
    /// In percent, up to 100.
    pub level: u8,
    pub voice: bool,
    pub messages: bool,
    pub connection: bool,
}

impl Default for CueSettings {
    fn default() -> Self {
        Self {
            on: true,
            level: 70,
            voice: true,
            messages: true,
            connection: true,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct SoundSettings {
    /// Without one, it is the computer's. With its name, to say which one is missing.
    pub microphone: Option<Device>,
    pub speakers: Option<Device>,
    /// In percent, up to `LOUDEST`.
    pub input: u8,
    pub output: u8,
    pub suppresses_noise: bool,
    pub cues: CueSettings,
    pub shortcuts: Shortcuts,
    /// Those who are not at the usual level, by Account.
    members: BTreeMap<String, u8>,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            microphone: None,
            speakers: None,
            input: USUAL,
            output: USUAL,
            suppresses_noise: false,
            cues: CueSettings::default(),
            shortcuts: Shortcuts::default(),
            members: BTreeMap::new(),
        }
    }
}

/// What a member hears and is heard with, as a client begins.
#[derive(Clone)]
pub struct Setup {
    pub devices: Devices,
    /// Where the shortcuts are pressed.
    pub keys: Keys,
    pub settings: SoundSettings,
    /// The WAV file of each cue. One that cannot be read is not heard.
    pub cues: fn(Cue) -> &'static [u8],
}

impl From<Devices> for Setup {
    /// Everything as usual, no cues, and nobody's keys.
    fn from(devices: Devices) -> Self {
        Self {
            devices,
            keys: Keys::Nowhere,
            settings: SoundSettings::default(),
            cues: |_| &[],
        }
    }
}

/// A level as the media wants it.
pub(crate) fn gain(percent: u8) -> f32 {
    f32::from(percent) / f32::from(USUAL)
}

impl SoundSettings {
    /// How loud that member is here, wherever it is shown.
    pub fn member(&self, user: &str) -> u8 {
        self.members.get(user).copied().unwrap_or(USUAL)
    }

    pub fn set_member(&mut self, user: &str, level: u8) {
        if level == USUAL {
            self.members.remove(user);
        } else {
            self.members.insert(user.into(), level.min(LOUDEST));
        }
    }

    pub(crate) fn picked(&self) -> Picked {
        let id = |device: &Option<Device>| device.as_ref().map(|device| device.id.clone());
        Picked {
            microphone: id(&self.microphone),
            speakers: id(&self.speakers),
        }
    }

    /// What cannot be read is as it is for a new member, and nothing else with it.
    fn read(saved: &Map<String, Value>) -> Self {
        let usual = Self::default();
        let level = |name: &str, most: u8, usual| read_level(saved.get(name), most, usual);
        let is_on = |name: &str, usual| saved.get(name).and_then(Value::as_bool).unwrap_or(usual);
        let device = |name: &str| {
            let device = saved.get(name)?;
            Some(Device {
                id: device["id"].as_str()?.into(),
                name: device["name"].as_str()?.into(),
            })
        };
        let members = saved.get("members").and_then(Value::as_object);
        let mut all = Self {
            microphone: device("microphone"),
            speakers: device("speakers"),
            input: level("input", LOUDEST, usual.input),
            output: level("output", LOUDEST, usual.output),
            suppresses_noise: is_on("suppressNoise", usual.suppresses_noise),
            cues: CueSettings {
                on: is_on("cues", usual.cues.on),
                level: level("cueLevel", 100, usual.cues.level),
                voice: is_on("voiceCues", usual.cues.voice),
                messages: is_on("messageCues", usual.cues.messages),
                connection: is_on("connectionCues", usual.cues.connection),
            },
            shortcuts: Shortcuts::read(saved),
            members: BTreeMap::new(),
        };
        for (user, saved) in members.into_iter().flatten() {
            all.set_member(user, read_level(Some(saved), LOUDEST, USUAL));
        }
        all
    }

    /// As it is saved, without the members.
    fn write(&self) -> impl Iterator<Item = (&'static str, Value)> {
        let device = |device: &Option<Device>| match device {
            Some(device) => json!({ "id": device.id, "name": device.name }),
            None => Value::Null,
        };
        let cues = &self.cues;
        let sound = [
            ("microphone", device(&self.microphone)),
            ("speakers", device(&self.speakers)),
            ("input", self.input.into()),
            ("output", self.output.into()),
            ("suppressNoise", self.suppresses_noise.into()),
            ("cues", cues.on.into()),
            ("cueLevel", cues.level.into()),
            ("voiceCues", cues.voice.into()),
            ("messageCues", cues.messages.into()),
            ("connectionCues", cues.connection.into()),
        ];
        sound.into_iter().chain(self.shortcuts.write())
    }

    /// Changes in `saved` only what is different from `before`: another copy of the program
    /// may have changed the rest, and a newer one may have saved something beside it. The mode
    /// goes with the shortcuts that it is about: a key for one means nothing in another.
    fn write_changes(&self, before: &Self, saved: &mut Map<String, Value>) {
        let is_new = |action| self.shortcuts.of(action) != before.shortcuts.of(action);
        let is_about_mode = is_new(Action::PushToTalk) || is_new(Action::PushToMute);
        for ((name, now), (_, before)) in self.write().zip(before.write()) {
            if now != before || name == MODE && is_about_mode {
                saved.insert(name.into(), now);
            }
        }
        let known = self.members.keys().chain(before.members.keys());
        let changed = known.filter(|user| self.member(user) != before.member(user));
        for user in changed {
            let members = object(saved.entry("members").or_insert(Value::Null));
            match self.members.get(user) {
                Some(level) => members.insert(user.clone(), (*level).into()),
                None => members.remove(user),
            };
        }
    }
}

fn read_level(saved: Option<&Value>, most: u8, usual: u8) -> u8 {
    let level = saved.and_then(Value::as_f64);
    level.map_or(usual, |level| level.round().clamp(0.0, most.into()) as u8)
}

/// The settings, and where they are written down. Without a file they last until the program
/// ends.
#[derive(Default)]
pub struct Sounds {
    now: SoundSettings,
    file: Option<Arc<File>>,
}

struct File {
    drawer: Drawer,
    /// What the file was last told, and what it is to be told next. Nothing once it is no
    /// longer written.
    told: Mutex<Option<(SoundSettings, SoundSettings)>>,
    /// Somebody writes soon, and then takes what is new until then with it.
    is_due: AtomicBool,
}

impl File {
    fn write(&self) {
        self.is_due.store(false, Ordering::Release);
        self.drawer.change(|mine| {
            let (before, now) = self.told.lock().clone()?;
            if before == now {
                return None;
            }
            now.write_changes(&before, mine);
            Some(move || {
                if let Some(told) = &mut *self.told.lock() {
                    told.0 = now;
                }
            })
        });
    }
}

impl Sounds {
    pub fn read(file: Option<PathBuf>, address: &Address, account: &str) -> Self {
        let Some(path) = file else {
            return Self::default();
        };
        let drawer = Drawer::new(path, NAME, address, account);
        let lost = || SoundSettings {
            shortcuts: Shortcuts::lost(),
            ..SoundSettings::default()
        };
        let (told, now) = match drawer.read() {
            Ok(saved) => {
                let now = SoundSettings::read(&saved);
                (now.clone(), now)
            }
            // It still says what the member chose, so only what they change is written.
            Err(Unread::Held) => (lost(), lost()),
            // It says nothing, so that nobody may be heard has to be written, too.
            Err(Unread::Damaged) => (SoundSettings::default(), lost()),
        };
        Self {
            file: Some(Arc::new(File {
                drawer,
                told: Mutex::new(Some((told, now.clone()))),
                is_due: AtomicBool::default(),
            })),
            now,
        }
    }

    pub fn now(&self) -> &SoundSettings {
        &self.now
    }

    pub fn has_file(&self) -> bool {
        self.file.is_some()
    }

    /// Says whether anything is different.
    pub fn change(&mut self, change: impl FnOnce(&mut SoundSettings)) -> bool {
        let before = self.now.clone();
        change(&mut self.now);
        if self.now == before {
            return false;
        }
        if let Some(file) = &self.file {
            if let Some(told) = &mut *file.told.lock() {
                told.1.clone_from(&self.now);
            }
            if !file.is_due.swap(true, Ordering::AcqRel) {
                let file = file.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(REST);
                    file.write();
                });
            }
        }
        true
    }

    /// Writes down what is there so far, and what changes from now on.
    pub fn save_in(&mut self, path: PathBuf, address: &Address, account: &str) {
        let file = File {
            drawer: Drawer::new(path, NAME, address, account),
            told: Mutex::new(Some((SoundSettings::default(), self.now.clone()))),
            is_due: AtomicBool::default(),
        };
        file.write();
        self.file = Some(Arc::new(file));
    }

    /// From now on they last until the program ends.
    pub fn stop_saving(&mut self) {
        if let Some(file) = self.file.take() {
            // For a write that has not begun.
            *file.told.lock() = None;
        }
    }

    /// Removes what is saved for an address.
    pub fn forget(path: &Path, address: &Address) {
        drawer::forget(path, NAME, address, None);
    }

    /// Returns once everything is on the disk.
    pub fn settle(&self) {
        if let Some(file) = &self.file {
            file.write();
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use voxly_platform::shortcuts::Binding;

    use super::*;
    use crate::shortcuts::MicrophoneMode;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("voxly-sound-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn file(&self) -> PathBuf {
            self.0.join("sound.json")
        }

        fn at(&self, host: &str, account: &str) -> Sounds {
            Sounds::read(Some(self.file()), &at(host), account)
        }

        fn saved(&self) -> Value {
            serde_json::from_slice(&std::fs::read(self.file()).unwrap()).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn at(host: &str) -> Address {
        Address::typed(&format!("https://{host}.example.com")).unwrap()
    }

    fn headset() -> Device {
        Device {
            id: "wasapi:{0.0.1}".into(),
            name: "Headset (Ünal's)".into(),
        }
    }

    #[test]
    fn a_new_member_starts_as_on_the_web() {
        let usual = SoundSettings::default();
        assert_eq!((usual.input, usual.output), (100, 100));
        assert!(!usual.suppresses_noise);
        assert_eq!((usual.microphone, usual.speakers), (None, None));
        let cues = usual.cues;
        assert_eq!(cues.level, 70);
        assert!(cues.on && cues.voice && cues.messages && cues.connection);
    }

    #[test]
    fn each_account_on_each_installation_has_its_own() {
        let folder = Folder::new("own");
        let mut ada = folder.at("one", "ada");
        assert!(ada.change(|it| {
            it.microphone = Some(headset());
            it.input = 180;
            it.output = 40;
            it.suppresses_noise = true;
            it.cues.level = 0;
            it.cues.messages = false;
            it.set_member("bo", 150);
        }));
        ada.settle();
        let mut elsewhere = folder.at("two", "ada");
        assert!(*elsewhere.now() == SoundSettings::default());
        elsewhere.change(|it| it.input = 10);
        elsewhere.settle();
        assert!(*folder.at("one", "bo").now() == SoundSettings::default());

        let again = folder.at("one", "ada");
        assert!(again.now() == ada.now());
        assert_eq!(
            (again.now().member("bo"), again.now().member("cy")),
            (150, 100)
        );
        assert_eq!(folder.at("two", "ada").now().input, 10);

        Sounds::forget(&folder.file(), &at("one"));
        assert!(*folder.at("one", "ada").now() == SoundSettings::default());
        assert_eq!(folder.at("two", "ada").now().input, 10);
    }

    #[test]
    fn what_cannot_be_read_is_as_usual_and_takes_nothing_with_it() {
        let folder = Folder::new("damage");
        std::fs::write(
            folder.file(),
            r#"{"sound":{"https://one.example.com":{"ada":{
                "microphone":{"id":5},"speakers":"loud","input":900,"output":-3,"cueLevel":400,
                "suppressNoise":"yes","voiceCues":false,"members":{"bo":"x","cy":31.6,"di":250}}}}}"#,
        )
        .unwrap();
        let ada = folder.at("one", "ada");
        let now = ada.now();
        assert_eq!((&now.microphone, &now.speakers), (&None, &None));
        assert_eq!((now.input, now.output, now.cues.level), (200, 0, 100));
        assert!(!now.suppresses_noise && now.cues.on && !now.cues.voice);
        let members = ["bo", "cy", "di"].map(|user| now.member(user));
        assert_eq!(members, [100, 32, 200]);
        for broken in ["", "[1]", "{\"sound\":2}"] {
            std::fs::write(folder.file(), broken).unwrap();
            is_as_usual_and_silent(&folder.at("one", "ada"));
        }
    }

    fn is_as_usual_and_silent(sounds: &Sounds) {
        let now = sounds.now();
        assert!(!now.shortcuts.is_complete(), "somebody would be heard");
        let shortcuts = now.shortcuts.clone();
        let usual = SoundSettings {
            shortcuts,
            ..SoundSettings::default()
        };
        assert!(*now == usual);
    }

    /// Whoever chose push to talk must not come back on an open microphone.
    #[test]
    fn a_damaged_file_lets_nobody_be_heard_until_they_choose_again() {
        let folder = Folder::new("silent");
        let everybody = ["", "{\"sound\":", "[1]", "{\"sound\":2}"];
        let there = r#"{"sound":{"https://one.example.com":3}}"#;
        for broken in everybody.into_iter().chain([there]) {
            std::fs::write(folder.file(), broken).unwrap();
            let mut ada = folder.at("one", "ada");
            is_as_usual_and_silent(&ada);
            // Something else that they change does not make up for it, for them or for others.
            ada.change(|it| it.input = 30);
            ada.settle();
            let mut ada = folder.at("one", "ada");
            assert_eq!(ada.now().input, 30);
            assert!(!ada.now().shortcuts.is_complete(), "{broken}");
            is_as_usual_and_silent(&folder.at("one", "bo"));
            let elsewhere = folder.at("two", "ada");
            assert_eq!(elsewhere.now().shortcuts.is_complete(), broken == there);

            ada.change(|it| it.shortcuts.set_mode(MicrophoneMode::Open).unwrap());
            ada.settle();
            let ada = folder.at("one", "ada");
            assert_eq!(ada.now().shortcuts.mode(), MicrophoneMode::Open);
            assert!(ada.now().shortcuts.is_complete());
            assert_eq!(ada.now().input, 30);
        }

        // One Account's part alone.
        let one = r#"{"sound":{"https://one.example.com":{"ada":3,"cy":{"input":5}}}}"#;
        std::fs::write(folder.file(), one).unwrap();
        is_as_usual_and_silent(&folder.at("one", "ada"));
        assert!(*folder.at("one", "bo").now() == SoundSettings::default());
        assert_eq!(folder.at("one", "cy").now().input, 5);
    }

    /// As when another program looks through it just then.
    #[cfg(unix)]
    #[test]
    fn a_file_that_another_program_holds_is_not_written_over() {
        use std::os::unix::fs::PermissionsExt;

        let folder = Folder::new("held");
        let hold = |held: bool| {
            let mode = if held { 0o000 } else { 0o600 };
            let permissions = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(folder.file(), permissions).unwrap();
        };
        let mut ada = folder.at("one", "ada");
        ada.change(|it| {
            it.output = 40;
            let push = Binding::read("KeyV");
            it.shortcuts.set(Action::PushToTalk, push).unwrap();
            it.shortcuts.set_mode(MicrophoneMode::PushToTalk).unwrap();
        });
        ada.settle();
        let before = folder.saved();

        hold(true);
        let mut again = folder.at("one", "ada");
        is_as_usual_and_silent(&again);
        again.change(|it| it.input = 30);
        again.settle();
        Sounds::forget(&folder.file(), &at("one"));
        hold(false);
        assert_eq!(folder.saved(), before);
        // What could not be written then is written later.
        again.settle();
        let now = folder.at("one", "ada");
        assert_eq!((now.now().input, now.now().output), (30, 40));
        assert!(now.now().shortcuts == ada.now().shortcuts);

        // The mode the member sees as they choose a key for it is the one that counts.
        ada.change(|it| it.shortcuts.set_mode(MicrophoneMode::Open).unwrap());
        ada.settle();
        hold(true);
        let mut again = folder.at("one", "ada");
        again.change(|it| {
            let push = Binding::read("KeyB");
            it.shortcuts.set(Action::PushToTalk, push).unwrap();
        });
        hold(false);
        again.settle();
        let now = folder.at("one", "ada");
        assert_eq!(now.now().shortcuts.mode(), MicrophoneMode::PushToTalk);
        assert!(now.now().shortcuts.is_complete());

        // A key for something else says nothing about it.
        ada = folder.at("one", "ada");
        ada.change(|it| it.shortcuts.set_mode(MicrophoneMode::Open).unwrap());
        ada.settle();
        hold(true);
        let mut again = folder.at("one", "ada");
        let mute = || Binding::read("F8");
        again.change(|it| it.shortcuts.set(Action::Mute, mute()).unwrap());
        hold(false);
        again.settle();
        let now = folder.at("one", "ada");
        assert!(now.now().shortcuts.of(Action::Mute) == mute().as_ref());
        assert_eq!(now.now().shortcuts.mode(), MicrophoneMode::Open);
    }

    /// Otherwise the next start would have an open microphone.
    #[cfg(unix)]
    #[test]
    fn what_could_not_be_written_is_written_later() {
        use std::os::unix::fs::PermissionsExt;

        let folder = Folder::new("full");
        let allow = |mode| {
            let permissions = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(folder.file().parent().unwrap(), permissions).unwrap();
        };
        let mut ada = folder.at("one", "ada");
        ada.change(|it| it.input = 30);
        ada.settle();
        allow(0o500);
        ada.change(|it| {
            let push = Binding::read("KeyV");
            it.shortcuts.set(Action::PushToTalk, push).unwrap();
            it.shortcuts.set_mode(MicrophoneMode::PushToTalk).unwrap();
        });
        ada.settle();
        allow(0o700);
        let mode = || folder.at("one", "ada").now().shortcuts.mode();
        assert_eq!(mode(), MicrophoneMode::Open);
        ada.settle();
        assert_eq!(mode(), MicrophoneMode::PushToTalk);
    }

    #[test]
    fn two_copies_of_the_program_and_a_newer_one_keep_each_others_changes() {
        let folder = Folder::new("two");
        let newer = r#"{"sound":{"https://one.example.com":{"ada":{"equalizer":[1,2]}}}}"#;
        std::fs::write(folder.file(), newer).unwrap();
        let (mut one, mut other) = (folder.at("one", "ada"), folder.at("one", "ada"));
        one.change(|it| {
            it.output = 50;
            it.set_member("bo", 20);
        });
        one.settle();
        other.change(|it| {
            it.input = 30;
            it.set_member("cy", 30);
        });
        other.settle();
        one.change(|it| it.set_member("bo", 100));
        one.settle();
        let now = folder.at("one", "ada");
        let now = now.now();
        assert_eq!((now.input, now.output), (30, 50));
        assert_eq!((now.member("bo"), now.member("cy")), (100, 30));
        let saved = folder.saved();
        let ada = &saved["sound"]["https://one.example.com"]["ada"];
        assert_eq!(ada["equalizer"], json!([1, 2]));
    }

    #[test]
    fn it_is_saved_by_itself_and_not_for_an_address_that_is_forgotten() {
        let folder = Folder::new("later");
        let mut ada = Sounds::default();
        ada.change(|it| it.input = 60);
        assert!(!folder.file().exists());
        ada.save_in(folder.file(), &at("one"), "ada");
        assert_eq!(folder.at("one", "ada").now().input, 60);
        for level in 60..=90 {
            ada.change(|it| it.input = level);
        }
        assert!(!ada.change(|it| it.input = 90));
        std::thread::sleep(REST * 3);
        assert_eq!(folder.at("one", "ada").now().input, 90);

        ada.change(|it| it.input = 10);
        ada.stop_saving();
        Sounds::forget(&folder.file(), &at("one"));
        std::thread::sleep(REST * 2);
        assert!(!folder.saved().to_string().contains("one.example"));
        assert_eq!(ada.now().input, 10);
    }
}
