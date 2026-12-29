//! What small dialogs hold: a question, one name to fill in, or something with a title.

use std::rc::Rc;

use gpui::{
    AnyView, App, ClickEvent, Context, ElementId, Entity, FocusHandle, FontWeight, Role,
    SharedString, Task, Window, div, prelude::*, px,
};

use super::{
    buttons::{Button, IconButton, Tone},
    field::{Field, Kind, Submitted},
    layers::{self, Layer, Weight},
};
use crate::{
    look::Look,
    settings::{Said, fonts, look, say},
    web::{icons, words},
    words::Word,
};

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// A question's is larger in a larger window.
fn large(window: &Window) -> f32 {
    (f32::from(window.viewport_size().width) * 0.03).clamp(22., 30.)
}

fn title(look: &Look, text: SharedString, size: f32, cx: &App) -> impl IntoElement + use<> {
    div()
        .id("title")
        .role(Role::Heading)
        .aria_label(text.clone())
        .font_family(fonts(cx).heading.clone())
        .font_weight(FontWeight(610.))
        .text_size(px(size))
        .line_height(px((size * 1.25).round()))
        .text_color(look.fg)
        .child(text)
}

fn leave(_: &ClickEvent, window: &mut Window, cx: &mut App) {
    layers::leave(window, cx);
}

fn actions(buttons: impl IntoIterator<Item = Button>) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .justify_end()
        .gap(px(8.))
        .children(buttons)
}

/// Asks before something is done.
#[derive(Clone)]
pub struct Question {
    pub title: Said,
    pub copy: Said,
    pub confirm: Said,
    /// `Danger` for what destroys something.
    pub tone: Tone,
    /// What has to be typed exactly before it can be done.
    pub typed: Option<SharedString>,
    pub act: Act,
}

struct Asking {
    key: ElementId,
    question: Question,
    cancel: FocusHandle,
    typed: Option<Entity<Field>>,
}

impl Question {
    pub fn dialog(self, key: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Layer {
        let key = key.into();
        let name = self.title.clone();
        let asking = cx.new(|cx| {
            let typed = self.typed.as_ref().map(|_| {
                let field =
                    cx.new(|cx| Field::new(Kind::Line, words::COMMON_TYPE_TO_CONFIRM, window, cx));
                cx.subscribe_in(
                    &field,
                    window,
                    |this: &mut Asking, _, _: &Submitted, window, cx| {
                        this.confirm(window, cx);
                    },
                )
                .detach();
                cx.observe(&field, |_, _, cx| cx.notify()).detach();
                field
            });
            Asking {
                key: key.clone(),
                cancel: cx.focus_handle(),
                question: self,
                typed,
            }
        });
        // The safe choice, or else what has to be typed first.
        let first = match &asking.read(cx).typed {
            Some(field) => field.read(cx).handle(),
            None => asking.read(cx).cancel.clone(),
        };
        Layer::dialog(key, name, Weight::Question, asking, cx).first(&first)
    }
}

impl Asking {
    fn sure(&self, cx: &App) -> bool {
        match (&self.typed, &self.question.typed) {
            (Some(field), Some(wanted)) => field.read(cx).text() == wanted.as_ref(),
            _ => true,
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sure(cx) {
            return;
        }
        let (key, act) = (self.key.clone(), self.question.act.clone());
        window.defer(cx, move |window, cx| {
            layers::close(&key, window, cx);
            act(window, cx);
        });
    }
}

impl Render for Asking {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let Question {
            title: name,
            copy,
            confirm,
            tone,
            ..
        } = self.question.clone();
        let cancel = Button::new(
            look,
            "cancel",
            say(words::COMMON_CANCEL, cx),
            Tone::Ghost,
            leave,
        )
        .focus(&self.cancel);
        let confirm = Button::new(
            look,
            "confirm",
            confirm.now(cx),
            tone,
            cx.listener(|this, _, window, cx| this.confirm(window, cx)),
        )
        .disabled(!self.sure(cx));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(title(look, name.now(cx), large(window), cx))
            .child(
                div()
                    .id("copy")
                    .role(Role::Label)
                    .aria_label(copy.now(cx))
                    .child(copy.now(cx)),
            )
            .children(self.typed.clone())
            .child(actions([cancel, confirm]))
    }
}

type Save = Rc<dyn Fn(String, &mut Window, &mut App) -> Task<bool>>;

/// Gives something another name.
#[derive(Clone)]
pub struct Rename {
    pub title: Word,
    pub label: Word,
    pub confirm: Word,
    /// The shortest and longest it can be, as the server counts, and what says so.
    pub length: (usize, usize),
    pub wrong_length: Word,
    /// Whether that is said from the start.
    pub hint: bool,
    pub failed: Word,
    /// Says whether it worked. If so, the dialog closes.
    pub save: Save,
}

struct Renaming {
    key: ElementId,
    rename: Rename,
    field: Entity<Field>,
    error: Option<Word>,
    saving: Option<Task<()>>,
}

impl Rename {
    pub fn dialog(
        self,
        key: impl Into<ElementId>,
        now: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Layer {
        let key = key.into();
        let name = self.title;
        let renaming = cx.new(|cx| {
            let field = cx.new(|cx| {
                let mut field = Field::new(Kind::Line, self.label, window, cx);
                field.set(now, cx);
                field.select_all();
                field
            });
            cx.subscribe_in(
                &field,
                window,
                |this: &mut Renaming, _, _: &Submitted, window, cx| {
                    this.save(window, cx);
                },
            )
            .detach();
            cx.observe(&field, |_, _, cx| cx.notify()).detach();
            Renaming {
                key: key.clone(),
                rename: self,
                field,
                error: None,
                saving: None,
            }
        });
        let first = renaming.read(cx).field.read(cx).handle();
        let this = renaming.downgrade();
        Layer::dialog(key, name, Weight::Question, renaming, cx)
            .first(&first)
            // What was sent cannot be called back.
            .guarded(move |_, cx| {
                this.read_with(cx, |this, _| this.saving.is_none())
                    .unwrap_or(true)
            })
    }
}

impl Renaming {
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.field.read(cx);
        if self.saving.is_some() || field.trimmed() == field.saved() {
            return;
        }
        let name = field.trimmed().to_string();
        let (shortest, longest) = self.rename.length;
        if !(shortest..=longest).contains(&name.encode_utf16().count()) {
            self.error = Some(self.rename.wrong_length);
            return cx.notify();
        }
        self.error = None;
        // The button is about to be disabled, and must not take the focus with it.
        self.field.update(cx, |field, cx| field.focus(window, cx));
        let saved = (self.rename.save)(name, window, cx);
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            let saved = saved.await;
            let key = this.update(cx, |this, cx| {
                this.saving = None;
                this.error = (!saved).then_some(this.rename.failed);
                cx.notify();
                this.key.clone()
            });
            if let Ok(key) = key
                && saved
            {
                let _ = cx.update(|window, cx| layers::close(&key, window, cx));
            }
        }));
        cx.notify();
    }
}

impl Render for Renaming {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let field = self.field.read(cx);
        let same = field.trimmed() == field.saved();
        let saving = self.saving.is_some();
        let cancel = Button::new(
            look,
            "cancel",
            say(words::COMMON_CANCEL, cx),
            Tone::Ghost,
            leave,
        )
        .disabled(saving);
        let confirm = Button::new(
            look,
            "confirm",
            say(self.rename.confirm, cx),
            Tone::Primary,
            cx.listener(|this, _, window, cx| this.save(window, cx)),
        )
        .disabled(saving || same);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(title(
                look,
                say(self.rename.title, cx).into(),
                large(window),
                cx,
            ))
            .child(self.field.clone())
            .child(line(
                look,
                self.error,
                self.rename.hint.then_some(self.rename.wrong_length),
                cx,
            ))
            .child(actions([cancel, confirm]))
    }
}

/// Under a field: what is wrong, or else a hint. It is there before there is anything to
/// say, so nothing jumps.
fn line(
    look: &Look,
    error: Option<Word>,
    hint: Option<Word>,
    cx: &App,
) -> impl IntoElement + use<> {
    let said = error.or(hint).map(|word| say(word, cx));
    div()
        .id("line")
        .min_h(px(18.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(if error.is_some() {
            look.danger
        } else {
            look.muted
        })
        .when_some(said, |line, said| {
            let role = if error.is_some() {
                Role::Alert
            } else {
                Role::Label
            };
            line.role(role).aria_label(said).child(said)
        })
}

/// Something to read or work in, with its title beside a button that closes it.
pub struct Titled {
    title: Said,
    view: AnyView,
    close: FocusHandle,
}

impl Titled {
    pub fn dialog(
        key: impl Into<ElementId>,
        title: impl Into<Said>,
        view: impl Into<AnyView>,
        cx: &mut App,
    ) -> Layer {
        let (title, view) = (title.into(), view.into());
        let name = title.clone();
        let close = cx.focus_handle();
        let first = close.clone();
        let titled = cx.new(|_| Self { title, view, close });
        Layer::dialog(key, name, Weight::Titled, titled, cx).first(&first)
    }
}

impl Render for Titled {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let close = IconButton::new(
            look,
            "close",
            say(words::COMMON_CLOSE, cx),
            icons::CLOSE,
            leave,
        )
        .focus(&self.close);
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(title(look, self.title.now(cx), 17., cx))
                    .child(close),
            )
            .child(self.view.clone())
    }
}
