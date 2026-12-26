import { downloadVoiceDiagnostics } from "../../lib/voiceDiagnostics.js";
import { useRef, useState } from "react";
import { initial, voiceSignalPresentation } from "../../app/presentation.js";
import type { ShellActions, ShellModel, Translate } from "../../app/types.js";
import { ConfirmDialog } from "../../components/ui/Dialogs.js";
import { HeadsetIcon } from "../../components/ui/Icons.js";
import { ApplicationUpdateStatus } from "../ApplicationUpdateStatus.js";
import type { ConnectionHealth } from "../../lib/useConnectionHealth.js";
import type { VoiceQuality } from "../../lib/useVoiceQuality.js";
import { selfPresenceState } from "../../lib/presenceChoice.js";
import { AccountCard } from "./AccountCard.js";
import { CallControls } from "./CallControls.js";
import { PresenceDot } from "./AccountStatusMenu.js";
import { heldRoles } from "../../lib/roles.js";
type VoiceDockProps = Pick<
  ShellModel,
  | "activeServerId"
  | "activeVoiceRoomId"
  | "connectionHealth"
  | "controls"
  | "currentNickname"
  | "currentRoom"
  | "microphoneTestActive"
  | "route"
  | "rooms"
  | "servers"
  | "serverRoles"
  | "socketState"
  | "t"
  | "user"
  | "voiceModeration"
  | "micLockedByRoom"
  | "voiceQuality"
  | "voiceSnapshots"
  | "microphoneHealthWarning"
  | "onlineUsers"
  | "serverMembers"
  | "presenceChoice"
  | "language"
  | "timeFormat"
> &
  Pick<
    ShellActions,
    "onJoinVoice" | "onLeaveVoice" | "onLogout" | "onNavigate" | "onToggleControl" | "onPresenceChoiceChange"
  > & {
    onOpenSettings: () => void;
    onOpenProfile: () => void;
    onOpenAudioSettings?: () => void;
    surface?: "dock" | "drawer";
  };

export function VoiceDock(props: VoiceDockProps) {
  const [confirmingLogout, setConfirmingLogout] = useState(false);
  const accountMenuRef = useRef<HTMLDetailsElement>(null);
  const [accountOpen, setAccountOpen] = useState(false);
  const self = props.onlineUsers.find((member) => member.userId === props.user.id);
  const selfEntry = props.serverMembers.find((member) => member.userId === props.user.id);
  const selfState = selfPresenceState(props.presenceChoice.status, self?.status);
  const roomName = props.activeVoiceRoomId
    ? (props.rooms.voice.find((room) => room.id === props.activeVoiceRoomId)?.name ?? props.t("room.lobbyVoice"))
    : props.t("common.offline");
  const canJoinCurrentVoice = !props.activeVoiceRoomId && props.route.name === "voice";
  return (
    <footer className={`voice-dock ${props.surface === "drawer" ? "drawer-voice-status" : ""}`}>
      <div className="dock-room">
        <div className="dock-connection">
          <ConnectionSignal
            health={props.connectionHealth}
            quality={props.voiceQuality}
            inCall={Boolean(props.activeVoiceRoomId)}
            t={props.t}
          />
          <span className="dock-status">
            <strong>{roomName}</strong>
          </span>
        </div>
        {props.microphoneHealthWarning ? (
          <span className="microphone-health-warning" role="status">
            <span>{props.t("audio.captureFault")}</span>
            <button className="btn btn-ghost" type="button" onClick={props.onOpenAudioSettings ?? props.onOpenSettings}>
              {props.t("audio.openSettings")}
            </button>
          </span>
        ) : null}
        <ApplicationUpdateStatus t={props.t} />
      </div>
      <div className={`dock-controls ${canJoinCurrentVoice ? "is-join-only" : ""}`}>
        {canJoinCurrentVoice ? (
          <button
            className="btn btn-primary"
            type="button"
            disabled={props.socketState !== "live"}
            onClick={() => props.onJoinVoice(props.currentRoom?.id ?? "lobby")}
          >
            <HeadsetIcon off={false} />
            <span>{props.t("room.joinCurrentVoice")}</span>
          </button>
        ) : null}
        {props.activeVoiceRoomId && props.surface !== "drawer" ? <CallControls {...props} /> : null}
      </div>
      <div className="dock-self">
        <details
          className="account-menu"
          ref={accountMenuRef}
          onToggle={(event) => setAccountOpen(event.currentTarget.open)}
        >
          <summary aria-label={props.t("shell.accountMenu", { nickname: props.currentNickname })}>
            <span className={`avatar ${props.user.role === "owner" ? "owner" : ""}`} aria-hidden="true">
              {initial(props.currentNickname)}
              <PresenceDot state={selfState} />
            </span>
            {/* The name this Server reads, beside the avatar, so the chip says
                whose it is without opening it. Both lines truncate. */}
            <span className="account-chip-copy" aria-hidden="true">
              <strong className="account-chip-name">{props.currentNickname}</strong>
              <span className="account-chip-status">{props.t(`presence.${selfState}` as const)}</span>
            </span>
          </summary>
          {/* Mounted only while open, so closing the card also closes its Status
              flyouts, which live in portals outside the <details>. */}
          {accountOpen ? (
            <div className="account-menu-panel">
              <AccountCard
                menuRef={accountMenuRef}
                nickname={props.currentNickname}
                mentionCode={self?.mentionCode ?? selfEntry?.mentionCode}
                roles={heldRoles(props.serverRoles, self ?? selfEntry ?? {})}
                isOwner={props.user.role === "owner"}
                selfState={selfState}
                presenceChoice={props.presenceChoice}
                language={props.language}
                timeFormat={props.timeFormat}
                t={props.t}
                ownerPanelHref={
                  props.user.role === "owner" ? `/app/server/${encodeURIComponent(props.activeServerId)}/owner` : null
                }
                onPresenceChoiceChange={props.onPresenceChoiceChange}
                onNavigate={props.onNavigate}
                onOpenSettings={props.onOpenSettings}
                onEditProfile={props.onOpenProfile}
                onLogout={() => setConfirmingLogout(true)}
              />
            </div>
          ) : null}
        </details>
      </div>
      {confirmingLogout ? (
        <ConfirmDialog
          cancelLabel={props.t("common.cancel")}
          title={props.t("auth.signOutTitle")}
          copy={props.t("auth.signOutCopy")}
          confirmLabel={props.t("common.logout")}
          onCancel={() => setConfirmingLogout(false)}
          onConfirm={() => {
            setConfirmingLogout(false);
            void props.onLogout();
          }}
        />
      ) : null}
    </footer>
  );
}

export function ConnectionSignal({
  health,
  quality,
  inCall,
  t
}: {
  health: ConnectionHealth;
  quality: VoiceQuality;
  inCall: boolean;
  t: Translate;
}) {
  const [savingReport, setSavingReport] = useState(false);
  const [saveError, setSaveError] = useState(false);
  const { tone, value, label } = voiceSignalPresentation(health, quality, inCall, t);
  return (
    <span className={`connection-signal is-${tone}`} role="status" aria-label={label} title={label}>
      <svg viewBox="0 0 20 16" aria-hidden="true">
        <rect x="1" y="11" width="3" height="4" rx="1" />
        <rect x="6" y="8" width="3" height="7" rx="1" />
        <rect x="11" y="4" width="3" height="11" rx="1" />
        <rect x="16" y="1" width="3" height="14" rx="1" />
      </svg>
      <span>{value}</span>
      {inCall && (
        <button
          type="button"
          className="voice-diagnostics-download"
          disabled={savingReport}
          onClick={() => {
            setSavingReport(true);
            setSaveError(false);
            void downloadVoiceDiagnostics()
              .catch(() => setSaveError(true))
              .finally(() => setSavingReport(false));
          }}
          title={t("voiceQuality.downloadDiagnostics")}
          aria-label={t("voiceQuality.downloadDiagnostics")}
        >
          <svg viewBox="0 0 20 20" aria-hidden="true">
            <path d="M10 2v10m-4-4 4 4 4-4M3 13v4h14v-4" fill="none" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </button>
      )}
      {saveError ? (
        <span className="microphone-health-warning" role="alert">
          {t("voiceQuality.saveFailed")}
        </span>
      ) : null}
    </span>
  );
}

export function ReconnectOverlay({ health, t }: { health: ConnectionHealth; t: Translate }) {
  const copy =
    health.reason === "browser_offline"
      ? t("connection.browserOffline")
      : health.reconnectAttempt > 0
        ? t("connection.reconnectingCopy")
        : t("connection.serverUnreachable");
  return (
    <div className="reconnect-overlay" role="status" aria-live="assertive">
      <div className="reconnect-panel">
        <div className="reconnect-indicator" aria-hidden="true">
          <span className="reconnect-spinner" />
          <svg className="reconnect-logo" viewBox="0 0 512 512" width="48" height="48">
            <defs>
              <linearGradient id="reconnect-logo-gradient" x1="0" y1="1" x2="1" y2="0">
                <stop offset="0%" stopColor="#7E8996" />
                <stop offset="52%" stopColor="#BFC7D1" />
                <stop offset="100%" stopColor="#FFFFFF" />
              </linearGradient>
            </defs>
            <path
              d="M 110 125 L 235 360 L 335 245"
              fill="none"
              stroke="url(#reconnect-logo-gradient)"
              strokeWidth="94"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
            <g fill="url(#reconnect-logo-gradient)" shapeRendering="geometricPrecision">
              <rect x="282" y="116" width="26" height="56" rx="13" />
              <rect x="322" y="98" width="26" height="92" rx="13" />
              <rect x="362" y="80" width="26" height="128" rx="13" />
              <rect x="402" y="98" width="26" height="92" rx="13" />
              <rect x="442" y="116" width="26" height="56" rx="13" />
            </g>
          </svg>
        </div>
        <strong>{t("connection.reconnecting")}</strong>
        <span>{copy}</span>
      </div>
    </div>
  );
}
