//! Whether Windows keeps desktop apps from the microphone. The sound libraries only say
//! that something failed, or give silence.

#[cfg(any(windows, test))]
const ALLOWED: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

/// Always false outside Windows, where opening it says so.
pub fn is_refused() -> bool {
    #[cfg(windows)]
    {
        use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};
        let read = |root: &Key, path: &str| root.open(path).ok()?.get_string("Value").ok();
        // For the computer, for this account, and for its desktop apps.
        let desktop = format!(r"{ALLOWED}\NonPackaged");
        is_any_denied(&[
            read(LOCAL_MACHINE, ALLOWED),
            read(CURRENT_USER, ALLOWED),
            read(CURRENT_USER, &desktop),
        ])
    }
    #[cfg(not(windows))]
    false
}

/// What was never changed is allowed, or not written down at all.
#[cfg(any(windows, test))]
fn is_any_denied(values: &[Option<String>]) -> bool {
    values
        .iter()
        .flatten()
        .any(|value| value.eq_ignore_ascii_case("deny"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_switch_that_is_off_is_enough() {
        let allow = || Some("Allow".to_owned());
        assert!(!is_any_denied(&[None, None, None]));
        assert!(!is_any_denied(&[allow(), allow(), allow()]));
        assert!(is_any_denied(&[allow(), Some("Deny".into()), None]));
        assert!(is_any_denied(&[allow(), allow(), Some("Deny".into())]));
        assert!(ALLOWED.ends_with("microphone"));
    }
}
