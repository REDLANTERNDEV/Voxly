//! What the app asks over HTTP, by route: `DesktopRequests` in `packages/shared`.
//!
//! Most of these carry a secret, so none of them implements `Debug`.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    people::PublicUser,
    rooms::{CategorySummary, RoomSummary},
};

/// Read before anything else, and by itself: the rest may have changed.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ContractStatement {
    /// Not stated by an Installation older than the first desktop app that asks.
    pub contract_version: Option<u32>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CurrentUserResponse {
    pub user: PublicUser,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RoomsResponse {
    pub rooms: Vec<RoomSummary>,
    pub categories: Vec<CategorySummary>,
    pub uncategorized_position: i64,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RtcConfigResponse {
    pub ice_servers: Vec<RtcIceServer>,
    /// In seconds since 1970. `None` without a relay.
    pub expires_at: Option<i64>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RtcIceServer {
    pub urls: OneOrMore,
    pub username: Option<String>,
    pub credential: Option<String>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum OneOrMore {
    One(String),
    More(Vec<String>),
}

impl From<OneOrMore> for Vec<String> {
    fn from(urls: OneOrMore) -> Self {
        match urls {
            OneOrMore::One(url) => vec![url],
            OneOrMore::More(urls) => urls,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct LinkCode {
    pub code: String,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DeviceLinkClaim {
    pub claim_token: String,
    /// The number both sides show.
    pub confirmation: String,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ClaimToken {
    pub claim_token: String,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LaunchId {
    pub launch_id: String,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DesktopAuthorization {
    pub id: String,
    pub secret: String,
    pub confirmation: String,
    pub expires_in_seconds: f64,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct AuthorizationSecret {
    pub secret: String,
}

/// The session itself arrives as a cookie.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum DeviceSignInOutcome {
    Approved { user: PublicUser },
    Pending,
    Refused,
    Expired,
}

pub trait Route {
    const METHOD: &'static str;
    /// May hold one `:id`.
    const PATH: &'static str;
    /// `()` for a route that is sent nothing.
    type Body: Serialize;
    /// `()` for a route that answers with nothing.
    type Answer: DeserializeOwned;
}

macro_rules! routes {
    ($($method:literal $path:literal => $Route:ident($Body:ty) -> $Answer:ty,)+) => {
        $(
            pub struct $Route;

            impl Route for $Route {
                const METHOD: &'static str = $method;
                const PATH: &'static str = $path;
                type Body = $Body;
                type Answer = $Answer;
            }
        )+

        #[cfg(test)]
        pub(crate) fn each_route(
            mut visit: impl FnMut(&'static str, crate::examples::Shape, crate::examples::Shape),
        ) {
            $(visit(
                concat!($method, " ", $path),
                crate::examples::Shape::written::<$Body>(),
                crate::examples::Shape::read::<$Answer>(),
            );)+
        }
    };
}

routes! {
    "GET" "/api/config" => GetConfig(()) -> ContractStatement,
    "GET" "/api/me" => GetMe(()) -> CurrentUserResponse,
    "POST" "/api/session/confirm" => ConfirmSession(()) -> (),
    "GET" "/api/rooms" => GetRooms(()) -> RoomsResponse,
    "GET" "/api/rtc/config" => GetRtcConfig(()) -> RtcConfigResponse,
    "POST" "/api/devices/links/claim" => ClaimLink(LinkCode) -> DeviceLinkClaim,
    "POST" "/api/devices/links/collect" => CollectLink(ClaimToken) -> DeviceSignInOutcome,
    "POST" "/api/devices/desktop-authorizations" => RequestAuthorization(LaunchId) -> DesktopAuthorization,
    "POST" "/api/devices/desktop-authorizations/:id/collect" => CollectAuthorization(AuthorizationSecret) -> DeviceSignInOutcome,
}
