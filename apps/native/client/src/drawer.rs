//! A file on this computer with a part for each Installation and Account. Another copy of
//! the program, or a newer one, may write to it too, so only what changed is written.

use std::{
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use parking_lot::Mutex;
use serde_json::{Map, Value, json};
use voxly_platform::files;

use crate::address::Address;

/// One at a time in this program, whichever Account it is for.
static TURN: Mutex<()> = Mutex::new(());

/// Marks what took the place of something damaged: whoever has no part in it may have had one.
const LOST: &str = "lost";

/// Why nobody can say what was saved. A file that was never there is not among it.
pub(crate) enum Unread {
    /// Perhaps only for a moment, as when another program holds the file. It is not written over.
    Held,
    /// It is not what this program writes. The next change replaces it.
    Damaged,
}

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

    /// Nothing for whoever has nothing yet.
    pub fn read(&self) -> Result<Map<String, Value>, Unread> {
        let mut at = &mut read(&self.path).map_err(|_| Unread::Held)?;
        let mut is_lost = false;
        for name in self.way() {
            let here = at.as_object_mut().ok_or(Unread::Damaged)?;
            is_lost |= here.contains_key(LOST);
            match here.get_mut(name) {
                Some(next) => at = next,
                None if is_lost => return Err(Unread::Damaged),
                None => return Ok(Map::new()),
            }
        }
        at.as_object_mut()
            .map(std::mem::take)
            .ok_or(Unread::Damaged)
    }

    /// `change` answers with what to do once it is written, or nothing when there is nothing to
    /// write. It is not asked while the file is held.
    pub fn change<Done: FnOnce()>(
        &self,
        change: impl FnOnce(&mut Map<String, Value>) -> Option<Done>,
    ) {
        let _turn = TURN.lock();
        if let Ok(mut all) = read(&self.path)
            && let Some(done) = change(self.mine(&mut all))
            && replace(&self.path, &all)
        {
            done();
        }
    }

    fn mine<'a>(&self, all: &'a mut Value) -> &'a mut Map<String, Value> {
        let mut at = all;
        for name in self.way() {
            if !at.is_object() {
                *at = json!({ LOST: true });
            }
            at = object(at).entry(name).or_insert_with(|| json!({}));
        }
        object(at)
    }

    fn way(&self) -> [&str; 3] {
        [self.name, &self.origin, &self.account]
    }
}

/// Removes what is saved for an address, or for one Account there.
pub(crate) fn forget(path: &Path, name: &str, address: &Address, account: Option<&str>) {
    let _turn = TURN.lock();
    let Ok(mut all) = read(path) else {
        return;
    };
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

/// What is no JSON is `null`, and so no object either.
fn read(path: &Path) -> io::Result<Value> {
    match std::fs::read(path) {
        Ok(text) => Ok(serde_json::from_slice(&text).unwrap_or_default()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(json!({})),
        Err(error) => {
            log::warn!("a file could not be read: {:?}", error.kind());
            Err(error)
        }
    }
}

fn replace(path: &Path, all: &Value) -> bool {
    let replaced = files::replace(path, all.to_string().as_bytes());
    if let Err(error) = &replaced {
        log::warn!("a file could not be saved: {:?}", error.kind());
    }
    replaced.is_ok()
}

pub(crate) fn object(value: &mut Value) -> &mut Map<String, Value> {
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    value.as_object_mut().expect("it was just made one")
}
