//! What can go wrong on the way in, so that the window can say it in its own words.

use voxly_contract::version::Outdated;
use voxly_platform::links;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    BadAddress,
    NeedsHttps,
    BadName,
    /// The list of addresses is full.
    TooManyAddresses,
    /// The list of addresses could not be written.
    NotSaved,
    /// Nothing answered, or what answered is not Voxly.
    Unreachable,
    Outdated(Outdated),
    CodeInvalid,
    /// This server asks for Turnstile, which only a browser can answer.
    NeedsBrowser,
    OpenLinkInvalid,
    /// A link that belongs to another address than the one in use.
    OpenLinkElsewhere,
    /// The sign-in the browser started has ended or was already used.
    OpenLinkUsed,
    /// It carries an Invite and starts no sign-in.
    OpenLinkInvite,
    BrowserUnsupported,
    BrowserTaken,
    BrowserLate,
    Refused,
    Expired,
    TooOften,
    Other,
}

impl Trouble {
    pub fn of(error: &anyhow::Error) -> Self {
        if let Some(trouble) = error.downcast_ref::<Self>() {
            return *trouble;
        }
        if let Some(outdated) = error.downcast_ref::<Outdated>() {
            return Self::Outdated(*outdated);
        }
        if let Some(failure) = error.downcast_ref::<links::Failure>() {
            return match failure {
                links::Failure::Unsupported => Self::BrowserUnsupported,
                links::Failure::Taken => Self::BrowserTaken,
                links::Failure::Late => Self::BrowserLate,
                links::Failure::System(_) => Self::Other,
            };
        }
        match error.downcast_ref::<Answered>() {
            Some(answered) if answered.status == 429 => Self::TooOften,
            Some(answered) if answered.status >= 500 => Self::Unreachable,
            Some(_) => Self::Other,
            None if error.is::<reqwest::Error>() => Self::Unreachable,
            None => Self::Other,
        }
    }

    /// Whether the same question may get an answer a little later.
    pub fn may_pass(self) -> bool {
        matches!(self, Self::Unreachable | Self::TooOften)
    }
}

/// For the log and the headless client.
impl std::fmt::Display for Trouble {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::BadAddress => "That address is not valid",
            Self::NeedsHttps => "A Voxly address must use https",
            Self::BadName => "That name cannot be used",
            Self::TooManyAddresses => "There are too many saved addresses",
            Self::NotSaved => "The addresses could not be saved",
            Self::Unreachable => "No Voxly server answered there",
            Self::Outdated(which) => return which.fmt(formatter),
            Self::CodeInvalid => "That Link code is not valid",
            Self::NeedsBrowser => {
                "This server does not take Link codes here. Sign in with your browser instead."
            }
            Self::OpenLinkInvalid => "That link is not valid",
            Self::OpenLinkElsewhere => "That link is for another Voxly address",
            Self::OpenLinkUsed => "That link has expired or was already used",
            Self::OpenLinkInvite => "That link carries an Invite",
            Self::BrowserUnsupported => return links::Failure::Unsupported.fmt(formatter),
            Self::BrowserTaken => return links::Failure::Taken.fmt(formatter),
            Self::BrowserLate => return links::Failure::Late.fmt(formatter),
            Self::Refused => "The other side refused this sign-in",
            Self::Expired => "That sign-in has expired",
            Self::TooOften => "The server asks to wait before trying again",
            Self::Other => "That did not work",
        })
    }
}

impl std::error::Error for Trouble {}

/// The server's no: the route without what was filled in, and never the body, which can
/// hold a token.
#[derive(Debug)]
pub struct Answered {
    pub path: &'static str,
    pub status: u16,
    pub code: String,
}

impl std::fmt::Display for Answered {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} answered {} {}",
            self.path, self.status, self.code
        )
    }
}

impl std::error::Error for Answered {}
