//! The dialog where the member chooses their shortcuts.
//!
//! What they press is never typed anywhere: the hook that hears shortcuts in a call says what
//! it saw, so a shortcut that is chosen here is one that works. Nothing else reads a key.

use gpui::{
    App, Context, Div, FocusHandle, Role, SharedString, Subscription, WeakEntity, Window, div,
    prelude::*, px,
};
use voxly_client::{
    ClientCommand,
    shortcuts::{MicrophoneMode, NotChanged, Shortcuts},
};
use voxly_platform::shortcuts::{Action, Binding, Draft};

use super::{SOUND, Voxly};
use crate::{
    Dismiss,
    entry::said,
    look::Look,
    parts::{
        Control, Focus,
        buttons::{Button, IconButton, Tone},
        dialogs::Titled,
        layers,
        pages::{card, quiet},
    },
    settings::{fonts, look, say},
    web::{icons, words},
    words::{self as own, Word, fill},
};

pub(super) const SHORTCUTS: &str = "shortcuts";

pub(super) fn action_name(action: Action) -> Word {
    match action {
        Action::Mute => words::DESKTOP_SETTINGS_MUTE,
        Action::Deafen => words::DESKTOP_SETTINGS_DEAFEN,
        Action::PushToTalk => words::DESKTOP_SETTINGS_PUSH_TO_TALK,
        Action::PushToMute => words::DESKTOP_SETTINGS_PUSH_TO_MUTE,
    }
}

pub(super) fn mode_name(mode: MicrophoneMode) -> Word {
    match mode {
        MicrophoneMode::Open => words::DESKTOP_SETTINGS_OPEN_MIC,
        MicrophoneMode::PushToTalk => words::DESKTOP_SETTINGS_PUSH_TO_TALK,
        MicrophoneMode::PushToMute => words::DESKTOP_SETTINGS_PUSH_TO_MUTE,
    }
}

/// What goes on in the dialog. It is gone with it.
#[derive(Default)]
pub(super) struct Choosing {
    recording: Option<Action>,
    draft: Option<Draft>,
    /// Escape ended the recording, and is still on its way to the window.
    escape_is_due: bool,
    /// The change that was not made, and why.
    refused: Option<(Action, Option<Binding>, NotChanged)>,
    /// Nobody can listen for keys here.
    failed: Option<Action>,
    /// Where what is pressed counts, for each shortcut.
    fields: Vec<FocusHandle>,
}

impl Voxly {
    pub(super) fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if layers::is_open(&SHORTCUTS.into(), window, cx) {
            return;
        }
        let voxly = cx.entity();
        let page = cx.new(|cx| {
            cx.observe(&voxly, |_, _, cx| cx.notify()).detach();
            // Whatever closed it.
            cx.on_release(|this: &mut ShortcutPage, cx| {
                let _ = this.voxly.update(cx, |voxly, _| {
                    // Unless it is open again by now.
                    if voxly.choosing.fields == this.fields {
                        voxly.stop_recording();
                        voxly.choosing = Choosing::default();
                    }
                });
            })
            .detach();
            let fields = Action::ALL.map(|_| cx.focus_handle());
            let buttons = Action::ALL.map(|_| cx.focus_handle());
            let controls = fields.iter().chain(&buttons);
            let left = controls.map(|control| {
                cx.on_focus_out(control, window, |_, _, window, cx| {
                    // It is heard of while a frame is drawn, when nobody can ask for the next.
                    cx.defer_in(window, |this, window, cx| this.is_left(window, cx));
                })
            });
            ShortcutPage {
                voxly: voxly.downgrade(),
                _left: left.collect(),
                fields,
                buttons,
            }
        });
        self.choosing = Choosing {
            fields: page.read(cx).fields.to_vec(),
            ..Choosing::default()
        };
        Titled::dialog(SHORTCUTS, words::SETTINGS_SHORTCUTS, page, cx)
            .otherwise(&self.account.chip)
            .open(window, cx);
    }

    fn record(&mut self, action: Action) {
        // One that goes on for another shortcut would keep what was pressed for that.
        self.stop_recording();
        self.choosing = Choosing {
            recording: Some(action),
            fields: std::mem::take(&mut self.choosing.fields),
            ..Choosing::default()
        };
        self.recordings += 1;
        self.send(ClientCommand::RecordShortcut(Some(self.recordings)));
    }

    /// Nothing of it is kept.
    pub(super) fn stop_recording(&mut self) {
        if self.choosing.recording.take().is_some() {
            self.choosing.draft = None;
            self.send(ClientCommand::RecordShortcut(None));
        }
    }

    /// Only what is pressed in the field counts. Enter on the button that stops is no
    /// shortcut, but what was begun in the field may end elsewhere.
    pub(super) fn recorded(&mut self, draft: Option<Draft>, window: &Window) {
        let Some(action) = self.choosing.recording else {
            return;
        };
        let field = self.choosing.fields.get(action as usize);
        let is_in_field = field.is_some_and(|field| field.is_focused(window));
        let is_held =
            |draft: &Option<Draft>| matches!(draft, Some(Draft::Chord { is_held, .. }) if *is_held);
        if is_in_field || is_held(&self.choosing.draft) && !is_held(&draft) {
            self.choosing.draft = draft;
        }
    }

    /// The recording ended by itself.
    pub(super) fn not_recording(&mut self, failed: bool, window: &Window) {
        let Some(action) = self.choosing.recording.take() else {
            return;
        };
        self.choosing.draft = None;
        if failed {
            self.choosing.failed = Some(action);
        } else {
            self.choosing.escape_is_due = window.is_window_active();
        }
    }

    fn save_recorded(&mut self, cx: &mut Context<Self>) {
        if let (Some(action), Some(Draft::Chord { binding, .. })) =
            (self.choosing.recording, self.choosing.draft.take())
        {
            self.change_shortcut(action, Some(binding), cx);
        }
        self.stop_recording();
    }

    fn change_shortcut(
        &mut self,
        action: Action,
        binding: Option<Binding>,
        cx: &mut Context<Self>,
    ) {
        let wanted = binding.clone();
        self.try_shortcuts(action, wanted, |all| all.set(action, binding), cx);
    }

    fn try_shortcuts(
        &mut self,
        action: Action,
        wanted: Option<Binding>,
        change: impl FnOnce(&mut Shortcuts) -> Result<(), NotChanged>,
        cx: &mut Context<Self>,
    ) {
        let mut done = Ok(());
        self.change_sound(|sound| done = change(&mut sound.shortcuts), cx);
        self.choosing.failed = None;
        self.choosing.refused = done.err().map(|why| (action, wanted, why));
        cx.notify();
    }
}

struct ShortcutPage {
    voxly: WeakEntity<Voxly>,
    /// Hears when one of these loses the focus.
    _left: Vec<Subscription>,
    fields: [FocusHandle; 4],
    buttons: [FocusHandle; 4],
}

/// What is said below a shortcut, and whether it is trouble.
type Remark = (SharedString, bool);

struct Shown {
    action: Action,
    value: SharedString,
    is_set: bool,
    is_recording: bool,
    remark: Option<Remark>,
}

fn label(binding: &Binding, cx: &App) -> String {
    binding.shown(say(own::MOUSE, cx))
}

fn shown(all: &Shortcuts, choosing: &Choosing, action: Action, cx: &App) -> Shown {
    let word = |word| Some((say(word, cx).into(), true));
    let taken = |binding: &Binding, by: Action| {
        let text = say(words::DESKTOP_SETTINGS_DUPLICATE_OF, cx);
        let text = fill(text, "shortcut", &label(binding, cx));
        let text = fill(&text, "action", say(action_name(by), cx));
        Some((text.into(), true))
    };
    let bound = all.of(action);
    let is_recording = choosing.recording == Some(action);
    let value = match (is_recording, &choosing.draft, bound) {
        (true, Some(Draft::Chord { binding, .. }), _) | (false, _, Some(binding)) => {
            label(binding, cx)
        }
        (true, _, _) => say(words::DESKTOP_SETTINGS_PRESS, cx).into(),
        (false, _, None) => say(words::DESKTOP_SETTINGS_NONE, cx).into(),
    };
    let remark = if is_recording {
        match &choosing.draft {
            Some(Draft::Unusable) => word(words::DESKTOP_SETTINGS_INVALID),
            // A chord that is still growing may become another one.
            Some(Draft::Chord {
                binding,
                is_held: false,
            }) if all.taken_by(action, binding).is_some() => {
                let by = all.taken_by(action, binding);
                by.and_then(|by| taken(binding, by))
            }
            _ => Some((
                say(words::DESKTOP_SETTINGS_RECORDING_HINT, cx).into(),
                false,
            )),
        }
    } else if choosing.failed == Some(action) {
        word(own::SHORTCUTS_UNHEARD)
    } else {
        let refused = choosing.refused.as_ref();
        match refused.filter(|(refused, ..)| *refused == action) {
            Some((_, _, NotChanged::Needed)) => word(words::DESKTOP_SETTINGS_REQUIRED),
            Some((_, Some(binding), NotChanged::TakenBy(by))) => taken(binding, *by),
            Some((_, None, NotChanged::TakenBy(_))) => word(words::DESKTOP_SETTINGS_DUPLICATE),
            None => None,
        }
    };
    Shown {
        action,
        value: value.into(),
        is_set: bound.is_some(),
        is_recording,
        remark,
    }
}

impl ShortcutPage {
    fn act(
        &self,
        act: impl Fn(&mut Voxly, &mut Window, &mut Context<Voxly>) + 'static,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
        let voxly = self.voxly.clone();
        move |_, window, cx| {
            let _ = voxly.update(cx, |voxly, cx| act(voxly, window, cx));
        }
    }

    /// The shortcut, or what is pressed for it. It takes no key for itself.
    fn field(
        &self,
        look: &'static Look,
        shown: &Shown,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let is_recording = shown.is_recording;
        let control = Control {
            look,
            id: ("shortcut", shown.action as usize).into(),
            role: Role::TextInput,
            name: say(action_name(shown.action), cx).into(),
            radius: 6.,
            border: 1.,
            disabled: false,
            focus: Focus::Button,
            handle: Some(self.fields[shown.action as usize].clone()),
        };
        control
            .build(window, cx)
            .cursor_default()
            .aria_value(shown.value.clone())
            .flex_1()
            .min_w_0()
            .min_h(px(44.))
            .px(px(12.))
            .flex()
            .items_center()
            .border_color(if is_recording {
                look.accent
            } else {
                look.border
            })
            .bg(look.field)
            .font_family(fonts(cx).code.clone())
            .text_size(px(12.))
            .line_height(px(18.))
            .child(div().min_w_0().child(shown.value.clone()))
            .when(is_recording, |field| {
                field.on_key_down(|_, _, cx| cx.stop_propagation())
            })
    }

    fn row(&self, look: &'static Look, shown: &Shown, window: &mut Window, cx: &mut App) -> Div {
        let action = shown.action;
        let at = action as usize;
        let name = say(action_name(action), cx);
        let of = |word| SharedString::from(format!("{}: {name}", say(word, cx)));
        let is_recording = shown.is_recording;
        let clear = (shown.is_set && !is_recording).then(|| {
            let clear = self.act(move |voxly, _, cx| voxly.change_shortcut(action, None, cx));
            let label = of(words::DESKTOP_SETTINGS_CLEAR);
            IconButton::new(look, ("clear", at), label, icons::CLOSE, clear)
        });
        let (word, tone) = if is_recording {
            (words::DESKTOP_SETTINGS_STOP_RECORDING, Tone::Danger)
        } else {
            (words::DESKTOP_SETTINGS_EDIT_KEYBIND, Tone::Ghost)
        };
        let (field, button) = (self.fields[at].clone(), self.buttons[at].clone());
        let edit = self.act(move |voxly, window, cx| {
            if voxly.choosing.recording == Some(action) {
                voxly.save_recorded(cx);
                window.focus(&button, cx);
            } else {
                voxly.record(action);
                window.focus(&field, cx);
            }
            cx.notify();
        });
        let edit = Button::new(look, ("edit", at), say(word, cx), tone, edit)
            .spoken(of(word))
            .focus(&self.buttons[at]);
        let reset = self.act(move |voxly, _, cx| {
            let usual = Shortcuts::default().of(action).cloned();
            voxly.try_shortcuts(action, usual, |all| all.reset(action), cx);
        });
        let label = of(words::DESKTOP_SETTINGS_RESET);
        let reset = IconButton::new(look, ("reset", at), label, icons::REFRESH, reset);
        let audio = matches!(action, Action::PushToTalk | Action::PushToMute).then(|| {
            let open = self.act(|voxly, window, cx| {
                layers::close(&SHORTCUTS.into(), window, cx);
                voxly.open_sound(window, cx);
            });
            let word = words::DESKTOP_SETTINGS_EDIT_AUDIO;
            Button::new(look, ("audio", at), say(word, cx), Tone::Ghost, open).spoken(of(word))
        });
        let field = self.field(look, shown, window, cx);
        let remark = shown.remark.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .min_h(px(37.))
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .child(name)
                    .children(audio),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(field)
                    .children(clear)
                    .child(edit)
                    .child(reset.disabled(is_recording)),
            )
            .children(remark.map(|(text, wrong)| {
                div()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .child(said(look, text, wrong))
            }))
    }

    /// Whoever goes on to anything but the button that stops chooses nothing, and what they
    /// press there is not read.
    fn is_left(&self, window: &Window, cx: &mut App) {
        let _ = self.voxly.update(cx, |voxly, cx| {
            let Some(at) = voxly.choosing.recording.map(|action| action as usize) else {
                return;
            };
            if !self.fields[at].is_focused(window) && !self.buttons[at].is_focused(window) {
                voxly.stop_recording();
                cx.notify();
            }
        });
    }

    /// Escape ends a recording before it closes the dialog.
    fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<Self>) {
        let ended = self.voxly.update(cx, |voxly, cx| {
            let choosing = &mut voxly.choosing;
            let action = choosing.recording;
            let ended = std::mem::take(&mut choosing.escape_is_due) || action.is_some();
            voxly.stop_recording();
            cx.notify();
            ended
        });
        if !ended.unwrap_or_default() {
            return cx.propagate();
        }
        let field = self.fields.iter().position(|it| it.is_focused(window));
        if let Some(at) = field {
            window.focus(&self.buttons[at], cx);
        }
    }
}

impl Render for ShortcutPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let page = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .on_action(cx.listener(Self::dismiss));
        let Some(voxly) = self.voxly.upgrade() else {
            return page;
        };
        let voxly = voxly.read(cx);
        let all = &voxly.sound.settings.now().shortcuts;
        let rows = Action::ALL.map(|action| shown(all, &voxly.choosing, action, cx));
        let hint = quiet(look, say(words::DESKTOP_SETTINGS_SHORTCUT_HINT, cx));
        page.child(hint)
            .children(rows.map(|shown| card(look).child(self.row(look, &shown, window, cx))))
    }
}

impl Voxly {
    /// The other dialog about the same.
    pub(super) fn go_to_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        layers::close(&SOUND.into(), window, cx);
        self.open_shortcuts(window, cx);
    }
}
