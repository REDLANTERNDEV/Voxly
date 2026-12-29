//! The remembered addresses, through the file they are kept in.

mod support;

use support::Folder;
use voxly_client::{address::Address, installations::Installations, trouble::Trouble};

fn address(text: &str) -> Address {
    Address::typed(text).unwrap()
}

#[test]
fn addresses_names_and_the_default_are_there_next_time() {
    let folder = Folder::new();
    let file = folder.file("installations.json");
    let (friends, work) = (
        address("friends.example.test"),
        address("work.example.test"),
    );
    let mut saved = Installations::read(Some(file.clone()));
    assert!(saved.list().is_empty());
    saved.remember(&friends, "  Friends ").unwrap();
    saved.remember(&work, "").unwrap();
    saved.set_default(Some(&work)).unwrap();
    saved.set_open_at_start(true).unwrap();

    let mut saved = Installations::read(Some(file.clone()));
    let titles: Vec<_> = saved.list().iter().map(|known| known.title()).collect();
    assert_eq!(titles, ["Friends", "work.example.test"]);
    assert_eq!(saved.to_open(), Some(&work));
    saved.rename(&work, "Work").unwrap();
    // Added again, it keeps its name.
    saved.remember(&work, "").unwrap();
    saved.set_open_at_start(false).unwrap();

    let saved = Installations::read(Some(file));
    assert_eq!(saved.list().len(), 2);
    assert_eq!(saved.get(&work).unwrap().title(), "Work");
    assert!(saved.is_default(&work));
    assert_eq!(saved.to_open(), None);
}

#[test]
fn a_forgotten_default_is_no_longer_opened_at_the_start() {
    let folder = Folder::new();
    let file = folder.file("installations.json");
    let friends = address("friends.example.test");
    let mut saved = Installations::read(Some(file.clone()));
    saved.remember(&friends, "").unwrap();
    saved.signed_in(&friends).unwrap();
    assert_eq!(saved.to_open(), Some(&friends));
    saved.forget(&friends).unwrap();
    let saved = Installations::read(Some(file));
    assert!(saved.list().is_empty() && saved.to_open().is_none() && !saved.has_default());
}

#[test]
fn signing_in_somewhere_that_was_not_to_be_remembered_saves_nothing() {
    let folder = Folder::new();
    let file = folder.file("installations.json");
    let mut saved = Installations::read(Some(file.clone()));
    saved.signed_in(&address("friends.example.test")).unwrap();
    saved
        .set_default(Some(&address("friends.example.test")))
        .unwrap();
    assert!(saved.list().is_empty() && !saved.has_default());
}

#[test]
fn names_and_numbers_have_limits() {
    let mut saved = Installations::read(None);
    let friends = address("friends.example.test");
    assert_eq!(
        saved.remember(&friends, &"n".repeat(81)),
        Err(Trouble::BadName)
    );
    assert_eq!(saved.remember(&friends, "a\u{7}b"), Err(Trouble::BadName));
    saved.remember(&friends, &"ş".repeat(80)).unwrap();
    for number in 1..32 {
        saved
            .remember(&address(&format!("s{number}.example.test")), "")
            .unwrap();
    }
    let one_more = saved.remember(&address("last.example.test"), "");
    assert_eq!(one_more, Err(Trouble::TooManyAddresses));
    assert_eq!(saved.list().len(), 32);
    // A known one is still not one more.
    saved.remember(&friends, "Friends").unwrap();
}

#[test]
fn damage_costs_one_entry_and_a_newer_versions_values_survive() {
    let folder = Folder::new();
    let file = folder.file("installations.json");
    let text = r#"{
        "later": 1,
        "default": "https://gone.example.test",
        "openAtStart": true,
        "installations": [
            { "origin": "https://friends.example.test", "name": "Friends", "colour": "red" },
            { "origin": "http://plain.example.test" },
            { "origin": "https://me:secret@friends.example.test" },
            { "origin": "https://friends.example.test" },
            { "origin": 7 },
            "nonsense",
            { "origin": "https://work.example.test", "name": 3 }
        ]
    }"#;
    std::fs::write(&file, text).unwrap();
    let mut saved = Installations::read(Some(file.clone()));
    let titles: Vec<_> = saved.list().iter().map(|known| known.title()).collect();
    assert_eq!(titles, ["Friends", "work.example.test"]);
    assert!(saved.to_open().is_none());
    saved.rename(&address("work.example.test"), "Work").unwrap();
    let written: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(written["later"], 1);
    assert_eq!(written["installations"][0]["colour"], "red");

    std::fs::write(&file, "{ half").unwrap();
    assert!(Installations::read(Some(file)).list().is_empty());
}

#[test]
fn what_could_not_be_saved_is_not_shown_as_saved() {
    let folder = Folder::new();
    // A file where the folder should be.
    std::fs::write(folder.file("in-the-way"), "").unwrap();
    let mut saved = Installations::read(Some(folder.file("in-the-way").join("list.json")));
    let told = saved.remember(&address("friends.example.test"), "");
    assert_eq!(told, Err(Trouble::NotSaved));
    assert!(saved.list().is_empty());
}

#[test]
fn a_second_copy_of_the_program_does_not_undo_what_the_first_saved() {
    let folder = Folder::new();
    let file = folder.file("installations.json");
    let open = || Installations::read(Some(file.clone()));
    let (mut one, mut two) = (open(), open());
    let (first, second) = (address("one.example"), address("two.example"));
    one.remember(&first, "One").unwrap();
    two.remember(&second, "Two").unwrap();
    assert_eq!(open().list().len(), 2);
    one.rename(&second, "Second").unwrap();
    assert_eq!(open().get(&second).unwrap().title(), "Second");
    // While it cannot be read, nothing that is known is dropped.
    std::fs::write(&file, "{").unwrap();
    one.forget(&first).unwrap();
    assert_eq!(open().list().len(), 1);
}
