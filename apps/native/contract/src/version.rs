//! Whether this app and an Installation can work together (ADR-0049).

use std::ops::RangeInclusive;

/// The contract versions this app speaks. The newest is `contractVersion` in
/// `packages/shared`; keep an older one for as long as this app still works with it.
pub const SPOKEN: RangeInclusive<u32> = 1..=1;
/// What an Installation speaks that is too old to state a version.
const UNSTATED: u32 = 1;

/// The side that needs the update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outdated {
    App,
    Server,
}

impl Outdated {
    /// `None` when a server that states `stated` works with an app that speaks `spoken`.
    pub fn between(spoken: &RangeInclusive<u32>, stated: Option<u32>) -> Option<Self> {
        let stated = stated.unwrap_or(UNSTATED);
        if stated > *spoken.end() {
            Some(Self::App)
        } else if stated < *spoken.start() {
            Some(Self::Server)
        } else {
            None
        }
    }
}

/// For the log. The window has words of its own for it.
impl std::fmt::Display for Outdated {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::App => "this app is too old for the server",
            Self::Server => "the server is too old for this app",
        })
    }
}

impl std::error::Error for Outdated {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_older_side_needs_the_update() {
        assert_eq!(Outdated::between(&(2..=3), Some(4)), Some(Outdated::App));
        assert_eq!(Outdated::between(&(2..=3), Some(3)), None);
        assert_eq!(Outdated::between(&(2..=3), Some(2)), None);
        assert_eq!(Outdated::between(&(2..=3), Some(1)), Some(Outdated::Server));
    }

    #[test]
    fn a_server_that_states_nothing_speaks_the_first_contract() {
        assert_eq!(Outdated::between(&SPOKEN, None), None);
        assert_eq!(Outdated::between(&(2..=2), None), Some(Outdated::Server));
    }
}
