//! The member's own microphone and headset in a call: what they want, what an owner or the
//! channel allows, and so what is sent at every instant.
//!
//! What the member wants is kept once, and never overwritten by a lock. Whatever locks the
//! microphone also refuses to change that wish, so lifting the lock restores what was there.

use voxly_contract::voice::{VoiceMediaState, VoiceModerationState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Microphone {
    /// Not in use. Only pressing for it opens one.
    #[default]
    Closed,
    Live,
    /// It was live and is gone. It returns by itself, to what the member had.
    Lost,
}

/// What came of the wish to be heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmuted {
    Now,
    /// A microphone has to be opened first.
    Opening,
    /// Something locks it, or nothing would change.
    Refused,
}

#[derive(Clone, Debug, Default)]
pub struct Controls {
    /// The member wants to be heard. Kept while something else silences them.
    on: bool,
    microphone: Microphone,
    /// Pressed for, and not open yet.
    opening: bool,
    deafened: bool,
    moderation: VoiceModerationState,
    /// In the AFK room nobody is heard.
    locked: bool,
    /// The server has let the member in.
    entered: bool,
}

impl Controls {
    /// On the way into a call. A microphone that is wanted has to be opened first.
    pub fn joining(heard: bool, deafened: bool) -> Self {
        Self {
            opening: heard,
            deafened,
            ..Self::default()
        }
    }

    /// Into another channel that the member picked: a new call, with the same microphone.
    pub fn switching(&self) -> Self {
        let is_live = self.microphone == Microphone::Live;
        Self {
            on: is_live,
            microphone: if is_live {
                Microphone::Live
            } else {
                Microphone::Closed
            },
            opening: !is_live,
            moderation: self.moderation.clone(),
            ..Self::default()
        }
    }

    /// Into another channel without having picked it: everything stays as the member had it.
    /// One they were not heard with is closed.
    pub fn moving(&self, locked: bool) -> Self {
        let on = self.on && self.microphone == Microphone::Live && !locked;
        Self {
            on,
            microphone: if on {
                Microphone::Live
            } else {
                Microphone::Closed
            },
            opening: self.opening && !locked,
            deafened: self.deafened,
            moderation: self.moderation.clone(),
            locked,
            entered: false,
        }
    }

    /// The server let the member in, or back in.
    pub fn entered(&mut self, moderation: &VoiceModerationState, locked: bool) {
        self.entered = true;
        self.lock_room(locked);
        self.moderate(moderation);
    }

    /// Whether the microphone may be sent at this instant, unless a shortcut is held or has to
    /// be. See `Holds`.
    pub fn is_heard(&self) -> bool {
        self.entered && self.media().mic
    }

    pub fn hears_members(&self) -> bool {
        !self.deafened && !self.moderation.deafened
    }

    /// What everybody else is told.
    pub fn media(&self) -> VoiceMediaState {
        VoiceMediaState {
            mic: self.on && self.microphone == Microphone::Live && !self.is_silenced(),
            deafened: self.deafened,
            ..VoiceMediaState::default()
        }
    }

    /// For a microphone that is gone, and comes back by itself.
    pub fn is_waiting(&self) -> bool {
        self.microphone == Microphone::Lost
    }

    /// Whether the device is to be open, or to be waited for.
    pub fn uses_microphone(&self) -> bool {
        self.opening || self.microphone != Microphone::Closed
    }

    /// Whether it can be turned on without opening one.
    pub fn is_live(&self) -> bool {
        self.microphone == Microphone::Live
    }

    pub fn is_opening(&self) -> bool {
        self.opening
    }

    pub fn is_deafened(&self) -> bool {
        self.deafened
    }

    pub fn moderation(&self) -> &VoiceModerationState {
        &self.moderation
    }

    pub fn is_locked_by_room(&self) -> bool {
        self.locked
    }

    fn is_silenced(&self) -> bool {
        self.deafened || self.moderation.muted || self.locked
    }

    /// Says whether it changed anything.
    pub fn mute(&mut self) -> bool {
        if self.is_silenced() {
            return false;
        }
        let was_opening = std::mem::take(&mut self.opening);
        std::mem::take(&mut self.on) || was_opening
    }

    pub fn unmute(&mut self) -> Unmuted {
        if self.is_silenced() || self.opening {
            return Unmuted::Refused;
        }
        if self.microphone != Microphone::Live {
            self.opening = true;
            return Unmuted::Opening;
        }
        if std::mem::replace(&mut self.on, true) {
            Unmuted::Refused
        } else {
            Unmuted::Now
        }
    }

    /// Says whether it changed anything. It never opens a microphone.
    pub fn deafen(&mut self, deafened: bool) -> bool {
        if self.deafened == deafened || (!deafened && self.moderation.deafened) {
            return false;
        }
        self.deafened = deafened;
        self.opening &= !deafened;
        true
    }

    /// The server did not take it.
    pub fn undo_deafen(&mut self) {
        self.deafened = false;
    }

    /// What an owner decided, by the server's word alone.
    pub fn moderate(&mut self, moderation: &VoiceModerationState) {
        self.moderation = moderation.clone();
        self.opening &= !moderation.muted;
    }

    /// Whether this is the AFK room. Leaving it, or a changed setting, makes nobody heard.
    pub fn lock_room(&mut self, locked: bool) {
        self.locked = locked;
        if locked {
            self.on = false;
            self.opening = false;
            self.microphone = Microphone::Closed;
        }
    }

    /// One that is no longer wanted is not used, which closes it.
    pub fn opened(&mut self) {
        if std::mem::take(&mut self.opening) {
            self.on = true;
        } else if self.microphone == Microphone::Closed {
            return;
        }
        self.microphone = Microphone::Live;
    }

    pub fn not_opened(&mut self) {
        self.opening = false;
    }

    pub fn lost(&mut self) {
        if self.microphone == Microphone::Live {
            self.microphone = Microphone::Lost;
        }
    }

    /// The server's answer to what it was told last. `asked` says whether that was that the
    /// member is heard: with push to talk they mostly are not, and did not mute themselves.
    pub fn answered(
        &mut self,
        asked: bool,
        media: &VoiceMediaState,
        moderation: &VoiceModerationState,
    ) {
        self.moderate(moderation);
        self.deafened = media.deafened;
        if asked && self.media().mic && !media.mic {
            self.on = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn muted(muted: bool) -> VoiceModerationState {
        VoiceModerationState {
            muted,
            deafened: false,
        }
    }

    /// In a call with a live microphone, as after an ordinary join.
    fn talking() -> Controls {
        let mut controls = Controls::joining(true, false);
        controls.opened();
        controls.entered(&VoiceModerationState::default(), false);
        controls
    }

    #[test]
    fn nobody_hears_the_member_before_the_server_let_them_in() {
        let mut controls = Controls::joining(true, false);
        controls.opened();
        assert!(!controls.is_heard());
        controls.entered(&VoiceModerationState::default(), false);
        assert!(controls.is_heard());
    }

    #[test]
    fn deafening_silences_the_microphone_and_undeafening_restores_it() {
        let mut controls = talking();
        assert!(controls.deafen(true));
        assert!(!controls.is_heard() && !controls.hears_members());
        assert!(!controls.deafen(true), "nothing changed");
        assert!(controls.deafen(false));
        assert!(controls.is_heard() && controls.hears_members());

        controls.mute();
        controls.deafen(true);
        controls.deafen(false);
        assert!(!controls.is_heard(), "muted before, muted after");
    }

    #[test]
    fn undeafening_never_opens_a_microphone() {
        let mut controls = Controls::joining(false, false);
        controls.entered(&VoiceModerationState::default(), false);
        controls.deafen(true);
        controls.deafen(false);
        assert_eq!(controls.microphone, Microphone::Closed);
        assert!(!controls.is_heard());

        // One that was unplugged meanwhile is not restored by it either.
        let mut controls = talking();
        controls.deafen(true);
        controls.lost();
        controls.deafen(false);
        assert_eq!(controls.microphone, Microphone::Lost);
        assert!(!controls.is_heard());
    }

    #[test]
    fn a_locked_microphone_cannot_be_turned_and_comes_back_as_it_was() {
        let mut controls = talking();
        controls.moderate(&muted(true));
        assert!(!controls.is_heard());
        assert_eq!(controls.unmute(), Unmuted::Refused);
        assert!(!controls.mute());
        controls.moderate(&muted(false));
        assert!(controls.is_heard());

        controls.mute();
        controls.moderate(&muted(true));
        controls.moderate(&muted(false));
        assert!(!controls.is_heard());
        assert_eq!(controls.unmute(), Unmuted::Now);

        controls.deafen(true);
        assert_eq!(controls.unmute(), Unmuted::Refused);
        assert!(!controls.mute());
    }

    #[test]
    fn undeafening_under_an_owners_mute_restores_nothing_until_it_is_lifted() {
        let mut controls = talking();
        controls.moderate(&muted(true));
        controls.deafen(true);
        controls.deafen(false);
        assert!(!controls.is_heard());
        controls.moderate(&muted(false));
        assert!(controls.is_heard());

        controls.deafen(true);
        controls.moderate(&muted(true));
        controls.moderate(&muted(false));
        assert!(!controls.is_heard(), "still deafened");
    }

    #[test]
    fn an_owners_deafen_leaves_the_members_own_controls_alone() {
        let mut controls = talking();
        let deafened = VoiceModerationState {
            muted: false,
            deafened: true,
        };
        controls.moderate(&deafened);
        assert!(controls.is_heard() && !controls.hears_members());
        assert!(!controls.is_deafened());
        assert!(!controls.deafen(false));
        controls.moderate(&VoiceModerationState::default());
        assert!(controls.hears_members());

        controls.deafen(true);
        controls.moderate(&deafened);
        assert!(
            !controls.deafen(false),
            "an owner's deafen is not the member's to end"
        );
        assert!(controls.is_deafened());
    }

    #[test]
    fn a_lost_microphone_comes_back_with_what_the_member_had() {
        let mut controls = talking();
        controls.lost();
        assert!(!controls.is_heard() && !controls.media().mic);
        controls.opened();
        assert!(controls.is_heard());

        controls.mute();
        controls.lost();
        controls.opened();
        assert!(!controls.is_heard());

        // Whatever locked it meanwhile still does.
        controls.unmute();
        controls.moderate(&muted(true));
        controls.lost();
        controls.opened();
        assert!(!controls.is_heard());
        controls.moderate(&muted(false));
        assert!(controls.is_heard());
    }

    #[test]
    fn a_closed_microphone_goes_live_once_it_has_opened() {
        let mut controls = Controls::joining(false, false);
        controls.entered(&VoiceModerationState::default(), false);
        assert_eq!(controls.unmute(), Unmuted::Opening);
        assert!(!controls.media().mic && !controls.is_heard());
        assert_eq!(controls.unmute(), Unmuted::Refused, "one is enough");
        controls.opened();
        assert!(controls.uses_microphone());
        assert!(controls.media().mic && controls.is_heard());
    }

    /// What was pressed for no longer holds, so the microphone closes again.
    #[test]
    fn one_that_opens_too_late_is_not_kept() {
        let too_late: [fn(&mut Controls); 4] = [
            |controls| assert!(controls.deafen(true)),
            |controls| controls.moderate(&muted(true)),
            |controls| controls.lock_room(true),
            |controls| assert!(controls.mute()),
        ];
        for change in too_late {
            let mut controls = Controls::joining(false, false);
            controls.entered(&VoiceModerationState::default(), false);
            controls.unmute();
            change(&mut controls);
            controls.opened();
            assert!(!controls.uses_microphone());
            assert_eq!(controls.microphone, Microphone::Closed);
            controls.deafen(false);
            controls.moderate(&muted(false));
            controls.lock_room(false);
            assert!(!controls.is_heard());
        }
    }

    #[test]
    fn one_that_does_not_open_leaves_the_member_muted() {
        let mut controls = Controls::joining(true, false);
        controls.not_opened();
        controls.entered(&VoiceModerationState::default(), false);
        assert!(!controls.media().mic && !controls.is_heard());
        assert_eq!(controls.unmute(), Unmuted::Opening, "it can be tried again");
        controls.not_opened();
        assert!(!controls.is_heard());
    }

    #[test]
    fn the_afk_channel_turns_the_microphone_off_for_good() {
        let mut controls = talking();
        controls.lock_room(true);
        assert!(!controls.is_heard() && !controls.media().mic);
        assert_eq!(controls.unmute(), Unmuted::Refused);
        controls.lock_room(false);
        assert!(!controls.is_heard(), "nobody goes live by a setting");

        let mut moved = talking().moving(true);
        assert!(!moved.media().mic);
        moved.entered(&VoiceModerationState::default(), true);
        assert!(!moved.is_heard());
        assert_eq!(moved.microphone, Microphone::Closed);
    }

    #[test]
    fn a_move_keeps_mute_and_deafen_and_what_lies_under_an_owners_mute() {
        let same = |controls: &Controls| {
            let mut moved = controls.moving(false);
            moved.entered(&controls.moderation, false);
            moved
        };
        assert!(same(&talking()).is_heard());

        let mut controls = talking();
        controls.mute();
        assert!(!same(&controls).is_heard());

        let mut controls = talking();
        controls.deafen(true);
        let mut moved = same(&controls);
        assert!(moved.is_deafened() && !moved.is_heard());
        moved.deafen(false);
        assert!(moved.is_heard());

        let mut controls = talking();
        controls.moderate(&muted(true));
        let mut moved = same(&controls);
        assert!(!moved.is_heard());
        moved.moderate(&muted(false));
        assert!(moved.is_heard());

        // A microphone that is gone does not come back in the next channel.
        let mut controls = talking();
        controls.lost();
        assert!(!same(&controls).media().mic);
        assert_eq!(same(&controls).microphone, Microphone::Closed);
    }

    #[test]
    fn a_deafen_the_server_did_not_take_is_undone_whole() {
        let mut controls = talking();
        controls.deafen(true);
        controls.undo_deafen();
        assert!(!controls.is_deafened() && controls.is_heard());

        // The other way round it stays deafened, and the wish survives.
        controls.deafen(true);
        assert!(controls.is_deafened() && !controls.is_heard());
        controls.deafen(false);
        assert!(controls.is_heard());

        // A later word of the owner stays.
        controls.deafen(true);
        controls.moderate(&muted(true));
        controls.undo_deafen();
        assert!(!controls.is_heard());
    }

    #[test]
    fn the_servers_answer_decides() {
        let mut controls = talking();
        let mut media = controls.media();
        media.deafened = true;
        controls.answered(true, &media, &VoiceModerationState::default());
        assert!(controls.is_deafened() && !controls.is_heard());

        // Off without a reason this side knows: the channel closed it.
        let mut controls = talking();
        let mut media = controls.media();
        media.mic = false;
        controls.answered(true, &media, &VoiceModerationState::default());
        assert!(!controls.is_heard() && !controls.media().mic);

        // Nobody asked for more, so nothing was refused.
        let mut controls = talking();
        controls.answered(false, &media, &VoiceModerationState::default());
        assert!(controls.is_heard());

        // With a reason it is that reason's, and what the member wants stays.
        let mut controls = talking();
        controls.answered(true, &media, &muted(true));
        controls.moderate(&muted(false));
        assert!(controls.is_heard());
    }

    /// Every way a call can go, step by step, against the three promises: an owner's mute
    /// holds at every instant, so does deafen, and only pressing for it opens a microphone.
    #[test]
    fn no_order_of_events_breaks_a_promise() {
        let mut seed = 7_u32;
        let mut random = move |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % below
        };
        let mut heard = 0;
        for _ in 0..4000 {
            let mut controls = talking();
            // What the server last said, and what the member last did, kept apart from it.
            let (mut owner, mut deafened, mut asked) = (false, false, false);
            for _ in 0..24 {
                let before = controls.microphone;
                let step = random(13);
                let answers_a_press = step == 9 && asked;
                match step {
                    0 => drop(controls.mute()),
                    1 => asked = controls.unmute() == Unmuted::Opening || asked,
                    2 | 3 => {
                        controls.deafen(true);
                        deafened = true;
                    }
                    4 | 5 => {
                        controls.deafen(false);
                        deafened = false;
                        assert_eq!(controls.microphone, before);
                    }
                    6 => {
                        owner = true;
                        controls.moderate(&muted(true));
                    }
                    7 => {
                        owner = false;
                        controls.moderate(&muted(false));
                    }
                    8 => controls.lost(),
                    9 if before == Microphone::Lost || asked => {
                        controls.opened();
                        asked = false;
                    }
                    // A return after an outage, and a move.
                    10 => controls.entered(&muted(owner), false),
                    11 => {
                        controls = controls.moving(false);
                        assert!(!controls.is_heard() || !owner);
                        controls.entered(&muted(owner), false);
                    }
                    12 => {
                        let media = controls.media();
                        controls.answered(true, &media, &muted(owner));
                    }
                    _ => {}
                }
                assert!(!controls.is_heard() || (!owner && !deafened));
                assert_eq!(controls.is_heard(), controls.media().mic);
                if before == Microphone::Closed && controls.microphone == Microphone::Live {
                    assert!(answers_a_press, "only pressing for it opens one");
                }
                heard += u32::from(controls.is_heard());
            }
        }
        assert!(
            heard > 10_000,
            "the member has to be heard at times: {heard}"
        );
    }
}
