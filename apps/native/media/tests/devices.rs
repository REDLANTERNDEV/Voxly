//! The microphone and the speakers of a computer whose devices are plugged in and out.

use std::{sync::mpsc, time::Duration};

use voxly_media::{
    audio::Audio,
    devices::{Change, Devices, Noted, Pretend, Unheard},
};

struct Computer {
    pretend: Pretend,
    audio: Audio,
    changes: mpsc::Receiver<Change>,
}

fn computer(prepare: impl FnOnce(&Pretend)) -> Computer {
    let pretend = Pretend::default();
    prepare(&pretend);
    let (changed, changes) = mpsc::channel();
    let audio = Audio::open(Devices::Pretend(pretend.clone()), move |change| {
        let _ = changed.send(change);
    });
    Computer {
        audio: audio.unwrap(),
        pretend,
        changes,
    }
}

impl Computer {
    fn next(&self) -> Change {
        let next = self.changes.recv_timeout(Duration::from_secs(2));
        next.expect("nothing changed")
    }

    fn says_nothing(&self) {
        let said = self.changes.recv_timeout(Duration::from_millis(150));
        assert!(said.is_err(), "{said:?}");
    }

    /// Whether the call gets sound, over more than one swell of the tone.
    fn is_heard(&self) -> bool {
        (0..70).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            self.audio.microphone_level() > 0.01
        })
    }

    fn open(&self) {
        self.audio.open_microphone();
        assert_eq!(self.next(), Change::MicrophoneOpened);
    }
}

#[test]
fn a_microphone_is_closed_until_it_is_asked_for_and_silent_until_it_is_unmuted() {
    let computer = computer(|_| {});
    computer.says_nothing();
    assert_eq!(computer.pretend.noted(), []);
    computer.open();
    assert!(!computer.is_heard());
    computer.audio.set_muted(false);
    assert!(computer.is_heard());
    computer.audio.close_microphone();
    computer.says_nothing();
    assert!(!computer.is_heard());
    let all = [
        Noted::MicrophoneOpened,
        Noted::Heard(true),
        Noted::MicrophoneClosed,
    ];
    assert_eq!(computer.pretend.noted(), all);
}

#[test]
fn a_mute_outlives_the_device() {
    let computer = computer(|_| {});
    computer.open();
    computer.pretend.set_microphones(&[]);
    assert_eq!(computer.next(), Change::MicrophoneLost);
    computer.pretend.set_microphones(&["another"]);
    assert_eq!(computer.next(), Change::MicrophoneBack);
    computer.pretend.set_microphones(&["a third", "another"]);
    computer.says_nothing();
    assert!(!computer.is_heard());
    assert!(!computer.pretend.noted().contains(&Noted::Heard(true)));
}

#[test]
fn a_lost_microphone_is_said_once_and_comes_back() {
    let computer = computer(|_| {});
    computer.audio.set_muted(false);
    computer.open();
    computer.pretend.set_microphones(&[]);
    assert_eq!(computer.next(), Change::MicrophoneLost);
    computer.says_nothing();
    assert!(!computer.is_heard());
    computer.pretend.set_microphones(&["microphone"]);
    assert_eq!(computer.next(), Change::MicrophoneBack);
    assert!(computer.is_heard());
}

#[test]
fn another_microphone_takes_over_without_a_word() {
    let computer = computer(|pretend| pretend.set_microphones(&["headset", "built in"]));
    computer.audio.set_muted(false);
    computer.open();
    // Unplugged, and Windows picks the other one.
    computer.pretend.set_microphones(&["built in"]);
    computer.says_nothing();
    assert!(computer.is_heard());
    // Plugged in again, and picked again.
    computer.pretend.set_microphones(&["headset", "built in"]);
    computer.says_nothing();
    assert!(computer.is_heard());
}

#[test]
fn a_microphone_nobody_uses_is_not_opened_when_it_comes_back() {
    let computer = computer(|_| {});
    computer.open();
    computer.audio.close_microphone();
    computer.pretend.set_microphones(&[]);
    computer.says_nothing();
    computer.pretend.forget();
    computer.pretend.set_microphones(&["microphone"]);
    computer.says_nothing();
    assert_eq!(computer.pretend.noted(), []);
}

#[test]
fn a_microphone_that_does_not_open_says_why_and_is_not_tried_unasked() {
    let computer = computer(|pretend| pretend.set_microphones(&[]));
    let ask = |why| {
        computer.audio.open_microphone();
        assert_eq!(computer.next(), Change::MicrophoneNotOpened(why));
    };
    ask(Unheard::Missing);
    computer.pretend.set_microphones(&["microphone"]);
    for why in [Unheard::Refused, Unheard::Unavailable] {
        computer.pretend.refuse(Some(why));
        ask(why);
    }
    computer.pretend.refuse(None);
    computer.says_nothing();
    computer.open();
}

#[test]
fn a_press_that_fails_does_not_end_the_wait_for_a_lost_one() {
    let computer = computer(|_| {});
    computer.open();
    computer.pretend.set_microphones(&[]);
    assert_eq!(computer.next(), Change::MicrophoneLost);
    computer.audio.open_microphone();
    let missing = Change::MicrophoneNotOpened(Unheard::Missing);
    assert_eq!(computer.next(), missing);
    computer.pretend.set_microphones(&["microphone"]);
    assert_eq!(computer.next(), Change::MicrophoneBack);
}

#[test]
fn missing_speakers_are_said_and_end_nothing() {
    let computer = computer(|pretend| pretend.set_speakers(&[]));
    assert_eq!(computer.next(), Change::Speakers(false));
    computer.open();
    computer.pretend.set_speakers(&["speakers"]);
    assert_eq!(computer.next(), Change::Speakers(true));
    computer.pretend.set_speakers(&["a headset"]);
    computer.says_nothing();
    computer.pretend.set_speakers(&[]);
    assert_eq!(computer.next(), Change::Speakers(false));
}

#[test]
fn leaving_lets_go_of_the_microphone() {
    let computer = computer(|_| {});
    computer.open();
    let Computer { pretend, audio, .. } = computer;
    drop(audio);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(pretend.noted().last(), Some(&Noted::MicrophoneClosed));
}
