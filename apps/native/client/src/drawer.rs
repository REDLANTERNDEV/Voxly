//! A file on this computer with a part for each Installation and Account. Another copy of
//! the program, or a newer one, may write to it too, so only what changed is written.

use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use serde_json::{Map, Value};
use voxly_platform::files;

use crate::address::Address;

/// One at a time in this program, whichever Account it is for.
static TURN: Mutex<()> = Mutex::new(());

pub(crate) struct Drawer {
    path: PathBuf,
    /// What the file is about.
    name: &'static str,
    origin: String,
    account: String,
}

impl Drawer {
    pub fn new(path: PathBuf, name: &'static str, address: &Address, account: &str) -> Self {
        Self {
            path,
            name,
            origin: address.origin(),
            account: account.into(),
        }
    }

    /// What cannot be read is as if it was never there.
    pub fn read(&self) -> Map<String, Value> {
        std::mem::take(self.mine(&mut read(&self.path)))
    }

    /// `change` says whether there is anything to write.
    pub fn change(&self, change: impl FnOnce(&mut Map<String, Value>) -> bool) {
        let _turn = TURN.lock();
        let mut all = read(&self.path);
        if change(self.mine(&mut all)) {
            replace(&self.path, &all);
        }
    }

    fn mine<'a>(&self, all: &'a mut Value) -> &'a mut Map<String, Value> {
        let mut at = object(all);
        for name in [self.name, &self.origin, &self.account] {
            at = object(at.entry(name).or_insert(Value::Null));
        }
        at
    }
}

/// Removes what is saved for an address, or for one Account there.
pub(crate) fn forget(path: &Path, name: &str, address: &Address, account: Option<&str>) {
    let _turn = TURN.lock();
    let mut all = read(path);
    let Some(addresses) = all.get_mut(name).and_then(Value::as_object_mut) else {
        return;
    };
    let origin = address.origin();
    let Some(accounts) = addresses.get_mut(&origin) else {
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
        addresses.remove(&origin);
    }
    replace(path, &all);
}

fn read(path: &Path) -> Value {
    let text = std::fs::read(path).ok();
    text.and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

fn replace(path: &Path, all: &Value) {
    if let Err(error) = files::replace(path, all.to_string().as_bytes()) {
        log::warn!("a file could not be saved: {:?}", error.kind());
    }
}

pub(crate) fn object(value: &mut Value) -> &mut Map<String, Value> {
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    value.as_object_mut().expect("it was just made one")
}
