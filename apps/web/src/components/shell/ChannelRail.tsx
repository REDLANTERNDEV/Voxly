import type { NotificationMuteRequest, PresenceUser, RoomNotificationLevel, RoomSummary } from "@voxly/shared";
import { useState, type ReactNode } from "react";
import { ApiError } from "../../api.js";
import { serverPath } from "../../app/navigation.js";
import {
  canInviteToActiveServer,
  memberRolesMenu,
  moderationActor,
  voiceMembersForRoom
} from "../../app/presentation.js";
import type { MemberAction, ShellActions, ShellModel, Translate } from "../../app/types.js";
import { ChannelNameDialog, ConfirmDialog } from "../../components/ui/Dialogs.js";
import {
  CameraIcon,
  ChevronIcon,
  BellIcon,
  BellOffIcon,
  EditIcon,
  EyeIcon,
  GearIcon,
  HashIcon,
  TrashIcon,
  LockIcon,
  HeadsetIcon,
  MicIcon,
  ScreenIcon,
  SpeakerIcon
} from "../../components/ui/Icons.js";
import { NavLink } from "../../components/ui/Navigation.js";
import { ChannelAccessDialog } from "../../features/owner/ChannelAccessDialog.js";
import {
  canMemberEnter,
  canModeratePerson as canModeratePersonFor,
  canDisconnectMember,
  canMovePerson,
  canRenameMember,
  canVoiceModerate
} from "../../lib/memberDirectory.js";
import { serverMenuHeight, serverMenuItems } from "../../lib/serverSettings.js";
import { voiceChannelActivation } from "../../lib/voiceChannelActivation.js";
import { sidebarVoiceStatusKeys, sidebarVoiceStatusLabelKeys } from "../../lib/voiceControls.js";
import { DEFAULT_VOLUME_PERCENT } from "../../lib/voiceVolume.js";
import { ContextMenu } from "../ContextMenu.js";
import { roomOwnMute, unreadBadge } from "../../lib/serverNotifications.js";
import { NotificationMenuItems } from "./NotificationMenuItems.js";
import { LiveStreamPopover } from "../LiveStreamPopover.js";
import { InviteQuickAction } from "../../features/invites/InviteQuickAction.js";
import {
  MemberActionMenu,
  memberActionMenuHeight,
  isRowPress,
  MenuSeparator,
  openSidebarMenuFromPointer,
  SidebarMenuTrigger,
  type SidebarActionMenuController
} from "./SidebarMenus.js";
import { ChannelOrganizer, type ChannelRoomActions } from "./ChannelOrganizer.js";
import { CallLength } from "./CallLength.js";
import { useProfileCard } from "../../app/profileCardContext.js";
import { Avatar } from "../ui/Avatar.js";
type ChannelRailProps = Pick<
  ShellModel,
  | "activeServerId"
  | "activeVoiceRoomId"
  | "appConfig"
  | "audioDevices"
  | "audioLevels"
  | "controls"
  | "currentNickname"
  | "language"
  | "memberVolumes"
  | "microphoneTestActive"
  | "microphoneTestError"
  | "noiseSuppression"
  | "noiseSuppressionSupported"
  | "notificationSounds"
  | "rooms"
  | "serverMembers"
  | "serverRoles"
  | "categories"
  | "uncategorizedPosition"
  | "route"
  | "servers"
  | "socketState"
  | "t"
  | "theme"
  | "roomIndicators"
  | "roomNotificationStates"
  | "serverNotificationTime"
  | "user"
  | "voiceModeration"
  | "voiceSnapshots"
  | "callStarts"
  | "micLockedByRoom"
> &
  Pick<
    ShellActions,
    | "onCloseAudioSettings"
    | "onCreateRoom"
    | "onCreateCategory"
    | "onRenameCategory"
    | "onDeleteCategory"
    | "onSaveRoomLayout"
    | "onRenameRoom"
    | "onUpdateRoomAccess"
    | "onDeleteRoom"
    | "onInputVolumeChange"
    | "onJoinVoice"
    | "onLanguageChange"
    | "onMemberVolumeChange"
    | "onNavigate"
    | "onNoiseSuppressionChange"
    | "onNotificationSoundsChange"
    | "onOutputVolumeChange"
    | "onSelectServer"
    | "onThemeChange"
    | "onToggleControl"
    | "onToggleMicrophoneTest"
    | "onSetMemberRole"
    | "onVoiceModeration"
    | "onWatchLive"
    | "onMoveMember"
    | "onRoomNotificationSettingsChange"
    | "onMarkRoomRead"
  > & {
    actionMenu: SidebarActionMenuController;
    onRequestNickname: (user: PresenceUser, returnFocus: HTMLButtonElement | null) => void;
    onRequestMemberAction: (user: PresenceUser, action: MemberAction, roomId?: string) => void;
    onOpenSettings: () => void;
    mobileStatus?: ReactNode;
    /** A server menu item asking the rail to open its invite popover or a create form. */
    railRequest?: RailRequest | null;
    onRailRequestHandled?: () => void;
  };

export type RailRequest = { kind: "invite" | "room" | "category"; nonce: number };

/**
 * A channel's name, and for a Private channel a muted lock that a screen
 * reader hears as words rather than missing.
 */
function ChannelLabel({ room, t }: { room: RoomSummary; t: ChannelRailProps["t"] }) {
  return (
    <span className="channel-label">
      <span className="channel-name">{room.name}</span>
      {room.isPrivate ? (
        <span className="channel-lock" title={t("channel.private")}>
          <LockIcon />
          <span className="sr-only">{t("channel.private")}</span>
        </span>
      ) : null}
    </span>
  );
}

export function ChannelRail(props: ChannelRailProps) {
  const openProfileCard = useProfileCard();
  const actor = moderationActor(props);

  const canInvite = canInviteToActiveServer(props);
  const activeServer = props.servers.find((server) => server.id === props.activeServerId);
  // Channel actions follow Manage channels, exactly as the server checks them (ADR-0038).
  const canManageChannels = Boolean(activeServer?.permissions.includes("manageChannels"));
  const [renameTarget, setRenameTarget] = useState<{ room: RoomSummary; trigger: HTMLButtonElement | null } | null>(
    null
  );
  const [deleteTarget, setDeleteTarget] = useState<RoomSummary | null>(null);
  const [accessTarget, setAccessTarget] = useState<{ room: RoomSummary; trigger: HTMLButtonElement | null } | null>(
    null
  );
  const [deleteError, setDeleteError] = useState("");
  const [notificationError, setNotificationError] = useState("");
  const saveNotifications = (save: Promise<unknown>) => {
    setNotificationError("");
    void save.catch(() => setNotificationError(props.t("server.notificationSaveFailed")));
  };
  const [moveTarget, setMoveTarget] = useState<RoomSummary | null>(null);
  const [joiningRoomId, setJoiningRoomId] = useState<string | null>(null);
  const activateVoiceRoom = (room: RoomSummary) => {
    // A Listed channel without access is seen, never entered (ADR-0037).
    if (props.socketState !== "live" || !room.canEnter) return;
    const action = voiceChannelActivation(props.activeVoiceRoomId, room.id);
    if (action === "open") {
      props.onNavigate(serverPath(props.activeServerId, "voice", room.id));
      return;
    }
    if (action === "confirm-move") {
      setMoveTarget(room);
      return;
    }
    setJoiningRoomId(room.id);
    void props
      .onJoinVoice(room.id)
      .then((joined) => {
        if (joined) props.onNavigate(serverPath(props.activeServerId, "voice", room.id));
      })
      .finally(() => setJoiningRoomId(null));
  };
  const categoryChoices = [
    { id: null, name: props.t("room.uncategorized") },
    ...props.categories.map((category) => ({ id: category.id, name: category.name }))
  ];
  const renderRoom = (room: RoomSummary, actions: ChannelRoomActions) => {
    // A channel's own actions reach only channels the holder can enter, as the
    // server checks: a Listed one they may only read offers none.
    const manage = canManageChannels && room.canEnter;
    const indicator = props.roomIndicators[room.id];
    const notificationState = props.roomNotificationStates[room.id];
    // Notification controls are for text channels the member can read.
    const notifications: ChannelNotificationControls | undefined =
      room.kind === "text" && notificationState
        ? {
            muted: roomOwnMute(notificationState, props.serverNotificationTime),
            level: notificationState.level,
            canMarkRead: notificationState.latestSequence > notificationState.lastReadSequence,
            onMute: (mute) => saveNotifications(props.onRoomNotificationSettingsChange(room.id, { mute })),
            onLevel: (level) => saveNotifications(props.onRoomNotificationSettingsChange(room.id, { level })),
            // A failed Mark as read leaves the badge, which says so; the next visit retries.
            onMarkRead: () => void props.onMarkRoomRead(room.id).catch(() => undefined)
          }
        : undefined;
    const actionMenuHeight = channelActionMenuHeight({ notifications: Boolean(notifications), manage });
    const hasMenu = manage || Boolean(notifications);
    const actionControl = hasMenu ? (
      <ChannelActionsControl
        actionMenu={props.actionMenu}
        room={room}
        categories={categoryChoices}
        actions={actions}
        manage={manage}
        notifications={notifications}
        disabled={props.rooms.text.length + props.rooms.voice.length <= 1}
        onRename={(trigger) => setRenameTarget({ room, trigger })}
        onAccess={(trigger) => setAccessTarget({ room, trigger })}
        onRequest={() => setDeleteTarget(room)}
        t={props.t}
      />
    ) : null;
    const rowData = {
      "data-drop-room": room.id,
      "data-drop-category-id": room.categoryId ?? "",
      "data-drag-kind": canManageChannels ? "room" : undefined,
      "data-drag-id": canManageChannels ? room.id : undefined
    };
    if (room.kind === "text") {
      return (
        <div
          className={`channel-row ${indicator?.unread ? "is-unread" : ""} ${indicator?.muted ? "is-muted" : ""}`}
          key={room.id}
          {...rowData}
          onContextMenu={
            hasMenu
              ? (event) =>
                  openSidebarMenuFromPointer(event, props.actionMenu, `channel:${room.id}`, 220, actionMenuHeight)
              : undefined
          }
          // The keyboard's way to the menu a right-click opens, for every
          // reader: the row's link takes focus, and the key bubbles here.
          onKeyDown={
            hasMenu
              ? (event) => {
                  if (event.key !== "ContextMenu" && !(event.shiftKey && event.key === "F10")) return;
                  event.preventDefault();
                  const rect = event.currentTarget.getBoundingClientRect();
                  props.actionMenu.open({
                    key: `channel:${room.id}`,
                    x: rect.right - 220,
                    y: rect.bottom + 4,
                    menuWidth: 220,
                    menuHeight: actionMenuHeight,
                    trigger: null
                  });
                }
              : undefined
          }
        >
          <NavLink
            className={`channel-item ${props.route.name === "text" && props.route.roomId === room.id ? "is-active" : ""}`}
            href={serverPath(props.activeServerId, "text", room.id)}
            onNavigate={props.onNavigate}
          >
            <span className="channel-prefix" aria-hidden="true">
              <HashIcon />
            </span>
            <ChannelLabel room={room} t={props.t} />
            {indicator?.mentions ? (
              <span className="badge unread-badge mention-badge">
                <span aria-hidden="true">{unreadBadge(indicator.mentions)}</span>
                <span className="sr-only">
                  {props.t(indicator.mentions === 1 ? "channel.mention" : "channel.mentions", {
                    count: indicator.mentions
                  })}
                </span>
              </span>
            ) : indicator?.unread ? (
              <span className="sr-only">{props.t("channel.unread")}</span>
            ) : (
              <span />
            )}
          </NavLink>
          {actionControl}
        </div>
      );
    }

    const members = voiceMembersForRoom(props, room.id);
    const callStart = props.callStarts[room.id];
    // The server withholds a Listed channel's Call length from people who
    // cannot enter it; the rail does not show one it may still hold either.
    const showCallLength = callStart !== undefined && room.canEnter;
    const moveTargetsFor = (user: PresenceUser) =>
      props.rooms.voice.filter((target) => target.id !== room.id && canMemberEnter(target, user, props.serverRoles));
    return (
      <div className="voice-channel-block" key={room.id}>
        <div
          className="channel-row"
          {...rowData}
          onContextMenu={
            hasMenu
              ? (event) =>
                  openSidebarMenuFromPointer(event, props.actionMenu, `channel:${room.id}`, 220, actionMenuHeight)
              : undefined
          }
        >
          <NavLink
            className={`channel-item ${props.route.name === "voice" && props.route.roomId === room.id ? "is-active" : ""}`}
            href={serverPath(props.activeServerId, "voice", room.id)}
            onNavigate={props.onNavigate}
            // A Listed channel without access is seen, never entered
            // (ADR-0037): no join, no move, and no opening its stage.
            disabledReason={room.canEnter ? undefined : props.t("channel.noAccessVoice")}
            onClick={(event) => {
              if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
              event.preventDefault();
              if (joiningRoomId) return;
              activateVoiceRoom(room);
            }}
          >
            <span className={`channel-prefix ${showCallLength ? "is-calling" : ""}`} aria-hidden="true">
              <SpeakerIcon />
            </span>
            <ChannelLabel room={room} t={props.t} />
            {showCallLength ? <CallLength startedAt={callStart} t={props.t} /> : null}
          </NavLink>
          {actionControl}
        </div>
        {members.length > 0 ? (
          <div className="voice-channel-users">
            {members.map((member) => {
              const isRemote = member.user.userId !== props.user.id;
              // Your own name is yours. Somebody else's takes Manage members and rank.
              const canRename = !isRemote || canRenameMember(actor, props.serverRoles, member.user);
              const canVoiceModerateMember = canVoiceModerate(actor, props.serverRoles, member.user);
              const canModeratePerson = canModeratePersonFor(actor, props.serverRoles, member.user);
              const canDisconnect = canDisconnectMember(actor, member.user);
              const canMove = canMovePerson(actor, member.user);
              const roles = memberRolesMenu(props, member.user);
              const canAssignRoles = Boolean(roles);
              const menuHeight = memberActionMenuHeight({
                hasVolume: isRemote,
                canRename,
                canDisconnect,
                canModerate: canModeratePerson,
                canVoiceModerate: canVoiceModerateMember,
                canAssignRoles,
                canMove: canMove && moveTargetsFor(member.user).length > 0,
                hasSelfControls: !isRemote && Boolean(props.activeVoiceRoomId)
              });
              const hasActions = isRemote || canRename || canVoiceModerateMember || canAssignRoles || !isRemote;
              const menuKey = `rail-member:${member.user.userId}`;
              return (
                <div
                  className={`voice-channel-user ${props.activeVoiceRoomId === room.id && props.voiceSnapshots[room.id]?.viewerInVoiceRoom && member.media.speaking && member.media.mic && !member.media.deafened && !member.moderation.muted ? "is-speaking" : ""}`}
                  key={member.user.userId}
                  tabIndex={hasActions ? 0 : undefined}
                  onClick={(event) => {
                    if (isRowPress(event)) openProfileCard?.(member.user, event.currentTarget);
                  }}
                  onContextMenu={
                    hasActions
                      ? (event) => openSidebarMenuFromPointer(event, props.actionMenu, menuKey, 220, menuHeight)
                      : undefined
                  }
                  onKeyDown={
                    hasActions
                      ? (event) => {
                          if (event.key === "Enter" && event.target === event.currentTarget) {
                            event.preventDefault();
                            openProfileCard?.(member.user, event.currentTarget);
                            return;
                          }
                          if (event.key !== "ContextMenu" && !(event.shiftKey && event.key === "F10")) return;
                          event.preventDefault();
                          const rect = event.currentTarget.getBoundingClientRect();
                          props.actionMenu.open({
                            key: menuKey,
                            x: rect.right - 220,
                            y: rect.bottom + 4,
                            menuWidth: 220,
                            menuHeight,
                            trigger: null
                          });
                        }
                      : undefined
                  }
                >
                  <Avatar userId={member.user.userId} name={member.user.nickname} />
                  <span className="voice-channel-user-copy">
                    <span className="voice-channel-user-name">
                      {member.media.screen && room.canEnter ? (
                        <LiveStreamPopover
                          icon={<ScreenIcon off={false} />}
                          liveLabel={props.t("common.live")}
                          nickname={member.user.nickname}
                          watchLabel={props.t("voice.watchStream")}
                          watchAriaLabel={props.t("voice.watchUserStream", { nickname: member.user.nickname })}
                          onWatch={() =>
                            props.onWatchLive({
                              serverId: props.activeServerId,
                              roomId: room.id,
                              publisherUserId: member.user.userId,
                              nickname: member.user.nickname
                            })
                          }
                        />
                      ) : (
                        <span>{member.user.nickname}</span>
                      )}
                    </span>
                  </span>
                  <span className="voice-channel-statuses">
                    {member.moderation.deafened ? (
                      <span className="voice-channel-status is-enforced" aria-label={props.t("member.ownerDeafened")}>
                        <HeadsetIcon off />
                      </span>
                    ) : null}
                    {member.moderation.muted ? (
                      <span className="voice-channel-status is-enforced" aria-label={props.t("member.ownerMuted")}>
                        <MicIcon off />
                      </span>
                    ) : null}
                    {sidebarVoiceStatusKeys(member.media, member.moderation).map((status) => (
                      <span
                        className={`voice-channel-status is-${status} is-self`}
                        aria-label={props.t(sidebarVoiceStatusLabelKeys[status])}
                        key={status}
                      >
                        {status === "deafened" ? (
                          <HeadsetIcon off />
                        ) : status === "camera" ? (
                          <CameraIcon off={false} />
                        ) : (
                          <MicIcon off />
                        )}
                      </span>
                    ))}
                  </span>
                  {hasActions ? (
                    <MemberActionMenu
                      actionMenu={props.actionMenu}
                      menuKey={menuKey}
                      member={member.user}
                      volume={
                        isRemote ? (props.memberVolumes[member.user.userId] ?? DEFAULT_VOLUME_PERCENT) : undefined
                      }
                      onVolumeChange={
                        isRemote ? (volume) => props.onMemberVolumeChange(member.user.userId, volume) : undefined
                      }
                      canRename={canRename}
                      canDisconnect={canDisconnect}
                      canModerate={canModeratePerson}
                      moderation={canVoiceModerateMember ? member.moderation : undefined}
                      onVoiceModeration={
                        canVoiceModerateMember
                          ? (moderation) => {
                              void props.onVoiceModeration(member.user.userId, moderation);
                            }
                          : undefined
                      }
                      roles={roles}
                      moveTargets={canMove ? moveTargetsFor(member.user) : undefined}
                      onMove={
                        canMove ? (targetRoomId) => props.onMoveMember(member.user.userId, targetRoomId) : undefined
                      }
                      selfControls={
                        !isRemote && props.activeVoiceRoomId
                          ? {
                              mic: props.controls.mic.on,
                              deafen: props.controls.deafen.on,
                              micEnabled:
                                !props.micLockedByRoom &&
                                !props.voiceModeration.muted &&
                                props.controls.mic.enabled &&
                                props.socketState === "live",
                              deafenEnabled:
                                !props.voiceModeration.deafened &&
                                props.controls.deafen.enabled &&
                                !props.microphoneTestActive &&
                                props.socketState === "live",
                              onToggle: props.onToggleControl
                            }
                          : undefined
                      }
                      onRename={(returnFocus) => props.onRequestNickname(member.user, returnFocus)}
                      onRequestAction={(action) => props.onRequestMemberAction(member.user, action, room.id)}
                      t={props.t}
                    />
                  ) : null}
                </div>
              );
            })}
          </div>
        ) : null}
      </div>
    );
  };
  return (
    <aside
      className="rail"
      onContextMenu={
        canManageChannels
          ? (event) => {
              if (event.defaultPrevented) return;
              const target = event.target as Element;
              if (
                target.closest(
                  "button, a, input, select, .rail-head, .server-switcher, [data-drop-room], [data-drop-category]"
                )
              )
                return;
              event.preventDefault();
              props.actionMenu.open({
                key: "channel-layout:background",
                x: event.clientX,
                y: event.clientY,
                menuWidth: 196,
                menuHeight: 88,
                trigger: null
              });
            }
          : undefined
      }
    >
      <div className="rail-head">
        {/* The Server's name opens its menu, the same one its icon's right-click
            opens in the workspace rail (design decision 14). */}
        <button
          className="rail-server-name rail-server-menu"
          type="button"
          title={activeServer?.name}
          aria-label={props.t("serverMenu.label", { server: activeServer?.name ?? "Voxly" })}
          aria-haspopup="menu"
          aria-expanded={props.actionMenu.active?.key === `server-menu:${props.activeServerId}`}
          onClick={(event) => {
            const key = `server-menu:${props.activeServerId}`;
            if (props.actionMenu.active?.key === key) {
              props.actionMenu.close();
              return;
            }
            const rect = event.currentTarget.getBoundingClientRect();
            props.actionMenu.open({
              key,
              x: rect.left,
              y: rect.bottom,
              menuWidth: 220,
              menuHeight: serverMenuHeight(serverMenuItems(activeServer).length),
              trigger: event.currentTarget
            });
          }}
        >
          <span>{activeServer?.name ?? "Voxly"}</span>
          <ChevronIcon direction="down" />
        </button>
        {canInvite ? (
          <InviteQuickAction
            allowPermanent={Boolean(activeServer?.permissions.includes("manageInvites"))}
            openRequest={props.railRequest?.kind === "invite" ? props.railRequest.nonce : 0}
            onOpenRequestHandled={props.onRailRequestHandled}
            serverId={props.activeServerId}
            serverName={activeServer?.name ?? "Voxly"}
            publicUrl={props.appConfig.publicUrl}
            t={props.t}
          />
        ) : null}
      </div>
      <ChannelOrganizer
        serverId={props.activeServerId}
        categories={props.categories}
        uncategorizedPosition={props.uncategorizedPosition}
        rooms={[...props.rooms.text, ...props.rooms.voice]}
        canManage={canManageChannels}
        onCreateRequestHandled={props.onRailRequestHandled}
        createRequest={
          props.railRequest && props.railRequest.kind !== "invite"
            ? { kind: props.railRequest.kind, nonce: props.railRequest.nonce }
            : null
        }
        actionMenu={props.actionMenu}
        t={props.t}
        onCreateCategory={props.onCreateCategory}
        onRenameCategory={props.onRenameCategory}
        onDeleteCategory={props.onDeleteCategory}
        onCreateRoom={props.onCreateRoom}
        members={props.serverMembers}
        roles={props.serverRoles}
        onSaveLayout={props.onSaveRoomLayout}
        renderRoom={renderRoom}
      />
      {/* The rail is the drawer a phone opens with "Rooms", and the dock's own
          settings button is hidden at that width — so this is the mobile way
          in. On a wide screen it sits below the channels, out of the way of
          the list people actually use. */}
      <button className="btn btn-ghost rail-settings" type="button" onClick={props.onOpenSettings}>
        <GearIcon />
        <span>{props.t("settings.open")}</span>
      </button>
      {props.mobileStatus}
      {deleteError || notificationError ? (
        <p className="error-text" aria-live="polite">
          {deleteError || notificationError}
        </p>
      ) : null}
      {accessTarget ? (
        <ChannelAccessDialog
          key={accessTarget.room.id}
          room={accessTarget.room}
          members={props.serverMembers}
          roles={props.serverRoles}
          lockedReason={
            accessTarget.room.isAfk
              ? props.t("channel.accessAfkLocked")
              : activeServer?.welcomeRoomId === accessTarget.room.id
                ? props.t("channel.accessWelcomeLocked")
                : null
          }
          returnFocus={accessTarget.trigger}
          t={props.t}
          onCancel={() => setAccessTarget(null)}
          onSave={(access) => props.onUpdateRoomAccess(accessTarget.room.id, access)}
        />
      ) : null}
      {renameTarget ? (
        <ChannelNameDialog
          key={renameTarget.room.id}
          name={renameTarget.room.name}
          returnFocus={renameTarget.trigger}
          t={props.t}
          onCancel={() => setRenameTarget(null)}
          onSave={(name) => props.onRenameRoom(renameTarget.room.id, name)}
        />
      ) : null}
      {deleteTarget ? (
        <ConfirmDialog
          cancelLabel={props.t("common.cancel")}
          title={props.t("room.deleteTitle", { channel: deleteTarget.name })}
          copy={props.t("room.deleteCopy")}
          confirmLabel={props.t("common.delete")}
          confirmationText={deleteTarget.name}
          confirmationLabel={props.t("common.typeToConfirm")}
          onCancel={() => setDeleteTarget(null)}
          onConfirm={() => {
            const room = deleteTarget;
            setDeleteTarget(null);
            setDeleteError("");
            void props.onDeleteRoom(room.id).catch((error: unknown) => {
              if (error instanceof ApiError && error.code === "last_room") {
                setDeleteError(props.t("room.lastRoom"));
              } else {
                setDeleteError(props.t("common.deleteFailed"));
              }
            });
          }}
        />
      ) : null}
      {moveTarget ? (
        <ConfirmDialog
          cancelLabel={props.t("common.cancel")}
          title={props.t("voice.moveTitle")}
          copy={props.t("voice.moveCopy", {
            current:
              props.rooms.voice.find((room) => room.id === props.activeVoiceRoomId)?.name ?? props.t("room.lobbyVoice"),
            target: moveTarget.name
          })}
          confirmLabel={props.t("voice.moveConfirm")}
          onCancel={() => setMoveTarget(null)}
          onConfirm={() => {
            const room = moveTarget;
            setMoveTarget(null);
            setJoiningRoomId(room.id);
            void props
              .onJoinVoice(room.id)
              .then((joined) => {
                if (joined) props.onNavigate(serverPath(props.activeServerId, "voice", room.id));
              })
              .finally(() => setJoiningRoomId(null));
          }}
        />
      ) : null}
    </aside>
  );
}

/**
 * 40px rows and padding: a text channel's own three (Mark as read, Mute,
 * Notification settings) for everyone, then a manager's five (Rename, Channel
 * access, Move up, Move down, Delete) and the category picker.
 */
export function channelActionMenuHeight(input: { notifications: boolean; manage: boolean }) {
  return 34 + (input.notifications ? 160 : 0) + (input.manage ? 240 : 0);
}

/** A text channel's own notification controls, for the member looking at it. */
export interface ChannelNotificationControls {
  /** Muted by its own setting; a muted Server is changed from the server menu. */
  muted: boolean;
  level: RoomNotificationLevel;
  canMarkRead: boolean;
  onMute(request: NotificationMuteRequest): void;
  onLevel(level: RoomNotificationLevel): void;
  onMarkRead(): void;
}

/**
 * The icons inside a channel row and the menu they and a right-click open.
 * The bell mutes a text channel for whoever looks at it; the gear, for Manage
 * channels holders only, opens the same menu with the channel's own actions.
 */
export function ChannelActionsControl({
  actionMenu,
  room,
  categories,
  actions,
  disabled,
  manage,
  notifications,
  onRequest,
  onRename,
  onAccess,
  t
}: {
  actionMenu: SidebarActionMenuController;
  room: RoomSummary;
  categories: Array<{ id: string | null; name: string }>;
  actions: ChannelRoomActions;
  disabled: boolean;
  manage: boolean;
  notifications?: ChannelNotificationControls;
  onRequest: () => void;
  onRename?: (trigger: HTMLButtonElement | null) => void;
  onAccess?: (trigger: HTMLButtonElement | null) => void;
  t: Translate;
}) {
  const menuKey = `channel:${room.id}`;
  const label = t("room.actionsFor", { channel: room.name });
  const menuHeight = channelActionMenuHeight({ notifications: Boolean(notifications), manage });
  if (!manage && !notifications) return null;
  return (
    <>
      <span className="channel-row-icons">
        {notifications ? (
          <button
            className="channel-row-icon"
            type="button"
            aria-pressed={notifications.muted}
            aria-label={t(notifications.muted ? "notify.unmuteChannelFor" : "notify.muteChannelFor", {
              channel: room.name
            })}
            title={t(notifications.muted ? "notify.unmuteChannel" : "notify.muteChannel")}
            onClick={() => notifications.onMute(notifications.muted ? { mode: "enabled" } : { mode: "indefinite" })}
          >
            {notifications.muted ? <BellOffIcon /> : <BellIcon />}
          </button>
        ) : null}
        {manage ? (
          <SidebarMenuTrigger
            actionMenu={actionMenu}
            menuKey={menuKey}
            label={t("channel.settingsFor", { channel: room.name })}
            title={t("channel.settings")}
            className="channel-row-icon"
            icon={<GearIcon />}
            menuWidth={220}
            menuHeight={menuHeight}
          />
        ) : (
          // Without the gear a mouse right-clicks and a keyboard uses the
          // Context Menu key; a touchscreen has neither, so it gets this,
          // always in the markup and shown only to a coarse pointer.
          <SidebarMenuTrigger
            actionMenu={actionMenu}
            menuKey={menuKey}
            label={t("notify.channelOptionsFor", { channel: room.name })}
            title={t("notify.channelOptions")}
            className="channel-row-icon channel-row-touch-menu"
            menuWidth={220}
            menuHeight={menuHeight}
          />
        )}
      </span>
      {actionMenu.active?.key === menuKey ? (
        <ContextMenu descriptor={actionMenu.active} label={label} onClose={actionMenu.close}>
          {notifications ? (
            <>
              <button
                type="button"
                role="menuitem"
                disabled={!notifications.canMarkRead}
                onClick={() => {
                  actionMenu.close();
                  notifications.onMarkRead();
                }}
              >
                <span>{t("notify.markRead")}</span>
                <EyeIcon />
              </button>
              <NotificationMenuItems
                scope="channel"
                muted={notifications.muted}
                level={notifications.level}
                t={t}
                onMute={(request) => {
                  actionMenu.close();
                  notifications.onMute(request);
                }}
                onLevel={(level) => {
                  actionMenu.close();
                  notifications.onLevel(level);
                }}
              />
              {manage ? <MenuSeparator /> : null}
            </>
          ) : null}
          {manage ? (
            <>
              {onRename ? (
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    const trigger = actionMenu.active?.trigger ?? null;
                    actionMenu.close();
                    onRename(trigger);
                  }}
                >
                  <span>{t("channel.rename")}</span>
                  <EditIcon />
                </button>
              ) : null}
              {onAccess ? (
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    const trigger = actionMenu.active?.trigger ?? null;
                    actionMenu.close();
                    onAccess(trigger);
                  }}
                >
                  <span>{t("channel.access")}</span>
                  <LockIcon />
                </button>
              ) : null}
              <label className="channel-move-menu-field">
                <span>{t("channel.moveTo")}</span>
                <select
                  className="input"
                  aria-label={t("channel.moveTo")}
                  value={room.categoryId ?? ""}
                  onChange={(event) => {
                    const categoryId = event.currentTarget.value || null;
                    actionMenu.close();
                    if (categoryId !== room.categoryId) actions.moveTo(categoryId);
                  }}
                >
                  {categories.map((category) => (
                    <option value={category.id ?? ""} key={category.id ?? "uncategorized"}>
                      {category.name}
                    </option>
                  ))}
                </select>
              </label>
              <button
                type="button"
                role="menuitem"
                disabled={!actions.canMoveUp}
                onClick={() => {
                  actionMenu.close();
                  actions.moveUp();
                }}
              >
                {t("channel.moveUp")}
              </button>
              <button
                type="button"
                role="menuitem"
                disabled={!actions.canMoveDown}
                onClick={() => {
                  actionMenu.close();
                  actions.moveDown();
                }}
              >
                {t("channel.moveDown")}
              </button>
              <MenuSeparator />
              <button
                className="is-danger"
                type="button"
                disabled={disabled}
                onClick={() => {
                  actionMenu.close();
                  onRequest();
                }}
              >
                <span>{t("room.deleteChannel")}</span>
                <TrashIcon />
              </button>
            </>
          ) : null}
        </ContextMenu>
      ) : null}
    </>
  );
}
