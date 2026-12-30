//! What is taken for an update, and what comes of it.

use std::time::Duration;

use super::{
    pretend::{Answer, Service, Signer, says},
    *,
};

const CURRENT: Version = Version([0, 1, 0]);
const NEXT: Version = Version([0, 2, 0]);
/// Windows programs begin with these letters.
const SETUP: &[u8] = b"MZ the next version";

#[tokio::test]
async fn a_file_is_genuine_only_with_the_signature_of_this_channel() {
    let (service, signer, stranger) = (Service::start().await, Signer::new(), Signer::new());
    let channel = service.channel(&signer);
    let signature = signer.sign_as(SETUP, NEXT);
    assert_eq!(channel.check(SETUP, &signature, NEXT), Ok(()));

    let refused = Err(Trouble::NotGenuine);
    let changed = b"MZ the next versioN";
    assert_eq!(channel.check(changed, &signature, NEXT), refused);
    assert_eq!(channel.check(&SETUP[..10], &signature, NEXT), refused);
    let foreign = stranger.sign_as(SETUP, NEXT);
    assert_eq!(channel.check(SETUP, &foreign, NEXT), refused);
    for none in ["", "unsigned", &signature[..40]] {
        assert_eq!(channel.check(SETUP, none, NEXT), refused, "{none}");
    }
}

/// The signature is real each time. Only what it was given for is something else.
#[tokio::test]
async fn a_genuine_file_counts_only_as_what_it_was_signed_as() {
    let (service, signer) = (Service::start().await, Signer::new());
    let channel = service.channel(&signer);
    let refused = Err(Trouble::NotGenuine);
    let old = signer.sign_as(SETUP, CURRENT);
    assert_eq!(channel.check(SETUP, &old, NEXT), refused, "an old one");

    let name = file_name(NEXT);
    for says in [
        // Today's Voxly, if somebody signs both with one key.
        says("Voxly_0.2.0_x64-setup.exe", "0.2.0"),
        says(&name, "0.1.0"),
        format!("timestamp:1\tfile:{name}"),
        "timestamp:1\tversion:0.2.0".into(),
        format!("version:0.1.0\tfile:{name}\tversion:0.2.0"),
        String::new(),
    ] {
        let signature = signer.sign(SETUP, &says);
        assert_eq!(channel.check(SETUP, &signature, NEXT), refused, "{says}");
    }
}

/// Signed once by the tool that signs releases, with a key that was thrown away. The tests
/// around this one sign with another library.
#[test]
fn what_the_release_tool_signs_is_understood() {
    let key = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDFBQzg4NzA2QzA5NjY0QjIKUldTeVpKYkFCb2ZJR25yV2VDRFBJUUFBNVhBaHk4cy9iVUo1alIwWlh2N1RYbTNrUkk1YjF6VGsK";
    let signature = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTeVpKYkFCb2ZJR3JDN0Foc1ZwVk9ENVJQVVIxbFRlaWVDblJoeUxqN3F5WWxqaFRsdlMxTTJ1UlV0bzFkTmJqQ09oL2JaY2NQUDZxeEVza0FuWWRDYkhUQXoxR01qL3dZPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NjM2NzYzCWZpbGU6dm94bHktcHJldmlldy0wLjIuMC14NjQtc2V0dXAuZXhlCXZlcnNpb246MC4yLjAKbjdNN0ZzWGU1aitiQ3pObkJxTHVWNzlxR2x4MHZTTnBoc3RtM0VUOURXL2VBNjlNUUhsL1N2Qlo1M0NOZFpheTJHQkpZMmM0TG5idVRNK3NHa1YyRGc9PQo=";
    let endpoint = "https://updates.example/latest.json";
    let channel = UpdateChannel::read(Some(endpoint), Some(key))
        .unwrap()
        .unwrap();
    assert_eq!(channel.check(b"MZtest", signature, NEXT), Ok(()));
    let refused = Err(Trouble::NotGenuine);
    assert_eq!(channel.check(b"MZtest", signature, CURRENT), refused);
    assert_eq!(channel.check(b"MZTest", signature, NEXT), refused);
}

#[test]
fn a_program_has_a_whole_channel_or_none() {
    let key = Signer::new().key();
    let endpoint = "https://updates.example/latest.json";
    for none in [None, Some(""), Some(" ")] {
        assert!(UpdateChannel::read(none, none).unwrap().is_none());
        assert!(UpdateChannel::read(Some(endpoint), none).is_err());
        assert!(UpdateChannel::read(none, Some(&key)).is_err());
    }
    assert!(
        UpdateChannel::read(Some(endpoint), Some(&key))
            .unwrap()
            .is_some()
    );
    assert!(UpdateChannel::read(Some(endpoint), Some("a key")).is_err());
    for unsafe_one in [
        "http://updates.example/latest.json",
        "http://127.0.0.1/latest.json",
        "https://me:secret@updates.example/latest.json",
        "file:///tmp/latest.json",
        "latest.json",
    ] {
        assert!(
            UpdateChannel::read(Some(unsafe_one), Some(&key)).is_err(),
            "{unsafe_one}"
        );
    }
}

#[test]
fn versions_are_three_numbers_and_nothing_else() {
    let version = |text: &str| text.parse::<Version>();
    assert_eq!(version("0.10.2").unwrap().to_string(), "0.10.2");
    assert!(version("0.10.0") > version("0.9.9") && version("1.0.0") > version("0.99.99"));
    for wrong in [
        "",
        "1",
        "1.2",
        "1.2.3.4",
        "1.2.3-beta",
        "v1.2.3",
        "01.2.3",
        "1.2.+3",
        "1..3",
        "1.2.3 ",
        "1.2.99999999999",
    ] {
        assert!(version(wrong).is_err(), "{wrong}");
    }
}

/// A program at version 0.1.0 that was built for this service.
struct Program {
    service: Service,
    signer: Signer,
    folder: Folder,
    updater: Updater,
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let name = format!("voxly-updates-{}", uuid::Uuid::new_v4());
        Self(std::env::temp_dir().join(name))
    }

    fn names(&self) -> Vec<String> {
        let files = std::fs::read_dir(&self.0).into_iter().flatten();
        let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Program {
    async fn start() -> Self {
        let (service, signer, folder) = (Service::start().await, Signer::new(), Folder::new());
        let updater = Updater::new(service.channel(&signer), CURRENT, folder.0.clone());
        Self {
            service,
            signer,
            folder,
            updater,
        }
    }

    fn publish(&self, version: &str) {
        self.service.publish(&self.signer, version, SETUP);
    }

    /// The program is started again on the same computer.
    fn again(&self) -> Updater {
        let channel = self.service.channel(&self.signer);
        Updater::new(channel, CURRENT, self.folder.0.clone())
    }

    /// The phase and what went wrong.
    fn is(&self) -> (Phase, Option<Trouble>) {
        let State { phase, trouble, .. } = self.updater.state();
        (phase, trouble)
    }
}

#[tokio::test]
async fn a_newer_version_is_fetched_quietly_and_waits() {
    let program = Program::start().await;
    assert_eq!(program.is(), (Phase::Idle, None));
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Ready, None));
    assert_eq!(program.updater.state().version, Some(NEXT));

    // Nobody is told more than that somebody asks.
    for request in program.service.heard() {
        let request = request.to_lowercase();
        for telling in ["cookie:", "origin:", "referer:", "voxly/", "0.1.0"] {
            assert!(!request.contains(telling), "{telling} is in {request}");
        }
    }

    let waiting = program.updater.take().await.unwrap();
    assert_eq!(program.is(), (Phase::Installing, None));
    assert_eq!(waiting.version, NEXT);
    assert_eq!(std::fs::read(&waiting.file).unwrap(), SETUP);
}

#[tokio::test]
async fn what_is_not_newer_is_never_fetched() {
    let program = Program::start().await;
    for old in ["0.1.0", "0.0.9"] {
        program.publish(old);
        program.updater.look(Asked::Itself).await;
        assert_eq!(program.is(), (Phase::Current, None), "{old}");
        let name = file_name(old.parse().unwrap());
        assert_eq!(program.service.times_asked(&name), 0);
    }
    assert_eq!(program.updater.take().await, None);
}

#[tokio::test]
async fn an_offer_that_is_not_for_this_program_is_refused_unread() {
    let program = Program::start().await;
    let signature = program.signer.sign_as(SETUP, NEXT);
    let good = program.service.manifest(NEXT, &signature);
    let with = |path: &str, value: serde_json::Value| {
        let mut manifest = good.clone();
        *manifest.pointer_mut(path).unwrap() = value;
        manifest
    };
    let file = "/platforms/windows-x86_64/url";
    for wrong in [
        with("/version", "0.2.0-beta.1".into()),
        with("/version", serde_json::Value::Null),
        with("/platforms", serde_json::json!({ "darwin-aarch64": {} })),
        with(file, "ftp://127.0.0.1/setup.exe".into()),
        with(file, "http://me:secret@127.0.0.1/setup.exe".into()),
        serde_json::json!("<html>"),
    ] {
        program.service.offer(&wrong);
        program.updater.check(Asked::Member).await;
        let refused = (Phase::Failed, Some(Trouble::NotForThis));
        assert_eq!(program.is(), refused, "{wrong}");
    }
    let endless = Answer::Say(vec![b' '; 200 * 1024]);
    program.service.put("latest.json", endless);
    program.updater.check(Asked::Member).await;
    assert_eq!(program.is(), (Phase::Failed, Some(Trouble::NotForThis)));
    assert_eq!(program.service.times_asked(&file_name(NEXT)), 0);
}

/// From the service to the end: nothing of it may stay or be installed.
#[tokio::test]
async fn a_file_that_is_not_whole_or_not_genuine_never_waits() {
    let program = Program::start().await;
    let name = file_name(NEXT);
    let changed = b"MZ the next versioN".to_vec();
    let cases = [
        (Answer::Say(changed), Trouble::NotGenuine),
        (Answer::Say(SETUP[..9].to_vec()), Trouble::NotGenuine),
        (Answer::CutShort(SETUP.to_vec()), Trouble::Unreachable),
        (
            Answer::CutShortInParts(SETUP.to_vec()),
            Trouble::Unreachable,
        ),
        (Answer::Refuse, Trouble::Unreachable),
        (Answer::Claims(MOST + 1), Trouble::NotForThis),
    ];
    for (answer, trouble) in cases {
        program.publish("0.2.0");
        program.service.put(&name, answer);
        program.updater.check(Asked::Member).await;
        program.updater.fetch(Asked::Member).await;
        assert_eq!(program.is(), (Phase::Available, Some(trouble)));
        assert_eq!(program.updater.take().await, None);
        assert_eq!(program.folder.names(), [""; 0]);
    }

    // Real files with a real signature, only not from here, or not for this version.
    let foreign = Signer::new().sign_as(SETUP, NEXT);
    let older = program.signer.sign_as(SETUP, CURRENT);
    for signature in [foreign, older, String::new()] {
        program.publish("0.2.0");
        program
            .service
            .offer(&program.service.manifest(NEXT, &signature));
        program.updater.check(Asked::Member).await;
        program.updater.fetch(Asked::Member).await;
        let refused = (Phase::Available, Some(Trouble::NotGenuine));
        assert_eq!(program.is(), refused);
        assert_eq!(program.updater.take().await, None);
    }

    // The next good one is taken all the same.
    program.publish("0.2.0");
    program.updater.check(Asked::Member).await;
    program.updater.fetch(Asked::Member).await;
    assert_eq!(program.is(), (Phase::Ready, None));
}

#[tokio::test]
async fn a_file_that_changes_while_it_waits_is_not_installed() {
    let program = Program::start().await;
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    let file = program.folder.0.join(file_name(NEXT));
    std::fs::write(&file, b"MZ something else").unwrap();
    assert_eq!(program.updater.take().await, None);
    let refused = (Phase::Available, Some(Trouble::NotGenuine));
    assert_eq!(program.is(), refused);
    assert_eq!(program.folder.names(), [""; 0]);
}

/// What the part with an administrator's rights does. It believes nothing it is told.
#[tokio::test]
async fn an_administrator_runs_only_what_was_checked_where_nobody_else_can_write() {
    let program = Program::start().await;
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    let waiting = program.updater.take().await.unwrap();
    let channel = program.service.channel(&program.signer);
    let safe = Folder::new();
    std::fs::create_dir_all(&safe.0).unwrap();
    std::fs::write(safe.0.join("left-over.dll"), "from before").unwrap();
    let unpack = |channel: &UpdateChannel, current, waiting: &Waiting| {
        channel.unpack(current, waiting, &safe.0).ok()
    };

    let copy = unpack(&channel, CURRENT, &waiting).unwrap();
    assert_eq!(copy.parent(), Some(&*safe.0));
    assert_eq!(std::fs::read(&copy).unwrap(), SETUP);
    assert_eq!(safe.names().len(), 1, "something else lies beside it");

    let as_newer = Waiting {
        version: Version([0, 3, 0]),
        ..waiting.clone()
    };
    assert_eq!(unpack(&channel, CURRENT, &as_newer), None);
    assert_eq!(unpack(&channel, NEXT, &waiting), None, "it is not newer");
    let other = program.service.channel(&Signer::new());
    assert_eq!(unpack(&other, CURRENT, &waiting), None);
    std::fs::write(&waiting.file, b"MZ swapped after the check").unwrap();
    assert_eq!(unpack(&channel, CURRENT, &waiting), None);
    assert_eq!(
        std::fs::read(copy).ok(),
        None,
        "the old copy is still there"
    );
}

#[tokio::test]
async fn what_the_member_put_off_is_not_fetched_again_by_itself() {
    let program = Program::start().await;
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    assert!(!program.updater.state().put_off);
    program.updater.cancel();
    assert_eq!(program.is(), (Phase::Available, None));
    assert_eq!(program.folder.names(), [""; 0]);
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Available, None));
    assert!(program.updater.state().put_off);

    // The next version is another matter, and so is asking for this one.
    program.updater.fetch(Asked::Member).await;
    assert_eq!(program.is(), (Phase::Ready, None));
    program.updater.cancel();
    program.publish("0.3.0");
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Ready, None));
}

#[tokio::test]
async fn a_download_stops_when_the_member_says_so() {
    let program = Program::start().await;
    program.publish("0.2.0");
    let half = Answer::Stall(vec![b'M'; 100]);
    program.service.put(&file_name(NEXT), half);
    let updater = program.updater.clone();
    let looking = tokio::spawn(async move { updater.look(Asked::Itself).await });
    let mut states = program.updater.states();
    let under_way = |state: &State| state.phase == Phase::Downloading { percent: Some(50) };
    states.wait_for(under_way).await.unwrap();

    // Neither a second look nor the installer gets in between.
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.updater.take().await, None);
    program.updater.cancel();
    looking.await.unwrap();
    assert_eq!(program.is(), (Phase::Available, None));
    assert_eq!(program.folder.names(), [""; 0]);
}

#[tokio::test]
async fn an_installer_that_did_not_start_waits_for_the_next_time() {
    let program = Program::start().await;
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    program.updater.take().await.unwrap();
    program.updater.not_installed(false);
    assert_eq!(program.is(), (Phase::Ready, None));
    program.updater.take().await.unwrap();
    program.updater.not_installed(true);
    let failed = (Phase::Ready, Some(Trouble::NotInstalled));
    assert_eq!(program.is(), failed);
    assert!(program.updater.take().await.is_some());
}

#[tokio::test]
async fn the_next_start_uses_what_waits_and_clears_what_is_over() {
    let program = Program::start().await;
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    for (name, text) in [
        (file_name(CURRENT), "MZ this version"),
        ("voxly-preview-0.2.0-x64-setup.exe.77.new".into(), "half"),
        ("something.txt".into(), "not ours"),
    ] {
        std::fs::write(program.folder.0.join(name), text).unwrap();
    }
    let updater = program.again();
    let kept = [
        "something.txt",
        "voxly-preview-0.2.0-x64-setup.exe",
        "voxly-preview-0.2.0-x64-setup.exe.sig",
    ];
    assert_eq!(program.folder.names(), kept);
    updater.look(Asked::Itself).await;
    assert_eq!(updater.state().phase, Phase::Ready);
    let times = program.service.times_asked(&file_name(NEXT));
    assert_eq!(times, 1, "it was fetched again");
}

#[tokio::test]
async fn only_what_the_member_asked_for_reports_a_service_out_of_reach() {
    let program = Program::start().await;
    program.service.put("latest.json", Answer::Refuse);
    for minutes in [2, 10, 60, 60] {
        program.updater.look(Asked::Itself).await;
        assert_eq!(program.is(), (Phase::Idle, None));
        let pause = Duration::from_secs(minutes * 60);
        assert_eq!(program.updater.pause(), pause);
    }
    program.updater.check(Asked::Member).await;
    assert_eq!(program.is(), (Phase::Failed, Some(Trouble::Unreachable)));

    program.publish("0.1.0");
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Current, None));
    assert_eq!(program.updater.pause(), Duration::from_secs(3600));

    // Interrupted on its own, it says nothing either, and goes on next time.
    program.publish("0.2.0");
    let interrupted = Answer::CutShort(SETUP.to_vec());
    program.service.put(&file_name(NEXT), interrupted);
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Available, None));
    assert_eq!(program.updater.pause(), Duration::from_secs(120));
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Ready, None));
}

/// The service says each time that there is something, so that alone is no success.
#[tokio::test]
async fn a_download_that_keeps_breaking_is_not_tried_all_the_time() {
    let program = Program::start().await;
    program.publish("0.2.0");
    let interrupted = || Answer::CutShort(SETUP.to_vec());
    for minutes in [2, 10, 60, 60] {
        program.service.put(&file_name(NEXT), interrupted());
        program.updater.look(Asked::Itself).await;
        let pause = Duration::from_secs(minutes * 60);
        assert_eq!(program.updater.pause(), pause);
    }
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Ready, None));
    assert_eq!(program.updater.pause(), Duration::from_secs(3600));
}

/// Like every build but a release.
#[test]
fn this_build_has_no_channel() {
    if option_env!("VOXLY_PREVIEW_UPDATE_ENDPOINT").is_none() {
        assert!(UpdateChannel::built_in().is_none());
    }
}

#[tokio::test]
async fn it_looks_at_the_start_and_again_after_every_pause() {
    let program = Program::start().await;
    program.publish("0.1.0");
    let updater = program.updater.clone();
    let hour = Duration::from_millis(20);
    let looking = tokio::spawn(updater.keep_looking(move |_| hour));
    let start = std::time::Instant::now();
    while program.service.times_asked("latest.json") < 3 {
        assert!(start.elapsed() < Duration::from_secs(10), "it stopped");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    looking.abort();
    assert!(program.updater.state().looked);
}

#[tokio::test]
async fn an_update_that_waits_stays_ready_while_the_program_looks_again() {
    let program = Program::start().await;
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    let answers = program.service.times_asked("latest.json");
    program
        .service
        .put("latest.json", Answer::Stall(b"{".to_vec()));
    let updater = program.updater.clone();
    let looking = tokio::spawn(async move { updater.look(Asked::Itself).await });
    while program.service.times_asked("latest.json") == answers {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(program.is(), (Phase::Ready, None));
    assert!(program.updater.take().await.is_some());
    looking.abort();
    assert_eq!(program.is(), (Phase::Installing, None));

    // What it hears now is for later.
    program.publish("0.3.0");
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Installing, None));
    assert_eq!(program.updater.state().version, Some(NEXT));
}

#[tokio::test]
async fn a_version_that_was_taken_back_does_not_wait_any_longer() {
    let program = Program::start().await;
    program.publish("0.2.0");
    program.updater.look(Asked::Itself).await;
    program.publish("0.1.0");
    program.updater.look(Asked::Itself).await;
    assert_eq!(program.is(), (Phase::Current, None));
    assert_eq!(program.updater.state().version, None);
    assert_eq!(program.folder.names(), [""; 0]);
}
