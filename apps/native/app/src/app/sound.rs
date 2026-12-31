//! How the member wants things to sound: the dialog with their devices, levels and cues, and
//! how loud each other member is.

use gpui::{
    AnyElement, App, Context, Div, ElementId, FontWeight, Role, SharedString, WeakEntity, Window,
    div, prelude::*, px,
};
use voxly_client::{
    CallTrouble, ClientCommand, MicrophoneTest,
    cues::Cue,
    sound::{LOUDEST, SoundSettings, Sounds},
};
use voxly_media::devices::{Device, End, There};

use super::{Voxly, why_not};
use crate::{
    entry::said,
    look::Look,
    parts::{
        Control, Focus,
        buttons::{Button, Tone},
        dialogs::Titled,
        layers,
        menu::{Item, Menu, Row},
        place::Place,
        slider::Slider,
        switches::Toggle,
    },
    settings::{fonts, look, say},
    web::{icons, sounds, words},
    words::{self as own, Word, fill},
};

pub(super) const SOUND: &str = "sound";

/// The web client's file for it.
pub(super) fn cue_file(cue: Cue) -> &'static [u8] {
    match cue {
        Cue::VoiceJoin => sounds::VOICE_JOIN,
        Cue::VoiceLeave => sounds::VOICE_LEAVE,
        Cue::PeerJoin => sounds::VOICE_PEER_JOIN,
        Cue::PeerLeave => sounds::VOICE_PEER_LEAVE,
        Cue::Mute => sounds::MUTE,
        Cue::Unmute => sounds::UNMUTE,
        Cue::Deafen => sounds::DEAFEN,
        Cue::Undeafen => sounds::UNDEAFEN,
        Cue::ShareStart => sounds::SCREEN_SHARE_START,
        Cue::ShareStop => sounds::SCREEN_SHARE_STOP,
        Cue::Message => sounds::MESSAGE,
        Cue::ConnectionLost => sounds::CONNECTION_LOST,
        Cue::ConnectionRestored => sounds::CONNECTION_RESTORED,
    }
}

/// What the window knows about sound at the Installation that is open.
#[derive(Default)]
pub(super) struct Sounding {
    pub settings: Sounds,
    pub test: MicrophoneTest,
    /// What there is to pick from, once the computer has said so.
    there: Option<There>,
    /// The device picked last could not be opened. The one before is still in use.
    not_picked: Option<End>,
}

fn is_testing(test: MicrophoneTest) -> bool {
    matches!(test, MicrophoneTest::Starting | MicrophoneTest::Listening)
}

impl Sounding {
    pub fn is_testing(&self) -> bool {
        is_testing(self.test)
    }

    pub fn listed(&mut self, there: There) {
        self.there = Some(there);
    }

    /// The device that was picked opened, or it did not.
    pub fn tried(&mut self, end: End, opened: bool) {
        if !opened {
            self.not_picked = Some(end);
        } else if self.not_picked == Some(end) {
            self.not_picked = None;
        }
    }
}

impl Voxly {
    /// At once, and for the next time.
    fn change_sound(&mut self, change: impl FnOnce(&mut SoundSettings), cx: &mut Context<Self>) {
        if self.sound.settings.change(change) {
            let now = self.sound.settings.now().clone();
            self.send(ClientCommand::Sound(now));
            cx.notify();
        }
    }

    /// How loud somebody else is here, for the menu of every place that shows them.
    pub(super) fn volume_of(
        voxly: &WeakEntity<Self>,
        user: &str,
        name: &str,
        cx: &App,
    ) -> Option<Row> {
        let entity = voxly.upgrade()?;
        let this = entity.read(cx);
        if this.workspace.account().id == user {
            return None;
        }
        let level = this.sound.settings.now().member(user);
        let label = fill(say(words::VOICE_MEMBER_VOLUME, cx), "nickname", name);
        let (voxly, user) = (voxly.clone(), user.to_owned());
        let range = (level.into(), LOUDEST.into());
        let volume = Row::level("volume", label, range, move |level, _, cx| {
            let _ = voxly.update(cx, |this, cx| {
                this.change_sound(|sound| sound.set_member(&user, percent(level)), cx);
            });
        });
        Some(volume.icon(icons::VOLUME))
    }

    pub(super) fn open_sound(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if layers::is_open(&SOUND.into(), window, cx) {
            return;
        }
        self.sound.there = None;
        self.sound.not_picked = None;
        self.send(ClientCommand::ListDevices(true));
        let voxly = cx.entity();
        let page = cx.new(|cx| {
            cx.observe(&voxly, |_, _, cx| cx.notify()).detach();
            // Whatever closed it.
            cx.on_release(|this: &mut SoundPage, cx| {
                let _ = this.voxly.update(cx, |voxly, _| {
                    voxly.send(ClientCommand::TestMicrophone(false));
                    voxly.send(ClientCommand::ListDevices(false));
                });
            })
            .detach();
            SoundPage {
                voxly: voxly.downgrade(),
                microphone: Place::default(),
                speakers: Place::default(),
            }
        });
        Titled::dialog(SOUND, words::SETTINGS_AUDIO, page, cx)
            .otherwise(&self.account.chip)
            .open(window, cx);
    }
}

fn percent(level: u32) -> u8 {
    level.min(LOUDEST.into()) as u8
}

struct SoundPage {
    voxly: WeakEntity<Voxly>,
    /// The control for the microphone, and below it its choices.
    microphone: Place,
    speakers: Place,
}

/// What differs between the two ends of the sound.
struct Ends {
    key: &'static str,
    name: Word,
    unavailable: Word,
    not_opened: Word,
    /// The one that the settings name.
    of: fn(&mut SoundSettings) -> &mut Option<Device>,
}

const MICROPHONE: Ends = Ends {
    key: "microphone",
    name: words::AUDIO_MICROPHONE,
    unavailable: words::AUDIO_INPUT_UNAVAILABLE,
    not_opened: words::VOICE_ERROR_MICROPHONE_REOPEN,
    of: |sound| &mut sound.microphone,
};
const SPEAKERS: Ends = Ends {
    key: "speakers",
    name: words::AUDIO_OUTPUT,
    unavailable: words::AUDIO_UNAVAILABLE,
    not_opened: words::AUDIO_ERROR_OUTPUT_CHANGE,
    of: |sound| &mut sound.speakers,
};

fn ends(end: End) -> &'static Ends {
    match end {
        End::Microphone => &MICROPHONE,
        End::Speakers => &SPEAKERS,
    }
}

impl Sounding {
    fn picked(&self, end: End) -> Option<&Device> {
        let settings = self.settings.now();
        match end {
            End::Microphone => settings.microphone.as_ref(),
            End::Speakers => settings.speakers.as_ref(),
        }
    }

    fn devices(&self, end: End) -> &[Device] {
        let there = self.there.as_ref();
        there.map_or(&[], |there| match end {
            End::Microphone => &there.microphones,
            End::Speakers => &there.speakers,
        })
    }

    /// The one that was picked is not there. Before the computer has said what is, nothing is
    /// missing.
    fn is_missing(&self, end: End) -> bool {
        let is_there = |picked: &Device| self.devices(end).iter().any(|it| it.id == picked.id);
        self.there.is_some() && self.picked(end).is_some_and(|picked| !is_there(picked))
    }
}

/// One end, as the dialog shows it.
struct Shown {
    end: End,
    picked: Option<SharedString>,
    is_missing: bool,
    is_refused: bool,
}

/// What can be picked: the computer's own choice, everything there is, and what was picked
/// before even if it is gone.
fn choices(voxly: &WeakEntity<Voxly>, end: End, cx: &App) -> Vec<Item> {
    let Some(entity) = voxly.upgrade() else {
        return Vec::new();
    };
    let sound = &entity.read(cx).sound;
    let picked = sound.picked(end);
    let choice = |id: String, name: SharedString, device: Option<Device>| {
        let voxly = voxly.clone();
        let is_picked = picked.map(|it| &it.id) == device.as_ref().map(|it| &it.id);
        Row::act(id, name, move |_, cx| {
            let _ = voxly.update(cx, |voxly, cx| {
                voxly.sound.not_picked = None;
                voxly.change_sound(|sound| *(ends(end).of)(sound) = device.clone(), cx);
            });
        })
        .picked(is_picked)
    };
    let default = say(words::AUDIO_SYSTEM_DEFAULT, cx).into();
    let mut rows = vec![choice("default".into(), default, None).into()];
    if let Some(gone) = picked.filter(|_| sound.is_missing(end)) {
        let row = choice("gone".into(), gone.name.clone().into(), Some(gone.clone()));
        rows.push(
            row.detail(say(ends(end).unavailable, cx))
                .disabled(true)
                .into(),
        );
    }
    rows.extend(sound.devices(end).iter().map(|device| {
        let (id, name) = (format!("device-{}", device.id), device.name.clone().into());
        choice(id, name, Some(device.clone())).into()
    }));
    rows
}

fn quiet(look: &Look, word: Word, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(look.muted)
        .child(say(word, cx))
}

fn heading(word: Word, cx: &App) -> impl IntoElement {
    let text = say(word, cx);
    div()
        .id(text)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(text)
        .font_family(fonts(cx).heading.clone())
        .font_weight(FontWeight(610.))
        .text_size(px(15.))
        .line_height(px(22.))
        .child(text)
}

fn part(look: &Look) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .p(px(14.))
        .rounded(px(10.))
        .bg(look.bg)
}

impl SoundPage {
    /// Changes the settings from a control of this dialog.
    fn change<T: 'static>(
        &self,
        change: impl Fn(&mut SoundSettings, T) + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let voxly = self.voxly.clone();
        move |value, _, cx| {
            let _ = voxly.update(cx, |voxly, cx| {
                voxly.change_sound(|sound| change(sound, value), cx);
            });
        }
    }

    fn level(
        &self,
        look: &'static Look,
        (id, name): (&'static str, Word),
        (value, most): (u8, u8),
        change: impl Fn(&mut SoundSettings, u8) + 'static,
        cx: &App,
    ) -> Slider {
        let change = self.change(move |sound, level| change(sound, percent(level)));
        Slider::new(look, id, say(name, cx), value.into(), most.into(), change)
    }

    fn switch(
        &self,
        look: &'static Look,
        (id, name, hint): (&'static str, Word, Option<Word>),
        on: bool,
        change: impl Fn(&mut SoundSettings, bool) + 'static,
        cx: &App,
    ) -> impl IntoElement {
        let change = self.change(change);
        let turn = move |on: &bool, window: &mut Window, cx: &mut App| change(*on, window, cx);
        let name = say(name, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .child(name)
                    .child(Toggle::switch(look, id, name, on, turn)),
            )
            .children(hint.map(|hint| quiet(look, hint, cx)))
    }

    /// The device in use, and a press for the others.
    fn device(
        &self,
        look: &'static Look,
        shown: Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let end = shown.end;
        let ends = ends(end);
        let place = match end {
            End::Microphone => &self.microphone,
            End::Speakers => &self.speakers,
        };
        let default = say(words::AUDIO_SYSTEM_DEFAULT, cx);
        let picked = shown.picked.unwrap_or(default.into());
        let missing = shown.is_missing.then(|| say(ends.unavailable, cx));
        let key = ElementId::from(format!("{}-choices", ends.key));
        let is_open = layers::is_open(&key, window, cx);
        let value = match missing {
            Some(missing) => format!("{picked}, {missing}").into(),
            None => picked.clone(),
        };
        let open = {
            let (voxly, place) = (self.voxly.clone(), place.clone());
            move |window: &mut Window, cx: &mut App| {
                let voxly = voxly.clone();
                let rows = move |cx: &App| choices(&voxly, end, cx);
                Menu::open_choices(key.clone(), ends.name, place.clone(), rows, window, cx);
            }
        };
        let control = Control {
            look,
            id: ends.key.into(),
            role: Role::Button,
            name: say(ends.name, cx).into(),
            radius: 6.,
            border: 1.,
            disabled: false,
            focus: Focus::Button,
            handle: None,
        };
        let control = control
            .build(window, cx)
            .aria_description(value)
            .aria_expanded(is_open)
            .min_h(px(42.))
            .px(px(12.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .border_color(look.border)
            .bg(look.field)
            .hover(|style| style.border_color(look.border_strong))
            .text_size(px(14.))
            .line_height(px(21.))
            .child(place.mark())
            .child(div().min_w_0().truncate().child(picked))
            .child(icons::CHEVRON_DOWN.draw(14., look.muted))
            .on_click(move |_, window, cx| open(window, cx));
        let wrong = shown.is_refused.then_some(ends.not_opened);
        let missing = missing.map(|text| said(look, text.into(), false));
        let wrong = wrong.map(|word| said(look, say(word, cx).into(), true));
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .text_size(px(12.))
            .line_height(px(18.))
            .child(control)
            .children(missing)
            .children(wrong)
            .into_any_element()
    }

    fn test(&self, look: &'static Look, test: MicrophoneTest, cx: &App) -> impl IntoElement {
        let is_on = is_testing(test);
        let (word, tone) = if is_on {
            (words::AUDIO_STOP_TEST, Tone::Danger)
        } else {
            (words::AUDIO_START_TEST, Tone::Ghost)
        };
        let voxly = self.voxly.clone();
        let button = Button::new(look, "test", say(word, cx), tone, move |_, _, cx| {
            let _ = voxly.update(cx, |voxly, _| {
                voxly.send(ClientCommand::TestMicrophone(!is_on));
            });
        });
        let failed = match test {
            MicrophoneTest::Failed(why) => {
                let title = say(words::AUDIO_MICROPHONE_TEST_ERROR_TITLE, cx);
                let why = say(why_not(CallTrouble::Microphone(why)), cx);
                Some(said(look, format!("{title}. {why}").into(), true))
            }
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(button)
            .child(quiet(look, words::AUDIO_TEST_HINT, cx))
            .children(failed)
    }
}

impl Render for SoundPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let page = div().flex().flex_col().gap(px(10.));
        let Some(voxly) = self.voxly.upgrade() else {
            return page;
        };
        let sound = &voxly.read(cx).sound;
        let (now, test) = (sound.settings.now().clone(), sound.test);
        let [microphone, speakers] = [End::Microphone, End::Speakers].map(|end| Shown {
            end,
            picked: sound.picked(end).map(|device| device.name.clone().into()),
            is_missing: sound.is_missing(end),
            is_refused: sound.not_picked == Some(end),
        });
        let microphone = self.device(look, microphone, window, cx);
        let speakers = self.device(look, speakers, window, cx);

        let name = ("input", words::AUDIO_INPUT_VOLUME);
        let input = self.level(look, name, (now.input, LOUDEST), |it, to| it.input = to, cx);
        let name = ("output", words::AUDIO_OUTPUT_VOLUME);
        let output = self.level(
            look,
            name,
            (now.output, LOUDEST),
            |it, to| it.output = to,
            cx,
        );
        let hint = Some(own::NOISE_SUPPRESSION_HINT);
        let name = ("noise", words::AUDIO_NOISE_SUPPRESSION, hint);
        let is_on = now.suppresses_noise;
        let noise = self.switch(look, name, is_on, |it, on| it.suppresses_noise = on, cx);

        let cues = now.cues;
        let hint = Some(words::AUDIO_NOTIFICATION_SOUNDS_HINT);
        let name = ("cues", words::AUDIO_NOTIFICATION_SOUNDS, hint);
        let all = self.switch(look, name, cues.on, |it, on| it.cues.on = on, cx);
        let each = cues.on.then(|| {
            let name = ("cue-level", words::AUDIO_NOTIFICATION_VOLUME);
            let level = (cues.level, 100);
            let level = self.level(look, name, level, |it, to| it.cues.level = to, cx);
            let name = ("voice-cues", words::AUDIO_NOTIFICATION_VOICE, None);
            let voice = self.switch(look, name, cues.voice, |it, on| it.cues.voice = on, cx);
            let name = ("message-cues", words::AUDIO_NOTIFICATION_MESSAGE, None);
            let on = cues.messages;
            let messages = self.switch(look, name, on, |it, on| it.cues.messages = on, cx);
            let name = (
                "connection-cues",
                words::AUDIO_NOTIFICATION_CONNECTION,
                None,
            );
            let on = cues.connection;
            let connection = self.switch(look, name, on, |it, on| it.cues.connection = on, cx);
            [
                level.into_any_element(),
                voice.into_any_element(),
                messages.into_any_element(),
                connection.into_any_element(),
            ]
        });

        page.child(heading(words::AUDIO_MICROPHONE, cx))
            .child(
                part(look)
                    .child(microphone)
                    .child(input)
                    .child(noise)
                    .child(self.test(look, test, cx)),
            )
            .child(heading(words::AUDIO_OUTPUT, cx))
            .child(part(look).child(speakers).child(output))
            .child(heading(words::AUDIO_NOTIFICATION_SOUNDS, cx))
            .child(part(look).child(all).children(each.into_iter().flatten()))
    }
}
