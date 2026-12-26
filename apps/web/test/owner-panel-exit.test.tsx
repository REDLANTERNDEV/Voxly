import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";
import type { RoomSummary } from "@voxly/shared";
import { OwnerPanel } from "../src/features/owner/OwnerPanel.js";
import type { RoomHistory } from "../src/lib/channelState.js";
import { translate, type LanguageCode } from "../src/lib/i18n.js";
import { firstServerRoomPath } from "../src/lib/navigation.js";

const room = (id: string, kind: "text" | "voice"): RoomSummary => ({
  id,
  serverId: "alpha",
  name: id,
  kind,
  categoryId: null,
  position: 10,
  isAfk: false,
  isPrivate: false,
  listed: false,
  canEnter: true
});

/** Where every link in the panel leads, and what the button is called. */
function exits(rooms: RoomSummary[], roomHistory: RoomHistory = {}, language: LanguageCode = "en") {
  const html = renderToStaticMarkup(
    <OwnerPanel
      user={{ id: "self", nickname: "Self", role: "owner", bannedAt: null }}
      currentNickname="Self"
      activeServerId="alpha"
      rooms={{
        text: rooms.filter((candidate) => candidate.kind === "text"),
        voice: rooms.filter((candidate) => candidate.kind === "voice")
      }}
      roomHistory={roomHistory}
      language={language}
      timeFormat="auto"
      deletionRequestRevision={0}
      t={(key, values) => translate(language, key, values)}
      onNavigate={() => {}}
      onCreateServer={async () => {}}
    />
  );
  assert.ok(html.includes(translate(language, "common.backToChat")));
  return [...html.matchAll(/<a [^>]*href="([^"]+)"/g)].map(([, href]) => href);
}

describe("leaving the owner panel", () => {
  it("goes back to the text channel last read, by the logo and by the button", () => {
    const rooms = [room("general", "text"), room("news", "text"), room("lobby", "voice")];
    const news = "/app/server/alpha/text/news";

    assert.deepEqual(exits(rooms, { alpha: { text: "news" } }), [news, news]);
    assert.deepEqual(exits(rooms, {}, "tr"), Array(2).fill("/app/server/alpha/text/general"));
  });

  it("goes to a voice channel when the Server has no text channel, not back to the panel", () => {
    assert.deepEqual(exits([room("lobby", "voice")]), Array(2).fill("/app/server/alpha/voice/lobby"));
    assert.deepEqual(
      exits([room("lobby", "voice")], { alpha: { text: "deleted" } }),
      Array(2).fill("/app/server/alpha/voice/lobby")
    );
  });
});

it("gives the phone's logo a channel that exists", () => {
  assert.match(
    readFileSync("src/components/shell/AppChrome.tsx", "utf8"),
    /<BrandLockup[^>]*href=\{firstServerRoomPath\([^}]*props\.roomHistory\[props\.activeServerId\]\?\.text/
  );
  assert.equal(
    firstServerRoomPath("alpha", [room("general", "text"), room("lobby", "voice")]),
    "/app/server/alpha/text/general"
  );
  assert.equal(
    firstServerRoomPath("alpha", [room("general", "text"), room("news", "text")], "news"),
    "/app/server/alpha/text/news"
  );
  assert.equal(firstServerRoomPath("alpha", [room("lobby", "voice")]), "/app/server/alpha/voice/lobby");
});
