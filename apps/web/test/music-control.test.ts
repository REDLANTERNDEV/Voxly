import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import type {
  MusicCommand,
  MusicControlAck,
  MusicQueueState,
  MusicSetLogAction,
  VoiceSnapshot,
  VoiceMemberState
} from "@voxly/shared";
import { translate, type TranslationKey } from "../src/lib/i18n.js";
import {
  isSendableInput,
  musicBotIn,
  musicErrorKey,
  musicQueueFor,
  musicQueueRows,
  musicRestingKey,
  musicSearchRows,
  musicSetLogRows,
  musicTransport,
  requestMusicCommand,
  requestJoinedMusicCommand,
  trackAddedMessage,
  trackLength,
  transportToggleCommand
} from "../src/lib/musicBot.js";

const musicPanel = readFileSync("src/features/voice/MusicPanel.tsx", "utf8");
const styles = readFileSync("src/styles.css", "utf8");
const queueHook = readFileSync("src/lib/useMusicQueue.ts", "utf8");
const voiceRoom = readFileSync("src/features/voice/VoiceRoomScreen.tsx", "utf8");
const musicWindow = readFileSync("src/components/shell/MusicWindow.tsx", "utf8");

function member(userId: string, overrides: Partial<VoiceMemberState> = {}): VoiceMemberState {
  return {
    user: { userId, nickname: userId, role: "member" },
    media: { mic: true, camera: false, screen: false, deafened: false, speaking: false },
    moderation: { muted: false, deafened: false },
    ...overrides
  };
}

const bot = member("music", { user: { userId: "music", nickname: "Music", role: "member", isBot: true } });

describe("finding the Music bot in a room", () => {
  it("picks the service account, not a person with a musical nickname", () => {
    const impostor = member("ada", { user: { userId: "ada", nickname: "Music", role: "member" } });

    assert.equal(musicBotIn([impostor, bot])?.user.userId, "music");
    assert.equal(musicBotIn([impostor]), undefined);
  });

  it("treats an absent flag as a person", () => {
    assert.equal(musicBotIn([member("ada")]), undefined);
  });
});

describe("what the transport controls are looking at", () => {
  const entry = (entryId: string) => ({
    entryId,
    requestedByUserId: "ada",
    track: { id: entryId, title: `Track ${entryId}`, durationSeconds: 60 }
  });
  const sounding: MusicQueueState = { playing: true, entries: [entry("a"), entry("b")], log: [] };
  const halted: MusicQueueState = { playing: false, entries: [entry("a")], log: [] };
  const mutedBot = { ...bot, moderation: { muted: true, deafened: false } };

  it("reads whether the music is playing from the Queue, not from the bot's speaking flag", () => {
    // The two can disagree — the server clamps `speaking` off for a muted
    // member, and they arrive in separate messages — and the Queue's own rows
    // already read the Queue. One fact, one publisher, one message.
    const talking = { ...bot, media: { ...bot.media, speaking: true } };

    assert.equal(musicTransport(talking, halted).playing, false, "a paused Queue is paused whatever the flag says");
    assert.equal(musicTransport(bot, sounding).playing, true, "and a playing one is playing");
  });

  it("names the entry Play, Pause and Skip act on", () => {
    assert.equal(musicTransport(bot, sounding).currentEntryId, "a", "the head, which is what a skip targets");
    assert.equal(musicTransport(bot, null).currentEntryId, null);
    assert.equal(musicTransport(bot, { playing: false, entries: [], log: [] }).currentEntryId, null);
  });

  it("never calls an empty Queue playing, whatever it was told", () => {
    // A Queue with nothing in it and `playing` true is not a state the bot
    // produces, and the panel must not offer Pause for it either way.
    assert.equal(musicTransport(bot, { playing: true, entries: [], log: [] }).playing, false);
  });

  it("says whether a bot is here at all", () => {
    assert.equal(musicTransport(bot, null).present, true);
    assert.equal(musicTransport(undefined, sounding).present, false);
  });

  it("keeps an owner's mute as information rather than as a button state", () => {
    // The mute now really does silence the bot — it enforces its own — so the
    // Queue and the room disagree: the Queue is running and nobody can hear it.
    // That is what the sentence is for. What the button offers still comes from
    // the Queue, so a muted bot with music running still offers Pause, because
    // pausing is still a thing a member can meaningfully do to the Queue.
    const transport = musicTransport(mutedBot, sounding);

    assert.equal(transport.muted, true);
    assert.equal(transport.playing, true);
    assert.equal(musicRestingKey(transport), "music.muted");
  });

  it("only mentions the mute while something is playing", () => {
    // Playing is the one state the mute explains: the Queue says a Track is
    // running and the room is silent. Over a paused or an empty Queue the
    // silence needs no explaining and the sentence would be noise.
    assert.equal(musicRestingKey(musicTransport(mutedBot, halted)), null);
    assert.equal(musicRestingKey(musicTransport(mutedBot, null)), null);
    // The bot silences itself now (ticket 12), so the sentence reports a fact
    // rather than asking the member to finish the job by pausing it.
    assert.doesNotMatch(translate("en", "music.muted"), /Pause/i);
    assert.doesNotMatch(translate("tr", "music.muted"), /[Dd]uraklat/);
  });

  it("says nothing while the room is behaving exactly as it looks", () => {
    // Playing and paused are on the transport control and on the Queue's head
    // already. A third telling is one more thing to read for a room that is
    // doing what it appears to be doing, so this line stays empty for it.
    assert.equal(musicRestingKey(musicTransport(bot, sounding)), null);
    assert.equal(musicRestingKey(musicTransport(bot, halted)), null);
    assert.equal(musicRestingKey(musicTransport(bot, null)), null);
    // No bot has been summoned. Saying "ready" here would be a promise the
    // panel cannot keep: a server with no Music bot at all looks identical.
    assert.equal(musicRestingKey(musicTransport(undefined, null)), null);
  });

  it("asks for the half of the toggle the member cannot see", () => {
    assert.deepEqual(transportToggleCommand(musicTransport(bot, sounding)), { kind: "stop" });
    assert.deepEqual(transportToggleCommand(musicTransport(bot, halted)), { kind: "play" });
  });
});

describe("asking for music", () => {
  const track = { id: "aB3dE5gH7jK", title: "Nocturne in E-flat major", durationSeconds: 273 };

  function socketDouble(answer: MusicControlAck = { ok: true, kind: "track", track: null }) {
    const sent: Array<{ roomId: string; command: MusicCommand }> = [];
    return {
      sent,
      socket: {
        emit(
          _event: "music:control",
          payload: { roomId: string; command: MusicCommand },
          ack: (response: MusicControlAck) => void
        ) {
          sent.push(payload);
          ack(answer);
        }
      }
    };
  }

  it("guards stale client command paths until this Device has confirmed voice membership", async () => {
    const { sent, socket } = socketDouble();
    const command = { kind: "play" } as const;
    const snapshot = { roomId: "lobby", viewerInVoiceRoom: true, members: [bot] };
    for (const [active, state] of [
      [null, snapshot],
      ["elsewhere", snapshot],
      ["lobby", { ...snapshot, viewerInVoiceRoom: false }],
      ["lobby", { ...snapshot, members: [] }]
    ] as Array<[string | null, VoiceSnapshot]>) {
      assert.deepEqual(await requestJoinedMusicCommand(socket, "lobby", command, active, state, bot.user.userId), {
        ok: false,
        error: "not_in_voice_room"
      });
    }
    assert.equal(sent.length, 0);
    await requestJoinedMusicCommand(socket, "lobby", command, "lobby", snapshot, bot.user.userId);
    assert.equal(sent.length, 1);
  });

  it("sends the pasted link for the named room and resolves with the Track", async () => {
    const { sent, socket } = socketDouble({ ok: true, kind: "track", track });
    const command = { kind: "add", input: "https://youtu.be/aB3dE5gH7jK" } as const;

    const response = await requestMusicCommand(socket, "lobby", command);

    assert.deepEqual(sent, [{ roomId: "lobby", command }]);
    assert.deepEqual(response, { ok: true, kind: "track", track });
  });

  it("sends a typed name on the same verb, and takes back the Results", async () => {
    // One field and one verb, because which of the two a string is is the bot's
    // knowledge. A browser that split them would be the copy that drifts.
    const results = [{ track, channel: "A Channel", url: "https://www.youtube.com/watch?v=aB3dE5gH7jK" }];
    const { sent, socket } = socketDouble({ ok: true, kind: "results", results });
    const command = { kind: "add", input: "nocturne in e flat" } as const;

    const response = await requestMusicCommand(socket, "lobby", command);

    assert.deepEqual(sent, [{ roomId: "lobby", command }]);
    assert.deepEqual(response, { ok: true, kind: "results", results });
  });

  it("sends the commands that carry no link the same way", async () => {
    const { sent, socket } = socketDouble();

    for (const kind of ["play", "stop", "leave"] as const) {
      assert.deepEqual(await requestMusicCommand(socket, "lobby", { kind }), { ok: true, kind: "track", track: null });
    }
    assert.deepEqual(
      sent.map((entry) => entry.command.kind),
      ["play", "stop", "leave"]
    );
  });

  it("sends a skip and a removal with the entry they name", async () => {
    const { sent, socket } = socketDouble();

    await requestMusicCommand(socket, "lobby", { kind: "skip", entryId: "entry-1" });
    await requestMusicCommand(socket, "lobby", { kind: "remove", entryId: "entry-2" });

    assert.deepEqual(
      sent.map((entry) => entry.command),
      [
        { kind: "skip", entryId: "entry-1" },
        { kind: "remove", entryId: "entry-2" }
      ]
    );
  });

  it("answers without a round trip when there is no socket or no room", async () => {
    assert.deepEqual(await requestMusicCommand(null, "lobby", { kind: "play" }), {
      ok: false,
      error: "not_in_voice_room"
    });
    assert.deepEqual(await requestMusicCommand({ emit: () => assert.fail("must not emit") }, null, { kind: "play" }), {
      ok: false,
      error: "not_in_voice_room"
    });
  });

  it("does not send an input that is only whitespace", () => {
    // The browser holds no opinion about which links are playable, nor about
    // whether this is a link at all — both are the bot's knowledge and a second
    // copy of either here would be the one that drifts. "Is there anything here
    // at all" is the whole check.
    assert.equal(isSendableInput(""), false);
    assert.equal(isSendableInput("   \n "), false);
    assert.equal(isSendableInput("https://youtu.be/aB3dE5gH7jK"), true);
    assert.equal(isSendableInput("nocturne in e flat"), true, "the bot gets to answer that one");
    assert.equal(isSendableInput("probably not a link"), true);
  });
});

describe("naming the Track that started", () => {
  it("writes a length the way a person reads one", () => {
    assert.equal(trackLength(273), "4:33");
    assert.equal(trackLength(9), "0:09");
    assert.equal(trackLength(600), "10:00");
    assert.equal(trackLength(3_851), "1:04:11", "an hour-long mix does not read as 64 minutes");
    assert.equal(trackLength(0), "0:00");
  });

  it("confirms what was added, in both languages", () => {
    const track = { id: "aB3dE5gH7jK", title: "Nocturne in E-flat major", durationSeconds: 273 };
    const english = trackAddedMessage(track, (key, values) => translate("en", key, values));
    const turkish = trackAddedMessage(track, (key, values) => translate("tr", key, values));

    for (const message of [english, turkish]) {
      assert.match(message, /Nocturne\s+in\s+E-flat\s+major/, "the title is not translated, and must survive");
      assert.match(message, /4:33/);
    }
    assert.notEqual(english, turkish);
  });
});

describe("what a refusal says", () => {
  it("gives every refusal its own sentence, in both languages", () => {
    const errors = [
      "bot_offline",
      "no_music_bot",
      "afk_room",
      "not_in_voice_room",
      "room_not_found",
      "unsupported_link",
      "track_unavailable",
      "live_stream",
      "track_too_long",
      "extractor_failed",
      "bot_timeout",
      "queue_full",
      "bot_failed"
    ] as const;
    const english = errors.map((error) => translate("en", musicErrorKey(error)));
    const turkish = errors.map((error) => translate("tr", musicErrorKey(error)));

    assert.equal(new Set(english).size, errors.length, "no two refusals may read the same");
    assert.equal(new Set(turkish).size, errors.length);
    for (const [index, message] of english.entries()) {
      assert.notEqual(message, turkish[index], `${errors[index]} must actually be translated`);
    }
  });

  it("translates the controls themselves in both languages", () => {
    const keys = [
      "music.title",
      "music.inputLabel",
      "music.inputPlaceholder",
      "music.add",
      "music.play",
      "music.pause",
      "music.skip",
      "music.remove",
      "music.removeTrack",
      "music.leave",
      "music.muted",
      "music.summoning",
      "music.queue",
      "music.queueEmpty",
      "music.nowPlaying",
      "music.pausedTrack",
      "music.upNext",
      "music.queuePosition",
      "music.requestedBy",
      "music.queued",
      "music.requesterUnknown",
      "music.results",
      "music.resultsFound",
      "music.resultsEmpty",
      "music.chooseResult",
      "music.chooseResultUnknown",
      "music.chooseClosest",
      "music.closest",
      "music.log",
      "music.logAdded",
      "music.logSkipped",
      "music.logRemoved",
      "music.logPaused",
      "music.logResumed",
      "music.logFailedUnavailable",
      "music.logFailedSource",
      "music.logFailedBot",
      "music.logTrackUnknown"
    ] as const;
    for (const key of keys) {
      assert.notEqual(translate("en", key), translate("tr", key), `${key} must be translated`);
    }
  });

  it("says each thing a member can have done differently, in both languages", () => {
    // A log whose five verbs read alike explains nothing. Asserted per language
    // because Turkish builds these sentences in its own word order rather than
    // by substituting words into English's.
    const actions = ["added", "skipped", "removed", "paused", "resumed"] as const;
    for (const language of ["en", "tr"] as const) {
      const said = musicSetLogRows(
        {
          playing: true,
          entries: [],
          log: actions.map((action, index) => ({
            lineId: `line-${index}`,
            action,
            requestedByUserId: "ada",
            trackTitle: "Nocturne"
          }))
        },
        [member("ada", { user: { userId: "ada", nickname: "Ada", role: "member" } })],
        (key, values) => translate(language, key, values)
      ).map((row) => row.message);

      assert.equal(new Set(said).size, actions.length, `${language}: no two verbs may read the same`);
      for (const message of said) assert.match(message, /Ada/, `${language}: every line names who did it`);
    }
  });

  it("says each way a Track can fail differently, in both languages", () => {
    // Three sentences rather than one with the reason substituted into it. The
    // reason is the verb precisely so that each language owns the whole
    // sentence — Turkish does not put these words in English's order, and a
    // line stitched together out of translated fragments would have to.
    const failures = ["failedUnavailable", "failedSource", "failedBot"] as const;
    for (const language of ["en", "tr"] as const) {
      const said = musicSetLogRows(
        {
          playing: true,
          entries: [],
          log: failures.map((action, index) => ({
            lineId: `line-${index}`,
            action,
            requestedByUserId: null,
            trackTitle: "Nocturne"
          }))
        },
        [member("ada", { user: { userId: "ada", nickname: "Ada", role: "member" } })],
        (key, values) => translate(language, key, values)
      ).map((row) => row.message);

      assert.equal(new Set(said).size, failures.length, `${language}: no two reasons may read the same`);
      for (const message of said) assert.match(message, /Nocturne/, `${language}: every line names the Track`);
    }
  });
});

describe("the Queue as the panel reads it", () => {
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
    translate("en", key, values);
  const ada = member("ada", { user: { userId: "ada", nickname: "Ada", role: "member" } });
  const ece = member("ece", { user: { userId: "ece", nickname: "Ece", role: "member" } });

  function queueOf(entries: Array<[string, string, number, string]>, playing = true): MusicQueueState {
    return {
      playing,
      entries: entries.map(([entryId, title, durationSeconds, requestedByUserId]) => ({
        entryId,
        requestedByUserId,
        track: { id: entryId, title, durationSeconds }
      })),
      log: []
    };
  }

  it("marks the first Track as the one playing and numbers the rest", () => {
    const rows = musicQueueRows(
      queueOf([
        ["a", "Nocturne", 273, "ada"],
        ["b", "Gymnopédie", 195, "ece"]
      ]),
      [ada, ece],
      t
    );

    assert.deepEqual(
      rows.map((row) => row.isCurrent),
      [true, false]
    );
    assert.deepEqual(
      rows.map((row) => row.position),
      [1, 2]
    );
  });

  it("says the head of a paused Queue is paused, not playing", () => {
    // `playing` is on the published Queue for this. Without reading it the
    // panel would announce a Track as playing into a silent room.
    const paused = queueOf(
      [
        ["a", "One", 60, "ada"],
        ["b", "Two", 60, "ada"]
      ],
      false
    );

    const rows = musicQueueRows(paused, [ada], t);

    assert.equal(rows[0].positionLabel, translate("en", "music.pausedTrack"));
    assert.equal(rows[0].isCurrent, true, "it is still the Track the Queue is on");
    assert.equal(rows[1].positionLabel, translate("en", "music.upNext"));
  });

  it("says where each Track is in words, not only in styling", () => {
    const rows = musicQueueRows(
      queueOf([
        ["a", "One", 60, "ada"],
        ["b", "Two", 60, "ada"],
        ["c", "Three", 60, "ada"]
      ]),
      [ada],
      t
    );

    assert.deepEqual(
      rows.map((row) => row.positionLabel),
      [
        translate("en", "music.nowPlaying"),
        translate("en", "music.upNext"),
        translate("en", "music.queuePosition", { position: 3 })
      ]
    );
    assert.equal(new Set(rows.map((row) => row.positionLabel)).size, 3);
  });

  it("shows each entry's Requester and its length", () => {
    const rows = musicQueueRows(
      queueOf([
        ["a", "Nocturne", 273, "ada"],
        ["b", "Gymnopédie", 3_851, "ece"]
      ]),
      [ada, ece],
      t
    );

    assert.deepEqual(
      rows.map((row) => row.requester),
      ["Ada", "Ece"]
    );
    assert.deepEqual(
      rows.map((row) => row.length),
      ["4:33", "1:04:11"]
    );
  });

  it("resolves the Requester's current nickname rather than one copied onto the wire", () => {
    // The bot publishes ids. A nickname the bot had copied at the moment of
    // queueing would be the one that went stale when somebody renamed
    // themselves; resolving here means the Queue follows the rename.
    const renamed = member("ada", { user: { userId: "ada", nickname: "Ada Lovelace", role: "member" } });

    const [row] = musicQueueRows(queueOf([["a", "Nocturne", 273, "ada"]]), [renamed], t);

    assert.equal(row.requester, "Ada Lovelace");
  });

  it("names a Requester who has left rather than showing their id", () => {
    const [row] = musicQueueRows(queueOf([["a", "Nocturne", 273, "ada"]]), [ece], t);

    assert.equal(row.requester, translate("en", "music.requesterUnknown"));
    assert.doesNotMatch(row.requester, /ada/, "an id is true and useless to everyone reading it");
  });

  it("keeps two additions of the same Track apart", () => {
    const rows = musicQueueRows(
      queueOf([
        ["first", "Nocturne", 273, "ada"],
        ["second", "Nocturne", 273, "ece"]
      ]),
      [ada, ece],
      t
    );

    assert.equal(new Set(rows.map((row) => row.entryId)).size, 2, "each row has its own key");
    assert.deepEqual(
      rows.map((row) => row.requester),
      ["Ada", "Ece"]
    );
  });

  it("has no rows at all when the bot has published nothing", () => {
    assert.deepEqual(musicQueueRows(null, [ada], t), []);
  });

  it("shows the room's own Queue and never another room's", () => {
    const queues = { lobby: queueOf([["a", "Nocturne", 273, "ada"]]), studio: queueOf([["b", "Etude", 100, "ece"]]) };

    assert.deepEqual(
      musicQueueFor(queues, "lobby", bot)?.entries.map((entry) => entry.track.title),
      ["Nocturne"]
    );
    assert.deepEqual(
      musicQueueFor(queues, "studio", bot)?.entries.map((entry) => entry.track.title),
      ["Etude"]
    );
    assert.equal(musicQueueFor(queues, "green-room", bot), null);
  });

  it("forgets the Queue once the bot has left the channel", () => {
    // The bot owns the Queue. A list left over from a Set that ended is a list
    // of Tracks nobody is going to hear.
    const queues = { lobby: queueOf([["a", "Nocturne", 273, "ada"]]) };

    assert.equal(musicQueueFor(queues, "lobby", undefined), null);
    assert.equal(musicQueueFor(queues, null, bot), null);
  });
});

/**
 * The Set log as the panel reads it. The same shape of helper as the Queue's
 * rows and for the same reason: the component arranges these, it does not
 * compute them — and the sentence is built here so each language owns its own
 * word order rather than having it assembled out of fragments in JSX.
 */
describe("the Set log as the panel reads it", () => {
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
    translate("en", key, values);
  const ada = member("ada", { user: { userId: "ada", nickname: "Ada", role: "member" } });
  const ece = member("ece", { user: { userId: "ece", nickname: "Ece", role: "member" } });

  function logOf(lines: Array<[MusicSetLogAction, string | null, string | null]>): MusicQueueState {
    return {
      playing: true,
      entries: [],
      log: lines.map(([action, requestedByUserId, trackTitle], index) => ({
        lineId: `line-${index}`,
        action,
        requestedByUserId,
        trackTitle
      }))
    };
  }

  it("says who did what, in one sentence per line", () => {
    const rows = musicSetLogRows(
      logOf([
        ["skipped", "ece", "Nocturne"],
        ["paused", "ada", null],
        ["added", "ada", "Nocturne"]
      ]),
      [ada, ece],
      t
    );

    assert.deepEqual(
      rows.map((row) => row.message),
      ["Ece skipped Nocturne", "Ada paused the music", "Ada added Nocturne"]
    );
  });

  it("tells a removal apart from a skip", () => {
    // Two verbs on purpose (ADR-0006), and the log is where the difference is
    // visible to a member: one moved past what was playing, the other took a
    // Track out of the list somebody was waiting for.
    const rows = musicSetLogRows(
      logOf([
        ["removed", "ada", "Nocturne"],
        ["skipped", "ada", "Nocturne"]
      ]),
      [ada],
      t
    );

    assert.notEqual(rows[0].message, rows[1].message);
    assert.match(rows[0].message, /removed/);
  });

  it("resolves the member's current nickname rather than one copied onto the wire", () => {
    // The same rule as the Queue's Requester and for the same reason: the bot
    // publishes ids, and a nickname it had copied would be the one that went
    // stale the moment somebody renamed themselves. ADR-0005.
    const renamed = member("ada", { user: { userId: "ada", nickname: "Ada Lovelace", role: "member" } });

    const [row] = musicSetLogRows(logOf([["paused", "ada", null]]), [renamed], t);

    assert.match(row.message, /Ada\s+Lovelace/);
  });

  it("names a member who has left rather than showing their id", () => {
    const [row] = musicSetLogRows(logOf([["skipped", "ada", "Nocturne"]]), [ece], t);

    assert.match(row.message, new RegExp(translate("en", "music.requesterUnknown")));
    assert.doesNotMatch(row.message, /\bada\b/, "an id is true and useless to everyone reading it");
  });

  it("gives every line its own key, so two identical pauses are two rows", () => {
    const rows = musicSetLogRows(
      logOf([
        ["paused", "ada", null],
        ["paused", "ada", null]
      ]),
      [ada],
      t
    );

    assert.equal(new Set(rows.map((row) => row.lineId)).size, 2);
    assert.equal(rows[0].message, rows[1].message, "and they really are identical to read");
  });

  it("has no rows at all when the bot has published nothing", () => {
    assert.deepEqual(musicSetLogRows(null, [ada], t), []);
    assert.deepEqual(musicSetLogRows(logOf([]), [ada], t), []);
  });

  it("explains a Track that would not play without naming anyone", () => {
    // The hole ADR-0008 left open and ADR-0011 filled. Nobody did this, so the
    // sentence has no subject to resolve — and the bot's own account in that
    // slot would read as somebody having pressed something.
    const rows = musicSetLogRows(
      logOf([
        ["failedUnavailable", null, "Nocturne"],
        ["failedSource", null, "Gymnopédie"],
        ["failedBot", null, "Clair de lune"]
      ]),
      [ada],
      t
    );

    assert.equal(new Set(rows.map((row) => row.message)).size, 3, "no two reasons may read the same");
    for (const row of rows) {
      assert.doesNotMatch(row.message, new RegExp(translate("en", "music.requesterUnknown")));
      assert.doesNotMatch(row.message, /Ada/, "no member did this");
    }
    assert.match(rows[0].message, /Nocturne/, "and the Track is still named");
  });

  it("tells a blocked Track apart from a source that is refusing the bot", () => {
    // The fourth acceptance criterion, where a member actually reads it: one
    // sends them to find another Track, the other sends the room to wait, and
    // one sentence for both sends half of them the wrong way.
    const [blocked] = musicSetLogRows(logOf([["failedUnavailable", null, "Nocturne"]]), [ada], t);
    const [refused] = musicSetLogRows(logOf([["failedSource", null, "Nocturne"]]), [ada], t);

    assert.notEqual(blocked.message, refused.message);
  });

  it("still reads as a sentence if a line arrives naming no Track", () => {
    // The contract allows a null title, for a pause and a resume. A verb that
    // should have carried one and did not is somebody else's bug, and the
    // answer to it is a line that still reads rather than a blank.
    const [row] = musicSetLogRows(logOf([["skipped", "ada", null]]), [ada], t);

    assert.match(row.message, /Ada\s+skipped\s+\S/);
  });
});

describe("what a search offers", () => {
  const results = [
    {
      track: { id: "aB3dE5gH7jK", title: "Nocturne in E-flat major", durationSeconds: 273 },
      channel: "A Channel",
      url: "https://www.youtube.com/watch?v=aB3dE5gH7jK"
    },
    {
      track: { id: "L0ngM1xH0ur", title: "Nocturne — 1 hour relaxing mix", durationSeconds: 3_714 },
      channel: "Study Mixes",
      url: "https://www.youtube.com/watch?v=L0ngM1xH0ur"
    }
  ];
  const english = (key: TranslationKey, values?: Record<string, string | number>) => translate("en", key, values);

  it("marks the one on offer, so it is not only the browser's focus ring", () => {
    // A member who submitted with the pointer gets focus moved
    // programmatically, and browsers deliberately draw no ring for that. The
    // "already selected" the design asks for would be invisible to exactly the
    // people who did not use the keyboard.
    const rows = musicSearchRows(results, english);

    assert.deepEqual(
      rows.map((row) => row.isClosest),
      [true, false]
    );
    assert.match(String(rows[0]?.label), /Closest\s+result/, "and its own name says so");
    assert.match(String(rows[0]?.label), /Nocturne\s+in\s+E-flat\s+major/);
    assert.doesNotMatch(String(rows[1]?.label), /Closest\s+result/);
  });

  it("gives each Result what tells it from the one above it", () => {
    // The length is what catches the hour-long mix and the channel is what
    // catches the cover. Both are why a member is being shown a list at all.
    const rows = musicSearchRows(results, english);

    assert.deepEqual(
      rows.map((row) => [row.title, row.length, row.channel]),
      [
        ["Nocturne in E-flat major", "4:33", "A Channel"],
        ["Nocturne — 1 hour relaxing mix", "1:01:54", "Study Mixes"]
      ]
    );
  });

  it("hands back the link the bot built rather than one of its own", () => {
    // The browser stores this and does not read it. Which links are playable is
    // not its knowledge, and building one here would be that second opinion.
    assert.deepEqual(
      musicSearchRows(results, english).map((row) => row.url),
      results.map((result) => result.url)
    );
  });

  it("names the Track in each control, not the action", () => {
    // A column of buttons all called "Add" tells a screen-reader user nothing
    // about which Track they are choosing — the same reason a Queue row's
    // Remove carries its own title.
    const [first, second] = musicSearchRows(results, english);

    assert.match(String(first?.label), /Nocturne\s+in\s+E-flat\s+major/);
    assert.match(String(first?.label), /4:33/);
    assert.match(String(first?.label), /A\s+Channel/);
    assert.notEqual(first?.label, second?.label);
    assert.notEqual(
      musicSearchRows(results, (key, values) => translate("tr", key, values))[0]?.label,
      first?.label,
      "and it is translated"
    );
  });

  it("still offers a Track whose channel the source did not name", () => {
    const nameless = [{ ...results[0]!, channel: "" }];
    const [row] = musicSearchRows(nameless, english);

    assert.equal(row?.channel, "");
    assert.match(String(row?.label), /Nocturne\s+in\s+E-flat\s+major/);
    assert.doesNotMatch(String(row?.label), /undefined|\bby\b\s*$/);
  });

  it("has nothing to show for a search that matched nothing", () => {
    assert.deepEqual(musicSearchRows([], english), []);
  });
});

describe("the results on the page", () => {
  it("keeps a member's Results out of the room", () => {
    // The one thing this panel shows that is not the published Queue. It lives
    // in component state, it arrives on this member's own acknowledgement, and
    // it must never reach `music:queue` — where the rule is the opposite,
    // because five members have to see one Queue. ADR-0007.
    assert.match(
      musicPanel,
      /const\s+\[results,\s+setResults\]\s+=\s+useState<MusicSearchResult\[\]>\s*\(\s*\[\]\s*\);/
    );
    assert.match(musicPanel, /if\s+\(\s*response\.kind\s+===\s+"results"\s*\)\s+\{\s*/);
    assert.doesNotMatch(queueHook, /result/i, "nothing about a search reaches the room's state");
    assert.doesNotMatch(musicPanel, /setQueues\(\s*/, "and the panel never writes the room's Queue");
  });

  it("takes a name and a link through one field and one submit", () => {
    // Which of the two a string is is the bot's answer, so nothing here looks
    // at it. There is no second control and no second verb.
    assert.match(
      musicPanel,
      /if\s+\(\s*isSendableInput\(\s*input\s*\)\s*\)\s+void\s+send\(\s*\{\s+kind:\s+"add",\s+input:\s+input\.trim\(\s*\)\s+\}\s*\);/
    );
    assert.doesNotMatch(musicPanel, /startsWith\(\s*"http|new\s+URL\(\s*|includes\(\s*"youtu/);
    assert.doesNotMatch(musicPanel, /inputMode="url"/, "the field takes words as often as a link now");
  });

  it("gives the list a role, so the heading labelling it is not dropped", () => {
    assert.match(musicPanel, /<section\s+aria-labelledby="musicResultsTitle"/);
    assert.match(
      musicPanel,
      /<p\s+className="label"\s+id="musicResultsTitle">\s*\{\s*t\(\s*"music\.results"\s*\)\s*\}\s*<\/p>\s*/
    );
  });

  it("offers the closest Result first and puts the keyboard on it", () => {
    // A member pressed Enter to search; pressing it again takes the obvious
    // answer. Tab reaches the rest, which is how every other control here is
    // reached.
    assert.match(musicPanel, /ref=\{\s*index\s+===\s+0\s+\?\s+firstResultRef\s+:\s+undefined\s*\}\s*/);
    assert.match(musicPanel, /if\s+\(\s*results\.length\s+>\s+0\s*\)\s+firstResultRef\.current\?\.focus\(\s*\);/);
    assert.match(musicPanel, /\s*\}\s*,\s+\[results\]\s*\);/);
  });

  it("catches the keyboard again when the list a member chose from goes away", () => {
    // Choosing unmounts the button under the cursor, exactly as removing a
    // Queue row does. One answer for both rather than a second mechanism.
    assert.match(
      musicPanel,
      /droppedFocus\.current\s+=\s+closesWhatWasPressed\s+\|\|\s+command\.kind\s+===\s+"skip"\s+\|\|\s+command\.kind\s+===\s+"remove";/
    );
    assert.match(musicPanel, /void\s+send\(\s*\{\s+kind:\s+"add",\s+input:\s+row\.url\s+\}\s*,\s+true\s*\)/);
    assert.match(musicPanel, /\s*\}\s*,\s+\[rows\.length,\s+results\.length\]\s*\);/);
  });

  it("lets the list be dismissed from anywhere in the panel, not only from inside it", () => {
    // Escape has to reach a member who has gone back to the field to ask a
    // different question, so the handler sits on the panel rather than on the
    // list it puts away.
    const panelSection = musicPanel.slice(musicPanel.indexOf('className="music-panel"'));

    assert.match(panelSection, /onKeyDown=\{\s*\(\s*event\s*\)\s+=>\s+\{\s*/);
    assert.match(
      musicPanel,
      /event\.key === "Escape" && results\.length > 0\) \{[^}]*event\.stopPropagation\(\);\s*dismissResults\(\);/
    );
    assert.doesNotMatch(musicPanel, /className="music-results"\s*\n?\s*onKeyDown/);
  });

  it("retires the sentence with the list it was pointing at", () => {
    // "Choose one to add it to the queue" left standing over an empty panel is
    // the live region describing something that is no longer there.
    assert.match(
      musicPanel,
      /setResults\(\s*\[\]\s*\);\s*\n\s*setAccepted\(\s*""\s*\);\s*\n\s*inputRef\.current\?\.focus\(\s*\);/
    );
  });

  it("puts the answer to the last question away when a new one is being typed", () => {
    assert.match(
      musicPanel,
      /setInput\(\s*event\.target\.value\s*\);\s*\n(?:\s*\/\/[^\n]*\n)*\s*setResults\(\s*\[\]\s*\);\s*\n\s*setAccepted\(\s*""\s*\);/
    );
  });

  it("says what happened for a reader who cannot see the list appear", () => {
    assert.match(
      musicPanel,
      /setAccepted\(\s*t\(\s*response\.results\.length\s+>\s+0\s+\?\s+"music\.resultsFound"\s+:\s+"music\.resultsEmpty"\s*\)\s*\);/
    );
    assert.match(musicPanel, /aria-live="polite"/);
  });

  it("introduces no scroll region of its own either", () => {
    // Same rule as the Queue: the call surface is the sole scroll owner, and a
    // fixed-height block here is a stage that has to shrink for it.
    for (const selector of ["music-results", "music-results-list", "music-result", "music-result-copy"]) {
      const rule = styles.match(new RegExp(`\\.${selector}\\s*\\{[^}]+\\}`))?.[0];
      assert.ok(rule, `${selector} must have a rule for this to be asserting anything`);
      assert.doesNotMatch(rule, /overflow(?:-y|-block)?:\s*(?:auto|scroll)/, selector);
      assert.doesNotMatch(rule, /(?:max-)?(?:block-size|height):/, selector);
    }
  });
});

describe("the Queue on the page", () => {
  it("renders the Queue the bot published rather than anything it remembered", () => {
    assert.match(musicPanel, /const\s+queue\s+=\s+musicQueueFor\(\s*queues,\s+roomId,\s+bot\s*\);/);
    assert.match(musicPanel, /const\s+rows\s+=\s+musicQueueRows\(\s*queue,\s+members,\s+t\s*\);/);
    assert.doesNotMatch(musicPanel, /useState<MusicTrackSummary/, "no locally remembered Track survives");
  });

  it("tells the playing Track apart by words as well as by colour", () => {
    assert.match(musicPanel, /<span\s+className="music-queue-position">\s*\{\s*row\.positionLabel\s*\}\s*<\/span>\s*/);
    assert.match(
      musicPanel,
      /className=\{\s*`music-queue-row\s+\$\{\s*row\.isCurrent\s+\?\s+"is-current"\s+:\s+""\s*\}\s*`\s*\}\s*/
    );
    assert.match(styles, /\.music-queue-row\.is-current\s+\{\s*[^}]*border-color:/);
  });

  it("gives the Queue a role, so the heading labelling it is not dropped", () => {
    // `aria-labelledby` on a plain div names nothing: without a role there is
    // no region for the heading to be the name of.
    assert.match(musicPanel, /<details\s+className="music-queue"\s+open=\{\s*queueOpen\s*\}\s*/);
    assert.match(
      musicPanel,
      /<summary\s+className="label"\s+id="musicQueueTitle">\s*<span>\s*\{\s*t\(\s*"music\.queue"\s*\)\s*\}\s*/
    );
  });

  it("gives every row its Requester and its length", () => {
    assert.match(musicPanel, /t\(\s*"music\.requestedBy",\s+\{\s+nickname:\s+row\.requester\s+\}\s*\)/);
    assert.match(musicPanel, /className="music-queue-length">\s*\{\s*row\.length\s*\}\s*/);
  });

  it("takes the Queue whole rather than merging what it was told before", () => {
    // A room where two members disagree about what is coming next is the
    // failure the published Queue exists to prevent, and a merged delta is
    // exactly how that happens.
    assert.match(
      queueHook,
      /setQueues\(\s*\(\s*current\s*\)\s+=>\s+\(\s*\{\s+\.\.\.current,\s+\[roomId\]:\s+state\s+\}\s*\)\s*\);/
    );
    assert.doesNotMatch(queueHook, /entries:\s+\[/, "nothing here builds a Queue of its own");
  });

  it("starts a new connection with no Queue it has not been told", () => {
    assert.match(queueHook, /setQueues\(\s*\{\s*\}\s*\);\s*\n\s*if\s+\(\s*!socket\s*\)\s+return;/);
  });

  it("opens in its own window, so it never takes room from the call", () => {
    assert.doesNotMatch(voiceRoom, /MusicPanel/);
    assert.match(musicWindow, /<ChatDialog[\s\S]{0,160}<MusicPanel/);
  });

  it("introduces no scroll region of its own, so the window is the only one", () => {
    // The window around it is the sole scroll owner; a Queue with its own
    // scrollbar would be a second one inside it.
    for (const selector of ["music-panel", "music-queue", "music-queue-list", "music-log", "music-log-list"]) {
      const rule = styles.match(new RegExp(`\\.${selector}\\s*\\{[^}]+\\}`))?.[0];
      // Found, not merely absent: a rule this test cannot see is a rule it
      // cannot hold, and a renamed class would pass silently.
      assert.ok(rule, `${selector} must have a rule for this to be asserting anything`);
      assert.doesNotMatch(rule, /overflow(?:-y|-block)?:\s*(?:auto|scroll)/, selector);
      assert.doesNotMatch(rule, /(?:max-)?(?:block-size|height):/, selector);
    }
  });
});

/**
 * The Set log on the page. Everything here reads the room's published Queue —
 * which is what the log arrives on — so a member who pressed nothing is given
 * the same explanation as the member who pressed something.
 */
describe("the Set log on the page", () => {
  it("renders the log the bot published, and holds none of its own", () => {
    assert.match(musicPanel, /const\s+logRows\s+=\s+musicSetLogRows\(\s*queue,\s+members,\s+t\s*\);/);
    assert.doesNotMatch(musicPanel, /useState<MusicSetLog/, "nothing here remembers a line");
  });

  it("gives the log a role, so the heading labelling it is not dropped", () => {
    assert.match(musicPanel, /<details\s+className="music-log">\s*/);
    assert.match(
      musicPanel,
      /<summary\s+className="label"\s+id="musicLogTitle">\s*<span>\s*\{\s*t\(\s*"music\.log"\s*\)\s*\}\s*<\/span>\s*<ChevronIcon\s+direction="down"\s+\/>\s*<\/summary>\s*/
    );
  });

  it("shows nothing at all until somebody has done something", () => {
    // Unlike the Queue, which says it is empty because an empty Queue is a
    // state the room is in. A Set nobody has touched yet has no story to tell,
    // and a heading over nothing is a heading that grows the page for nothing.
    assert.match(musicPanel, /\{\s*logRows\.length\s+>\s+0\s+\?\s+\(\s*/);
  });

  it("comes last, after the controls, because it is the part that grows", () => {
    // The Queue grows when a member adds; the log grows on every press anyone
    // makes, including a pause that changes nothing else on the page. Putting
    // it above the buttons would move them down under the pointer while
    // somebody else was acting.
    assert.ok(
      musicPanel.indexOf('className="music-panel-controls"') < musicPanel.indexOf('className="music-log"'),
      "the transport controls keep their place whatever the log does"
    );
  });

  it("is not a second live region competing with the status line", () => {
    // One `aria-live` in this panel, and it is the one that answers the member
    // who just pressed something. Announcing every other member's action over
    // the top of it would talk across the answer they were waiting for.
    assert.equal((musicPanel.match(/aria-live=/g) ?? []).length, 1);
  });

  it("keys each line by its own id rather than by what it says", () => {
    // Two members pausing in turn produce two identical sentences.
    assert.match(musicPanel, /key=\{\s*row\.lineId\s*\}\s*/);
  });
});

describe("the control's placement", () => {
  it("cannot come back with the next call once the last one ended", () => {
    assert.match(musicWindow, /if \(openFor && openFor !== activeVoiceRoomId\) setOpenFor\(null\);/);
  });

  it("is offered only to someone who is in the voice channel", () => {
    // The server refuses a summon from outside the room, so a button there
    // would only ever produce an error.
    const controls = readFileSync("src/components/shell/CallControls.tsx", "utf8");
    assert.match(musicWindow, /const available = isViewingOwnCall\(activeVoiceRoomId, activeVoiceRoomId, snapshot/);
    assert.match(controls, /disabled=\{!music\.available\}/);
  });

  it("reads playback from the published Queue rather than remembering a press", () => {
    assert.match(musicPanel, /const\s+bot\s+=\s+musicBotIn\(\s*members\s*\);/);
    assert.match(musicPanel, /const\s+transport\s+=\s+musicTransport\(\s*bot,\s+queue\s*\);/);
    assert.doesNotMatch(musicPanel, /media\.speaking/, "the buttons and the rows read one fact, not two");
  });

  it("offers the transport controls only once the bot is here", () => {
    // Before that there is nothing to stop and nothing to resume, and a Play
    // button that did nothing would look exactly like a broken one. Read from
    // the same helper the rest of the controls read, so there is one answer to
    // "what are these looking at" rather than two that could part company.
    assert.match(musicPanel, /\{\s*transport\.present\s+\?\s+\(\s*/);
  });

  it("goes quiet when there is nothing queued to act on", () => {
    assert.match(musicPanel, /const\s+transportDisabled\s+=\s+busy\s+\|\|\s+!transport\.currentEntryId;/);
    assert.match(musicPanel, /disabled=\{\s*transportDisabled\s*\}\s*/);
  });

  it("catches the keyboard when the control a member pressed goes away", () => {
    // Skipping the last Track disables the button under the cursor and removing
    // a row unmounts it; either way the browser drops focus to the document and
    // a keyboard user is left at the top of the page. Only this client's own
    // press counts — pulling focus for somebody else's skip would be worse.
    assert.match(
      musicPanel,
      /droppedFocus\.current\s+=\s+closesWhatWasPressed\s+\|\|\s+command\.kind\s+===\s+"skip"\s+\|\|\s+command\.kind\s+===\s+"remove";/
    );
    assert.match(
      musicPanel,
      /if\s+\(\s*document\.activeElement\s+===\s+document\.body\s*\)\s+inputRef\.current\?\.focus\(\s*\);/
    );
    assert.match(musicPanel, /\s*\}\s*,\s+\[rows\.length,\s+results\.length\]\s*\);/);
    assert.match(musicPanel, /ref=\{\s*inputRef\s*\}\s*/);
  });

  it("takes the link through a form, so Enter submits it", () => {
    assert.match(musicPanel, /<form\s+className="music-panel-link"/);
    assert.match(musicPanel, /type="submit"/);
    assert.match(musicPanel, /event\.preventDefault\(\s*\);/);
  });

  it("labels the link field and refuses to send an empty one", () => {
    assert.match(musicPanel, /aria-label=\{\s*t\(\s*"music\.inputLabel"\s*\)\s*\}\s*/);
    assert.match(musicPanel, /disabled=\{\s*busy\s+\|\|\s+!isSendableInput\(\s*input\s*\)\s*\}\s*/);
  });

  it("keeps a refused link in the field rather than making it be retyped", () => {
    assert.match(musicPanel, /if\s+\(\s*command\.kind\s+===\s+"add"\s*\)\s+setInput\(\s*""\s*\);/);
  });

  it("keeps the Reply's live region in the document even while it is empty", () => {
    // A live region that is rendered only once it has something to say is a
    // region the screen reader never registered, so the first Reply is the one
    // nobody hears. Rendered unconditionally, with the text as the only thing
    // that changes.
    assert.match(
      musicPanel,
      /<p\s+className=\{\s*`music-reply\s+[^`]*`\s*\}\s+role="status"\s+aria-live="polite"\s*>\s*\{\s*reply\s*\}\s*<\/p>\s*/
    );
    assert.doesNotMatch(musicPanel, /\{\s*reply\s+\?\s+\(?\s*<p/);
  });

  it("does not swap the Reply's role as the Reply changes", () => {
    // Screen readers do not reliably follow a region that changes between
    // status and alert, so the colour carries the difference and the role
    // stays put.
    assert.doesNotMatch(musicPanel, /role=\{\s*/);
    assert.match(
      musicPanel,
      /className=\{\s*`music-reply\s+\$\{\s*refusal\s+\?\s+"error-text"\s+:\s+accepted\s+&&\s+results.length\s+===\s+0\s+\?\s+"music-reply-announcement"\s+:\s+"muted\s+small"\s*\}\s*`\s*\}\s*/
    );
  });

  it("separates what the room is told from what this member is told", () => {
    // They shared one line and therefore took turns: a refusal while the bot
    // was muted showed one of the two and lost the other.
    assert.match(
      musicPanel,
      /const\s+reply\s+=\s+pending\s+\?\s+t\(\s*"music\.summoning"\s*\)\s+:\s+refusal\s+\|\|\s+accepted;/
    );
    assert.match(musicPanel, /const\s+roomNotice\s+=\s+restingKey\s+\?\s+t\(\s*restingKey\s*\)\s+:\s+"";/);
  });

  it("clears the Reply when the member starts asking something else", () => {
    // Editing the field is the start of a different question, and the answer
    // to the last one must not sit under it looking current. The refusal is
    // held to the same rule the Results and the acknowledgement already were.
    const onChange = musicPanel.match(/onChange=\{\s*\(\s*event\s*\)\s+=>\s+\{\s*[\s\S]*?\s*\}\s*\}\s*/)?.[0] ?? "";

    assert.match(onChange, /setResults\(\s*\[\]\s*\);/);
    assert.match(onChange, /setAccepted\(\s*""\s*\);/);
    assert.match(onChange, /onClearRefusal\(\);/);
  });

  it("holds the refusal in the window, so it outlives the panel that asked", () => {
    assert.doesNotMatch(musicPanel, /useState[^;]*refusal/i);
    assert.match(musicWindow, /setLastRefusal\(\{ roomId, messageKey \}\);/);
    assert.match(musicWindow, /refusal=\{refusal \? t\(refusal\) : ""\}/);
  });

  it("says a missed refusal over a fullscreen picture, which covers the notifications", () => {
    assert.match(voiceRoom, /scene\.fullscreen && missedRefusal/);
    assert.match(voiceRoom, /const sceneStatus = \[coveredError, coveredRefusal, stageStatus\]/);
  });

  it("marks the head of the Queue instead of describing it", () => {
    // The transport control and this row were saying the same thing twice.
    // The word survives as the mark's accessible name rather than as a column
    // of text, so nothing is lost to a member who reads rather than looks.
    assert.match(musicPanel, /role="img"\s+aria-label=\{\s*row\.positionLabel\s*\}\s*/);
    assert.match(
      musicPanel,
      /\{\s*transport\.playing\s+\?\s+\(?\s*<PlayingIcon\s+\/>\s*\)?\s*:\s+<PauseIcon\s+\/>\s*\}\s*/
    );
    assert.doesNotMatch(
      musicPanel,
      /<span\s+className="music-queue-position">\s*\{\s*row\.positionLabel\s*\}\s*<\/span>\s*<span\s+className="music-queue-copy">\s*/
    );
  });

  it("keeps a word on the control that sends the bot away", () => {
    // There is no shared mark for it, and it is the one control here whose
    // undo costs the room its Queue.
    assert.match(musicPanel, /<LeaveIcon\s+\/>\s*<span>\s*\{\s*t\(\s*"music\.leave"\s*\)\s*\}\s*<\/span>\s*/);
  });

  it("does not repeat the placeholder as a paragraph above the field", () => {
    assert.doesNotMatch(musicPanel, /music\.copy/);
    assert.match(musicPanel, /placeholder=\{\s*t\(\s*"music\.inputPlaceholder"\s*\)\s*\}\s*/);
  });

  it("labels the one toggle by what pressing it does, and not also by a state", () => {
    // "Pause, pressed" leaves a listener working out whether the music is
    // running or stopped — the one thing the label has already told them.
    assert.match(
      musicPanel,
      /\{\s*transport\.playing\s+\?\s+t\(\s*"music\.pause"\s*\)\s+:\s+t\(\s*"music\.play"\s*\)\s*\}\s*/
    );
    assert.match(
      musicPanel,
      /onClick=\{\s*\(\s*\)\s+=>\s+void\s+send\(\s*transportToggleCommand\(\s*transport\s*\)\s*\)\s*\}\s*/
    );
    assert.doesNotMatch(musicPanel, /aria-pressed/);
  });

  it("skips by naming the entry it believes is playing", () => {
    // Not "skip whatever is at the head now": a panel one message out of date
    // must skip nothing rather than skip the Track that moved up into place.
    assert.match(musicPanel, /void\s+send\(\s*\{\s+kind:\s+"skip",\s+entryId:\s+transport\.currentEntryId\s+\}\s*\);/);
    assert.match(musicPanel, /\{\s*t\(\s*"music\.skip"\s*\)\s*\}\s*/);
  });

  it("gives every row a remove control that names its own Track", () => {
    // A column of buttons all called "Remove" tells a screen-reader user
    // nothing about which Track they are about to lose.
    assert.match(
      musicPanel,
      /aria-label=\{\s*t\(\s*"music\.removeTrack",\s+\{\s+title:\s+row\.title\s+\}\s*\)\s*\}\s*/
    );
    assert.match(musicPanel, /void\s+send\(\s*\{\s+kind:\s+"remove",\s+entryId:\s+row\.entryId\s+\}\s*\)/);
    assert.match(musicPanel, /<button[^>]*\n?[\s\S]{0,300}?className="btn\s+btn-ghost\s+music-queue-remove"/);
    assert.match(
      musicPanel,
      /title=\{\s*t\(\s*"music\.remove"\s*\)\s*\}\s*/,
      "and a short one on hover, as the chat row controls do"
    );
    assert.match(styles, /\.music-queue-remove\s+\{\s*[^}]*inline-size:/);
    // The global `button:disabled` already dims and re-cursors every button.
    assert.doesNotMatch(styles, /\.music-queue-remove:disabled/);
  });

  it("keeps every control a real button, so the keyboard reaches all of them", () => {
    // No div-with-onClick anywhere in the panel: `type="button"` on each one is
    // also what stops a control inside the link form submitting it.
    const buttons = musicPanel.match(/<button/g) ?? [];
    const typed = musicPanel.match(/type="(?:button|submit)"/g) ?? [];

    assert.equal(
      buttons.length,
      6,
      "add, one per result, play/pause, skip, send away, and one per Queue row — a Set log line is not a control"
    );
    assert.equal(typed.length, buttons.length);
    assert.doesNotMatch(musicPanel, /<(?:div|span|li)[^>]*onClick/);
  });
});
