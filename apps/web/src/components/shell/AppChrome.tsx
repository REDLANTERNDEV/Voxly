import type { PresenceUser } from "@voxly/shared";
import type { ComponentProps, ReactNode } from "react";
import { useCallback, useEffect, useMemo, useReducer, useRef, useState } from "react";
import { memberRolesMenu, moderationActor } from "../../app/presentation.js";
import type { MemberAction, ShellActions, ShellModel } from "../../app/types.js";
import { ConfirmDialog, NicknameDialog } from "../../components/ui/Dialogs.js";
import { MenuIcon, UsersIcon } from "../../components/ui/Icons.js";
import { BrandLockup } from "../../components/ui/Navigation.js";
import { NotificationViewport, useNotificationCenter } from "../../components/ui/Notifications.js";
import type { AppNotification } from "../../lib/notifications.js";
import { contextMenuReducer, createContextMenuDescriptor } from "../../lib/contextMenu.js";
import { type TranslationKey } from "../../lib/i18n.js";
import { canMemberRead, channelAudience, memberPresenceState } from "../../lib/memberDirectory.js";
import { firstServerRoomPath } from "../../lib/navigation.js";
import { settingsRequestEvent, type RequestedSettingsSection } from "../../lib/settingsNavigation.js";
import { ChannelRail } from "./ChannelRail.js";
import { MemberPanel } from "./MemberPanel.js";
import { MusicWindow, missedRefusalMs } from "./MusicWindow.js";
import { ProfileCard } from "./ProfileCard.js";
import { ProfileDialog } from "./ProfileDialog.js";
import { anchorReturnFocus, type PopoverAnchor } from "../ui/AnchoredPopover.js";
import { ProfileCardContext, type OpenProfileCard, type ProfileCardPerson } from "../../app/profileCardContext.js";
import { requestComposerMention } from "../../lib/composerMention.js";
import { SettingsDialog, type SettingsSection } from "./SettingsDialog.js";
import type { SidebarActionMenuController } from "./SidebarMenus.js";
import { VoiceDock } from "./VoiceDock.js";
import { selfPresenceState } from "../../lib/presenceChoice.js";
import { serverVoiceActivities } from "../../lib/serverVoiceActivity.js";
import { StageActionsContext } from "./StageMemberActions.js";
import { WorkspaceRail } from "./WorkspaceRail.js";
import { ServerSettingsWindow } from "../../features/serverSettings/ServerSettingsWindow.js";
import type { ServerMenuItem } from "../../lib/serverSettings.js";
import type { RailRequest } from "./ChannelRail.js";
import { ServerRolesContext } from "../../app/serverRolesContext.js";
export function AppChrome(props: ShellModel & ShellActions & { children: ReactNode; mobileTitle: string }) {
  const { onCloseAudioSettings } = props;
  const mobileRoomsRef = useRef<HTMLButtonElement | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("account");
  const [settingsContextError, setSettingsContextError] = useState<TranslationKey | "">("");
  const [profileOpen, setProfileOpen] = useState(false);
  const [serverSettingsOpen, setServerSettingsOpen] = useState(false);
  const [railRequest, setRailRequest] = useState<RailRequest | null>(null);
  const railNonceRef = useRef(0);
  const clearRailRequest = useCallback(() => setRailRequest(null), []);
  const [nicknameTarget, setNicknameTarget] = useState<{
    user: PresenceUser;
    returnFocus: HTMLElement | null;
  } | null>(null);
  const [pendingMemberAction, setPendingMemberAction] = useState<{
    user: PresenceUser;
    roomId?: string;
    action: MemberAction;
    returnFocus: HTMLElement | null;
  } | null>(null);
  const [activeActionMenu, dispatchActionMenu] = useReducer(contextMenuReducer, null);
  const notifications = useNotificationCenter();
  const { push: pushNotification, dismiss: dismissNotification } = notifications;
  const deletionRequestRevisionRef = useRef(props.deletionRequestRevision);
  const previousVoiceErrorRef = useRef(props.voiceError);
  const closeActionMenu = useCallback(() => dispatchActionMenu({ type: "close" }), []);
  const openSettings = useCallback((section: SettingsSection = "account", contextError: TranslationKey | "" = "") => {
    setSettingsSection(section);
    setSettingsContextError(contextError);
    setSettingsOpen(true);
  }, []);
  const closeSettings = useCallback(() => {
    onCloseAudioSettings();
    setSettingsOpen(false);
    setSettingsContextError("");
  }, [onCloseAudioSettings]);
  const openActionMenu = useCallback((input: Parameters<SidebarActionMenuController["open"]>[0]) => {
    dispatchActionMenu({
      type: "open",
      menu: createContextMenuDescriptor({
        ...input,
        viewportWidth: window.innerWidth,
        viewportHeight: window.innerHeight
      })
    });
  }, []);
  const { channelsByServer, voiceSnapshots, activeVoiceRoomId } = props;
  const serverVoiceActivity = useMemo(
    () => serverVoiceActivities(channelsByServer, voiceSnapshots, activeVoiceRoomId),
    [channelsByServer, voiceSnapshots, activeVoiceRoomId]
  );
  const actionMenu = useMemo<SidebarActionMenuController>(
    () => ({
      active: activeActionMenu,
      close: closeActionMenu,
      open: openActionMenu
    }),
    [activeActionMenu, closeActionMenu, openActionMenu]
  );
  const openProfile = useCallback(() => setProfileOpen(true), []);
  const [profileCard, setProfileCard] = useState<{ person: ProfileCardPerson; anchor: PopoverAnchor } | null>(null);
  const closeProfileCard = useCallback(() => setProfileCard(null), []);
  // Pressing the same name again puts its card away.
  const openProfileCard = useCallback<OpenProfileCard>(
    (person, anchor) =>
      setProfileCard((current) =>
        current && current.anchor === anchor && current.person.userId === person.userId ? null : { person, anchor }
      ),
    []
  );
  const { activeServerId, onSelectServer } = props;
  // The server menu acts on the Server it was opened for, which may not be the
  // one on screen yet: switch to it first, then do what was asked there.
  const runServerMenuItem = useCallback(
    async (serverId: string, item: ServerMenuItem) => {
      if (serverId !== activeServerId) await onSelectServer(serverId);
      if (item === "settings") {
        setServerSettingsOpen(true);
        return;
      }
      const kind = item === "invite" ? "invite" : item === "createChannel" ? "room" : "category";
      railNonceRef.current += 1;
      setRailRequest({ kind, nonce: railNonceRef.current });
    },
    [activeServerId, onSelectServer]
  );
  const selfPresence = selfPresenceState(
    props.presenceChoice.status,
    props.onlineUsers.find((member) => member.userId === props.user.id)?.status
  );

  useEffect(() => {
    closeActionMenu();
    closeProfileCard();
  }, [closeActionMenu, closeProfileCard, props.activeServerId, props.currentRoom?.id, props.drawer, props.route.name]);

  useEffect(() => {
    const handleSettingsRequest = (event: Event) =>
      openSettings((event as CustomEvent<RequestedSettingsSection>).detail);
    window.addEventListener(settingsRequestEvent, handleSettingsRequest);
    return () => window.removeEventListener(settingsRequestEvent, handleSettingsRequest);
  }, [openSettings]);

  useEffect(() => {
    const previous = previousVoiceErrorRef.current;
    previousVoiceErrorRef.current = props.voiceError;
    if (previous.startsWith("voiceError.microphone") && previous !== props.voiceError) {
      dismissNotification(`voice-error:${previous}`);
      setSettingsContextError((current) => (current === previous ? "" : current));
    }
    if (!props.voiceError) return;
    pushNotification({
      id: `voice-error:${props.voiceError}`,
      tone: "danger",
      titleKey: "notification.voiceErrorTitle",
      messageKey: props.voiceError,
      timeoutMs: null,
      action: props.voiceError === "voiceError.microphoneDisconnected" ? undefined : "open-audio-settings"
    });
  }, [pushNotification, dismissNotification, props.voiceError, props.voiceErrorRevision]);

  useEffect(() => {
    if (!props.voiceNotice) return;
    pushNotification({
      id: `voice-notice:${props.voiceNotice}`,
      tone: "neutral",
      titleKey: "notification.voiceNoticeTitle",
      messageKey: props.voiceNotice,
      timeoutMs: 5_200
    });
  }, [pushNotification, props.voiceNotice, props.voiceNoticeRevision]);

  useEffect(() => {
    if (props.deletionRequestRevision === deletionRequestRevisionRef.current) return;
    deletionRequestRevisionRef.current = props.deletionRequestRevision;
    pushNotification({
      id: `account-deletion-request:${props.deletionRequestRevision}`,
      tone: "danger",
      titleKey: "notification.accountDeletionRequestTitle",
      messageKey: "notification.accountDeletionRequestCopy",
      timeoutMs: null
    });
  }, [pushNotification, props.deletionRequestRevision]);

  const handleNotificationAction = useCallback(
    (item: AppNotification) => {
      if (item.action === "open-audio-settings") openSettings("audio", item.messageKey);
    },
    [openSettings]
  );

  // What a question about a member goes back to: whatever opened the card it was
  // asked from, or else the menu.
  const requestMemberAction = (member: PresenceUser, action: MemberAction, roomId?: string) => {
    const returnFocus = profileCard ? anchorReturnFocus(profileCard.anchor) : (activeActionMenu?.trigger ?? null);
    closeActionMenu();
    setPendingMemberAction({ user: member, action, roomId, returnFocus });
  };
  const stageActions: ComponentProps<typeof StageActionsContext.Provider>["value"] = {
    activeServerId: props.activeServerId,
    servers: props.servers,
    serverRoles: props.serverRoles,
    user: props.user,
    rooms: props.rooms,
    memberVolumes: props.memberVolumes,
    activeVoiceRoomId: props.activeVoiceRoomId,
    controls: props.controls,
    micLockedByRoom: props.micLockedByRoom,
    voiceModeration: props.voiceModeration,
    socketState: props.socketState,
    microphoneTestActive: props.microphoneTestActive,
    t: props.t,
    onMemberVolumeChange: props.onMemberVolumeChange,
    onVoiceModeration: props.onVoiceModeration,
    onSetMemberRole: props.onSetMemberRole,
    onMoveMember: props.onMoveMember,
    onToggleControl: props.onToggleControl,
    actionMenu,
    onRequestNickname: (member, returnFocus) => setNicknameTarget({ user: member, returnFocus }),
    onRequestMemberAction: requestMemberAction
  };

  const cardUserId = profileCard?.person.userId;
  const cardMember = props.serverMembers.find((member) => member.userId === cardUserId);
  const cardIsSelf = cardUserId === props.user.id;
  const cardOnline = props.onlineUsers.find((member) => member.userId === cardUserId);
  const cardVoiceRoom = props.rooms.voice.find((room) =>
    props.voiceSnapshots[room.id]?.members.some((member) => member.user.userId === cardUserId)
  );
  // Server settings cover the Draft a Mention would go into.
  const writableRoom =
    props.route.name === "text" && props.currentRoom?.canEnter && !serverSettingsOpen ? props.currentRoom : null;
  const canMentionCardMember =
    writableRoom &&
    cardMember?.mentionCode &&
    !cardMember.isBot &&
    canMemberRead(writableRoom, cardMember, props.serverRoles);

  return (
    <ServerRolesContext.Provider value={props.serverRoles}>
      <ProfileCardContext.Provider value={openProfileCard}>
        <StageActionsContext.Provider value={stageActions}>
          <a className="skip-link" href="#main-content">
            {props.t("shell.skip")}
          </a>
          <div
            className={`drawer-scrim ${props.drawer ? "is-visible" : ""}`}
            onClick={() => props.onDrawerChange(null)}
          />
          <div className="mobile-topbar">
            <button
              ref={mobileRoomsRef}
              className="icon-btn"
              type="button"
              onClick={() => props.onDrawerChange(props.drawer === "channels" ? null : "channels")}
              aria-label={props.t("common.rooms")}
            >
              <MenuIcon />
              <span>{props.t("common.rooms")}</span>
            </button>
            <BrandLockup
              title={props.mobileTitle}
              subtitle=""
              href={firstServerRoomPath(
                props.activeServerId,
                [...props.rooms.text, ...props.rooms.voice],
                props.roomHistory[props.activeServerId]?.text
              )}
              onNavigate={props.onNavigate}
            />
            <button
              className="icon-btn"
              type="button"
              onClick={() => props.onDrawerChange(props.drawer === "members" ? null : "members")}
              aria-label={props.t("common.users")}
            >
              <UsersIcon />
              <span>{props.t("common.users")}</span>
            </button>
          </div>
          <MusicWindow
            activeVoiceRoomId={props.activeVoiceRoomId}
            voiceSnapshots={props.voiceSnapshots}
            musicQueues={props.musicQueues}
            socketState={props.socketState}
            user={props.user}
            onMusicControl={props.onMusicControl}
            onMissedRefusal={(messageKey) =>
              pushNotification({
                id: `music-refusal:${messageKey}`,
                tone: "danger",
                titleKey: "music.title",
                messageKey,
                timeoutMs: missedRefusalMs
              })
            }
            t={props.t}
          >
            <div
              className={`app-shell ${props.route.name === "voice" ? "is-voice-stage" : ""} ${
                props.route.name === "text" && !props.memberPanelOpen ? "is-members-hidden" : ""
              } drawer-${props.drawer ?? "none"}`}
            >
              <WorkspaceRail
                actionMenu={actionMenu}
                serverNotificationState={props.serverNotificationState}
                serverNotificationTime={props.serverNotificationTime}
                serverNotificationError={props.serverNotificationError}
                onServerNotificationSettingsChange={props.onServerNotificationSettingsChange}
                activeServerId={props.activeServerId}
                serverVoiceActivity={serverVoiceActivity}
                rooms={props.rooms}
                roomHistory={props.roomHistory}
                servers={props.servers}
                t={props.t}
                onNavigate={props.onNavigate}
                onSelectServer={async (serverId) => {
                  await props.onSelectServer(serverId);
                  props.onDrawerChange(null);
                  mobileRoomsRef.current?.focus();
                }}
                onCloseDrawer={() => {
                  props.onDrawerChange(null);
                  mobileRoomsRef.current?.focus();
                }}
                onOpenSettings={() => openSettings()}
                onServerMenuItem={(serverId, item) => {
                  void runServerMenuItem(serverId, item).catch(() => undefined);
                }}
              />
              <ChannelRail
                railRequest={railRequest}
                onRailRequestHandled={clearRailRequest}
                mobileStatus={
                  <div className="mobile-drawer-status">
                    <VoiceDock
                      {...props}
                      surface="drawer"
                      onOpenSettings={() => openSettings()}
                      onOpenAudioSettings={() => openSettings("audio")}
                      onOpenProfile={openProfile}
                    />
                  </div>
                }
                onOpenSettings={() => openSettings()}
                onToggleControl={props.onToggleControl}
                micLockedByRoom={props.micLockedByRoom}
                activeServerId={props.activeServerId}
                activeVoiceRoomId={props.activeVoiceRoomId}
                appConfig={props.appConfig}
                audioDevices={props.audioDevices}
                audioLevels={props.audioLevels}
                controls={props.controls}
                currentNickname={props.currentNickname}
                language={props.language}
                memberVolumes={props.memberVolumes}
                microphoneTestActive={props.microphoneTestActive}
                microphoneTestError={props.microphoneTestError}
                noiseSuppression={props.noiseSuppression}
                noiseSuppressionSupported={props.noiseSuppressionSupported}
                notificationSounds={props.notificationSounds}
                rooms={props.rooms}
                categories={props.categories}
                uncategorizedPosition={props.uncategorizedPosition}
                route={props.route}
                servers={props.servers}
                socketState={props.socketState}
                t={props.t}
                theme={props.theme}
                roomIndicators={props.roomIndicators}
                roomNotificationStates={props.roomNotificationStates}
                serverNotificationTime={props.serverNotificationTime}
                onRoomNotificationSettingsChange={props.onRoomNotificationSettingsChange}
                onMarkRoomRead={props.onMarkRoomRead}
                user={props.user}
                voiceModeration={props.voiceModeration}
                voiceSnapshots={props.voiceSnapshots}
                callStarts={props.callStarts}
                onCloseAudioSettings={props.onCloseAudioSettings}
                onCreateRoom={props.onCreateRoom}
                onCreateCategory={props.onCreateCategory}
                onRenameCategory={props.onRenameCategory}
                onDeleteCategory={props.onDeleteCategory}
                onSaveRoomLayout={props.onSaveRoomLayout}
                onRenameRoom={props.onRenameRoom}
                onUpdateRoomAccess={props.onUpdateRoomAccess}
                serverMembers={props.serverMembers}
                onDeleteRoom={props.onDeleteRoom}
                onInputVolumeChange={props.onInputVolumeChange}
                onJoinVoice={props.onJoinVoice}
                onLanguageChange={props.onLanguageChange}
                onMemberVolumeChange={props.onMemberVolumeChange}
                onNavigate={props.onNavigate}
                onNoiseSuppressionChange={props.onNoiseSuppressionChange}
                onNotificationSoundsChange={props.onNotificationSoundsChange}
                onOutputVolumeChange={props.onOutputVolumeChange}
                onSelectServer={props.onSelectServer}
                onThemeChange={props.onThemeChange}
                onToggleMicrophoneTest={props.onToggleMicrophoneTest}
                onSetMemberRole={props.onSetMemberRole}
                serverRoles={props.serverRoles}
                onMoveMember={props.onMoveMember}
                onVoiceModeration={props.onVoiceModeration}
                onWatchLive={props.onWatchLive}
                actionMenu={actionMenu}
                onRequestNickname={(member, returnFocus) => setNicknameTarget({ user: member, returnFocus })}
                onRequestMemberAction={requestMemberAction}
              />
              {props.children}
              <MemberPanel
                selfVoice={
                  props.activeVoiceRoomId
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
                // A private channel lists only those with access to it (ADR-0037),
                // and follows its access as the room list refreshes.
                members={[...channelAudience(props.currentRoom, props.serverMembers, props.serverRoles)]}
                onlineUsers={[...channelAudience(props.currentRoom, props.onlineUsers, props.serverRoles)]}
                scopedToChannel={Boolean(props.currentRoom?.isPrivate && props.currentRoom.canEnter)}
                selfPresence={selfPresence}
                voiceRooms={props.rooms.voice}
                voiceSnapshots={props.voiceSnapshots}
                currentUser={props.user}
                actor={moderationActor(props)}
                memberVolumes={props.memberVolumes}
                onMemberVolumeChange={props.onMemberVolumeChange}
                onVoiceModeration={props.onVoiceModeration}
                serverRoles={props.serverRoles}
                rolesMenuFor={(member) => memberRolesMenu(props, member)}
                onMoveMember={props.onMoveMember}
                onRequestNickname={(member, returnFocus) => setNicknameTarget({ user: member, returnFocus })}
                onRequestMemberAction={requestMemberAction}
                actionMenu={actionMenu}
                t={props.t}
              />
              <VoiceDock
                activeServerId={props.activeServerId}
                serverRoles={props.serverRoles}
                activeVoiceRoomId={props.activeVoiceRoomId}
                channelsByServer={props.channelsByServer}
                serverAnswering={props.serverAnswering}
                voiceQuality={props.voiceQuality}
                voiceSnapshots={props.voiceSnapshots}
                microphoneHealthWarning={props.microphoneHealthWarning}
                onOpenAudioSettings={() => openSettings("audio")}
                onOpenSettings={() => openSettings()}
                onOpenProfile={openProfile}
                controls={props.controls}
                currentNickname={props.currentNickname}
                currentRoom={props.currentRoom}
                onlineUsers={props.onlineUsers}
                serverMembers={props.serverMembers}
                presenceChoice={props.presenceChoice}
                language={props.language}
                timeFormat={props.timeFormat}
                onPresenceChoiceChange={props.onPresenceChoiceChange}
                microphoneTestActive={props.microphoneTestActive}
                route={props.route}
                rooms={props.rooms}
                servers={props.servers}
                socketState={props.socketState}
                t={props.t}
                user={props.user}
                voiceModeration={props.voiceModeration}
                micLockedByRoom={props.micLockedByRoom}
                onJoinVoice={props.onJoinVoice}
                onLeaveVoice={props.onLeaveVoice}
                onLogout={props.onLogout}
                onNavigate={props.onNavigate}
                onToggleControl={props.onToggleControl}
              />
            </div>
          </MusicWindow>
          <NotificationViewport
            items={notifications.notifications}
            suspended={settingsOpen || profileOpen}
            t={props.t}
            onDismiss={notifications.dismiss}
            onExpire={notifications.expire}
            onAction={handleNotificationAction}
          />
          {settingsOpen ? (
            <SettingsDialog
              {...props}
              initialSection={settingsSection}
              contextError={settingsContextError}
              onClose={closeSettings}
              onOpenProfile={openProfile}
            />
          ) : null}
          {serverSettingsOpen ? (
            <ServerSettingsWindow
              user={props.user}
              servers={props.servers}
              serverRoles={props.serverRoles}
              activeServerId={props.activeServerId}
              rooms={props.rooms}
              appConfig={props.appConfig}
              language={props.language}
              timeFormat={props.timeFormat}
              t={props.t}
              onUpdateServerName={props.onUpdateServerName}
              onSetAfkTimeout={props.onSetAfkTimeout}
              onSetWelcome={props.onSetWelcome}
              onDeleteServer={props.onDeleteServer}
              onModerateMember={props.onModerateMember}
              onVoiceModeration={props.onVoiceModeration}
              onUpdateMemberNickname={props.onUpdateMemberNickname}
              serverMembers={props.serverMembers}
              onCreateRole={props.onCreateRole}
              onUpdateRole={props.onUpdateRole}
              onReorderRoles={props.onReorderRoles}
              onDeleteRole={props.onDeleteRole}
              onSetMemberRole={props.onSetMemberRole}
              onClose={() => setServerSettingsOpen(false)}
            />
          ) : null}
          {/* A sibling of Settings, never a child: React portal events bubble through
          the component tree, and Settings closes on a mousedown that reaches its
          backdrop. Closing this dialog leaves Settings open beneath it. */}
          {profileOpen ? (
            <ProfileDialog
              user={props.user}
              activeServerId={props.activeServerId}
              selfState={selfPresence}
              t={props.t}
              onSave={props.onUpdateOwnNickname}
              onClose={() => setProfileOpen(false)}
            />
          ) : null}
          {nicknameTarget ? (
            <NicknameDialog
              user={nicknameTarget.user}
              returnFocus={nicknameTarget.returnFocus}
              t={props.t}
              onCancel={() => setNicknameTarget(null)}
              onSave={async (nickname) => {
                await props.onUpdateMemberNickname(nicknameTarget.user.userId, nickname);
                setNicknameTarget(null);
              }}
            />
          ) : null}
          {pendingMemberAction ? (
            <ConfirmDialog
              cancelLabel={props.t("common.cancel")}
              title={props.t(`member.${pendingMemberAction.action}Title` as TranslationKey, {
                nickname: pendingMemberAction.user.nickname
              })}
              copy={props.t(`member.${pendingMemberAction.action}Copy` as TranslationKey)}
              confirmLabel={props.t(`member.${pendingMemberAction.action}` as TranslationKey)}
              onCancel={() => {
                const { returnFocus } = pendingMemberAction;
                setPendingMemberAction(null);
                window.setTimeout(() => returnFocus?.focus(), 0);
              }}
              onConfirm={() => {
                const pending = pendingMemberAction;
                setPendingMemberAction(null);
                if (pending.action === "disconnect" && pending.roomId) {
                  void props.onDisconnectMember(pending.roomId, pending.user.userId);
                } else if (pending.action === "kick" || pending.action === "ban") {
                  void props.onModerateMember(pending.user.userId, pending.action);
                }
              }}
            />
          ) : null}
          {profileCard ? (
            <ProfileCard
              key={profileCard.person.userId}
              person={profileCard.person}
              anchor={profileCard.anchor}
              serverId={props.activeServerId}
              member={cardMember}
              presence={cardIsSelf ? selfPresence : memberPresenceState(cardOnline ?? {}, Boolean(cardOnline))}
              isSelf={cardIsSelf}
              voiceRoomId={cardVoiceRoom?.id ?? null}
              moderation={
                cardVoiceRoom &&
                props.voiceSnapshots[cardVoiceRoom.id]?.members.find((member) => member.user.userId === cardUserId)
                  ?.moderation
              }
              language={props.language}
              t={props.t}
              onMention={
                canMentionCardMember && cardMember
                  ? () => {
                      closeProfileCard();
                      props.onDrawerChange(null);
                      // After the card has handed focus back, so the composer keeps it.
                      requestAnimationFrame(() => requestComposerMention(cardMember));
                    }
                  : undefined
              }
              onEditProfile={() => {
                closeProfileCard();
                // Likewise, so closing the dialog goes back to what opened the card.
                requestAnimationFrame(openProfile);
              }}
              onSelectServer={(serverId) => {
                closeProfileCard();
                setServerSettingsOpen(false);
                void props.onSelectServer(serverId);
              }}
              onClose={closeProfileCard}
            />
          ) : null}
        </StageActionsContext.Provider>
      </ProfileCardContext.Provider>
    </ServerRolesContext.Provider>
  );
}
