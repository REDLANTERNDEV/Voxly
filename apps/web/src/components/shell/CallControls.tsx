import { useContext } from "react";
import type { ShellActions, ShellModel } from "../../app/types.js";
import type { TranslationKey } from "../../lib/i18n.js";
import { controlPresentation } from "../../lib/voiceControls.js";
import { CameraIcon, HangUpIcon, HeadsetIcon, MicIcon, MusicIcon, ScreenIcon } from "../ui/Icons.js";
import { ControlButton } from "../ui/Primitives.js";
import { MusicWindowContext } from "./MusicWindow.js";

export type CallControlsProps = Pick<
  ShellModel,
  | "activeVoiceRoomId"
  | "controls"
  | "micLockedByRoom"
  | "microphoneTestActive"
  | "socketState"
  | "t"
  | "user"
  | "voiceModeration"
  | "voiceSnapshots"
> &
  Pick<ShellActions, "onLeaveVoice" | "onToggleControl">;

/**
 * Microphone and headset. The dock keeps these beside the member's name
 * through the whole call, and the full set below includes them, so a lock or an
 * owner's mute cannot show in only one.
 */
export function VoiceToggles(props: CallControlsProps) {
  const micControl = controlPresentation("mic", props.controls);
  const deafenControl = controlPresentation("deafen", props.controls);
  const selfMedia = props.activeVoiceRoomId
    ? props.voiceSnapshots[props.activeVoiceRoomId]?.members.find((member) => member.user.userId === props.user.id)
        ?.media
    : undefined;
  // Hold modes close publication without changing the button's manual-mute action.
  const micOn = props.controls.mic.on && (selfMedia?.mic ?? true);
  return (
    <>
      {props.micLockedByRoom ? (
        <ControlButton label={props.t("room.afkMuted")} active tone="danger" enabled={false} onClick={() => undefined}>
          <MicIcon off />
        </ControlButton>
      ) : props.voiceModeration.muted ? (
        <ControlButton
          label={props.t("member.ownerMuted")}
          active
          tone="danger"
          enabled={false}
          onClick={() => undefined}
        >
          <MicIcon off />
        </ControlButton>
      ) : (
        <ControlButton
          label={props.t(`common.${micControl.action}` as TranslationKey)}
          active={props.controls.mic.on}
          silenced={!micOn}
          tone={micControl.tone}
          enabled={props.controls.mic.enabled && props.socketState === "live"}
          onClick={() => props.onToggleControl("mic")}
        >
          <MicIcon off={!micOn} />
        </ControlButton>
      )}
      {props.voiceModeration.deafened ? (
        <ControlButton
          label={props.t("member.ownerDeafened")}
          active
          tone="danger"
          enabled={false}
          onClick={() => undefined}
        >
          <HeadsetIcon off />
        </ControlButton>
      ) : (
        <ControlButton
          label={props.t(`common.${deafenControl.action}` as TranslationKey)}
          active={props.controls.deafen.on}
          silenced={props.controls.deafen.on}
          tone={deafenControl.tone}
          enabled={props.controls.deafen.enabled && !props.microphoneTestActive && props.socketState === "live"}
          onClick={() => props.onToggleControl("deafen")}
        >
          <HeadsetIcon off={props.controls.deafen.on} />
        </ControlButton>
      )}
    </>
  );
}

/** Opens the Music window, and says while something is playing. */
function MusicButton({ t }: Pick<CallControlsProps, "t">) {
  const music = useContext(MusicWindowContext);
  if (!music) return null;
  const label = music.playing ? `${t("music.title")}, ${t("music.nowPlaying")}` : t("music.title");
  return (
    <button
      className={`icon-btn control-icon is-off music-button ${music.playing ? "is-playing" : ""}`}
      type="button"
      aria-haspopup="dialog"
      aria-expanded={music.open}
      aria-label={label}
      title={label}
      disabled={!music.available}
      onClick={music.onOpen}
    >
      <MusicIcon />
    </button>
  );
}

export function LeaveButton({ t, onLeaveVoice }: Pick<CallControlsProps, "t" | "onLeaveVoice">) {
  return (
    <button
      className="btn btn-danger dock-leave"
      type="button"
      aria-label={t("common.leave")}
      title={t("common.leave")}
      onClick={onLeaveVoice}
    >
      <HangUpIcon />
      <span>{t("common.leave")}</span>
    </button>
  );
}

/** Every call button: the call area, the dock, and the bottom bar on a narrow screen. */
export function CallControls(props: CallControlsProps) {
  const cameraControl = controlPresentation("camera", props.controls);
  const screenControl = controlPresentation("screenShare", props.controls);
  return (
    <>
      <div className="call-toggles">
        <VoiceToggles {...props} />
      </div>
      <ControlButton
        label={props.t(`common.${cameraControl.action}` as TranslationKey)}
        active={props.controls.camera.on}
        tone={cameraControl.tone}
        enabled={props.controls.camera.enabled && props.socketState === "live"}
        onClick={() => props.onToggleControl("camera")}
      >
        <CameraIcon off={!props.controls.camera.on} />
      </ControlButton>
      <ControlButton
        label={props.t(`common.${screenControl.action}` as TranslationKey)}
        active={props.controls.screenShare.on}
        tone={screenControl.tone}
        enabled={props.controls.screenShare.enabled && props.socketState === "live"}
        onClick={() => props.onToggleControl("screenShare")}
      >
        <ScreenIcon off={props.controls.screenShare.on} />
      </ControlButton>
      <MusicButton t={props.t} />
      <LeaveButton t={props.t} onLeaveVoice={props.onLeaveVoice} />
    </>
  );
}
