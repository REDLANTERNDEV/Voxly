//! Who is in the Server that is open, beside its text channels.

use gpui::{
    AnyElement, App, Context, Div, ElementId, FontWeight, MouseButton, Pixels, Point, Role,
    SharedString, Stateful, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use voxly_client::roster::{Heading, Person, Presence};
use voxly_contract::people::RoleSummary;

use super::{Voxly, rail::named};
use crate::{
    look::Look,
    parts::{
        Control, Focus, layers, marks,
        menu::{Item, Menu, Row},
        people::{self, AWAY, Avatar, Label, Whose, presence_word},
        place::Place,
        scrollbar::Scrollbar,
    },
    settings::{fonts, language, look, say},
    web::{icons, look::MEMBERBAR, words},
    words::{Word, fill},
};

/// A Role that every Server starts with has no name until somebody gives it one.
fn role_name(role: &RoleSummary, cx: &gpui::App) -> SharedString {
    use voxly_contract::people::RoleKind;
    let word = match (&role.name, &role.kind) {
        (Some(name), _) => return name.clone().into(),
        (None, Some(RoleKind::Admin)) => words::ROLE_ADMIN,
        (None, Some(RoleKind::Everyone)) => words::ROLE_EVERYONE,
        (None, _) => words::ROLE_RECRUITER,
    };
    say(word, cx).into()
}

/// How somebody is called to a screen reader: with all that their row shows.
fn spoken(person: &Person, cx: &gpui::App) -> SharedString {
    let mut said = vec![person.user.nickname.as_str()];
    let mut add = |so: bool, word: Word| said.extend(so.then(|| say(word, cx)));
    add(true, presence_word(person.presence));
    add(person.is_owner(), words::MEMBER_SERVER_OWNER);
    add(person.is_bot(), words::COMMON_BOT);
    said.join(", ").into()
}

impl Voxly {
    /// The Roles somebody holds in the Server that is open.
    pub(super) fn role_labels(&self, person: &Person, cx: &gpui::App) -> Vec<Label> {
        let held = self.workspace.roster().map(|it| it.held(&person.user));
        let labels = held.into_iter().flatten().map(|role| Label {
            name: role_name(role, cx),
            colour: role.color.clone().map(Into::into),
        });
        labels.collect()
    }

    /// A name or an avatar, whose press opens what there is to know of that person beside
    /// it. The other mouse button and the menu key open what can be done about them. Of a
    /// deleted Account nothing is left, so theirs opens nothing.
    pub(super) fn opens_profile(
        &self,
        look: &'static Look,
        place_of: &str,
        whose: Whose,
        spoken: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Whose::Account { id, name } = whose else {
            return div()
                .id(named(place_of, "deleted"))
                .role(Role::Label)
                .aria_label(spoken);
        };
        let key = named(place_of, id);
        let place = window.use_keyed_state(format!("place-{place_of}-{id}"), cx, |_, _| {
            Place::default()
        });
        let place = place.read(cx).clone();
        let mark = place.mark();
        let (id, name) = (id.to_owned(), SharedString::from(name.to_owned()));
        let menu = {
            let (voxly, key, id) = (cx.weak_entity(), key.clone(), id.clone());
            let (name, beside) = (name.clone(), place.clone());
            move |at: Option<Point<Pixels>>, window: &mut Window, cx: &mut App| {
                let place = at.map_or(beside.clone(), Place::at);
                let title = name.clone();
                let title = move |cx: &App| {
                    fill(say(words::MEMBER_ACTIONS_FOR, cx), "nickname", &title).into()
                };
                let (voxly, id, name) = (voxly.clone(), id.clone(), name.clone());
                let (key, beside) = (key.clone(), beside.clone());
                let menu = ElementId::from((key.clone(), "menu"));
                let rows = move |cx: &App| {
                    let volume = Voxly::volume_of(&voxly, &id, &name, cx);
                    let open = {
                        let (voxly, key, id) = (voxly.clone(), key.clone(), id.clone());
                        let (name, beside) = (name.clone(), beside.clone());
                        move |window: &mut Window, cx: &mut App| {
                            let _ = voxly.update(cx, |this, cx| {
                                let (key, name) = (key.clone(), name.clone());
                                this.open_profile(key, &id, name, &beside, window, cx);
                            });
                        }
                    };
                    let profile = Row::act("profile", say(words::PROFILE_CARD_OPEN, cx), open);
                    let mut rows = vec![profile.icon(icons::PROFILE).into(), Item::Separator];
                    rows.extend(volume.map(Item::from));
                    rows
                };
                Menu::open(menu, title, place, rows, window, cx);
            }
        };
        let by_key = menu.clone();
        Control {
            look,
            id: key.clone(),
            role: Role::Button,
            name: spoken,
            radius: 6.,
            border: 0.,
            disabled: false,
            focus: Focus::Inside,
            handle: None,
        }
        .build(window, cx)
        .child(mark)
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            menu(Some(event.position), window, cx);
        })
        .on_key_down(move |event, window, cx| {
            if layers::is_menu_key(event) {
                by_key(None, window, cx);
            }
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_profile(key.clone(), &id, name.clone(), &place, window, cx);
        }))
    }

    pub(super) fn members(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let search = self.search.read(cx).text().to_owned();
        let members = self.workspace.members(&search);
        let scoped = members.as_ref().is_some_and(|members| members.scoped);
        let title = say(
            if scoped {
                words::CHANNEL_ACCESS_MEMBERS
            } else {
                words::COMMON_MEMBERS
            },
            cx,
        );
        let online = members.as_ref().map_or(0, |members| members.online);
        let online = (online > 0).then(|| {
            let word = say(words::COMMON_ONLINE, cx).to_lowercase();
            let text = SharedString::from(format!("{online} {word}"));
            div()
                .id("online")
                .role(Role::Label)
                .aria_label(text.clone())
                .text_size(px(11.))
                .text_color(look.muted)
                .child(text)
        });
        let toolbar = div()
            .px(px(6.))
            .pt(px(2.))
            .pb(px(14.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .id("members")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(title)
                    .min_w_0()
                    .truncate()
                    .font_family(fonts(cx).heading.clone())
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .children(online);
        let none = members
            .as_ref()
            .is_some_and(|members| members.sections.is_empty() && !search.trim().is_empty());
        let none = none.then(|| {
            let text = say(words::MEMBER_NO_RESULTS, cx);
            div()
                .id("no-results")
                .role(Role::Status)
                .aria_label(text)
                .px(px(6.))
                .py(px(8.))
                .text_size(px(12.))
                .text_color(look.muted)
                .child(text)
        });
        let sections = members.into_iter().flat_map(|members| members.sections);
        let mut drawn = Vec::new();
        for section in sections {
            let count = section.count.to_string();
            let (id, title, colour, count) = match section.heading {
                Heading::Role(role) => {
                    let title = say(words::MEMBER_ROLE_GROUP, cx);
                    // The name last, since anything may be in one.
                    let title = fill(title, "count", &count);
                    let title = fill(&title, "role", &role_name(role, cx));
                    (role.id.as_str(), title, role.color.as_deref(), None)
                }
                Heading::Online => (
                    "online",
                    say(words::COMMON_ONLINE, cx).into(),
                    None,
                    Some(count),
                ),
                Heading::Offline => (
                    "offline",
                    say(words::COMMON_OFFLINE, cx).into(),
                    None,
                    Some(count),
                ),
            };
            let title = SharedString::from(title);
            let spoken = match &count {
                Some(count) => format!("{title}, {count}").into(),
                None => title.clone(),
            };
            let title = language(cx).capitals(&title);
            let name = match colour {
                Some(_) => people::tinted(look, title, colour),
                None => div().child(title),
            };
            let people = section.people.iter();
            let people = people.map(|person| self.member(look, person, window, cx));
            let people: Vec<_> = people.collect();
            drawn.push(
                div()
                    .mt(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .id(named("heading", id))
                            .role(Role::Heading)
                            .aria_level(3)
                            .aria_label(spoken)
                            .px(px(6.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .text_size(px(11.))
                            .line_height(px(11.))
                            .font_weight(FontWeight(650.))
                            .text_color(look.rail_muted)
                            .child(name.min_w_0().truncate())
                            .children(count.map(|count| marks::count(look, count))),
                    )
                    .children(people),
            );
        }
        let scrolled = self.members.clone();
        let handle = scrolled.handle.clone();
        div()
            .flex_none()
            .w(px(MEMBERBAR))
            .h_full()
            .relative()
            .rounded(px(10.))
            .border_1()
            .border_color(look.panel_separator)
            .bg(linear_gradient(
                160.,
                linear_color_stop(look.surface_warm, 0.),
                linear_color_stop(look.surface, 0.3),
            ))
            .on_key_down({
                let scrolled = scrolled.clone();
                move |event, window, cx| scrolled.key(event, window, cx)
            })
            .child(
                div()
                    .id("member-list")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .px(px(10.))
                    .py(px(14.))
                    .child(toolbar)
                    .child(div().mx(px(2.)).mb(px(18.)).child(self.search.clone()))
                    .children(none)
                    .children(drawn)
                    .child(scrolled.follow()),
            )
            .child(Scrollbar::new(look, "members-scrollbar", &handle))
            .into_any_element()
    }

    fn member(
        &self,
        look: &'static Look,
        person: &Person,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let user = &person.user;
        let whose = || Whose::Account {
            id: &user.user_id,
            name: &user.nickname,
        };
        let avatar = Avatar {
            whose: whose(),
            size: 30.,
            speaking: false,
            presence: Some(person.presence),
            behind: look.surface,
        };
        // Somebody Invisible stands where everybody else sees them.
        let away = matches!(person.presence, Presence::Offline | Presence::Invisible);
        let tint = people::tint(look, person.colour);
        let (saturation, opacity) = AWAY;
        let (avatar, tint, opacity) = if away {
            (
                avatar.draw_away(look, cx),
                tint.saturated(saturation),
                opacity,
            )
        } else {
            (avatar.draw(look, cx), tint, 1.)
        };
        let standing = people::standing(look, person.is_owner(), person.is_bot(), cx);
        self.opens_profile(look, "member", whose(), spoken(person, cx), window, cx)
            .min_h(px(42.))
            .px(px(10.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .hover(|style| style.bg(look.member_row_hover))
            .child(avatar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_size(px(13.))
                    .line_height(px(15.6))
                    .font_weight(FontWeight(590.))
                    .opacity(opacity)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(tint)
                            .child(user.nickname.clone()),
                    )
                    .children(standing),
            )
            .into_any_element()
    }
}
