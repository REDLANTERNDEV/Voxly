// Disposable state and media only; these fixtures never use a real capture or Account.
import React, { useEffect, useState } from "react";
import { SettingsDialog } from "../../src/components/shell/SettingsDialog.js";
import { LiveStreamPopover } from "../../src/components/LiveStreamPopover.js";
import { ScreenIcon } from "../../src/components/ui/Icons.js";
import { createRoot } from "react-dom/client";
import { StageActionsContext } from "../../src/components/shell/StageMemberActions.js";
import { MusicWindow } from "../../src/components/shell/MusicWindow.js";
import { VoiceDock } from "../../src/components/shell/VoiceDock.js";
import { VoiceRoomScreen } from "../../src/features/voice/VoiceRoomScreen.js";
import { InviteScreen } from "../../src/features/auth/InviteScreen.js";
import { OwnerClaimScreen, AccessClaimScreen } from "../../src/features/auth/ClaimScreens.js";
import { LinkDeviceScreen } from "../../src/features/auth/LinkDeviceScreen.js";
import { RecoverScreen } from "../../src/features/auth/RecoverScreen.js";
import { DesktopBrowserApproval } from "../../src/features/auth/DesktopBrowserSignIn.js";
import { createInitialVoiceControls } from "../../src/lib/voiceControls.js";
import { translate } from "../../src/lib/i18n.js";
import "../../src/styles.css";
import "../../src/visual-refresh.css";
const params = new URLSearchParams(location.search);
const user = { id: "self", nickname: "Mira", role: "member", bannedAt: null };
const room = {
  id: "voice",
  serverId: "fixture",
  kind: "voice",
  categoryId: null,
  name: "Lobby",
  isAfk: false,
  position: 0
};
const member = {
  user: { userId: "publisher", nickname: "Alex", role: "member" },
  media: { mic: true, camera: false, screen: true, speaking: true, deafened: false },
  moderation: { muted: false, deafened: false },
  mediaInstanceId: "publisher"
};
function SettingsFixture() {
  const [revision, setRevision] = useState(0),
    [input, setInput] = useState("mic-a"),
    [output, setOutput] = useState("speaker-a"),
    [open, setOpen] = useState(true);
  useEffect(() => {
    const timer = setInterval(() => setRevision((value) => value + 1), 1000);
    return () => clearInterval(timer);
  }, []);
  const t = (key, values) => translate("en", key, values);
  const devices = {
    inputs: [
      { deviceId: "mic-a", label: "Microphone A" },
      { deviceId: "mic-b", label: "Microphone B" }
    ],
    outputs: [
      { deviceId: "speaker-a", label: "Speaker A" },
      { deviceId: "speaker-b", label: "Speaker B" }
    ],
    selectedInputId: input,
    selectedOutputId: output,
    loading: false,
    error: "",
    errorOccurrences: 0,
    errorRevision: 0,
    unavailableSelections: [],
    outputSelectionSupported: true,
    refresh: async () => {},
    selectInput: setInput,
    selectOutput: async (value) => setOutput(value)
  };
  return (
    <>
      <output>Updates: {revision}</output>
      {open ? (
        <SettingsDialog
          user={user}
          audioDevices={devices}
          initialSection="audio"
          t={t}
          audioLevels={{ input: 100, output: 100 }}
          noiseSuppression={false}
          noiseSuppressionSupported={true}
          notificationSounds={{}}
          microphoneTestActive={false}
          microphoneTestError=""
          microphoneTestErrorOccurrences={0}
          microphoneTestErrorRevision={0}
          onCloseAudioSettings={() => {}}
          onClose={() => setOpen(false)}
          onToggleMicrophoneTest={async () => {}}
          onNoiseSuppressionChange={() => {}}
          onInputVolumeChange={() => {}}
          onOutputVolumeChange={() => {}}
        />
      ) : null}
    </>
  );
}
window.fetch = async (input, options) => {
  if (params.get("state") === "loading") return new Promise(() => {});
  const path = String(input);
  let result = { error: "invalid_token" },
    status = 400;
  if (path.includes("/preview")) {
    result = { serverName: "Community", expiresAt: null, remainingUses: 5 };
    status = 200;
  }
  if (path.includes("/desktop-authorizations")) {
    result = {
      confirmation: "482917",
      label: "Voxly desktop",
      origin: "https://chat.example.com",
      expiresAt: new Date(Date.now() + 90000).toISOString(),
      status: "pending"
    };
    status = 200;
  }
  return new Response(JSON.stringify(result), { status, headers: { "content-type": "application/json" } });
};
function Check() {
  const [language, setLanguage] = useState(params.get("lang") === "tr" ? "tr" : "en");
  const [joined, setJoined] = useState(false),
    [targets, setTargets] = useState([]),
    [pending, setPending] = useState(null),
    [live, setLive] = useState(true);
  const [memberMenu, setMemberMenu] = useState(null);
  const [offline, setOffline] = useState(false);
  const [errorRevision, setErrorRevision] = useState(0);
  const [missedRefusal, setMissedRefusal] = useState("");
  const [stream] = useState(() => {
    const canvas = document.createElement("canvas");
    canvas.width = 1280;
    canvas.height = 720;
    const paint = canvas.getContext("2d");
    paint.fillStyle = "#25292e";
    paint.fillRect(0, 0, 1280, 720);
    paint.fillStyle = "#e5e7eb";
    paint.font = "48px sans-serif";
    paint.fillText("Disposable screen source", 80, 360);
    const media = canvas.captureStream(1);
    const audio = new AudioContext();
    const destination = audio.createMediaStreamDestination();
    destination.stream.getAudioTracks().forEach((track) => media.addTrack(track));
    return media;
  });
  const t = (key, values) => translate(language, key, values);
  const entry = { language, t, onLanguageChange: setLanguage, turnstileSiteKey: null };
  const screen = params.get("screen") ?? "voice";
  if (screen === "settings") return <SettingsFixture />;
  if (screen === "live")
    return (
      <div style={{ padding: 120 }}>
        <LiveStreamPopover
          icon={<ScreenIcon off={false} />}
          liveLabel="LIVE"
          nickname="Alex"
          watchAriaLabel="Watch Alex"
          watchLabel="Watch stream"
          onWatch={() => {}}
        />
      </div>
    );
  if (screen === "invite")
    return (
      <InviteScreen
        {...entry}
        initialToken="fixture-token-without-any-authority"
        existingUser={false}
        currentUser={null}
        timeFormat="auto"
        onAccepted={() => {}}
      />
    );
  if (screen === "owner-claim")
    return (
      <OwnerClaimScreen {...entry} token={params.get("state") === "loading" ? "fixture" : ""} onClaimed={() => {}} />
    );
  if (screen === "access-claim")
    return (
      <AccessClaimScreen
        {...entry}
        token={params.get("state") === "loading" ? "fixture" : ""}
        onClaimed={() => {}}
        onNavigate={() => {}}
      />
    );
  if (screen === "link") return <LinkDeviceScreen {...entry} onLinked={() => {}} />;
  if (screen === "recover") return <RecoverScreen {...entry} onRecovered={() => {}} />;
  if (screen === "approval")
    return (
      <DesktopBrowserApproval {...entry} id="12345678-1234-1234-1234-123456789abc" user={user} authState="ready" />
    );
  // `crowd` fills the room: long names, every status mark, and a second share.
  const crowd = params.has("crowd")
    ? ["Christopher Montgomery-Smith", "Zoë", "Mehmet Can Yıldırım", "Sam"].map((nickname, index) => ({
        ...member,
        user: { ...member.user, userId: `crowd-${index}`, nickname },
        media: { ...member.media, screen: index === 1, mic: index !== 0, deafened: index === 0, speaking: index === 3 }
      }))
    : [];
  const members = [
    ...(params.has("music")
      ? [
          {
            ...member,
            user: { userId: "bot", nickname: "Music", role: "member", isBot: true },
            media: { ...member.media, screen: false, speaking: false }
          }
        ]
      : []),
    ...crowd,
    { ...member, media: { ...member.media, screen: live, camera: params.has("camera") } },
    ...(joined
      ? [
          {
            ...member,
            user: { userId: "self", nickname: "Mira", role: "member" },
            media: { ...member.media, screen: false, speaking: false }
          }
        ]
      : [])
  ];
  const stageActions = {
    activeServerId: room.serverId,
    servers: [],
    serverRoles: [],
    user,
    rooms: { text: [], voice: [room] },
    memberVolumes: {},
    activeVoiceRoomId: joined ? room.id : null,
    controls: createInitialVoiceControls(),
    micLockedByRoom: false,
    voiceModeration: { muted: false, deafened: false },
    socketState: "live",
    microphoneTestActive: false,
    t,
    actionMenu: {
      active: memberMenu,
      open: ({ key, x, y, trigger }) => setMemberMenu({ key, position: { x, y }, trigger }),
      close: () => setMemberMenu(null)
    },
    onMemberVolumeChange: () => {},
    onVoiceModeration: async () => {},
    onSetMemberRole: async () => {},
    onMoveMember: () => {},
    onToggleControl: () => {},
    onRequestNickname: () => {},
    onRequestMemberAction: () => {}
  };
  const voiceSnapshots = {
    voice: { roomId: room.id, viewerInVoiceRoom: joined && !(offline && params.has("unconfirmed")), members }
  };
  // `music` brings the bot, with one Track playing and one waiting.
  const musicQueues = params.has("music")
    ? {
        voice: {
          roomId: room.id,
          playing: true,
          entries: ["Night drive", "A much longer Track title that has to wrap or be cut somewhere"].map(
            (title, index) => ({
              entryId: `entry-${index}`,
              requestedByUserId: "publisher",
              track: { title, durationSeconds: 215 + index }
            })
          ),
          log: []
        }
      }
    : {};
  const voiceModeration = { muted: params.has("ownerMuted"), deafened: false };
  const toolbar = (
    <div style={{ padding: 12, display: "flex", flexWrap: "wrap", gap: 12 }}>
      <button className="btn" onClick={() => setLive(false)}>
        End source
      </button>
      <button
        className="btn"
        onClick={() => {
          setJoined(false);
          setTargets([]);
          setPending(null);
        }}
      >
        Leave room
      </button>
      <button className="btn" onClick={() => setOffline((value) => !value)}>
        Toggle connection
      </button>
      <output>
        {joined ? "Joined" : "Outside"} · subscriptions: {targets.length} {missedRefusal}
      </output>
    </div>
  );
  const voiceRoom = (
    <VoiceRoomScreen
      screenConnectionWarnings={params.has("warning") ? { publisher: true } : {}}
      screenHeights={{ publisher: 720 }}
      voiceError={errorRevision ? "voiceError.camera" : ""}
      voiceErrorRevision={errorRevision}
      socketState={offline ? "reconnecting" : "live"}
      screenPlaybackStates={{ publisher: params.get("playback") ?? "ready" }}
      micLockedByRoom={false}
      microphoneTestActive={false}
      voiceModeration={voiceModeration}
      onLeaveVoice={() => {
        setJoined(false);
        setTargets([]);
      }}
      onToggleControl={() => setErrorRevision((count) => count + 1)}
      user={user}
      currentNickname="Mira"
      currentRoom={room}
      route={{ name: "voice", roomId: room.id, serverId: room.serverId }}
      activeServerId={room.serverId}
      activeVoiceRoomId={joined ? room.id : null}
      controls={createInitialVoiceControls()}
      visualTargets={targets}
      voiceSnapshots={voiceSnapshots}
      remoteStreams={
        joined && live
          ? [
              { userId: "publisher", kind: "screen", stream },
              ...(params.has("camera") ? [{ userId: "publisher", kind: "camera", stream }] : [])
            ]
          : []
      }
      peerConnectionStates={{ publisher: "connected" }}
      localPreviews={[]}
      memberVolumes={{}}
      screenVolumes={{}}
      pendingLiveWatch={pending}
      audioLevels={{ input: 100, output: 100 }}
      t={t}
      onJoinVoice={async () => {
        if (params.has("failJoin")) return false;
        setJoined(true);
        return true;
      }}
      onWatchLive={setPending}
      onLiveWatchHandled={() => setPending(null)}
      onRequestVoiceSnapshot={() => {}}
      onSetVisualSubscriptions={async (next) => {
        if (params.has("failUnwatch") && next.length === 0) return { ok: false, error: "not_in_voice_room" };
        setTargets(next);
        return { ok: true, targets: next };
      }}
      onMemberVolumeChange={() => {}}
      onScreenVolumeChange={() => {}}
    />
  );
  const results = ["Harbour", "Harbour (live)"].map((title, index) => ({
    url: `https://example.com/${index}`,
    channel: "Fixture",
    track: { id: `result-${index}`, title, durationSeconds: 200 + index }
  }));
  return (
    <StageActionsContext value={stageActions}>
      <MusicWindow
        activeVoiceRoomId={joined ? room.id : null}
        voiceSnapshots={voiceSnapshots}
        musicQueues={musicQueues}
        socketState="live"
        user={user}
        onMusicControl={async () => {
          if (!params.has("refuse")) return { ok: true, kind: "results", results };
          await new Promise((resolve) => setTimeout(resolve, 400));
          return { ok: false, error: "track_unavailable" };
        }}
        onMissedRefusal={(key) => setMissedRefusal(t(key))}
        t={t}
      >
        {params.has("dock") ? (
          <div className="app-shell is-voice-stage">
            <aside className="workspace-rail" />
            <aside className="rail">{toolbar}</aside>
            {voiceRoom}
            <VoiceDock
              {...{ t, user, controls: createInitialVoiceControls(), activeServerId: room.serverId, currentRoom: room }}
              language={params.get("lang") ?? "en"}
              timeFormat="auto"
              activeVoiceRoomId={joined ? room.id : null}
              currentNickname="Mira"
              route={{ name: "voice", roomId: room.id, serverId: room.serverId }}
              rooms={{ text: [], voice: [room] }}
              servers={[]}
              serverRoles={[]}
              channelsByServer={{ fixture: { rooms: [room], categories: [], uncategorizedPosition: 0 } }}
              serverAnswering
              serverMembers={[]}
              onlineUsers={[]}
              presenceChoice={{ status: "online", expiresAt: null }}
              socketState="live"
              voiceModeration={voiceModeration}
              voiceQuality={{ grade: "measuring", symptom: "none", reading: null, transport: null }}
              voiceSnapshots={voiceSnapshots}
              onToggleControl={() => {}}
              onLeaveVoice={() => {
                setJoined(false);
                setTargets([]);
              }}
              onJoinVoice={async () => {
                setJoined(true);
                return true;
              }}
            />
          </div>
        ) : (
          <div style={{ height: "100dvh", display: "grid", gridTemplateRows: "auto minmax(0, 1fr)" }}>
            {toolbar}
            {voiceRoom}
          </div>
        )}
      </MusicWindow>
    </StageActionsContext>
  );
}
document.documentElement.dataset.theme = params.get("theme") ?? "dark";
createRoot(document.getElementById("root")).render(<Check />);
