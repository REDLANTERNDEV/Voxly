//! The addresses a member remembered. There is nothing secret here: a session is in
//! `keep`, and forgetting an address leaves it alone.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use voxly_platform::files;

use crate::{address::Address, trouble::Trouble};

const LIMIT: usize = 32;
/// Counted as JavaScript does, like every other name in Voxly.
pub const LONGEST_NAME: usize = 80;

#[derive(Clone)]
pub struct Installation {
    pub address: Address,
    pub name: Option<String>,
    /// What a newer version wrote about it.
    more: Map<String, Value>,
}

impl Installation {
    /// Its name, or else its address.
    pub fn title(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.address.short())
    }
}

#[derive(Clone, Default)]
pub struct Installations {
    file: Option<PathBuf>,
    list: Vec<Installation>,
    default: Option<Address>,
    open_at_start: bool,
    more: Map<String, Value>,
}

impl Installations {
    /// Without a file, the list lasts until the program ends. What cannot be read of it
    /// is left out rather than keeping the member from the rest.
    pub fn read(file: Option<PathBuf>) -> Self {
        let saved = file.as_deref().and_then(saved);
        Self::of(file, saved.unwrap_or_default())
    }

    fn of(file: Option<PathBuf>, mut more: Map<String, Value>) -> Self {
        let mut list: Vec<Installation> = Vec::new();
        if let Some(Value::Array(entries)) = more.remove("installations") {
            for entry in entries {
                let Value::Object(mut entry) = entry else {
                    continue;
                };
                let origin = entry.remove("origin");
                let address = origin
                    .as_ref()
                    .and_then(Value::as_str)
                    .and_then(Address::exact);
                let Some(address) = address else { continue };
                if list.len() == LIMIT || list.iter().any(|known| known.address == address) {
                    continue;
                }
                let name = entry.remove("name");
                let name = name.as_ref().and_then(Value::as_str).unwrap_or_default();
                list.push(Installation {
                    address,
                    name: tidy(name).unwrap_or_default(),
                    more: entry,
                });
            }
        }
        let default = more.remove("default");
        let default = default
            .as_ref()
            .and_then(Value::as_str)
            .and_then(Address::exact);
        let default = default.filter(|named| list.iter().any(|known| known.address == *named));
        let open_at_start = more.remove("openAtStart") == Some(true.into());
        Self {
            file,
            list,
            default,
            open_at_start,
            more,
        }
    }

    pub fn list(&self) -> &[Installation] {
        &self.list
    }

    pub fn get(&self, address: &Address) -> Option<&Installation> {
        self.list.iter().find(|known| known.address == *address)
    }

    pub fn is_default(&self, address: &Address) -> bool {
        self.default.as_ref() == Some(address)
    }

    pub fn has_default(&self) -> bool {
        self.default.is_some()
    }

    pub fn open_at_start(&self) -> bool {
        self.open_at_start
    }

    /// Which one to open as the program starts.
    pub fn to_open(&self) -> Option<&Address> {
        self.default.as_ref().filter(|_| self.open_at_start)
    }

    /// Also for one that is remembered already, which may get its name this way.
    pub fn remember(&mut self, address: &Address, name: &str) -> Result<(), Trouble> {
        let name = tidy(name)?;
        self.change(|next| {
            if let Some(known) = next.find(address) {
                known.name = name.or(known.name.take());
            } else if next.list.len() < LIMIT {
                next.list.push(Installation {
                    address: address.clone(),
                    name,
                    more: Map::new(),
                });
            } else {
                return Err(Trouble::TooManyAddresses);
            }
            Ok(())
        })
    }

    pub fn rename(&mut self, address: &Address, name: &str) -> Result<(), Trouble> {
        let name = tidy(name)?;
        self.change(|next| {
            if let Some(known) = next.find(address) {
                known.name = name;
            }
            Ok(())
        })
    }

    pub fn set_default(&mut self, address: Option<&Address>) -> Result<(), Trouble> {
        self.change(|next| {
            next.default = address.filter(|named| next.get(named).is_some()).cloned();
            next.open_at_start &= next.default.is_some();
            Ok(())
        })
    }

    pub fn set_open_at_start(&mut self, open: bool) -> Result<(), Trouble> {
        self.change(|next| {
            next.open_at_start = open && next.default.is_some();
            Ok(())
        })
    }

    /// After a finished sign-in, a remembered Installation is the one to open next time.
    pub fn signed_in(&mut self, address: &Address) -> Result<(), Trouble> {
        if self.get(address).is_none() {
            return Ok(());
        }
        self.change(|next| {
            next.default = Some(address.clone());
            next.open_at_start = true;
            Ok(())
        })
    }

    pub fn forget(&mut self, address: &Address) -> Result<(), Trouble> {
        self.change(|next| {
            next.list.retain(|known| known.address != *address);
            if next.is_default(address) {
                next.default = None;
                next.open_at_start = false;
            }
            Ok(())
        })
    }

    fn find(&mut self, address: &Address) -> Option<&mut Installation> {
        self.list.iter_mut().find(|known| known.address == *address)
    }

    /// The window shows what was written, or what was there before.
    fn change(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<(), Trouble>,
    ) -> Result<(), Trouble> {
        // Another copy of this program may have changed the file.
        let saved = self.file.as_deref().and_then(saved);
        let mut next = match saved {
            Some(saved) => Self::of(self.file.clone(), saved),
            None => self.clone(),
        };
        change(&mut next)?;
        if let Some(file) = &next.file {
            files::replace(file, next.written().to_string().as_bytes()).map_err(|error| {
                log::warn!("the addresses could not be saved: {:?}", error.kind());
                Trouble::NotSaved
            })?;
        }
        *self = next;
        Ok(())
    }

    fn written(&self) -> Value {
        let mut all = self.more.clone();
        let entry = |known: &Installation| {
            let mut entry = known.more.clone();
            entry.insert("origin".into(), known.address.origin().into());
            entry.insert("name".into(), known.name.clone().into());
            Value::Object(entry)
        };
        let list: Vec<_> = self.list.iter().map(entry).collect();
        all.insert("installations".into(), list.into());
        all.insert(
            "default".into(),
            json!(self.default.as_ref().map(Address::origin)),
        );
        all.insert("openAtStart".into(), self.open_at_start.into());
        Value::Object(all)
    }
}

fn saved(file: &Path) -> Option<Map<String, Value>> {
    let text = std::fs::read(file).ok()?;
    serde_json::from_slice(&text).ok()
}

/// `None` for an empty name: the address stands in for it.
pub fn tidy(name: &str) -> Result<Option<String>, Trouble> {
    let name = name.trim();
    if name.encode_utf16().count() > LONGEST_NAME || name.chars().any(char::is_control) {
        return Err(Trouble::BadName);
    }
    Ok(Some(name.to_owned()).filter(|name| !name.is_empty()))
}
