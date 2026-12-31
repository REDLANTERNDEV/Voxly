//! The microphone and the speakers of a computer whose devices are plugged in and out.

use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use voxly_media::{
    audio::Audio,
    devices::{Change, Devices, End, Noted, Picked, Pretend, Unheard},
};

struct Computer {
    pretend: Pretend,
    audio: Audio,
    changes: mpsc::Receiver<Change>,
}

fn computer(prepare: impl FnOnce(&Pretend)) -> Computer {
    with_picked(Picked::default(), prepare)
}

fn with_picked(picked: Picked, prepare: impl FnOnce(&Pretend)) -> Computer {
    let pretend = Pretend::default();
    prepare(&pretend);
    let (changed, changes) = mpsc::channel();
    let audio = Audio::open_with(Devices::Pretend(pretend.clone()), picked, move |change| {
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
        self.pretend.record();
        std::thread::sleep(Duration::from_millis(700));
        let sent = self.pretend.recorded().sent;
        // One block after the other, as the call gets them.
        sent.chunks(480).any(|block| {
            let energy: f32 = block.iter().map(|it| f32::from(*it).powi(2)).sum();
            (energy / block.len() as f32).sqrt() > 0.01 * 32_768.0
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

fn picked(microphone: Option<&str>, speakers: Option<&str>) -> Picked {
    Picked {
        microphone: microphone.map(Into::into),
        speakers: speakers.map(Into::into),
    }
}

/// How often a microphone was opened and closed, in order.
fn openings(computer: &Computer) -> Vec<Noted> {
    let is_opening = |it: &Noted| matches!(it, Noted::MicrophoneOpened | Noted::MicrophoneClosed);
    computer
        .pretend
        .noted()
        .into_iter()
        .filter(is_opening)
        .collect()
}

#[test]
fn whoever_picked_a_microphone_is_heard_through_no_other() {
    let both = ["built in", "headset"];
    let computer = with_picked(picked(Some("headset"), None), |it| {
        it.set_microphones(&both)
    });
    computer.audio.set_muted(false);
    computer.open();
    computer.pretend.set_microphones(&["built in"]);
    assert_eq!(computer.next(), Change::MicrophoneLost);
    computer.says_nothing();
    assert!(!computer.is_heard());
    // The computer's own choice changes nothing either.
    computer.pretend.set_microphones(&["another", "built in"]);
    computer.says_nothing();
    computer.pretend.set_microphones(&both);
    assert_eq!(computer.next(), Change::MicrophoneBack);
    assert!(computer.is_heard());
}

#[test]
fn a_picked_microphone_that_is_away_from_the_start_is_missing() {
    let computer = with_picked(picked(Some("headset"), None), |_| {});
    computer.audio.open_microphone();
    let missing = Change::MicrophoneNotOpened(Unheard::Missing);
    assert_eq!(computer.next(), missing);
    // Another one does it, without being asked for again.
    computer.audio.pick(End::Microphone, None);
    computer.says_nothing();
    computer.open();
}

#[test]
fn picking_another_microphone_ends_the_wait_for_a_lost_one() {
    let computer = with_picked(picked(Some("headset"), None), |it| {
        it.set_microphones(&["built in", "headset"]);
    });
    computer.open();
    computer.pretend.set_microphones(&["built in"]);
    assert_eq!(computer.next(), Change::MicrophoneLost);
    computer
        .audio
        .pick(End::Microphone, Some("built in".into()));
    assert_eq!(computer.next(), Change::MicrophoneBack);
}

#[test]
fn picked_speakers_that_are_away_leave_it_to_the_others() {
    let computer = with_picked(picked(None, Some("headset")), |_| {});
    computer.pretend.record();
    let is_played = |name: &str| {
        let before = computer.pretend.recorded().played;
        std::thread::sleep(Duration::from_millis(200));
        let after = computer.pretend.recorded().played;
        let length = |all: &std::collections::HashMap<_, Vec<_>>| all.get(name).map(Vec::len);
        length(&after) > length(&before)
    };
    assert!(is_played("speakers"));
    computer.pretend.set_speakers(&["speakers", "headset"]);
    std::thread::sleep(Duration::from_millis(200));
    assert!(is_played("headset") && !is_played("speakers"));
    computer.pretend.set_speakers(&["speakers"]);
    std::thread::sleep(Duration::from_millis(200));
    assert!(is_played("speakers"));
    computer.says_nothing();
}

#[test]
fn a_device_that_does_not_open_leaves_the_one_before_in_use() {
    let both = ["one", "two"];
    let computer = computer(|it| {
        it.set_microphones(&both);
        it.set_speakers(&both);
    });
    computer.audio.set_muted(false);
    computer.open();
    computer.pretend.forget();
    computer.pretend.break_device(Some("two"));
    for end in [End::Microphone, End::Speakers] {
        computer.audio.pick(end, Some("two".into()));
        assert_eq!(computer.next(), Change::Picked(end, false));
    }
    computer.says_nothing();
    assert!(computer.is_heard());
    assert_eq!(openings(&computer), []);

    // Once it opens after all, that is said too.
    computer.pretend.break_device(None);
    computer.pretend.set_speakers(&["two"]);
    assert_eq!(computer.next(), Change::Picked(End::Speakers, true));
    computer.pretend.set_microphones(&["two"]);
    assert_eq!(computer.next(), Change::Picked(End::Microphone, true));
    computer.says_nothing();
}

#[test]
fn the_devices_are_listed_while_somebody_wants_to_know() {
    let computer = computer(|_| {});
    computer.says_nothing();
    let listed = || {
        let Change::Listed(there) = computer.next() else {
            panic!("no list");
        };
        let names = |all: Vec<voxly_media::devices::Device>| {
            let all = all
                .into_iter()
                .map(|it| format!("{} is {}", it.id, it.name));
            all.collect::<Vec<_>>().join(", ")
        };
        (names(there.microphones), names(there.speakers))
    };
    computer.audio.list_devices(true);
    let first = ("microphone is The microphone", "speakers is The speakers");
    assert_eq!(listed(), (first.0.into(), first.1.into()));
    computer.says_nothing();
    computer.pretend.set_speakers(&["speakers", "headset"]);
    let both = "speakers is The speakers, headset is The headset";
    assert_eq!(listed(), (first.0.into(), both.into()));
    computer.audio.list_devices(false);
    computer.pretend.set_speakers(&["speakers"]);
    computer.says_nothing();
}

/// Everything a member can change while they speak and listen, one after the other, at places
/// of the tone that are never the same.
#[test]
fn nothing_the_member_changes_makes_a_click_or_a_gap() {
    let both = ["one", "two"];
    let computer = computer(|it| {
        it.set_microphones(&both);
        it.set_speakers(&both);
    });
    computer.audio.set_muted(false);
    computer.open();
    computer.audio.listen_to_microphone(true);
    let pause = |milliseconds| std::thread::sleep(Duration::from_millis(milliseconds));
    pause(200);
    computer.pretend.forget();
    computer.pretend.record();
    let started = Instant::now();
    for round in 0..6 {
        let device = both[(round + 1) % 2];
        pause(170);
        computer.audio.pick(End::Microphone, Some(device.into()));
        pause(130);
        computer.audio.pick(End::Speakers, Some(device.into()));
        pause(110);
        computer.audio.suppress_noise(round % 2 == 0);
        pause(70);
        computer.audio.set_input_level([0.2, 1.0, 2.0][round % 3]);
        pause(70);
        computer.audio.set_output_level([1.0, 0.3][round % 2]);
    }
    let took = started.elapsed();
    let recording = computer.pretend.recorded();
    computer.says_nothing();

    // The tone is at most 9000 loud, and made twice as loud. A jump is another thing.
    let steepest = 18_000.0 * 300.0 * std::f32::consts::TAU / 48_000.0;
    let is_smooth = |what: &str, samples: &[i16]| {
        for (index, three) in samples.windows(3).enumerate() {
            let [a, b, c] = [three[0], three[1], three[2]].map(f32::from);
            let bend = (a - 2.0 * b + c).abs();
            assert!(
                bend < steepest * 1.5,
                "{what}: a click of {bend} at {index}"
            );
        }
        assert!(samples.iter().any(|sample| sample.abs() > 1000), "{what}");
    };
    is_smooth("sent", &recording.sent);
    for name in both {
        is_smooth(name, &recording.played[name]);
    }
    // One device after the other, and each sends every one of its blocks once.
    let streams: Vec<_> = recording.blocks.chunk_by(|a, b| a.0 == b.0).collect();
    assert!(streams.is_sorted_by(|a, b| a[0].0 < b[0].0));
    for blocks in &streams {
        let follows = |two: &[(u64, u32)]| two[0].1 + 1 == two[1].1;
        assert!(blocks.windows(2).all(follows), "{blocks:?}");
    }
    assert_eq!(streams.len(), 7);
    // And none waits for the next. They have no common clock, so where one takes over from
    // another, up to a block may be there twice or not at all. So may one at either end.
    let (sent, due) = (recording.blocks.len(), took.as_millis() as usize / 10);
    assert!(
        sent.abs_diff(due) <= streams.len(),
        "{sent} blocks in {took:?}"
    );
    // The next one is there before the one before it goes.
    let turns = [Noted::MicrophoneOpened, Noted::MicrophoneClosed].repeat(6);
    assert_eq!(openings(&computer), turns);
}
