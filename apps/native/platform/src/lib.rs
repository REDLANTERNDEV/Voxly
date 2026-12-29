//! What Voxly asks of the operating system. Windows code stays behind this crate, so
//! macOS and Linux can follow.

pub mod capture;
pub mod identity;
pub mod links;

/// The language the member chose for their computer, such as `tr-TR`.
pub fn language() -> Option<String> {
    sys_locale::get_locale()
}
