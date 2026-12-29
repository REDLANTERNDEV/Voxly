//! The member's session on this computer, one encrypted file for each Installation.
//!
//! In a folder that stays on this computer. In one that Windows carries to the member's
//! other computers, two of them would share a session, and each would retire the token
//! the other holds.

use std::{collections::BTreeMap, io, path::PathBuf, sync::Arc};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use voxly_platform::{
    files, local_folder,
    locker::{Locker, locker},
};

use crate::address::Address;

/// No session is near this.
const LARGEST: usize = 64 * 1024;

/// Holds session tokens, so it never implements `Debug`.
pub(crate) type Cookies = BTreeMap<String, String>;

/// What is in the file once it is open.
#[derive(Serialize, Deserialize)]
struct Kept {
    origin: String,
    cookies: Cookies,
}

pub(crate) enum Found {
    Nothing,
    Session(Cookies),
    /// Something else holds the file just now, as a virus scanner may.
    Busy,
    /// Something is there that this Windows user cannot open, or that is damaged.
    Unreadable,
}

/// Which sign-in to an Installation this is. Only the newest may write or remove its file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turn(u64);

#[derive(Debug)]
pub(crate) enum NotKept {
    /// A newer sign-in has the file now.
    Superseded,
    /// This system cannot encrypt it, so it is not written at all.
    Nowhere,
    Failed(&'static str),
}

pub struct Keep {
    place: Option<(PathBuf, Box<dyn Locker>)>,
    /// Held while a file is written or removed as well.
    turns: Mutex<BTreeMap<String, u64>>,
}

impl Keep {
    /// Sessions last until the program ends unless there are both a folder and a locker.
    pub fn new(folder: Option<PathBuf>, locker: Option<Box<dyn Locker>>) -> Arc<Self> {
        Arc::new(Self {
            place: folder.zip(locker),
            turns: Mutex::default(),
        })
    }

    pub fn nowhere() -> Arc<Self> {
        Self::new(None, None)
    }

    /// For this Windows user on this computer.
    pub fn here() -> Arc<Self> {
        Self::new(
            local_folder().map(|folder| folder.join("sessions")),
            locker(),
        )
    }

    pub(crate) fn begin(&self, address: &Address) -> Turn {
        let mut turns = self.turns.lock();
        let turn = turns.entry(address.origin()).or_default();
        *turn += 1;
        Turn(*turn)
    }

    pub(crate) fn is_newest(&self, address: &Address, turn: Turn) -> bool {
        self.turns.lock().get(&address.origin()) == Some(&turn.0)
    }

    pub(crate) fn read(&self, address: &Address) -> Found {
        let Some((folder, locker)) = &self.place else {
            return Found::Nothing;
        };
        let origin = address.origin();
        let locked = match std::fs::read(folder.join(file_name(&origin))) {
            Ok(locked) if locked.len() <= LARGEST => locked,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Found::Nothing,
            Ok(_) => return Found::Unreadable,
            Err(_) => return Found::Busy,
        };
        let kept = locker
            .open(&locked, &origin)
            .ok()
            .and_then(|text| serde_json::from_slice::<Kept>(&text).ok());
        match kept {
            Some(kept) if kept.origin == origin && !kept.cookies.is_empty() => {
                Found::Session(kept.cookies)
            }
            _ => Found::Unreadable,
        }
    }

    /// Once this returns, the session survives a crash.
    pub(crate) fn write(
        &self,
        address: &Address,
        turn: Turn,
        cookies: &Cookies,
    ) -> Result<(), NotKept> {
        let turns = self.turns.lock();
        let origin = address.origin();
        if turns.get(&origin) != Some(&turn.0) {
            return Err(NotKept::Superseded);
        }
        let Some((folder, locker)) = &self.place else {
            return Err(NotKept::Nowhere);
        };
        let kept = Kept {
            origin: origin.clone(),
            cookies: cookies.clone(),
        };
        let text = serde_json::to_vec(&kept).map_err(|_| NotKept::Failed("not written down"))?;
        let locked = locker
            .lock(&text, &origin)
            .map_err(|_| NotKept::Failed("not encrypted"))?;
        files::replace(&folder.join(file_name(&origin)), &locked)
            .map_err(|_| NotKept::Failed("not saved"))
    }

    /// `kept` is what the ended session wrote there. Another copy of this program may have
    /// put a newer one in its place.
    pub(crate) fn forget(&self, address: &Address, turn: Turn, kept: &Cookies) {
        let turns = self.turns.lock();
        let origin = address.origin();
        if turns.get(&origin) != Some(&turn.0) {
            return;
        }
        match self.read(address) {
            Found::Session(now) if now != *kept => return,
            _ => {}
        }
        if let Some((folder, _)) = &self.place
            && let Err(error) = std::fs::remove_file(folder.join(file_name(&origin)))
            && error.kind() != io::ErrorKind::NotFound
        {
            log::warn!("an ended session could not be removed: {:?}", error.kind());
        }
    }
}

/// An origin has characters that a file name cannot have.
fn file_name(origin: &str) -> String {
    let hash = Sha256::digest(origin.as_bytes());
    let name: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    name + ".session"
}
