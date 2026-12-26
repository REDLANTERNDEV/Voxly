import { downloadVoiceDiagnostics } from "../../lib/voiceDiagnostics.js";
import { useCallback, useRef, useState } from "react";
import { initial, voiceSignalPresentation } from "../../app/presentation.js";
import type { ShellActions, ShellModel, Translate } from "../../app/types.js";
import { ContextMenu } from "../../components/ContextMenu.js";
import { createContextMenuDescriptor, type ContextMenuDescriptor } from "../../lib/contextMenu.js";
import { ConfirmDialog } from "../../components/ui/Dialogs.js";
import { HeadsetIcon } from "../../components/ui/Icons.js";
import { ApplicationUpdateStatus } from "../ApplicationUpdateStatus.js";
import type { ConnectionHealth } from "../../lib/useConnectionHealth.js";
import type { VoiceQuality } from "../../lib/useVoiceQuality.js";
import { selfPresenceState } from "../../lib/presenceChoice.js";
import { AccountCard } from "./AccountCard.js";
import { CallControls, VoiceToggles } from "./CallControls.js";
import { PresenceDot } from "./AccountStatusMenu.js";
import { heldRoles } from "../../lib/roles.js";
import { channelName } from "../../lib/serverChannels.js";
import { isViewingOwnCall } from "../../lib/viewedCall.js";
type VoiceDockProps = Pick<
  ShellModel,
  | "activeServerId"
  | "activeVoiceRoomId"
  | "channelsByServer"
  | "controls"
  | "currentNickname"
  | "currentRoom"
  | "microphoneTestActive"
  | "route"
  | "rooms"
  | "servers"
  | "serverRoles"
  | "serverAnswering"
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

/**
 * The dock at the foot of the channel list: the call it is in, the
 * call's buttons while another channel is on screen, and who you are. On a
 * narrow screen the same markup is the bottom call bar and the drawer's status.
 */
export function VoiceDock(props: VoiceDockProps) {
  const [confirmingLogout, setConfirmingLogout] = useState(false);
  const accountMenuRef = useRef<HTMLDetailsElement>(null);
  const [accountOpen, setAccountOpen] = useState(false);
  const self = props.onlineUsers.find((member) => member.userId === props.user.id);
  const selfEntry = props.serverMembers.find((member) => member.userId === props.user.id);
  const selfState = selfPresenceState(props.presenceChoice.status, self?.status);
  const call = props.activeVoiceRoomId
    ? {
        // Across every Server: the call goes on while another one is on screen.
        roomName: channelName(props.channelsByServer, props.activeVoiceRoomId) ?? props.t("room.lobbyVoice"),
        othersPresent: Boolean(
          props.voiceSnapshots[props.activeVoiceRoomId]?.members.some((member) => member.user.userId !== props.user.id)
        )
      }
    : null;
  const viewedVoiceRoomId = props.route.name === "voice" ? (props.currentRoom?.id ?? props.route.roomId) : null;
  // The call area draws the buttons there; only a wide screen hides these.
  const callOnScreen = isViewingOwnCall(
    viewedVoiceRoomId,
    props.activeVoiceRoomId,
    viewedVoiceRoomId ? props.voiceSnapshots[viewedVoiceRoomId] : undefined,
    props.user.id
  );
  const canJoinCurrentVoice = !props.activeVoiceRoomId && props.route.name === "voice";
  return (
    <footer className={`voice-dock ${props.surface === "drawer" ? "drawer-voice-status" : ""}`}>
      <div className="dock-room">
        <ConnectionSignal
          socketState={props.socketState}
          serverAnswering={props.serverAnswering}
          quality={props.voiceQuality}
          call={call}
          surface={props.surface ?? "dock"}
          t={props.t}
        />
        {props.microphoneHealthWarning ? (
          <span className="microphone-health-warning dock-notice" role="status">
            <span>{props.t("audio.captureFault")}</span>
            <button className="btn btn-ghost" type="button" onClick={props.onOpenAudioSettings ?? props.onOpenSettings}>
              {props.t("audio.openSettings")}
            </button>
          </span>
        ) : null}
        <ApplicationUpdateStatus t={props.t} />
      </div>
      <div
        className={`dock-controls ${canJoinCurrentVoice ? "is-join-only" : ""} ${callOnScreen ? "is-on-stage" : ""}`}
      >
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
        {props.activeVoiceRoomId && props.surface !== "drawer" ? (
          <div className="dock-toggles" role="group" aria-label={props.t("voice.microphoneAndHeadset")}>
            <VoiceToggles {...props} />
          </div>
        ) : null}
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

type CallPlace = { roomName: string; othersPresent: boolean };

export function ConnectionSignal({
  socketState,
  serverAnswering,
  quality,
  call,
  surface,
  t
}: Pick<ShellModel, "socketState" | "serverAnswering"> & {
  quality: VoiceQuality;
  call: CallPlace | null;
  surface: "dock" | "drawer";
  t: Translate;
}) {
  const signal = voiceSignalPresentation({ socketState, serverAnswering }, quality, call, t);
  return (
    <>
      {/* The verdict alone: a latency in here would be read out at every sample. */}
      <span className="sr-only" role="status">
        {signal?.value}
      </span>
      {signal && call ? (
        <CallConnection signal={signal} roomName={call.roomName} surface={surface} t={t} />
      ) : signal ? (
        <div className="dock-connection dock-notice">
          <span className={`connection-signal is-${signal.tone}`} aria-hidden="true">
            <SignalBars />
            <span className="dock-status">
              <strong>{signal.value}</strong>
            </span>
          </span>
        </div>
      ) : null}
    </>
  );
}

function SignalBars() {
  return (
    <svg viewBox="0 0 20 16" aria-hidden="true">
      <rect x="1" y="11" width="3" height="4" rx="1" />
      <rect x="6" y="8" width="3" height="7" rx="1" />
      <rect x="11" y="4" width="3" height="11" rx="1" />
      <rect x="16" y="1" width="3" height="14" rx="1" />
    </svg>
  );
}

/** Mounted only during a call, so a popover left open cannot return with the next one. */
function CallConnection({
  signal,
  roomName,
  surface,
  t
}: {
  signal: NonNullable<ReturnType<typeof voiceSignalPresentation>>;
  roomName: string;
  surface: "dock" | "drawer";
  t: Translate;
}) {
  const [menu, setMenu] = useState<ContextMenuDescriptor | null>(null);
  const close = useCallback(() => setMenu(null), []);
  return (
    <div className="dock-connection dock-notice">
      <button
        type="button"
        className={`connection-signal is-${signal.tone}`}
        aria-haspopup="dialog"
        aria-expanded={Boolean(menu)}
        aria-label={`${signal.value}, ${roomName}. ${t("voiceQuality.details")}`}
        onClick={(event) => {
          if (menu) {
            close();
            return;
          }
          const rect = event.currentTarget.getBoundingClientRect();
          setMenu(
            createContextMenuDescriptor({
              key: `voice-connection:${surface}`,
              x: rect.left,
              y: rect.top - 6,
              above: true,
              toggles: true,
              trigger: event.currentTarget,
              menuWidth: 260,
              menuHeight: 0,
              viewportWidth: window.innerWidth,
              viewportHeight: window.innerHeight
            })
          );
        }}
      >
        <SignalBars />
        <span className="dock-status">
          <strong>{signal.value}</strong>
          <span className="dock-status-room">{roomName}</span>
        </span>
      </button>
      {signal.detail?.latency && !menu ? (
        <span className="connection-latency-tip" aria-hidden="true">
          {signal.detail.latency}
        </span>
      ) : null}
      {menu && signal.detail ? (
        <ContextMenu descriptor={menu} label={t("voiceQuality.details")} onClose={close}>
          <VoiceConnectionDetail detail={signal.detail} t={t} />
        </ContextMenu>
      ) : null}
    </div>
  );
}

function VoiceConnectionDetail({
  detail,
  t
}: {
  detail: { latency: string | null; loss: string | null; route: string | null; note: string };
  t: Translate;
}) {
  const [savingReport, setSavingReport] = useState(false);
  const [saveError, setSaveError] = useState(false);
  const rows = [
    [t("voiceQuality.latency"), detail.latency],
    [t("voiceQuality.loss"), detail.loss],
    [t("voiceQuality.route"), detail.route]
  ];
  const measured = rows.some(([, value]) => value !== null);
  return (
    <div className="voice-connection-detail">
      <strong>{t("voiceQuality.details")}</strong>
      {measured ? (
        <dl>
          {rows.map(([label, value]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd>{value ?? "—"}</dd>
            </div>
          ))}
        </dl>
      ) : null}
      <p>{detail.note}</p>
      <button
        type="button"
        disabled={savingReport}
        onClick={() => {
          setSavingReport(true);
          setSaveError(false);
          void downloadVoiceDiagnostics()
            .catch(() => setSaveError(true))
            .finally(() => setSavingReport(false));
        }}
      >
        {t("voiceQuality.downloadDiagnostics")}
      </button>
      {saveError ? (
        <span className="microphone-health-warning" role="alert">
          {t("voiceQuality.saveFailed")}
        </span>
      ) : null}
    </div>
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
