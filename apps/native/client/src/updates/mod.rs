//! New versions of the program: finding them, fetching them, and telling a genuine one from
//! any other file.
//!
//! Where they come from and which key signs them is built into the program. No Installation,
//! link or file can change it. The service is not trusted: what it offers counts only with a
//! signature that names this program and that version.

use std::{
    fmt, fs, io,
    io::Read,
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use reqwest::Url;

#[cfg(any(test, feature = "pretend"))]
pub mod pretend;
#[cfg(test)]
mod tests;
mod updater;

pub use updater::{Asked, Phase, State, Updater};

/// No installer is larger.
pub const MOST: u64 = 256 * 1024 * 1024;

/// Nothing else is released: no word or letter follows the three numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// Of this program. All of its crates have the same.
    pub fn own() -> Self {
        let version = env!("CARGO_PKG_VERSION").parse();
        version.expect("a release has three numbers and nothing else")
    }
}

impl std::str::FromStr for Version {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let mut parts = text.split('.').map(|part| {
            let number: u32 = part.parse().map_err(|_| ())?;
            // One version has one spelling.
            (number.to_string() == part).then_some(number).ok_or(())
        });
        let mut next = || parts.next().ok_or(())?;
        let version = Self([next()?, next()?, next()?]);
        parts.next().is_none().then_some(version).ok_or(())
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self([major, minor, patch]) = self;
        write!(formatter, "{major}.{minor}.{patch}")
    }
}

/// What a release calls its installer. The signature holds this name too, so that a file of
/// another program does not count, whoever signed it.
pub fn file_name(version: Version) -> String {
    format!("voxly-preview-{version}-x64-setup.exe")
}

/// Why there is no update, for the window to say in its own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nothing answered, or not to the end.
    Unreachable,
    /// Not signed, not with this key, or as something else.
    NotGenuine,
    /// Older, for another system, too large, or from an address that is not secure.
    NotForThis,
    /// This computer did not let it in.
    NotInstalled,
}

/// An installer in a folder of the member, with its signature beside it. Any program of the
/// member can write there, so it is checked again by whoever starts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub version: Version,
    pub file: PathBuf,
}

impl Waiting {
    fn signature(&self) -> PathBuf {
        let mut name = self.file.clone().into_os_string();
        name.push(".sig");
        name.into()
    }
}

/// Where updates come from, and whose they have to be.
pub struct UpdateChannel {
    endpoint: Url,
    key: PublicKey,
}

impl UpdateChannel {
    /// Whoever builds the program decides where its updates come from. Without that it never
    /// asks for any.
    pub fn built_in() -> Option<Self> {
        let channel = Self::read(
            option_env!("VOXLY_PREVIEW_UPDATE_ENDPOINT"),
            option_env!("VOXLY_PREVIEW_UPDATE_KEY"),
        );
        channel.unwrap_or_else(|error| {
            log::error!("this program was built with a broken channel: {error}");
            None
        })
    }

    /// None when the program was built without one: it then never asks for updates. Half of
    /// one is a mistake of whoever built it.
    pub fn read(endpoint: Option<&str>, key: Option<&str>) -> Result<Option<Self>, &'static str> {
        let given = |text: Option<&str>| {
            let text = text.map(str::trim).filter(|text| !text.is_empty());
            text.map(str::to_owned)
        };
        let (endpoint, key) = match (given(endpoint), given(key)) {
            (None, None) => return Ok(None),
            (Some(endpoint), Some(key)) => (endpoint, key),
            (Some(_), None) => return Err("updates have an address and no key"),
            (None, Some(_)) => return Err("updates have a key and no address"),
        };
        let endpoint = endpoint.parse::<Url>().ok();
        let endpoint = endpoint.filter(|endpoint| is_plain(endpoint, "https"));
        Ok(Some(Self {
            endpoint: endpoint.ok_or("the address of updates is not a plain https address")?,
            key: read_key(&key).ok_or("the key of updates is not one")?,
        }))
    }

    /// For a computer of its own, which no test leaves.
    #[cfg(any(test, feature = "pretend"))]
    pub fn pretend(endpoint: Url, key: &str) -> Self {
        let key = read_key(key).unwrap();
        Self { endpoint, key }
    }

    /// Whether these bytes are the installer of exactly this version of this program.
    pub fn check(&self, bytes: &[u8], signature: &str, version: Version) -> Result<(), Trouble> {
        let signature = unwrap(signature).and_then(|text| Signature::decode(&text).ok());
        let signature = signature.ok_or(Trouble::NotGenuine)?;
        let verified = self.key.verify(bytes, &signature, false);
        // What the signer said counts only now: the signature covers it too.
        let said = signature.trusted_comment();
        let names = |name: &str, value: &str| {
            let mut said = said.split('\t').filter_map(|part| part.strip_prefix(name));
            said.next() == Some(value) && said.next().is_none()
        };
        let is_this =
            names("file:", &file_name(version)) && names("version:", &version.to_string());
        if verified.is_ok() && is_this {
            Ok(())
        } else {
            Err(Trouble::NotGenuine)
        }
    }

    /// For the part with an administrator's rights: a copy to start, in a folder where only
    /// administrators can write. It believes nothing of what it is told, and the bytes it
    /// checks are the bytes it writes, so nothing can be swapped in between.
    pub fn unpack(
        &self,
        current: Version,
        waiting: &Waiting,
        folder: &Path,
    ) -> Result<PathBuf, Trouble> {
        let refused = |_: io::Error| Trouble::NotInstalled;
        // An installer loads what lies beside it.
        match fs::remove_dir_all(folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(refused(error)),
            _ => {}
        }
        if waiting.version <= current {
            return Err(Trouble::NotForThis);
        }
        let bytes = self.read_whole(waiting)?;
        fs::create_dir_all(folder).map_err(refused)?;
        let copy = folder.join(file_name(waiting.version));
        fs::write(&copy, bytes).map_err(refused)?;
        Ok(copy)
    }

    /// What waits, if it is still what was fetched.
    fn read_whole(&self, waiting: &Waiting) -> Result<Vec<u8>, Trouble> {
        let read = |file: &Path, most: u64| {
            let mut bytes = Vec::new();
            fs::File::open(file)?.take(most).read_to_end(&mut bytes)?;
            io::Result::Ok(bytes)
        };
        let gone = |_| Trouble::NotGenuine;
        let bytes = read(&waiting.file, MOST).map_err(gone)?;
        let signature = read(&waiting.signature(), 4096).map_err(gone)?;
        let signature = String::from_utf8_lossy(&signature);
        self.check(&bytes, &signature, waiting.version)?;
        Ok(bytes)
    }
}

/// Whoever is asked learns nothing from the address, and nobody in between can answer.
fn is_plain(address: &Url, scheme: &str) -> bool {
    address.scheme() == scheme
        && address.host().is_some()
        && address.username().is_empty()
        && address.password().is_none()
        && address.fragment().is_none()
}

/// Keys and signatures are text files, each written as one line.
fn unwrap(line: &str) -> Option<String> {
    let bytes = STANDARD.decode(line.trim()).ok()?;
    String::from_utf8(bytes).ok()
}

fn read_key(line: &str) -> Option<PublicKey> {
    PublicKey::decode(&unwrap(line)?).ok()
}
