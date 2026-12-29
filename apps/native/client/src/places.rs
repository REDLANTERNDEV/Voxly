//! Where a member was last in each Server, and which categories they folded. It holds IDs
//! only, by Installation and Account, and no longer than the member can see them, the
//! session lasts and the address is remembered.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;
use serde_json::{Map, Value};
use voxly_platform::files;

use crate::address::Address;

#[derive(Clone, Default, PartialEq)]
struct Kept {
    /// The text channel read last.
    text: Option<String>,
    folded: BTreeSet<String>,
}

impl Kept {
    /// What cannot be read is as if it was never there.
    fn read(saved: &Value) -> Self {
        let folded = saved["folded"].as_array().into_iter().flatten();
        Self {
            text: saved["text"].as_str().map(str::to_owned),
            folded: folded
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect(),
        }
    }

    fn hear(&mut self, change: &Change) {
        match change {
            Change::Text(text) => self.text.clone_from(text),
            Change::Folded(id, true) => {
                self.folded.insert(id.clone());
            }
            Change::Folded(id, false) => {
                self.folded.remove(id);
            }
            Change::Gone => *self = Self::default(),
        }
    }
}

/// What is written down is a change and not all there is, because another copy of the
/// program may have changed the rest meanwhile.
enum Change {
    Text(Option<String>),
    Folded(String, bool),
    Gone,
}

impl Change {
    /// Leaves alone what a newer version saved beside it.
    fn write(self, entry: &mut Map<String, Value>) {
        match self {
            Self::Text(Some(text)) => {
                entry.insert("text".into(), text.into());
            }
            Self::Text(None) => {
                entry.remove("text");
            }
            Self::Folded(id, folded) => {
                let folds = entry.entry("folded").or_insert(Value::Null);
                if !folds.is_array() {
                    *folds = Value::Array(Vec::new());
                }
                let folds = folds.as_array_mut().expect("it was just made one");
                folds.retain(|known| *known != id);
                if folded {
                    folds.push(id.into());
                }
            }
            Self::Gone => entry.clear(),
        }
    }
}

/// Without a file they last until the program ends.
#[derive(Default)]
pub struct Places {
    servers: BTreeMap<String, Kept>,
    file: Option<Arc<File>>,
}

impl Places {
    pub fn read(file: Option<PathBuf>, address: &Address, account: &str) -> Self {
        let Some(path) = file else {
            return Self::default();
        };
        let file = File::new(path, address, account);
        let mut saved = read(&file.path);
        let servers = file.mine(&mut saved).iter();
        Self {
            servers: servers
                .map(|(id, kept)| (id.clone(), Kept::read(kept)))
                .collect(),
            file: Some(Arc::new(file)),
        }
    }

    pub(crate) fn has_file(&self) -> bool {
        self.file.is_some()
    }

    /// Writes down all there is so far, and what changes from now on.
    pub(crate) fn save_in(&mut self, path: PathBuf, address: &Address, account: &str) {
        let file = File::new(path, address, account);
        let all = self.servers.iter().flat_map(|(server, kept)| {
            let text = kept.text.iter().map(|id| Change::Text(Some(id.clone())));
            let folded = kept.folded.iter();
            let folded = folded.map(|id| Change::Folded(id.clone(), true));
            text.chain(folded).map(|change| (server.clone(), change))
        });
        *file.changed.lock() = all.collect();
        file.write();
        self.file = Some(Arc::new(file));
    }

    /// From now on they last until the program ends.
    pub(crate) fn stop_saving(&mut self) {
        if let Some(file) = self.file.take() {
            // For a write that has not begun.
            file.changed.lock().clear();
        }
    }

    /// Removes what is saved for an address, or for one Account there.
    pub fn forget(path: &Path, address: &Address, account: Option<&str>) {
        let _turn = TURN.lock();
        let mut all = read(path);
        let places = all.get_mut("places").and_then(Value::as_object_mut);
        let Some(places) = places else {
            return;
        };
        let origin = address.origin();
        let Some(accounts) = places.get_mut(&origin) else {
            return;
        };
        let is_empty = match (account, accounts.as_object_mut()) {
            (Some(account), Some(accounts)) => {
                accounts.remove(account);
                accounts.is_empty()
            }
            _ => true,
        };
        if is_empty {
            places.remove(&origin);
        }
        replace(path, &all);
    }

    pub fn last(&self, server: &str) -> Option<&str> {
        self.servers.get(server)?.text.as_deref()
    }

    pub fn is_folded(&self, server: &str, category: &str) -> bool {
        let kept = self.servers.get(server);
        kept.is_some_and(|kept| kept.folded.contains(category))
    }

    pub(crate) fn set_last(&mut self, server: &str, room: &str) {
        self.change(server, Change::Text(Some(room.into())));
    }

    pub(crate) fn fold(&mut self, server: &str, category: &str, folded: bool) {
        self.change(server, Change::Folded(category.into(), folded));
    }

    /// Forgets every channel and category of a Server but those that pass.
    pub(crate) fn keep(
        &mut self,
        server: &str,
        room: impl Fn(&str) -> bool,
        category: impl Fn(&str) -> bool,
    ) {
        let Some(kept) = self.servers.get(server) else {
            return;
        };
        let folded = kept.folded.iter().filter(|id| !category(id));
        let mut gone: Vec<_> = folded.map(|id| Change::Folded(id.clone(), false)).collect();
        if kept.text.as_deref().is_some_and(|id| !room(id)) {
            gone.push(Change::Text(None));
        }
        for change in gone {
            self.change(server, change);
        }
    }

    pub(crate) fn keep_servers(&mut self, server: impl Fn(&str) -> bool) {
        let known = self.servers.keys();
        let gone: Vec<_> = known.filter(|id| !server(id)).cloned().collect();
        for id in gone {
            self.change(&id, Change::Gone);
            self.servers.remove(&id);
        }
    }

    fn change(&mut self, server: &str, change: Change) {
        let kept = self.servers.entry(server.into()).or_default();
        let before = kept.clone();
        kept.hear(&change);
        if *kept == before && !matches!(change, Change::Gone) {
            return;
        }
        if let Some(file) = &self.file {
            file.changed.lock().push((server.into(), change));
            // The window does not wait for the disk.
            let file = file.clone();
            std::thread::spawn(move || file.write());
        }
    }

    /// Returns once everything is on the disk.
    pub fn settle(&self) {
        if let Some(file) = &self.file {
            file.write();
        }
    }
}

/// One at a time in this program, whichever Account it is for.
static TURN: Mutex<()> = Mutex::new(());

struct File {
    path: PathBuf,
    origin: String,
    account: String,
    /// Not written yet, by Server and in order.
    changed: Mutex<Vec<(String, Change)>>,
}

fn read(path: &Path) -> Value {
    let text = std::fs::read(path).ok();
    text.and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

fn replace(path: &Path, all: &Value) {
    if let Err(error) = files::replace(path, all.to_string().as_bytes()) {
        log::warn!("the last channels could not be saved: {:?}", error.kind());
    }
}

impl File {
    fn new(path: PathBuf, address: &Address, account: &str) -> Self {
        Self {
            path,
            origin: address.origin(),
            account: account.into(),
            changed: Mutex::default(),
        }
    }

    /// The part of the file for this Account.
    fn mine<'a>(&self, all: &'a mut Value) -> &'a mut Map<String, Value> {
        let mut at = object(all);
        for name in ["places", &self.origin, &self.account] {
            at = object(at.entry(name).or_insert(Value::Null));
        }
        at
    }

    fn write(&self) {
        let _turn = TURN.lock();
        let changed = std::mem::take(&mut *self.changed.lock());
        if changed.is_empty() {
            return;
        }
        let mut all = read(&self.path);
        let mine = self.mine(&mut all);
        for (server, change) in changed {
            let entry = object(mine.entry(server.clone()).or_insert(Value::Null));
            change.write(entry);
            if entry.is_empty() {
                mine.remove(&server);
            }
        }
        replace(&self.path, &all);
    }
}

fn object(value: &mut Value) -> &mut Map<String, Value> {
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    value.as_object_mut().expect("it was just made one")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_account_has_its_own_and_damage_is_passed_over() {
        let folder = std::env::temp_dir().join(format!("voxly-places-{}", std::process::id()));
        let path = folder.join("places.json");
        let address = Address::typed("https://chat.example.com").unwrap();
        let read = |account: &str| Places::read(Some(path.clone()), &address, account);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            &path,
            r#"{"later":1,"places":{"https://chat.example.com":{
                "ada":{"a":{"text":5,"folded":["x",7]},"b":[],"c":{"text":"kept"}},"bo":3}}}"#,
        )
        .unwrap();

        let mut ada = read("ada");
        assert_eq!(ada.last("a"), None);
        assert!(ada.is_folded("a", "x") && ada.last("c") == Some("kept"));
        let mut bo = read("bo");
        assert_eq!(bo.last("c"), None);
        bo.set_last("a", "general");
        ada.set_last("a", "news");
        ada.fold("a", "x", false);
        ada.keep_servers(|id| id == "a");
        for places in [&ada, &bo] {
            places.settle();
        }
        assert_eq!(read("bo").last("a"), Some("general"));
        let ada = read("ada");
        assert_eq!((ada.last("a"), ada.last("c")), (Some("news"), None));
        assert!(!ada.is_folded("a", "x"));
        let all: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(all["later"], 1);
        std::fs::remove_dir_all(&folder).unwrap();

        for broken in ["", "[1]", "{\"places\":2}"] {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(&path, broken).unwrap();
            assert_eq!(read("ada").last("a"), None);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn two_copies_of_the_program_and_a_newer_one_keep_each_others_changes() {
        let name = format!("voxly-places-two-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let path = folder.join("places.json");
        let address = Address::typed("https://chat.example.com").unwrap();
        let read = || Places::read(Some(path.clone()), &address, "ada");
        std::fs::create_dir_all(&folder).unwrap();
        let newer = r#"{"places":{"https://chat.example.com":{"ada":{"a":{"scroll":7}}}}}"#;
        std::fs::write(&path, newer).unwrap();

        let (mut one, mut other) = (read(), read());
        one.fold("a", "games", true);
        one.settle();
        other.set_last("a", "news");
        other.fold("a", "plans", true);
        other.settle();
        let now = read();
        assert!(now.is_folded("a", "games") && now.is_folded("a", "plans"));
        assert_eq!(now.last("a"), Some("news"));
        one.fold("a", "games", false);
        one.settle();
        let now = read();
        assert!(!now.is_folded("a", "games") && now.is_folded("a", "plans"));
        let all: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let entry = &all["places"]["https://chat.example.com"]["ada"]["a"];
        assert_eq!(entry["scroll"], 7);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn forgetting_takes_one_account_or_the_whole_address_and_nothing_else() {
        let name = format!("voxly-places-forget-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let path = folder.join("places.json");
        let at = |host: &str| Address::typed(&format!("https://{host}.example.com")).unwrap();
        let (one, two) = (at("one"), at("two"));
        let last = |address: &Address, account: &str| {
            let places = Places::read(Some(path.clone()), address, account);
            places.last("a").map(str::to_owned)
        };
        std::fs::create_dir_all(&folder).unwrap();
        // Nothing to forget is no trouble, whatever is there.
        for broken in ["", "[1]", "{}", "{\"places\":2}"] {
            std::fs::write(&path, broken).unwrap();
            Places::forget(&path, &one, None);
        }
        for (address, account) in [(&one, "ada"), (&one, "bo"), (&two, "ada")] {
            let mut places = Places::default();
            places.set_last("a", "news");
            assert_eq!(last(address, account), None);
            places.save_in(path.clone(), address, account);
        }
        Places::forget(&path, &one, Some("ada"));
        assert_eq!(last(&one, "ada"), None);
        assert!(last(&one, "bo").is_some() && last(&two, "ada").is_some());
        Places::forget(&path, &one, Some("bo"));
        let all = std::fs::read_to_string(&path).unwrap();
        assert!(!all.contains("one.example"), "{all}");
        Places::forget(&path, &two, None);
        assert_eq!(last(&two, "ada"), None);

        // What was about to be written is not written after that.
        let mut places = Places::read(Some(path.clone()), &two, "ada");
        for _ in 0..50 {
            places.set_last("a", "news");
            places.set_last("a", "general");
        }
        places.stop_saving();
        Places::forget(&path, &two, None);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(last(&two, "ada"), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
