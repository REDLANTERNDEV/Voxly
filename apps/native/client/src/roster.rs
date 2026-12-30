//! Who is in a Server: everybody, those of them who are online, and the Roles they hold.
//!
//! Only presence says that somebody is online. A directory or a new nickname never does,
//! and somebody whom presence does not name is offline.

use std::{borrow::Cow, cmp::Reverse};

use voxly_contract::{
    events::ServerEvent,
    people::{
        Permission, PresenceChoice, PresenceChoiceState, PresenceStatus, PresenceUser, RoleKind,
        RoleSummary, UserRole,
    },
    rooms::RoomSummary,
};

/// What the mark on an avatar says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Online,
    Idle,
    DoNotDisturb,
    Offline,
    /// Seen only by the member who picked it.
    Invisible,
}

impl Presence {
    fn of(user: &PresenceUser) -> Self {
        match user.status {
            Some(PresenceStatus::Idle) => Self::Idle,
            Some(PresenceStatus::Dnd) => Self::DoNotDisturb,
            _ => Self::Online,
        }
    }

    /// The member's own: what they picked, or what was measured while that is Online.
    pub(crate) fn own(picked: &PresenceChoiceState, idle: bool) -> Self {
        match picked.status {
            PresenceChoice::Idle => Self::Idle,
            PresenceChoice::Dnd => Self::DoNotDisturb,
            PresenceChoice::Invisible => Self::Invisible,
            PresenceChoice::Online | PresenceChoice::Unknown(_) if idle => Self::Idle,
            PresenceChoice::Online | PresenceChoice::Unknown(_) => Self::Online,
        }
    }
}

/// One Server's people, as the server last told of them.
#[derive(Clone, Default, PartialEq)]
pub struct Roster {
    directory: Vec<PresenceUser>,
    /// Whether the directory has arrived, and is not only what was heard meanwhile.
    is_loaded: bool,
    /// Accounts that were deleted, by their IDs. Not even a name is left of them.
    deleted: Vec<String>,
    online: Vec<PresenceUser>,
    /// The highest is first.
    roles: Vec<RoleSummary>,
}

fn is(id: &str) -> impl Fn(&PresenceUser) -> bool {
    move |user| user.user_id == id
}

impl Roster {
    /// Whether everybody is known, and not only who is online.
    pub fn is_loaded(&self) -> bool {
        self.is_loaded
    }

    pub fn is_deleted(&self, id: &str) -> bool {
        self.deleted.iter().any(|gone| gone == id)
    }

    /// Whether everybody else sees that person as Idle.
    pub(crate) fn is_idle(&self, id: &str) -> bool {
        let user = self.online.iter().find(|user| is(id)(user));
        user.is_some_and(|user| Presence::of(user) == Presence::Idle)
    }

    pub fn roles(&self) -> &[RoleSummary] {
        &self.roles
    }

    pub(crate) fn set_directory(&mut self, members: Vec<PresenceUser>) {
        self.directory = members;
        self.is_loaded = true;
    }

    pub(crate) fn set_roles(&mut self, mut roles: Vec<RoleSummary>) {
        roles.sort_by_key(|role| Reverse(role.position));
        self.roles = roles;
    }

    /// Everything the server says of one Server's people without being asked.
    pub(crate) fn hear(&mut self, event: &ServerEvent) {
        match event {
            ServerEvent::PresenceServerSnapshot(now) => self.online.clone_from(&now.users),
            ServerEvent::PresenceServerOnline(now) => put(&mut self.online, &now.user),
            ServerEvent::PresenceServerOffline(gone) => {
                self.online.retain(|user| user.user_id != gone.user_id);
            }
            ServerEvent::PresenceServerStatus(now) => {
                if let Some(user) = self.online.iter_mut().find(|user| is(&now.user_id)(user)) {
                    user.status = Some(now.status.clone());
                }
            }
            ServerEvent::ServerMemberUpdated(now) => {
                put(&mut self.directory, &now.user);
                let known = self
                    .online
                    .iter_mut()
                    .find(|user| is(&now.user.user_id)(user));
                if let Some(known) = known {
                    // It comes without their presence, which is no news of it.
                    let status = known.status.take();
                    known.clone_from(&now.user);
                    known.status = known.status.take().or(status);
                }
            }
            ServerEvent::ServerMemberDeleted(gone) => {
                for users in [&mut self.directory, &mut self.online] {
                    users.retain(|user| user.user_id != gone.user_id);
                }
                self.deleted.push(gone.user_id.clone());
            }
            _ => {}
        }
    }

    /// Everybody once. What presence says of somebody is newer than the directory.
    fn everybody(&self) -> impl Iterator<Item = (&PresenceUser, bool)> {
        let online = self.online.iter().map(|user| (user, true));
        let absent = |user: &&PresenceUser| !self.online.iter().any(is(&user.user_id));
        let offline = self.directory.iter().filter(absent);
        online.chain(offline.map(|user| (user, false)))
    }

    fn holds(&self, user: &PresenceUser, role: &RoleSummary) -> bool {
        let held = user.role_ids.as_deref().unwrap_or_default();
        role.kind == Some(RoleKind::Everyone) || held.contains(&role.id)
    }

    /// The Roles somebody holds, highest first. `@everyone` says nothing about them.
    pub fn held(&self, user: &PresenceUser) -> Vec<&RoleSummary> {
        let roles = self.roles.iter();
        let roles = roles.filter(|role| role.kind != Some(RoleKind::Everyone));
        roles.filter(|role| self.holds(user, role)).collect()
    }

    /// Of the highest Role that has one.
    fn colour(&self, user: &PresenceUser) -> Option<&str> {
        let mut held = self.held(user).into_iter();
        held.find_map(|role| role.color.as_deref())
    }

    /// Whether somebody may enter a channel, as far as this member is told. The server
    /// decides; this only says whom to list.
    fn may_enter(&self, user: &PresenceUser, room: &RoomSummary) -> bool {
        let access = room.access_user_ids.iter().flatten();
        if user.role == UserRole::Owner || access.into_iter().any(|id| *id == user.user_id) {
            return true;
        }
        if user.is_bot == Some(true) {
            return false;
        }
        let through = room.access_role_ids.as_deref().unwrap_or_default();
        self.roles.iter().any(|role| {
            let administers = role.permissions.contains(&Permission::Administrator);
            self.holds(user, role) && (administers || through.contains(&role.id))
        })
    }
}

fn put(users: &mut Vec<PresenceUser>, new: &PresenceUser) {
    match users.iter_mut().find(|user| is(&new.user_id)(user)) {
        Some(user) => user.clone_from(new),
        None => users.push(new.clone()),
    }
}

/// Somebody as a Server knows them, to be shown.
pub struct Person<'a> {
    pub user: Cow<'a, PresenceUser>,
    pub presence: Presence,
    /// Of their name, from their Roles.
    pub colour: Option<&'a str>,
}

impl Person<'_> {
    pub fn is_bot(&self) -> bool {
        self.user.is_bot == Some(true)
    }

    pub fn is_owner(&self) -> bool {
        self.user.role == UserRole::Owner
    }
}

pub enum Heading<'a> {
    /// A Role that is shown separately.
    Role(&'a RoleSummary),
    Online,
    Offline,
}

/// People under one heading. There is none without anybody.
pub struct Section<'a> {
    pub heading: Heading<'a>,
    /// A Bot is listed and never counted.
    pub count: usize,
    pub people: Vec<Person<'a>>,
}

/// The list beside a channel.
pub struct Members<'a> {
    /// Only those who may enter the private channel that is open.
    pub scoped: bool,
    /// People online, whatever is searched for.
    pub online: usize,
    pub sections: Vec<Section<'a>>,
}

/// The member who looks at a Server, as they are there.
pub(crate) struct Own<'a> {
    pub user: Cow<'a, PresenceUser>,
    pub presence: Presence,
}

impl Roster {
    pub(crate) fn person<'a>(&'a self, id: &str, own: Own<'a>) -> Option<Person<'a>> {
        if own.user.user_id == id {
            return Some(self.own(own));
        }
        let (user, online) = self.everybody().find(|(user, _)| user.user_id == id)?;
        Some(self.shown(user, online))
    }

    /// Their entry in the directory, or else in presence.
    pub(crate) fn entry(&self, id: &str) -> Option<&PresenceUser> {
        let mut entries = self.directory.iter().chain(&self.online);
        entries.find(|user| user.user_id == id)
    }

    fn shown<'a>(&'a self, user: &'a PresenceUser, online: bool) -> Person<'a> {
        Person {
            user: Cow::Borrowed(user),
            presence: if online {
                Presence::of(user)
            } else {
                Presence::Offline
            },
            colour: self.colour(user),
        }
    }

    fn own<'a>(&'a self, own: Own<'a>) -> Person<'a> {
        Person {
            colour: self.colour(&own.user),
            user: own.user,
            presence: own.presence,
        }
    }

    /// `room` narrows it to those who may enter, if that is a private channel the member
    /// may enter themselves. Of another they are not told who may.
    pub(crate) fn members<'a>(
        &'a self,
        own: Own<'a>,
        room: Option<&RoomSummary>,
        search: &str,
    ) -> Members<'a> {
        let room = room.filter(|room| room.is_private && room.can_enter);
        let id = own.user.user_id.clone();
        let others = self.everybody().filter(|(user, _)| user.user_id != id);
        let mut others: Vec<_> = others.collect();
        others.retain(|(user, _)| room.is_none_or(|room| self.may_enter(user, room)));
        let others = others.into_iter();
        let mut people: Vec<_> = others
            .map(|(user, online)| self.shown(user, online))
            .collect();
        people.push(self.own(own));
        // Invisible is where everybody else sees them.
        let is_here =
            |person: &&Person| !matches!(person.presence, Presence::Offline | Presence::Invisible);
        let here = people.iter().filter(is_here);
        let here = here.filter(|person| !person.is_bot()).count();
        let search = fold(search.trim());
        people.retain(|person| fold(&person.user.nickname).contains(&search));
        people.sort_by_cached_key(|person| {
            let name = &person.user.nickname;
            (fold(name), name.to_lowercase(), person.user.user_id.clone())
        });

        let (mut online, offline): (Vec<_>, Vec<_>) =
            people.into_iter().partition(|person| is_here(&person));
        let mut sections = Vec::new();
        let apart = self.roles.iter();
        let apart = apart.filter(|role| role.separate && role.kind != Some(RoleKind::Everyone));
        for role in apart {
            let (held, rest) = online
                .into_iter()
                .partition(|person: &Person| self.holds(&person.user, role));
            online = rest;
            sections.push((Heading::Role(role), held));
        }
        sections.push((Heading::Online, online));
        sections.push((Heading::Offline, offline));
        let sections = sections
            .into_iter()
            .filter(|(_, people)| !people.is_empty())
            .map(|(heading, people)| Section {
                heading,
                count: people.iter().filter(|person| !person.is_bot()).count(),
                people,
            });
        Members {
            scoped: room.is_some(),
            online: here,
            sections: sections.collect(),
        }
    }
}

/// A name as it is sorted and searched for: without the marks on its letters, so that
/// Çağla is among the Cs and is found as “cagla”.
fn fold(name: &str) -> String {
    let letters = name.chars().flat_map(char::to_lowercase);
    let letters = letters.filter(|letter| !('\u{300}'..='\u{36f}').contains(letter));
    let plain = letters.map(|letter| match letter {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ğ' => 'g',
        'ì'..='ï' | 'ı' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ş' => 's',
        'ù'..='ü' => 'u',
        letter => letter,
    });
    plain.collect()
}
