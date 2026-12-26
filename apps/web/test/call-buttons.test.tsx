import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";
import type { MusicQueueState, VoiceMemberState } from "@voxly/shared";
import { MusicWindow } from "../src/components/shell/MusicWindow.js";
import { VoiceDock } from "../src/components/shell/VoiceDock.js";
import { PeopleToggle } from "../src/features/voice/VoicePresentation.js";
import { translate, type LanguageCode } from "../src/lib/i18n.js";
import { createInitialVoiceControls } from "../src/lib/voiceControls.js";

const user = { id: "self", nickname: "Self", role: "member" as const, bannedAt: null };
const room = {
  id: "voice",
  name: "Lobby",
  serverId: "server",
  kind: "voice" as const,
  position: 0,
  categoryId: null,
  isAfk: false,
  isPrivate: false,
  listed: false,
  canEnter: true
};
const member = (userId: string, isBot = false) =>
  ({
    user: { userId, nickname: userId, role: "member", ...(isBot ? { isBot } : {}) },
    media: { mic: true, camera: false, screen: false, speaking: false, deafened: false },
    moderation: { muted: false, deafened: false }
  }) as VoiceMemberState;

/** The dock while the call it belongs to is the page on screen. */
function dock(language: LanguageCode, { confirmed = true, playing = false } = {}) {
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
    translate(language, key, values);
  const voiceSnapshots = {
    voice: { roomId: room.id, viewerInVoiceRoom: confirmed, members: [member("self"), member("music", true)] }
  };
  const queue = { roomId: room.id, playing, entries: [{ entryId: "one" }], log: [] } as unknown as MusicQueueState;
  return renderToStaticMarkup(
    <MusicWindow
      activeVoiceRoomId={room.id}
      voiceSnapshots={voiceSnapshots}
      musicQueues={{ voice: queue }}
      socketState="live"
      user={user}
      onMusicControl={async () => ({ ok: false, error: "bot_offline" })}
      onMissedRefusal={() => {}}
      t={t}
    >
      <VoiceDock
        t={t}
        user={user}
        controls={createInitialVoiceControls()}
        activeServerId="server"
        activeVoiceRoomId={room.id}
        currentNickname="Self"
        currentRoom={room}
        route={{ name: "voice", roomId: room.id, serverId: room.serverId }}
        rooms={{ text: [], voice: [room] }}
        servers={[]}
        serverRoles={[]}
        channelsByServer={{ server: { rooms: [room], categories: [], uncategorizedPosition: 0 } }}
        serverAnswering
        serverMembers={[]}
        onlineUsers={[]}
        presenceChoice={{ status: "online", until: null }}
        language={language}
        timeFormat="auto"
        socketState="live"
        microphoneTestActive={false}
        micLockedByRoom={false}
        voiceModeration={{ muted: false, deafened: false }}
        voiceQuality={{
          grade: "measuring",
          symptom: "none",
          reading: null,
          transport: null,
          recoveryRequests: [],
          clearPeers: []
        }}
        voiceSnapshots={voiceSnapshots}
        onJoinVoice={async () => true}
        onLeaveVoice={() => {}}
        onLogout={async () => {}}
        onNavigate={() => {}}
        onToggleControl={() => {}}
        onPresenceChoiceChange={async () => {}}
        onOpenSettings={() => {}}
        onOpenProfile={() => {}}
      />
    </MusicWindow>
  );
}

describe("the call's buttons in the dock", () => {
  for (const language of ["en", "tr"] as const) {
    it(`stay there while the call is the page on screen (${language})`, () => {
      const html = dock(language);
      for (const key of ["common.startCamera", "common.startScreenShare", "music.title", "common.leave"] as const)
        assert.ok(html.includes(`aria-label="${translate(language, key)}"`), key);
    });
  }

  it("offers Music only once the server confirms this Device is in the call", () => {
    const music = (html: string) => html.match(/<button[^>]*music-button[^>]*>/)?.[0] ?? "";

    assert.doesNotMatch(music(dock("en")), /disabled/);
    assert.match(music(dock("en", { confirmed: false })), /disabled/);
  });

  it("says that something is playing, and not only in green", () => {
    assert.match(dock("en", { playing: true }), /music-button is-playing"[^>]*aria-label="Music, Now playing"/);
  });
});

describe("the people button", () => {
  const render = (language: LanguageCode, hidden: boolean, streamInRow: boolean) =>
    renderToStaticMarkup(
      <PeopleToggle
        hidden={hidden}
        streamInRow={streamInRow}
        count={3}
        onToggle={() => {}}
        t={(key, values) => translate(language, key, values)}
      />
    );

  it("names what pressing it does, in both languages", () => {
    assert.match(render("en", false, false), /aria-label="Hide people"/);
    assert.match(render("en", true, false), /aria-label="Show people"/);
    assert.match(render("tr", false, false), /aria-label="Kişileri gizle"/);
    assert.match(render("tr", true, false), /aria-label="Kişileri göster"/);
  });

  it("marks a stream it hides, and only then", () => {
    assert.match(render("en", true, true), /aria-label="Show people, LIVE"[\s\S]*is-live/);
    assert.match(render("tr", true, true), /aria-label="Kişileri göster, CANLI"/);
    assert.doesNotMatch(render("en", false, true), /LIVE/);
    assert.doesNotMatch(render("en", true, false), /LIVE/);
  });
});
