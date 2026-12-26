import type { VoiceMediaState, VoiceModerationState } from "@voxly/shared";
import type { ReactNode, Ref } from "react";
import type { Translate } from "../../app/types.js";
import {
  CameraIcon,
  MaximizeIcon,
  MinimizeIcon,
  ScreenIcon,
  UsersIcon,
  VolumeIcon
} from "../../components/ui/Icons.js";
import { VolumeControl } from "../../components/ui/Primitives.js";
import { StreamActions } from "./StreamActions.js";
import {
  RecoveringScreenVideo,
  RemoteVideo,
  ScreenConnectionWarning,
  VoiceStatusBadges,
  type StageSource
} from "./VoicePresentation.js";

/**
 * One live picture, small in the grid or enlarged on the stage.
 *
 * Both sizes are this one element in one keyed list, so enlarging a stream
 * moves nothing and never interrupts it.
 */
export function StreamTile({
  source,
  selected,
  watched,
  enlarged,
  fullscreen,
  peopleHidden,
  disabled,
  retryDisabled,
  media,
  moderation,
  volume,
  callBar,
  buttonRef,
  onActivate,
  onRetry,
  onUnwatch,
  onVolume,
  onToggleFullscreen,
  onTogglePeople,
  t
}: {
  source: StageSource;
  selected: boolean;
  watched: boolean;
  enlarged: boolean;
  fullscreen: boolean;
  peopleHidden: boolean;
  disabled: boolean;
  /** Retry asks the publisher again, which needs a live connection. */
  retryDisabled: boolean;
  media: VoiceMediaState | undefined;
  moderation: VoiceModerationState | undefined;
  /** Absent when the stream carries no audio. */
  volume?: number;
  /** The call's controls, while fullscreen has covered every other copy. */
  callBar?: ReactNode;
  buttonRef: Ref<HTMLButtonElement>;
  onActivate(): void;
  onRetry?(): void;
  onUnwatch(): void;
  onVolume(value: number): void;
  /** Absent where the browser has no fullscreen to offer. */
  onToggleFullscreen?(): void;
  onTogglePeople(): void;
  t: Translate;
}) {
  const isScreen = source.kind === "screen";
  const failed = selected && source.connectionStatus === "failed";
  const unwatched = isScreen && !source.ownerIsLocal && !selected;
  const nickname = source.ownerName;
  // A share this Account is making from another Device: nothing of it is here.
  const elsewhere = isScreen && source.ownerIsLocal && !source.stream;
  const label = unwatched
    ? `${t("voice.watchStream")} — ${nickname}`
    : fullscreen
      ? t("common.exitFullscreen")
      : t(enlarged ? "voice.removeFromStage" : "voice.addToStage", { nickname });
  return (
    <StreamActions name={nickname} watched={watched} volume={volume} onVolume={onVolume} onUnwatch={onUnwatch} t={t}>
      {(menuTrigger) => (
        <>
          <button
            className="voice-stream-watch"
            ref={buttonRef}
            type="button"
            disabled={disabled}
            onClick={onActivate}
            aria-pressed={enlarged}
            aria-label={label}
          >
            {unwatched ? (
              <>
                <span className="stream-unwatched-background" aria-hidden="true" />
                <span className="stream-watch-label">{t("voice.watchStream")}</span>
              </>
            ) : elsewhere ? (
              <span className="stream-unwatched-background" aria-hidden="true" />
            ) : isScreen && !source.ownerIsLocal ? (
              <RecoveringScreenVideo
                stream={source.stream}
                connectionStatus={source.connectionStatus}
                onPlaybackReady={source.onPlaybackReady}
                t={t}
              />
            ) : source.stream ? (
              <RemoteVideo stream={source.stream} muted />
            ) : (
              <span className="stream-tile-notice">{t("voice.connecting")}</span>
            )}
          </button>
          {failed && onRetry ? (
            <button className="stream-tile-notice is-action" type="button" disabled={retryDisabled} onClick={onRetry}>
              {t("voice.retry")}
            </button>
          ) : null}
          <div className="stream-tile-badges">
            {source.connectionWarning ? <ScreenConnectionWarning t={t} /> : null}
            {source.height && !unwatched && !failed ? (
              <span
                className="stream-tile-badge"
                role="img"
                aria-label={t("voice.streamQuality", { height: source.height })}
              >
                {source.height}p
              </span>
            ) : null}
            {isScreen ? <span className="stream-tile-badge is-live">{t("common.live")}</span> : null}
          </div>
          <div className="stream-tile-footer">
            <span className="voice-tile-caption">
              {isScreen ? <ScreenIcon off={false} /> : <CameraIcon off={false} />}
              <strong>{nickname}</strong>
              <VoiceStatusBadges media={media} moderation={moderation} t={t} showVisual={false} />
            </span>
            {callBar}
            <div className="stream-tile-controls">
              {enlarged && isScreen && !source.ownerIsLocal ? (
                volume === undefined ? (
                  <button
                    className="icon-btn screen-audio-unavailable"
                    type="button"
                    disabled
                    aria-label={t("voice.noScreenAudio")}
                    title={t("voice.noScreenAudio")}
                  >
                    <VolumeIcon />
                  </button>
                ) : (
                  <details className="volume-popover stage-volume">
                    <summary aria-label={t("voice.screenVolume")} title={t("voice.screenVolume")}>
                      <VolumeIcon />
                    </summary>
                    <VolumeControl label={t("voice.screenVolume")} value={volume} onChange={onVolume} />
                  </details>
                )
              ) : null}
              {enlarged ? (
                <>
                  <button
                    className="icon-btn"
                    type="button"
                    onClick={onTogglePeople}
                    aria-pressed={peopleHidden}
                    aria-label={t("voice.hidePeople")}
                    title={t(peopleHidden ? "voice.showPeople" : "voice.hidePeople")}
                  >
                    <UsersIcon />
                  </button>
                  {onToggleFullscreen ? (
                    <button
                      className="icon-btn"
                      type="button"
                      onClick={onToggleFullscreen}
                      aria-label={t(fullscreen ? "common.exitFullscreen" : "common.fullscreen")}
                      title={t(fullscreen ? "common.exitFullscreen" : "common.fullscreen")}
                    >
                      {fullscreen ? <MinimizeIcon /> : <MaximizeIcon />}
                    </button>
                  ) : null}
                </>
              ) : null}
              {menuTrigger}
            </div>
          </div>
        </>
      )}
    </StreamActions>
  );
}
