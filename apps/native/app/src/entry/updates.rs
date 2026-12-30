//! What Home says about updates, and what the member can do about them.

use gpui::{AnyElement, Context, Role, SharedString, div, prelude::*, px};
use voxly_client::updates::{Phase, Version};

use super::{Entry, Outcome, card, heading, quiet};
use crate::{
    look::Look,
    parts::buttons::{Button, Tone},
    settings::say,
    update::{self, Updates},
    words::{self as own, Word, fill},
};

impl Entry {
    /// None where this program cannot be updated.
    pub(super) fn updates(
        &self,
        look: &'static Look,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let updates = self.updates.read(cx);
        if !updates.are_possible() {
            return None;
        }
        let phase = updates.state().phase;
        let (sentence, wrong) = updates.sentence(cx);
        let sentence = SharedString::from(sentence);
        let version = Version::own().to_string();
        let version = fill(say(own::THIS_VERSION, cx), "version", &version);
        let press = |id, word: Word, tone, act: fn(&mut Updates)| {
            let press = cx.listener(move |this, _, _, cx| this.updates.update(cx, |it, _| act(it)));
            Button::new(look, id, say(word, cx), tone, press)
        };
        let look_again = || {
            let word = own::CHECK_FOR_UPDATES;
            press("look", word, Tone::Ghost, Updates::look)
        };
        let buttons = match phase {
            Phase::Idle | Phase::Current | Phase::Failed => vec![look_again()],
            Phase::Checking => vec![look_again().disabled(true)],
            Phase::Available => vec![
                press("fetch", own::UPDATE_DOWNLOAD, Tone::Primary, Updates::fetch),
                look_again(),
            ],
            Phase::Downloading { .. } => {
                vec![press("stop", own::UPDATE_STOP, Tone::Ghost, |updates| {
                    updates.cancel();
                })]
            }
            Phase::Ready | Phase::Installing => {
                let installing = phase == Phase::Installing;
                let install = cx.listener(|_, _, _, cx| cx.emit(Outcome::Update));
                let word = say(own::UPDATE_INSTALL, cx);
                let discard = press("discard", own::UPDATE_DISCARD, Tone::Ghost, |updates| {
                    updates.cancel();
                });
                vec![
                    Button::new(look, "install", word, Tone::Primary, install).disabled(installing),
                    discard.disabled(installing),
                ]
            }
        };
        let percent = match phase {
            Phase::Downloading { percent } => Some(update::bar(look, percent, cx)),
            _ => None,
        };
        let said = div()
            .id("update-state")
            .role(if wrong { Role::Alert } else { Role::Status })
            .aria_label(sentence.clone())
            .when(wrong, |line| line.text_color(look.danger))
            .child(sentence);
        let buttons = div().flex().flex_wrap().gap(px(10.)).children(buttons);
        let card = card(look)
            .child(heading(own::UPDATES, 2, cx))
            .child(quiet(look, version))
            .child(said)
            .children(percent)
            .child(buttons);
        Some(card.into_any_element())
    }
}
