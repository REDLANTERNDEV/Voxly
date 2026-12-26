import type { useChatController } from "../features/chat/useChatController.js";
import { AuthEntryFrame } from "../features/auth/AuthEntryFrame.js";
import { OpenInDesktop } from "../components/OpenInDesktop.js";
import type { ChatMessage, PublicUser } from "@voxly/shared";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { AppShellSkeleton, MessageListSkeleton } from "../components/AppShellSkeleton.js";
import { AppChrome } from "../components/shell/AppChrome.js";
import { FatalState } from "../components/ui/Primitives.js";
import { InviteRequiredScreen, LandingPage } from "../features/auth/AuthScreens.js";
import { AccessClaimScreen, OwnerClaimScreen } from "../features/auth/ClaimScreens.js";
import { InviteScreen } from "../features/auth/InviteScreen.js";
import { LinkDeviceScreen } from "../features/auth/LinkDeviceScreen.js";
import { DesktopBrowserApproval } from "../features/auth/DesktopBrowserSignIn.js";
import { RecoverScreen } from "../features/auth/RecoverScreen.js";
import { TextRoomScreen } from "../features/chat/TextRoomScreen.js";
import { OwnerPanel } from "../features/owner/OwnerPanel.js";
import { VoiceRoomScreen } from "../features/voice/VoiceRoomScreen.js";
import type { AnalyticsSettings } from "../lib/analytics.js";
import type { LanguageCode } from "../lib/i18n.js";
import type { OutboxEntry } from "../lib/messageOutbox.js";
import type { TimeFormatPreference } from "../lib/timeFormat.js";
import { resolveInitialRoute } from "../lib/navigation.js";
import { applyDesktopSettings, desktopSettingsAvailable } from "../lib/desktopSettings.js";
import { desktopLaunchFromSearch, desktopLaunchId } from "../lib/desktopLinks.js";
import { fetchInviteLaunch } from "../api.js";
import { desktopSurfaceReady, startupSurface } from "../lib/startupSurface.js";
import type { LoadState, Route, ShellActions, ShellModel, Translate } from "./types.js";

export function AppRoutes({
  workspaceReady,
  workspaceError,
  route,
  user,
  authState,
  rtcConfigReady,
  shellProps,
  messages,
  language,
  timeFormat,
  t,
  renderSurface,
  turnstileSiteKey,
  analytics,
  signedOutReason,
  completeAuthentication,
  loadAcceptedServer,
  onOwnerClaimed,
  onAccessClaimed,
  navigate,
  changeLanguage,
  textRoomOutbox,
  textRoomActions
}: {
  route: Route;
  user: PublicUser | null;
  authState: LoadState;
  rtcConfigReady: boolean;
  workspaceReady: boolean;
  workspaceError: boolean;
  shellProps: (ShellModel & ShellActions) | null;
  /** Undefined while the text room's history has not arrived. */
  messages: ChatMessage[] | undefined;
  language: LanguageCode;
  timeFormat: TimeFormatPreference;
  t: Translate;
  renderSurface(surface: ReactNode): ReactNode;
  turnstileSiteKey: string | null;
  analytics: AnalyticsSettings | null;
  /** Why the member is here rather than in the app, when it is worth saying. */
  signedOutReason: "" | "reused" | "revoked" | "request_approved" | "owner_initiated";
  completeAuthentication(user: PublicUser): void;
  loadAcceptedServer(serverId: string): Promise<void>;
  onOwnerClaimed(user: PublicUser): void;
  onAccessClaimed(user: PublicUser, serverId: string): void;
  navigate(path: string): void;
  changeLanguage(language: LanguageCode): void;
  textRoomOutbox: OutboxEntry[];
  textRoomActions: ReturnType<ReturnType<typeof useChatController>["actionsForRoom"]> | null;
}) {
  const reportedReady = useRef(false);
  // The whole-app skeleton belongs to startup. Once a workspace has been drawn,
  // switching to a Server whose channels are still on their way keeps the
  // shell in place and waits inside it, rather than blanking the page.
  const [workspaceShown, setWorkspaceShown] = useState(false);
  if (workspaceReady && !workspaceShown) setWorkspaceShown(true);
  const waitInShell = Boolean(
    user && shellProps && workspaceShown && !workspaceReady && (route.name === "text" || route.name === "voice")
  );
  const [pendingLaunch, setPendingLaunch] = useState<string | null>(null);
  useEffect(() => {
    if (window.__VOXLY_DESKTOP_V1__?.version !== 1) return;
    const receive = (event: Event) => {
      const id: unknown = (event as CustomEvent<unknown>).detail;
      if (typeof id === "string" && desktopLaunchId(id)) setPendingLaunch(id);
    };
    window.addEventListener("voxly:desktop-launch", receive);
    return () => window.removeEventListener("voxly:desktop-launch", receive);
  }, []);
  useEffect(() => {
    if (!pendingLaunch || authState !== "ready") return;
    const id = pendingLaunch;
    setPendingLaunch(null);
    // A browser may have handed this app an Invite rather than a sign-in
    // (ADR-0036). The server knows which; an Invite opens its card here, in
    // the Account this app already holds, and leaves any call running.
    void fetchInviteLaunch(id).then(
      () => navigate(`/invite#launch=${id}`),
      () => {
        // An authenticated desktop Account and any ongoing call remain untouched.
        if (!user) window.location.assign(`/link-device?desktopLaunch=${id}`);
      }
    );
  }, [pendingLaunch, authState, user, navigate]);
  const arrivingLaunchId =
    route.name === "link-device" && window.__VOXLY_DESKTOP_V1__?.version === 1
      ? desktopLaunchFromSearch(window.location.search)
      : undefined;
  const [arrivingKind, setArrivingKind] = useState<"checking" | "sign-in">("checking");
  useEffect(() => {
    if (!arrivingLaunchId) return;
    let current = true;
    void fetchInviteLaunch(arrivingLaunchId).then(
      () => {
        if (current) navigate(`/invite#launch=${arrivingLaunchId}`);
      },
      () => {
        if (current) setArrivingKind("sign-in");
      }
    );
    return () => {
      current = false;
    };
  }, [arrivingLaunchId, navigate]);
  const arrivingDesktopLaunch = Boolean(arrivingLaunchId);
  const existingDesktopSession = arrivingDesktopLaunch && arrivingKind === "sign-in" && Boolean(user);
  useEffect(() => {
    if (existingDesktopSession) navigate("/");
  }, [existingDesktopSession, navigate]);
  useEffect(() => {
    const usable = desktopSurfaceReady({
      routeName: route.name,
      authState,
      desktopLaunch: arrivingDesktopLaunch,
      existingDesktopSession,
      authenticated: Boolean(user),
      rtcConfigReady,
      workspaceReady,
      workspaceError
    });
    if (!reportedReady.current && usable && desktopSettingsAvailable(window)) {
      reportedReady.current = true;
      void applyDesktopSettings({ kind: "ready" }).catch(() => {
        reportedReady.current = false;
      });
    }
  }, [
    authState,
    existingDesktopSession,
    arrivingDesktopLaunch,
    rtcConfigReady,
    workspaceReady,
    workspaceError,
    route.name,
    user
  ]);
  if (
    startupSurface(route.name, authState, arrivingDesktopLaunch) === "entry-loading" ||
    (arrivingDesktopLaunch && arrivingKind === "checking")
  )
    return (
      <AuthEntryFrame language={language} t={t} onLanguageChange={changeLanguage}>
        <p className="account-entry-loading" role="status">
          {t("system.loadingVoxly")}
        </p>
      </AuthEntryFrame>
    );
  if (existingDesktopSession) return renderSurface(<AppShellSkeleton t={t} />);
  if (startupSurface(route.name, authState, arrivingDesktopLaunch) === "shell-skeleton")
    return renderSurface(<AppShellSkeleton t={t} />);
  if (arrivingDesktopLaunch && authState === "error") return renderSurface(<FatalState t={t} />);
  if (authState === "error" && (route.name === "text" || route.name === "voice" || route.name === "owner"))
    return renderSurface(<FatalState t={t} />);
  const workspaceRoute =
    route.name === "text" || route.name === "voice" || route.name === "owner" || route.name === "landing";
  if (user && workspaceRoute && workspaceError) return renderSurface(<FatalState t={t} />);
  if (user && !rtcConfigReady && (route.name === "text" || route.name === "voice" || route.name === "owner"))
    return renderSurface(<AppShellSkeleton t={t} />);
  if (waitInShell && shellProps)
    return renderSurface(
      <AppChrome {...shellProps} mobileTitle={t("common.loading")}>
        <main className="main-panel" id="main-content" aria-busy="true">
          <MessageListSkeleton label={t("common.loading")} />
        </main>
      </AppChrome>
    );
  if (user && workspaceRoute && !workspaceReady) return renderSurface(<AppShellSkeleton t={t} />);
  if (route.name === "owner-claim") {
    return renderSurface(
      <OwnerClaimScreen
        token={route.token}
        language={language}
        t={t}
        onLanguageChange={changeLanguage}
        onClaimed={onOwnerClaimed}
      />
    );
  }
  // Before the signed-out fallback below, which otherwise sends every
  // sessionless route to the invite screen. A member arriving here already has
  // an account; they are proving it from a new Device.
  if (route.name === "link-device") {
    // A full load rather than a client navigation. The session cookie was set
    // by the request that just succeeded, but this app already asked
    // `/api/me` at startup and was told nobody was signed in — so navigating
    // in-place lands on the signed-out landing page and the member has to
    // refresh by hand before Voxly notices them. Reloading straight into the
    // app is what "I linked my phone and it just worked" requires.
    return renderSurface(
      <LinkDeviceScreen
        language={language}
        t={t}
        onLanguageChange={changeLanguage}
        turnstileSiteKey={turnstileSiteKey}
        onLinked={() => window.location.assign(resolveInitialRoute({ isAuthenticated: true, inviteToken: null }))}
      />
    );
  }
  if (route.name === "desktop-verify") {
    return renderSurface(
      <DesktopBrowserApproval
        id={route.id}
        user={user}
        authState={authState}
        language={language}
        t={t}
        onLanguageChange={changeLanguage}
      />
    );
  }
  if (route.name === "desktop-start") {
    return renderSurface(
      <AuthEntryFrame language={language} t={t} onLanguageChange={changeLanguage}>
        <section className="link-panel">
          <strong>{t("desktopSignIn.startTitle")}</strong>
          {user ? (
            <>
              <p className="muted small">{t("desktopSignIn.startCopy")}</p>
              <OpenInDesktop t={t} authenticated />
            </>
          ) : (
            <p className="muted small">{t("desktopSignIn.startSignedOut")}</p>
          )}
        </section>
      </AuthEntryFrame>
    );
  }
  if (route.name === "recover") {
    // A full reload rather than a client navigation: recovery revoked every
    // other session, and the shell must be rebuilt around the new one rather
    // than carrying state that belonged to a session which no longer exists.
    return renderSurface(
      <RecoverScreen
        language={language}
        t={t}
        onLanguageChange={changeLanguage}
        turnstileSiteKey={turnstileSiteKey}
        onRecovered={() => window.location.assign(resolveInitialRoute({ isAuthenticated: true, inviteToken: null }))}
      />
    );
  }
  if (route.name === "access-claim") {
    return renderSurface(
      <AccessClaimScreen
        token={route.token}
        language={language}
        t={t}
        onLanguageChange={changeLanguage}
        onNavigate={navigate}
        onClaimed={onAccessClaimed}
      />
    );
  }
  if (!user && route.name === "landing")
    return (
      <LandingPage
        language={language}
        analytics={analytics}
        signedOutReason={signedOutReason}
        t={t}
        onNavigate={navigate}
        onLanguageChange={changeLanguage}
      />
    );
  if (!user && route.name === "invite" && !route.token && !route.launchId)
    return <InviteRequiredScreen language={language} t={t} onNavigate={navigate} onLanguageChange={changeLanguage} />;
  if (!user || route.name === "invite") {
    return renderSurface(
      <InviteScreen
        // A second invite opened while the card is showing is a new card, not an edit of this one.
        key={route.name === "invite" ? (route.launchId ?? route.token) : ""}
        initialToken={route.name === "invite" ? route.token : ""}
        initialLaunchId={route.name === "invite" ? route.launchId : undefined}
        existingUser={Boolean(user)}
        currentUser={user}
        turnstileSiteKey={turnstileSiteKey}
        language={language}
        timeFormat={timeFormat}
        t={t}
        onLanguageChange={changeLanguage}
        onAccepted={(accepted, serverId) => {
          completeAuthentication(accepted);
          void loadAcceptedServer(serverId).catch(() => navigate("/"));
        }}
      />
    );
  }
  if (!shellProps) return renderSurface(<AppShellSkeleton t={t} />);
  // The owner panel covers the whole installation, so only the Installation owner opens it (ADR-0038).
  if (
    route.name === "owner" &&
    (shellProps.user.role !== "owner" || !shellProps.servers.some((server) => server.id === route.serverId))
  )
    return renderSurface(<AppShellSkeleton t={t} />);
  if (route.name === "owner")
    return renderSurface(
      <OwnerPanel
        user={shellProps.user}
        currentNickname={shellProps.currentNickname}
        activeServerId={shellProps.activeServerId}
        rooms={shellProps.rooms}
        roomHistory={shellProps.roomHistory}
        language={shellProps.language}
        timeFormat={shellProps.timeFormat}
        deletionRequestRevision={shellProps.deletionRequestRevision}
        t={shellProps.t}
        onNavigate={shellProps.onNavigate}
        onCreateServer={shellProps.onCreateServer}
      />
    );
  if (route.name === "voice")
    return renderSurface(
      <AppChrome {...shellProps} mobileTitle={shellProps.currentRoom?.name ?? t("room.lobbyVoice")}>
        <VoiceRoomScreen
          screenConnectionWarnings={shellProps.screenConnectionWarnings}
          screenHeights={shellProps.screenHeights}
          voiceError={shellProps.voiceError}
          voiceErrorRevision={shellProps.voiceErrorRevision}
          micLockedByRoom={shellProps.micLockedByRoom}
          microphoneTestActive={shellProps.microphoneTestActive}
          voiceModeration={shellProps.voiceModeration}
          onLeaveVoice={shellProps.onLeaveVoice}
          onToggleControl={shellProps.onToggleControl}
          user={shellProps.user}
          currentNickname={shellProps.currentNickname}
          route={shellProps.route}
          activeServerId={shellProps.activeServerId}
          rooms={shellProps.rooms}
          socketState={shellProps.socketState}
          activeVoiceRoomId={shellProps.activeVoiceRoomId}
          controls={shellProps.controls}
          visualTargets={shellProps.visualTargets}
          voiceSnapshots={shellProps.voiceSnapshots}
          musicQueues={shellProps.musicQueues}
          remoteStreams={shellProps.remoteStreams}
          peerConnectionStates={shellProps.peerConnectionStates}
          screenPlaybackStates={shellProps.screenPlaybackStates}
          onScreenPlaybackReady={shellProps.onScreenPlaybackReady}
          onRetryScreenPlayback={shellProps.onRetryScreenPlayback}
          localPreviews={shellProps.localPreviews}
          memberVolumes={shellProps.memberVolumes}
          screenVolumes={shellProps.screenVolumes}
          roomHistory={shellProps.roomHistory}
          pendingLiveWatch={shellProps.pendingLiveWatch}
          audioLevels={shellProps.audioLevels}
          t={shellProps.t}
          currentRoom={shellProps.currentRoom}
          onNavigate={shellProps.onNavigate}
          onJoinVoice={shellProps.onJoinVoice}
          onWatchLive={shellProps.onWatchLive}
          onLiveWatchHandled={shellProps.onLiveWatchHandled}
          onRequestVoiceSnapshot={shellProps.onRequestVoiceSnapshot}
          onSetVisualSubscriptions={shellProps.onSetVisualSubscriptions}
          onMusicControl={shellProps.onMusicControl}
          onMemberVolumeChange={shellProps.onMemberVolumeChange}
          onScreenVolumeChange={shellProps.onScreenVolumeChange}
        />
      </AppChrome>
    );
  if (route.name !== "text" || !textRoomActions) return renderSurface(<AppShellSkeleton t={t} />);
  return renderSurface(
    <AppChrome {...shellProps} mobileTitle={shellProps.currentRoom?.name ?? shellProps.t("room.textRoom")}>
      <TextRoomScreen
        key={shellProps.currentRoom?.id}
        canPin={Boolean(
          shellProps.servers
            .find((server) => server.id === shellProps.activeServerId)
            ?.permissions.includes("manageMessages")
        )}
        canMentionAllRoles={Boolean(
          shellProps.servers
            .find((server) => server.id === shellProps.activeServerId)
            ?.permissions.includes("manageRoles")
        )}
        serverMembers={shellProps.serverMembers}
        onlineUsers={shellProps.onlineUsers}
        contextMessages={textRoomActions.contextMessages}
        pinRevision={textRoomActions.pinRevision}
        identityChanges={textRoomActions.identityChanges}
        onOpenContext={textRoomActions.openContext}
        onBackToLatest={textRoomActions.backToLatest}
        onPin={textRoomActions.pin}
        onReact={textRoomActions.react}
        onClearReactions={textRoomActions.clearReactions}
        onWave={textRoomActions.wave}
        user={shellProps.user}
        language={shellProps.language}
        timeFormat={shellProps.timeFormat}
        memberPanelOpen={shellProps.memberPanelOpen}
        onMemberPanelOpenChange={shellProps.onMemberPanelOpenChange}
        externalPreviews={shellProps.externalPreviews}
        t={shellProps.t}
        currentRoom={shellProps.currentRoom}
        rooms={shellProps.rooms}
        roomHistory={shellProps.roomHistory}
        activeServerId={shellProps.activeServerId}
        onNavigate={shellProps.onNavigate}
        messages={messages ?? []}
        historyLoading={messages === undefined}
        outbox={textRoomOutbox}
        onSendMessage={textRoomActions.send}
        onRetrySend={textRoomActions.retrySend}
        onDiscardSend={textRoomActions.discardSend}
        onUpdateMessage={textRoomActions.update}
        onDeleteMessage={textRoomActions.delete}
        onSuppressEmbed={textRoomActions.suppressEmbed}
        unreadState={shellProps.currentRoom ? shellProps.roomNotificationStates[shellProps.currentRoom.id] : undefined}
        onMarkRoomRead={shellProps.onMarkRoomRead}
      />
    </AppChrome>
  );
}
