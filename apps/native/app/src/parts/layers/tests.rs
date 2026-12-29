//! Menus, popovers and dialogs as a member meets them: with the keyboard, the mouse and a
//! screen reader, in a window of its smallest size.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    Bounds, Entity, Keystroke, Modifiers, MouseButton, OperatingSystem, Pixels, PlatformInfo,
    PlatformTarget, Point, Size, Task, TestAppContext, VisualTestContext, div, point, px, size,
};
use serde_json::Value;

use super::*;
use crate::{
    listen_to_keys,
    parts::{
        buttons::{Button, Tone},
        dialogs::{Question, Rename, Titled},
        field::{Field, Kind},
        menu::{Item, Menu, Row},
        unsaved::{Saving, Unsaved, UnsavedBar},
    },
    settings::{self, look},
    web::words,
};

const SMALLEST: Size<Pixels> = size(px(860.), px(560.));

fn plain(text: &'static str) -> settings::Said {
    settings::Said::from(move |_: &App| text.into())
}

/// A page with one of everything that opens something.
struct Page {
    rows: Vec<&'static str>,
    held: Vec<&'static str>,
    /// What was done, in order.
    log: Rc<RefCell<Vec<String>>>,
    person: FocusHandle,
    /// Whether the person is still in the list.
    here: bool,
    /// Whether the menu has all of its rows, and one more below the Roles.
    whole: bool,
    below: bool,
    list: FocusHandle,
    card: Place,
    name: Entity<Field>,
    unsaved: Entity<Unsaved>,
    /// Answers a rename.
    answer: Option<bool>,
}

fn items(this: &Entity<Page>, cx: &App) -> Vec<Item> {
    let page = this.read(cx);
    let log = |what: &str| {
        let (log, what) = (page.log.clone(), what.to_string());
        move |_: &mut Window, _: &mut App| log.borrow_mut().push(what.clone())
    };
    let roles = ["admin", "dj", "owner"].map(|role| {
        let page = this.clone();
        Row::check(
            role,
            role,
            this.read(cx).held.contains(&role),
            move |on, _, cx| {
                page.update(cx, |page, cx| {
                    page.held.retain(|held| *held != role);
                    if on {
                        page.held.push(role);
                    }
                    cx.notify();
                });
            },
        )
        .locked((role == "owner").then_some("Only the owner"))
        .into()
    });
    let mut items: Vec<Item> = vec![Item::Separator];
    items.extend(
        page.rows
            .iter()
            .map(|id| Row::act(*id, *id, log(id)).into()),
    );
    items.extend([
        Item::Separator,
        Item::Separator,
        Row::act("off", "off", log("off")).disabled(true).into(),
    ]);
    if page.whole {
        items.push(Row::more("roles", "roles", roles.into()).into());
    }
    if page.below {
        items.push(Row::act("below", "below", log("below")).into());
    }
    items.extend([
        Item::Separator,
        Row::act("kick", "kick", {
            let page = this.clone();
            move |window, cx| {
                let log = page.read(cx).log.clone();
                Question {
                    title: plain("Kick?"),
                    copy: plain("They can come back."),
                    confirm: plain("Kick"),
                    tone: Tone::Danger,
                    typed: None,
                    act: Rc::new(move |_, _| log.borrow_mut().push("kicked".into())),
                }
                .dialog("kick", window, cx)
                .open(window, cx);
            }
        })
        .danger()
        .into(),
        Item::Separator,
    ]);
    items
}

impl Page {
    fn menu(this: &Entity<Self>, place: Place, window: &mut Window, cx: &mut App) {
        let page = this.clone();
        Menu::open(
            "menu",
            plain("Ada"),
            place,
            move |cx| items(&page, cx),
            window,
            cx,
        );
    }

    fn rename(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let page = this.clone();
        Rename {
            title: words::MEMBER_CHANGE_NICKNAME,
            label: words::MEMBER_NICKNAME_LABEL,
            confirm: words::COMMON_SAVE,
            length: (2, 32),
            wrong_length: words::MEMBER_NICKNAME_LENGTH,
            hint: true,
            failed: words::MEMBER_NICKNAME_UPDATE_FAILED,
            save: Rc::new(move |name, _, cx| {
                let page = page.clone();
                page.read(cx).log.borrow_mut().push(name);
                cx.spawn(async move |cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(50))
                            .await;
                        if let Some(answer) = page.update(cx, |page, _| page.answer.take()) {
                            return answer;
                        }
                    }
                }) as Task<bool>
            }),
        }
        .dialog("rename", "Ada", window, cx)
        .open(window, cx);
    }
}

/// What the popover and the titled dialog hold.
struct Card(Entity<Page>);

impl Render for Card {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let page = self.0.clone();
        let edited = self.0.read(cx).name.read(cx).edited();
        let reset = page.clone();
        let save = page.clone();
        div()
            .p(px(12.))
            .w(px(300.))
            .child(self.0.read(cx).name.clone())
            .child(Button::new(
                look,
                "rename",
                "rename",
                Tone::Ghost,
                move |_, window, cx| {
                    Page::rename(&page, window, cx);
                },
            ))
            .when(edited, |card| {
                card.child(UnsavedBar::new(
                    look,
                    self.0.read(cx).unsaved.read(cx),
                    words::PROFILE_UNSAVED_BLOCKED,
                    Saving {
                        now: false,
                        can: true,
                    },
                    move |_, _, cx| {
                        let (name, unsaved) = {
                            let page = reset.read(cx);
                            (page.name.clone(), page.unsaved.clone())
                        };
                        name.update(cx, |name, cx| name.reset(cx));
                        unsaved.update(cx, |unsaved, cx| unsaved.settle(cx));
                    },
                    move |_, _, cx| {
                        let (name, unsaved) = {
                            let page = save.read(cx);
                            (page.name.clone(), page.unsaved.clone())
                        };
                        name.update(cx, |name, cx| {
                            let text = name.trimmed().to_string();
                            name.set(&text, cx);
                        });
                        unsaved.update(cx, |unsaved, cx| unsaved.settle(cx));
                    },
                ))
            })
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let this = cx.entity();
        let person = self.person.clone();
        let by_mouse = this.clone();
        let by_key = this.clone();
        let place = Place::default();
        let mark = place.mark();
        let (by_button, at_button) = (this.clone(), place.clone());
        let open_card = this.clone();
        let open_titled = this.clone();
        let page = div()
            .size_full()
            .text_size(px(14.))
            .line_height(px(21.))
            .child(
                div()
                    .id("list")
                    .role(Role::List)
                    .aria_label("people")
                    .track_focus(&self.list.clone().tab_stop(true))
                    .size(px(20.)),
            )
            .when(self.here, |page| {
                page.child(
                    div()
                        .id("person")
                        .role(Role::ListItem)
                        .aria_label("Ada")
                        .track_focus(&person)
                        .relative()
                        .w(px(200.))
                        .h(px(34.))
                        .debug_selector(|| "person".into())
                        .child(mark)
                        .on_click(move |_, window, cx| {
                            Page::menu(&by_button, at_button.clone(), window, cx);
                        })
                        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            window.focus(&by_mouse.read(cx).person.clone(), cx);
                            Page::menu(&by_mouse, Place::at(event.position), window, cx);
                        })
                        .on_key_down(move |event, window, cx| {
                            if event.keystroke.key == "menu" {
                                Page::menu(&by_key, place.clone(), window, cx);
                            }
                        }),
                )
            })
            .child(
                div()
                    .relative()
                    .w(px(120.))
                    .debug_selector(|| "open-card".into())
                    .child(Button::new(
                        look,
                        "card",
                        "card",
                        Tone::Ghost,
                        move |_, window, cx| {
                            let (place, unsaved, name) = {
                                let page = open_card.read(cx);
                                (page.card.clone(), page.unsaved.clone(), page.name.clone())
                            };
                            let card = cx.new(|_| Card(open_card.clone()));
                            Layer::popover("card", plain("Card"), &place, card, cx)
                                .guarded(move |_, cx| {
                                    let edited = name.read(cx).edited();
                                    Unsaved::may_leave(&unsaved, edited, cx)
                                })
                                .open(window, cx);
                        },
                    ))
                    .child(self.card.mark()),
            )
            .child(
                div()
                    .w(px(120.))
                    .debug_selector(|| "open-titled".into())
                    .child(Button::new(
                        look,
                        "titled",
                        "titled",
                        Tone::Ghost,
                        move |_, window, cx| {
                            let card = cx.new(|_| Card(open_titled.clone()));
                            Titled::dialog("titled", plain("Titled"), card, cx).open(window, cx);
                        },
                    )),
            );
        root(page.into_any_element(), window, cx)
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.set_platform_info(PlatformInfo {
        os: OperatingSystem::Windows,
        target: PlatformTarget::Native,
    });
    cx.update(|cx| {
        settings::start(None, Some("en"), cx);
        cx.set_reduce_motion(true);
        listen_to_keys(cx);
    });
    let (page, cx) = cx.add_window_view(|window, cx| Page {
        rows: vec!["profile", "message"],
        held: vec!["dj"],
        log: Rc::default(),
        person: cx.focus_handle().tab_stop(true),
        here: true,
        whole: true,
        below: false,
        list: cx.focus_handle(),
        card: Place::default(),
        name: cx.new(|cx| {
            let mut field = Field::new(Kind::Line, words::MEMBER_NICKNAME_LABEL, window, cx);
            field.set("Ada", cx);
            field
        }),
        unsaved: cx.new(|_| Unsaved::default()),
        answer: None,
    });
    cx.simulate_resize(SMALLEST);
    cx.update(|window, _| window.activate_window());
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    (page, cx)
}

fn keys(cx: &mut VisualTestContext, keys: &'static str) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        // A button acts when the key comes up again.
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    }
}

fn tree(cx: &mut VisualTestContext) -> Value {
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    serde_json::from_str(&tree.unwrap()).unwrap()
}

/// What a screen reader says has the focus: its role and its name.
fn focused(cx: &mut VisualTestContext) -> String {
    let tree = tree(cx);
    let row = tree["active_descendant_focus"].as_str();
    let id = row.or(tree["gpui_focus"].as_str()).unwrap_or_default();
    let aria = &tree["nodes"][id]["aria"];
    let text = |key: &str| aria[key].as_str().unwrap_or_default().to_string();
    format!("{} {}", text("role"), text("label"))
}

/// The names of everything with a role, sorted.
fn all(cx: &mut VisualTestContext, role: &str) -> Vec<String> {
    let tree = tree(cx);
    let nodes = tree["nodes"].as_object().unwrap().values();
    let mut names: Vec<_> = nodes
        .filter(|node| node["aria"]["role"] == role)
        .map(|node| {
            node["aria"]["label"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    names.sort();
    names
}

fn log(page: &Entity<Page>, cx: &mut VisualTestContext) -> Vec<String> {
    page.read_with(cx, |page, _| page.log.borrow_mut().drain(..).collect())
}

fn focus_person(page: &Entity<Page>, cx: &mut VisualTestContext) {
    page.update_in(cx, |page, window, cx| {
        window.focus(&page.person.clone(), cx)
    });
    cx.run_until_parked();
}

/// Where something with a debug name was drawn, if it was.
fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.debug_bounds(name)
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>, button: MouseButton) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, button, Modifiers::default());
    cx.simulate_mouse_up(at, button, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn a_menu_works_with_the_keyboard_alone(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    keys(cx, "menu");
    assert_eq!(all(cx, "Menu"), ["Ada"]);
    // A row that can do nothing is passed over, and the ends meet.
    for (key, expected) in [
        ("home", "MenuItem profile"),
        ("down", "MenuItem message"),
        ("down", "MenuItem roles"),
        ("down", "MenuItem kick"),
        ("down", "MenuItem profile"),
        ("up", "MenuItem kick"),
        ("up", "MenuItem roles"),
        ("right", "MenuItemCheckBox admin"),
        ("left", "MenuItem roles"),
        ("enter", "MenuItemCheckBox admin"),
        ("end", "MenuItemCheckBox owner"),
        ("escape", "MenuItem roles"),
        ("home", "MenuItem profile"),
        ("right", "MenuItem profile"),
        ("left", "MenuItem profile"),
    ] {
        keys(cx, key);
        assert_eq!(focused(cx), expected, "after {key}");
        let mark = bounds(cx, "focus").expect("no focus mark");
        assert!(mark.size.width > px(0.));
    }
    keys(cx, "down enter");
    assert_eq!(all(cx, "Menu"), [""; 0]);
    assert_eq!(focused(cx), "ListItem Ada");
    assert_eq!(log(&page, cx), ["message"]);

    // Tab leaves it, and does nothing else.
    keys(cx, "menu tab");
    assert_eq!(all(cx, "Menu"), [""; 0]);
    assert_eq!(focused(cx), "ListItem Ada");
}

#[gpui::test]
fn rows_with_a_box_keep_the_menu_open_and_locked_ones_say_why(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    keys(cx, "menu up up right");
    let state = |cx: &mut VisualTestContext, name: &str| {
        let tree = tree(cx);
        let mut nodes = tree["nodes"].as_object().unwrap().values();
        nodes.find(|node| node["aria"]["label"] == name).unwrap()["aria"].clone()
    };
    assert_eq!(state(cx, "admin")["toggled"], "False");
    assert_eq!(state(cx, "dj")["toggled"], "True");
    assert_eq!(state(cx, "roles")["expanded"], true);
    keys(cx, "enter down space");
    assert_eq!(state(cx, "admin")["toggled"], "True");
    assert_eq!(state(cx, "dj")["toggled"], "False");
    assert_eq!(focused(cx), "MenuItemCheckBox dj");
    assert_eq!(bounds(cx, "why"), None);

    // It can be reached, because it has something to say. It cannot be pressed.
    keys(cx, "down enter");
    assert_eq!(focused(cx), "MenuItemCheckBox owner");
    let owner = state(cx, "owner");
    assert_eq!(
        (&owner["description"], &owner["toggled"]),
        (&"Only the owner".into(), &"False".into())
    );
    let why = bounds(cx, "why").expect("the reason is not seen");
    let list = bounds(cx, "menu-1").unwrap();
    assert!(!why.intersects(&list), "it covers the list");
}

#[gpui::test]
fn the_mouse_opens_a_menu_and_a_press_outside_closes_it(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    let person = bounds(cx, "person").unwrap();
    click(cx, person.center(), MouseButton::Right);
    let menu = bounds(cx, "menu-0").unwrap();
    assert_eq!(menu.origin, person.center());
    // The pointer has not moved: nothing is chosen for a stray key.
    assert_eq!(focused(cx), "Menu Ada");

    // Once more elsewhere: it moves there, and is still the only one.
    let other = person.origin + point(px(150.), px(3.));
    click(cx, other, MouseButton::Right);
    assert_eq!(bounds(cx, "menu-0").unwrap().origin, other);
    assert_eq!(all(cx, "Menu"), ["Ada"]);

    // Over the row that opens another, and across to that one.
    let row = menu.size.height - px(60.);
    let roles = other + point(px(100.), row);
    cx.simulate_mouse_move(roles, None, Modifiers::default());
    let list = bounds(cx, "menu-1").expect("it did not open");
    let admin = list.origin + point(px(20.), px(20.));
    click(cx, admin, MouseButton::Left);
    assert!(page.read_with(cx, |page, _| page.held.contains(&"admin")));
    assert!(bounds(cx, "menu-1").is_some());

    // The press that closes it also does what it is on.
    let button = bounds(cx, "open-titled").unwrap();
    let corner = point(px(850.), px(550.));
    click(cx, corner, MouseButton::Left);
    assert_eq!(bounds(cx, "menu-0"), None);
    assert_eq!(focused(cx), "ListItem Ada");
    click(cx, other, MouseButton::Right);
    let outside = point(px(4.), button.center().y);
    assert!(!bounds(cx, "menu-0").unwrap().contains(&outside));
    click(cx, outside, MouseButton::Left);
    assert_eq!(bounds(cx, "menu-0"), None);
    assert!(bounds(cx, "dialog").is_some());
}

#[gpui::test]
fn an_update_neither_closes_a_menu_nor_moves_the_choice(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    keys(cx, "menu down");
    let update = |cx: &mut VisualTestContext, rows: &[&'static str]| {
        page.update(cx, |page, cx| {
            page.rows = rows.to_vec();
            cx.notify();
        });
        focused(cx)
    };
    assert_eq!(
        update(cx, &["new", "profile", "message"]),
        "MenuItem message"
    );
    // The chosen row goes: the choice passes to its neighbour.
    assert_eq!(update(cx, &["new", "profile"]), "MenuItem profile");
    keys(cx, "end up right down");
    assert_eq!(focused(cx), "MenuItemCheckBox dj");
    assert_eq!(update(cx, &["a", "b", "c"]), "MenuItemCheckBox dj");
    page.update(cx, |page, cx| {
        page.held.clear();
        page.here = false;
        cx.notify();
    });
    assert_eq!(focused(cx), "MenuItemCheckBox dj");
    keys(cx, "enter");
    assert_eq!(page.read_with(cx, |page, _| page.held.clone()), ["dj"]);
}

#[gpui::test]
fn escape_closes_only_what_is_on_top(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    let open_now = |cx: &mut VisualTestContext| {
        let mut open = all(cx, "Dialog");
        open.extend(all(cx, "Menu"));
        open
    };
    focus_person(&page, cx);
    keys(cx, "tab enter");
    assert_eq!(open_now(cx), ["Card"]);
    // To the field in it, and its menu.
    keys(cx, "tab");
    assert_eq!(focused(cx), "TextInput Nickname");
    keys(cx, "shift-f10");
    assert_eq!(open_now(cx), ["Card", "Nickname"]);
    keys(cx, "escape");
    assert_eq!(open_now(cx), ["Card"]);
    assert_eq!(focused(cx), "TextInput Nickname");
    // From the popover to a dialog over it.
    keys(cx, "tab enter");
    assert_eq!(open_now(cx), ["Card", "Change nickname"]);
    keys(cx, "menu");
    assert_eq!(open_now(cx), ["Card", "Change nickname", "Nickname"]);
    for (left, focus) in [
        (&["Card", "Change nickname"][..], "TextInput Nickname"),
        (&["Card"], "Button rename"),
        (&[], "Button card"),
        (&[], "Button card"),
    ] {
        keys(cx, "escape");
        assert_eq!(open_now(cx), left);
        assert_eq!(focused(cx), focus);
    }
}

#[gpui::test]
fn an_input_method_keeps_escape_to_itself(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    keys(cx, "tab enter tab");
    let field = page.read_with(cx, |page, _| page.name.clone());
    field.update_in(cx, |field, window, cx| {
        gpui::EntityInputHandler::replace_and_mark_text_in_range(
            field, None, "に", None, window, cx,
        );
    });
    cx.run_until_parked();
    keys(cx, "escape");
    assert_eq!(all(cx, "Dialog"), ["Card"]);
    assert_eq!(
        field.read_with(cx, |field, _| field.text().to_string()),
        "に"
    );
}

#[gpui::test]
fn focus_stays_in_a_dialog_and_goes_back_after_it(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    // From a menu to a question: the menu has gone, so the person gets the focus back.
    keys(cx, "menu end enter");
    assert_eq!(all(cx, "Dialog"), ["Kick?"]);
    assert_eq!(focused(cx), "Button Cancel");
    for (key, expected) in [
        ("tab", "Button Kick"),
        ("tab", "Button Cancel"),
        ("shift-tab", "Button Kick"),
        ("shift-tab", "Button Cancel"),
    ] {
        keys(cx, key);
        assert_eq!(focused(cx), expected, "after {key}");
    }
    keys(cx, "enter");
    assert_eq!(all(cx, "Dialog"), [""; 0]);
    assert_eq!(focused(cx), "ListItem Ada");
    assert_eq!(log(&page, cx), [""; 0]);
    keys(cx, "menu end enter tab enter");
    assert_eq!(focused(cx), "ListItem Ada");
    assert_eq!(log(&page, cx), ["kicked"]);
}

#[gpui::test]
fn focus_goes_to_the_named_control_when_the_opener_has_gone(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    page.update_in(cx, |page, window, cx| {
        let (list, card) = (page.list.clone(), cx.new(|_| gpui::Empty));
        Titled::dialog("gone", plain("Gone"), card, cx)
            .otherwise(&list)
            .open(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(focused(cx), "Button Close");
    page.update(cx, |page, cx| {
        page.here = false;
        cx.notify();
    });
    keys(cx, "escape");
    assert_eq!(focused(cx), "List people");

    // Or to one that was named to have it in any case.
    page.update_in(cx, |page, window, cx| {
        let (list, card) = (page.list.clone(), cx.new(|_| gpui::Empty));
        window.blur(cx);
        Titled::dialog("named", plain("Named"), card, cx)
            .back_to(&list)
            .open(window, cx);
    });
    cx.run_until_parked();
    keys(cx, "enter");
    assert_eq!(focused(cx), "List people");
}

#[gpui::test]
fn a_dialog_closes_by_a_press_beside_it_and_not_in_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let button = bounds(cx, "open-titled").unwrap().center();
    click(cx, button, MouseButton::Left);
    let dialog = bounds(cx, "dialog").unwrap();
    click(cx, dialog.origin + point(px(6.), px(6.)), MouseButton::Left);
    assert!(bounds(cx, "dialog").is_some());
    // A menu over it: the press is for the menu alone.
    keys(cx, "tab menu");
    assert!(bounds(cx, "menu-0").is_some());
    let beside = dialog.origin - point(px(20.), px(0.));
    click(cx, beside, MouseButton::Left);
    assert!(bounds(cx, "menu-0").is_none() && bounds(cx, "dialog").is_some());
    click(cx, beside, MouseButton::Left);
    assert_eq!(bounds(cx, "dialog"), None);
    assert_eq!(focused(cx), "Button titled");
}

#[gpui::test]
fn the_button_that_opened_a_popover_closes_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let button = bounds(cx, "open-card").unwrap();
    let at = button.origin + point(px(10.), px(10.));
    for open in [true, false, true] {
        click(cx, at, MouseButton::Left);
        assert_eq!(bounds(cx, "popover").is_some(), open);
    }
    // Closed by a press elsewhere, and opened again by the keyboard.
    click(cx, point(px(850.), px(550.)), MouseButton::Left);
    assert_eq!(bounds(cx, "popover"), None);
    keys(cx, "enter");
    assert!(bounds(cx, "popover").is_some());
}

#[gpui::test]
fn the_button_that_opened_a_menu_closes_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let at = bounds(cx, "person").unwrap().center();
    for open in [true, false, true] {
        click(cx, at, MouseButton::Left);
        assert_eq!(bounds(cx, "menu-0").is_some(), open);
    }
}

#[gpui::test]
fn unsaved_changes_refuse_every_way_out(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    let button = bounds(cx, "open-card").unwrap();
    let at = button.origin + point(px(10.), px(10.));
    let outside = bounds(cx, "open-titled").unwrap();
    let outside = point(px(700.), outside.center().y);
    click(cx, at, MouseButton::Left);
    keys(cx, "tab");
    assert_eq!(bounds(cx, "unsaved"), None);
    cx.simulate_input("x");
    assert_eq!(all(cx, "Status"), ["Careful, you have unsaved changes!"]);

    keys(cx, "escape");
    assert_eq!(all(cx, "Alert"), [words::PROFILE_UNSAVED_BLOCKED.en]);
    assert!(bounds(cx, "popover").is_some());
    let bar = bounds(cx, "unsaved").unwrap();
    let message = bounds(cx, "unsaved-message").unwrap();
    assert!(message.right() <= bar.right(), "{message:?} in {bar:?}");
    assert_eq!(focused(cx), "TextInput Nickname");
    for place in [outside, at] {
        click(cx, place, MouseButton::Left);
        assert!(bounds(cx, "popover").is_some());
    }
    // It blinks for as long as on the web, and what has the focus keeps it.
    keys(cx, "tab tab");
    assert_eq!(focused(cx), "Button Reset");
    keys(cx, "escape");
    assert_eq!(focused(cx), "Button Reset");
    // Reset: it is quiet again, and lets go.
    keys(cx, "enter");
    assert_eq!(bounds(cx, "unsaved"), None);
    keys(cx, "escape");
    assert_eq!(bounds(cx, "popover"), None);

    // Or save.
    click(cx, at, MouseButton::Left);
    keys(cx, "tab");
    cx.simulate_input("y ");
    assert_eq!(all(cx, "Alert"), [""; 0]);
    keys(cx, "escape tab tab tab enter escape");
    assert_eq!(bounds(cx, "popover"), None);
    let saved = page.read_with(cx, |page, cx| page.name.read(cx).saved().to_string());
    assert_eq!(saved, "y");
}

#[gpui::test]
fn a_rename_says_what_is_wrong_and_waits_for_the_answer(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    page.update_in(cx, |_, window, cx| {
        let page = cx.entity();
        window.defer(cx, move |window, cx| Page::rename(&page, window, cx));
    });
    cx.run_until_parked();
    // The name is selected, and as it was it cannot be saved.
    keys(cx, "enter");
    assert_eq!(log(&page, cx), [""; 0]);
    cx.simulate_input("x");
    keys(cx, "enter");
    assert_eq!(all(cx, "Alert"), [words::MEMBER_NICKNAME_LENGTH.en]);
    cx.simulate_input("yz");
    keys(cx, "enter");
    assert_eq!(log(&page, cx), ["xyz"]);
    // Nothing closes it, or sends it twice, while the server thinks.
    keys(cx, "enter escape");
    assert_eq!(log(&page, cx), [""; 0]);
    assert_eq!(all(cx, "Dialog"), ["Change nickname"]);
    let answer = |cx: &mut VisualTestContext, answer: bool| {
        page.update(cx, |page, _| page.answer = Some(answer));
        cx.executor().advance_clock(Duration::from_millis(60));
        cx.run_until_parked();
    };
    answer(cx, false);
    assert_eq!(all(cx, "Alert"), [words::MEMBER_NICKNAME_UPDATE_FAILED.en]);
    assert_eq!(focused(cx), "TextInput Nickname");
    keys(cx, "enter");
    answer(cx, true);
    assert_eq!(all(cx, "Dialog"), [""; 0]);
}

fn question(log: Rc<RefCell<Vec<String>>>) -> Question {
    Question {
        title: plain("Delete?"),
        copy: plain("For good."),
        confirm: plain("Delete"),
        tone: Tone::Danger,
        typed: Some("oyun".into()),
        act: Rc::new(move |_, _| log.borrow_mut().push("deleted".into())),
    }
}

#[gpui::test]
fn some_questions_want_a_word_typed_first(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    page.update_in(cx, |page, window, cx| {
        let log = page.log.clone();
        question(log).dialog("delete", window, cx).open(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(focused(cx), "TextInput Type the exact name to confirm");
    cx.simulate_input("oyu");
    keys(cx, "enter");
    assert_eq!(log(&page, cx), [""; 0]);
    cx.simulate_input("n");
    keys(cx, "enter");
    assert_eq!(log(&page, cx), ["deleted"]);
}

#[gpui::test]
fn everything_stays_inside_the_window(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    // Windows at 200% can leave less than the smallest size.
    for view in [SMALLEST, size(px(640.), px(320.))] {
        for scale in [1., 1.25, 1.5, 2.] {
            cx.simulate_scale_factor_change(scale);
            cx.simulate_resize(view);
            let (right, bottom) = (view.width - px(1.), view.height - px(1.));
            let mid = point(view.width / 2., view.height / 2.);
            let all = Bounds::new(Point::default(), view).inset(px(7.9));
            for at in [
                point(px(0.), px(0.)),
                point(right, px(0.)),
                point(px(0.), bottom),
                point(right, bottom),
                mid,
            ] {
                let whole = |cx: &mut VisualTestContext, name: &'static str| {
                    let part = bounds(cx, name).unwrap_or_else(|| panic!("no {name}"));
                    let inside = all.contains(&part.origin) && all.contains(&part.bottom_right());
                    assert!(inside, "{name} from {at:?} at {scale}: {part:?}");
                    part
                };
                page.update_in(cx, |_, window, cx| {
                    let page = cx.entity();
                    let place = Place::at(at);
                    window.defer(cx, move |window, cx| Page::menu(&page, place, window, cx));
                });
                // To the locked row in the second list.
                keys(cx, "end up right end");
                let menu = whole(cx, "menu-0");
                let list = whole(cx, "menu-1");
                whole(cx, "why");
                assert!(!menu.intersects(&list), "from {at:?} at {scale}");
                let focus = whole(cx, "focus");
                assert!(list.contains(&focus.center()));
                keys(cx, "escape escape");

                page.update_in(cx, |page, window, cx| {
                    page.unsaved = cx.new(|_| Unsaved::default());
                    let this = cx.entity();
                    let card = cx.new(|_| Card(this));
                    Layer::popover("corner", plain("Corner"), &Place::at(at), card, cx)
                        .open(window, cx);
                });
                whole(cx, "popover");
                keys(cx, "escape");
            }
            for dialog in 0..3 {
                page.update_in(cx, |page, window, cx| {
                    let this = cx.entity();
                    let log = page.log.clone();
                    window.defer(cx, move |window, cx| match dialog {
                        0 => Page::rename(&this, window, cx),
                        1 => question(log).dialog("ask", window, cx).open(window, cx),
                        _ => {
                            let card = cx.new(|_| Card(this));
                            Titled::dialog("titled", plain("Titled"), card, cx).open(window, cx);
                        }
                    });
                });
                let whole = bounds(cx, "dialog").unwrap();
                assert!(all.contains(&whole.origin) && all.contains(&whole.bottom_right()));
                // And all that is in it can be reached and seen.
                for _ in 0..3 {
                    keys(cx, "tab");
                    let mark = bounds(cx, "focus").expect("no focus mark");
                    let seen = whole.contains(&mark.origin) && whole.contains(&mark.bottom_right());
                    assert!(
                        seen,
                        "{dialog} at {scale} in {view:?}: {mark:?} in {whole:?}"
                    );
                }
                keys(cx, "escape");
                assert_eq!(bounds(cx, "dialog"), None);
            }
        }
    }
}

#[gpui::test]
fn a_key_that_is_held_does_nothing_to_what_it_opened(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    keys(cx, "menu end");
    let enter = Keystroke::parse("enter").unwrap();
    for is_held in [false, true, true] {
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: enter.clone(),
            is_held,
            prefer_character_input: false,
        });
        cx.run_until_parked();
    }
    cx.simulate_event(gpui::KeyUpEvent { keystroke: enter });
    assert_eq!(all(cx, "Dialog"), ["Kick?"]);
    // Pressed again, it does.
    keys(cx, "enter");
    assert_eq!(all(cx, "Dialog"), [""; 0]);
}

#[gpui::test]
fn another_language_is_seen_in_what_is_open(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    let speak = |cx: &mut VisualTestContext, language| {
        cx.update(|_, cx| {
            let choices = settings::choices(cx);
            let language = Some(crate::words::Language::of([language]));
            settings::choose(
                settings::Choices {
                    language,
                    ..choices
                },
                cx,
            );
        });
    };
    page.update_in(cx, |_, window, cx| {
        let card = cx.new(|_| gpui::Empty);
        Titled::dialog("music", words::MUSIC_TITLE, card, cx).open(window, cx);
    });
    assert_eq!(all(cx, "Dialog"), ["Music"]);
    speak(cx, "tr");
    assert_eq!(all(cx, "Dialog"), ["Müzik"]);
    assert_eq!(all(cx, "Heading"), ["Müzik"]);
}

/// Without a frame between them, as from a fast mouse.
#[gpui::test]
fn a_mouse_faster_than_the_window_is_drawn_does_no_harm(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    keys(cx, "menu end up right");
    let (menu, list) = (bounds(cx, "menu-0").unwrap(), bounds(cx, "menu-1").unwrap());
    let moved = |position| {
        gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: Modifiers::default(),
        })
    };
    cx.update(|window, cx| {
        // Straight up is not on the way to the second list, so that one goes.
        for at in [
            menu.origin + point(px(20.), px(60.)),
            menu.origin + point(px(20.), px(20.)),
            list.origin + point(px(20.), px(20.)),
            list.origin + point(px(20.), px(60.)),
        ] {
            window.dispatch_event(moved(at), cx);
        }
    });
    assert_eq!(all(cx, "Menu"), ["Ada"]);
    // The row that opened the list goes, and the list is pressed before that is drawn.
    keys(cx, "end up right");
    let list = bounds(cx, "menu-1").unwrap();
    cx.update(|window, cx| {
        page.update(cx, |page, _| page.whole = false);
        for at in [px(20.), px(60.)] {
            let position = list.origin + point(px(20.), at);
            window.dispatch_event(moved(position), cx);
            window.dispatch_event(
                gpui::PlatformInput::MouseDown(MouseDownEvent {
                    position,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
            window.dispatch_event(
                gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                    position,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
        }
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_way_to_a_second_list_may_cross_other_rows(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    page.update(cx, |page, cx| {
        page.below = true;
        cx.notify();
    });
    let person = bounds(cx, "person").unwrap();
    click(cx, person.center(), MouseButton::Right);
    keys(cx, "home up up up");
    let menu = bounds(cx, "menu-0").unwrap();
    keys(cx, "right");
    let list = bounds(cx, "menu-1").unwrap();
    let row = bounds(cx, "row-roles").unwrap();
    let go = |cx: &mut VisualTestContext, at| {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
    };
    go(cx, point(menu.right() - px(60.), row.bottom() - px(4.)));
    // Down and to the right, over the row below, towards the last row of the list.
    let crossing = point(menu.right() - px(30.), row.bottom() + px(16.));
    assert!(menu.contains(&crossing) && !row.contains(&crossing));
    go(cx, crossing);
    assert!(bounds(cx, "menu-1").is_some(), "it went on the way");
    go(cx, point(list.left() + px(20.), list.bottom() - px(20.)));
    assert!(bounds(cx, "menu-1").is_some());
    // Who stays on the other row means that one.
    go(cx, point(menu.right() - px(60.), row.bottom() - px(4.)));
    go(cx, crossing);
    cx.executor().advance_clock(Duration::from_millis(500));
    assert_eq!(bounds(cx, "menu-1"), None);
}

#[gpui::test]
fn a_press_in_a_dialog_closes_a_menu_over_it(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    page.update_in(cx, |_, window, cx| {
        let page = cx.entity();
        window.defer(cx, move |window, cx| Page::rename(&page, window, cx));
    });
    let dialog = bounds(cx, "dialog").unwrap();
    let text = dialog.origin + point(px(60.), px(100.));
    click(cx, text, MouseButton::Right);
    let menu = bounds(cx, "menu-0").expect("no menu");
    // Again, a little further: it comes along.
    let other = text - point(px(20.), px(4.));
    click(cx, other, MouseButton::Right);
    assert_eq!(
        bounds(cx, "menu-0").unwrap().origin,
        menu.origin - point(px(20.), px(4.))
    );
    click(cx, other - point(px(10.), px(0.)), MouseButton::Left);
    assert_eq!(bounds(cx, "menu-0"), None);
    assert_eq!(all(cx, "Dialog"), ["Change nickname"]);
    assert_eq!(focused(cx), "TextInput Nickname");
}

#[gpui::test]
fn a_field_has_its_caret_again_after_its_menu(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    let name = page.read_with(cx, |page, _| page.name.clone());
    focus_person(&page, cx);
    keys(cx, "tab enter tab end left shift-f10 escape");
    cx.simulate_input("x");
    let text = |cx: &mut VisualTestContext| name.read_with(cx, |name, _| name.text().to_string());
    assert_eq!(text(cx), "Adxa");
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("yz".into()));
    keys(cx, "shift-f10 end up enter");
    cx.simulate_input("!");
    assert_eq!(text(cx), "Adxyz!a");
}

#[gpui::test]
fn focus_goes_on_when_the_opener_goes_after_the_dialog(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    focus_person(&page, cx);
    page.update_in(cx, |page, window, cx| {
        let (list, card) = (page.list.clone(), cx.new(|_| gpui::Empty));
        Titled::dialog("kick", plain("Kick"), card, cx)
            .otherwise(&list)
            .open(window, cx);
    });
    keys(cx, "enter");
    assert_eq!(focused(cx), "ListItem Ada");
    // The server says that they are gone.
    page.update(cx, |page, cx| {
        page.here = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(focused(cx), "List people");
}

/// Something with more in it than the window has room for.
struct Tall([FocusHandle; 2]);

impl Render for Tall {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let button = |id, focus: &FocusHandle| {
            Button::new(look, id, id, Tone::Ghost, |_, _, _| ()).focus(focus)
        };
        div()
            .child(button("top", &self.0[0]))
            .child(div().h(px(900.)))
            .child(button("bottom", &self.0[1]))
    }
}

#[gpui::test]
fn the_keyboard_reaches_all_of_a_long_dialog_or_popover(cx: &mut TestAppContext) {
    let (page, cx) = open(cx);
    let window = Bounds::new(Point::default(), SMALLEST);
    for dialog in [true, false] {
        page.update_in(cx, |page, window, cx| {
            let tall = cx.new(|cx| Tall([cx.focus_handle(), cx.focus_handle()]));
            if dialog {
                Titled::dialog("tall", plain("Tall"), tall, cx).open(window, cx);
            } else {
                Layer::popover("tall", plain("Tall"), &page.card, tall, cx).open(window, cx);
            }
        });
        let name = if dialog { "dialog" } else { "popover" };
        assert!(bounds(cx, name).unwrap().size.height < px(561.));
        let seen = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            let mark = bounds(cx, "focus").expect("no focus mark");
            window.contains(&mark.origin) && window.contains(&mark.bottom_right())
        };
        for (step, control) in [("tab", "Button top"), ("tab", "Button bottom")] {
            keys(cx, step);
            assert_eq!(focused(cx), control);
            assert!(seen(cx), "{control} in the {name}");
        }
        // The keys that scroll a page do so here, and the focus does not pull it back.
        keys(cx, "home");
        assert!(!seen(cx));
        keys(cx, "pagedown pagedown pagedown");
        assert!(seen(cx));
        keys(cx, "escape");
    }
}
