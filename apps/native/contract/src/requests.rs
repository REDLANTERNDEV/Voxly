//! What the app asks over HTTP, by route: `DesktopRequests` in `packages/shared`.
//!
//! Most of these carry a secret, so none of them implements `Debug`.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    people::{MemberProfile, Permission, PresenceUser, PublicUser, RoleSummary},
    rooms::{CategorySummary, JoinedServer, RoomSummary},
};

/// Read before anything else, and by itself: the rest may have changed.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ContractStatement {
    /// Not stated by an Installation older than the first desktop app that asks.
    pub contract_version: Option<u32>,
    /// Set when some steps ask for Turnstile, which runs in browsers only. A shape this
    /// app does not know counts as unset, so that it never hides the version above.
    #[serde(default, deserialize_with = "if_known")]
    pub turnstile: Option<Turnstile>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Turnstile {
    pub site_key: String,
}

fn if_known<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Turnstile>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| serde_json::from_value(value).ok()))
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct HealthResponse {
    pub status: HealthStatus,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Ok,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CurrentUserResponse {
    pub user: PublicUser,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct JoinedServersResponse {
    /// In the order the rail shows them.
    pub servers: Vec<JoinedServer>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RoomsResponse {
    pub rooms: Vec<RoomSummary>,
    pub categories: Vec<CategorySummary>,
    pub uncategorized_position: i64,
}

/// Everybody in a Server. Who of them is online comes over the socket.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ServerDirectoryResponse {
    pub members: Vec<PresenceUser>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ServerRolesResponse {
    pub roles: Vec<RoleSummary>,
    /// The member's own.
    pub permissions: Vec<Permission>,
    /// The position of their highest Role.
    pub rank: i64,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct MemberProfileResponse {
    pub profile: MemberProfile,
}

/// Without one, the account nickname shows in that Server again.
#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct NicknameChange {
    pub nickname: Option<String>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct NicknameChanged {
    pub user: PresenceUser,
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

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Cancelled {
    pub ok: bool,
}

words! {
    /// How far an app is with an Invite that a browser handed to it.
    pub enum InviteLaunchStatus {
        Waiting = "waiting",
        Opened = "opened",
        Joined = "joined",
    }
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct InviteLaunchState {
    pub status: InviteLaunchStatus,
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
    /// May hold one `:id`, and after it one `:member`.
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
    "GET" "/api/health" => GetHealth(()) -> HealthResponse,
    "GET" "/api/config" => GetConfig(()) -> ContractStatement,
    "GET" "/api/me" => GetMe(()) -> CurrentUserResponse,
    "POST" "/api/session/confirm" => ConfirmSession(()) -> (),
    "POST" "/api/logout" => SignOut(()) -> (),
    "GET" "/api/servers" => GetServers(()) -> JoinedServersResponse,
    "GET" "/api/servers/:id/rooms" => GetServerRooms(()) -> RoomsResponse,
    "GET" "/api/servers/:id/directory" => GetServerDirectory(()) -> ServerDirectoryResponse,
    "GET" "/api/servers/:id/roles" => GetServerRoles(()) -> ServerRolesResponse,
    "GET" "/api/servers/:id/members/:member/profile" => GetMemberProfile(()) -> MemberProfileResponse,
    "PATCH" "/api/servers/:id/members/:member/nickname" => ChangeNickname(NicknameChange) -> NicknameChanged,
    "GET" "/api/rtc/config" => GetRtcConfig(()) -> RtcConfigResponse,
    "POST" "/api/devices/links/claim" => ClaimLink(LinkCode) -> DeviceLinkClaim,
    "POST" "/api/devices/links/collect" => CollectLink(ClaimToken) -> DeviceSignInOutcome,
    "POST" "/api/devices/desktop-authorizations" => RequestAuthorization(LaunchId) -> DesktopAuthorization,
    "POST" "/api/devices/desktop-authorizations/:id/collect" => CollectAuthorization(AuthorizationSecret) -> DeviceSignInOutcome,
    "POST" "/api/devices/desktop-authorizations/:id/cancel" => CancelAuthorization(AuthorizationSecret) -> Cancelled,
    "GET" "/api/invite-launches/:id" => GetInviteLaunch(()) -> InviteLaunchState,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_shape_of_turnstile_does_not_hide_the_version() {
        let read = |text| serde_json::from_str::<ContractStatement>(text).unwrap();
        let changed = read(r#"{ "contractVersion": 9, "turnstile": ["one", "two"] }"#);
        assert_eq!(changed.contract_version, Some(9));
        assert!(changed.turnstile.is_none());
        assert!(
            read(r#"{ "turnstile": { "siteKey": "k", "more": 1 } }"#)
                .turnstile
                .is_some()
        );
        assert!(read(r#"{ "turnstile": null }"#).turnstile.is_none());
    }
}
