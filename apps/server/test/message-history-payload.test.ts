import { cookieJar } from "./sessionCookies.js";
import assert from "node:assert/strict";
import { afterEach, beforeEach, describe, it } from "node:test";
import type { ChatMessage, MessageMentionInput, PresenceUser } from "@voxly/shared";
import { createVoxlyApp, type VoxlyApp } from "../src/app.js";

/**
 * The exact shape the three message-list reads answer with, pinned as a
 * normalized snapshot. The reads batch their reaction and Mention lookups
 * across the page; this is what keeps that batching byte-for-byte equivalent
 * to resolving each message on its own, which the web client relies on.
 */
type Identity = { id: string; cookies: Record<string, string> };
const serverId = "the-basement";

describe("message history payload", () => {
  let app: VoxlyApp;
  let owner: Identity;
  beforeEach(async () => {
    app = await createVoxlyApp({
      databasePath: ":memory:",
      ownerBootstrapToken: "test",
      allowHttpOwnerBootstrap: true,
      secureCookies: false
    });
    const response = await app.server.inject({
      method: "POST",
      url: "/api/bootstrap/owner",
      payload: { bootstrapToken: "test", nickname: "Owner" }
    });
    owner = { id: response.json().user.id as string, cookies: cookieJar(response) };
  });
  afterEach(async () => {
    await app.close();
  });

  async function invite(nickname: string): Promise<Identity> {
    const created = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites",
      cookies: owner.cookies,
      payload: { label: "history test" }
    });
    const accepted = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { nickname, inviteToken: created.json().invite.token }
    });
    assert.equal(accepted.statusCode, 201, accepted.body);
    return { id: accepted.json().user.id as string, cookies: cookieJar(accepted) };
  }
  async function post(
    author: Identity,
    body: string,
    mentions: MessageMentionInput[] = [],
    replyToMessageId?: string
  ): Promise<ChatMessage> {
    const response = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: author.cookies,
      payload: { body, mentions, ...(replyToMessageId ? { replyToMessageId } : {}) }
    });
    assert.equal(response.statusCode, 201, response.body);
    return response.json().message as ChatMessage;
  }
  async function react(messageId: string, emoji: string, person: Identity) {
    const response = await app.server.inject({
      method: "PUT",
      url: `/api/rooms/general/messages/${messageId}/reactions/${encodeURIComponent(emoji)}`,
      cookies: person.cookies
    });
    assert.equal(response.statusCode, 200, response.body);
  }
  async function directory() {
    return (await app.server.inject({ url: `/api/servers/${serverId}/directory`, cookies: owner.cookies })).json()
      .members as PresenceUser[];
  }
  function person(label: string, start: number, userId: string): MessageMentionInput {
    return { kind: "person", userId, start, end: start + label.length };
  }

  /**
   * Replace ids, times and Mention codes so the snapshot is stable. Account ids
   * are random, so lists of them come back in an order that changes from run to
   * run: a reaction's people must still be in id order, and are then listed by
   * name; a frozen recipient list is stored as written and is only sorted.
   */
  function normalize(value: unknown, users: Map<string, string>, codes: Map<string, string>) {
    const walk = (node: unknown, key?: string): unknown => {
      if (Array.isArray(node)) {
        if (key === "userIds") {
          assert.deepEqual(node, [...(node as string[])].sort(), "a reaction lists its people in id order");
        }
        const items = node.map((item) => walk(item));
        return key === "userIds" || key === "recipientIds" ? (items as string[]).sort() : items;
      }
      if (node && typeof node === "object") {
        return Object.fromEntries(Object.entries(node).map(([name, item]) => [name, walk(item, name)]));
      }
      if (typeof node === "string") return users.has(node) ? `user-${users.get(node)}` : node;
      return node;
    };
    const seen = new Map<string, string>();
    let text = JSON.stringify(walk(value), null, 2);
    for (const [code, name] of codes) text = text.replaceAll(code, `CODE-${name}`);
    text = text.replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, (id) => {
      if (!seen.has(id)) seen.set(id, `id-${seen.size + 1}`);
      return seen.get(id)!;
    });
    return text.replace(/\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z/g, "<time>");
  }

  it("answers history, pins and context with the same resolved messages", async () => {
    const ahmet = await invite("Ahmet");
    const zeynep = await invite("Zeynep");
    const people = await directory();
    const codes = new Map(people.map((entry) => [entry.mentionCode!, entry.nickname]));
    const ahmetLabel = "@Ahmet";
    const zeynepLabel = "@Zeynep";

    const greeting = await post(owner, `hi ${ahmetLabel} and @everyone, ${zeynepLabel} too ${ahmetLabel}`, [
      person(ahmetLabel, 3, ahmet.id),
      { kind: "everyone", start: 14, end: 23 },
      person(zeynepLabel, 25, zeynep.id),
      person(ahmetLabel, 25 + zeynepLabel.length + 5, ahmet.id)
    ]);
    const answer = await post(ahmet, "ok   @Owner\n\nsee   you", [person("@Owner", 5, owner.id)], greeting.id);
    const edited = await post(zeynep, "first draft");
    const editResponse = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${edited.id}`,
      cookies: zeynep.cookies,
      payload: {
        body: `second draft @here ${ahmetLabel}`,
        mentions: [{ kind: "here", start: 13, end: 18 }, person(ahmetLabel, 19, ahmet.id)]
      }
    });
    assert.equal(editResponse.statusCode, 200, editResponse.body);
    const pinned = await post(ahmet, "pin me", [], answer.id);
    for (const id of [pinned.id, greeting.id]) {
      const pin = await app.server.inject({
        method: "PUT",
        url: `/api/rooms/general/messages/${id}/pin`,
        cookies: owner.cookies
      });
      assert.equal(pin.statusCode, 200, pin.body);
    }
    // Pins list newest first; two pins in the same millisecond would fall back to sequence.
    app.sqlite.prepare("update messages set pinned_at = ? where id = ?").run("2099-01-01T00:00:00.000Z", greeting.id);
    const doomed = await post(zeynep, "about to go");
    const orphan = await post(owner, "replying to nothing soon", [], doomed.id);
    const deletion = await app.server.inject({
      method: "DELETE",
      url: `/api/rooms/general/messages/${doomed.id}`,
      cookies: zeynep.cookies
    });
    assert.equal(deletion.statusCode, 204, deletion.body);
    await post(owner, "no reactions, no mentions");

    await react(greeting.id, "👍", owner);
    await react(greeting.id, "👍", ahmet);
    await react(greeting.id, "👍", zeynep);
    await react(greeting.id, "❤️", ahmet);
    await react(greeting.id, "😂", owner);
    await react(answer.id, "🔥", zeynep);
    await react(pinned.id, "👍", owner);
    // A removed reaction still moves the version on.
    await app.server.inject({
      method: "DELETE",
      url: `/api/rooms/general/messages/${pinned.id}/reactions/${encodeURIComponent("👍")}`,
      cookies: owner.cookies
    });

    // Renamed after posting: names resolve on read.
    const renamed = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${serverId}/members/${ahmet.id}/nickname`,
      cookies: owner.cookies,
      payload: { nickname: "Ahmo" }
    });
    assert.equal(renamed.statusCode, 200, renamed.body);
    // A Deleted account's generated labels anonymize on read.
    app.sqlite
      .prepare("update users set nickname = '', deleted_at = ? where id = ?")
      .run(new Date().toISOString(), zeynep.id);
    app.sqlite.prepare("update server_members set nickname = null where user_id = ?").run(zeynep.id);

    const history = await app.server.inject({ url: "/api/rooms/general/messages", cookies: owner.cookies });
    assert.equal(history.statusCode, 200);
    const pins = await app.server.inject({ url: "/api/rooms/general/pins", cookies: ahmet.cookies });
    const context = await app.server.inject({
      url: `/api/rooms/general/messages/${edited.id}/context`,
      cookies: owner.cookies
    });
    const single = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${orphan.id}`,
      cookies: owner.cookies,
      payload: { body: "replying to nothing now", mentions: [] }
    });

    const snapshot = normalize(
      { history: history.json(), pins: pins.json(), context: context.json(), single: single.json() },
      new Map([
        [owner.id, "Owner"],
        [ahmet.id, "Ahmet"],
        [zeynep.id, "Zeynep"]
      ]),
      codes
    );
    if (process.env.VOXLY_PRINT_SNAPSHOT) console.log(snapshot);
    assert.equal(snapshot, expected);
  });
});

const expected = String.raw`{
  "history": {
    "messages": [
      {
        "kind": "memberJoined",
        "body": "",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-1",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 1,
        "userId": "user-Ahmet",
        "nickname": "Ahmo",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "memberJoined",
        "body": "",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-2",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 2,
        "userId": "user-Zeynep",
        "nickname": "",
        "authorDeleted": true,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "hi @Ahmo and @everyone, @#CODE-Zeynep too @Ahmo",
        "mentions": [
          {
            "kind": "person",
            "userId": "user-Ahmet",
            "id": "id-3",
            "start": 3,
            "end": 8,
            "nickname": "Ahmo",
            "mentionCode": "CODE-Ahmet",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet"
            ]
          },
          {
            "kind": "everyone",
            "id": "id-4",
            "start": 13,
            "end": 22,
            "nickname": "",
            "mentionCode": "",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet",
              "user-Owner",
              "user-Zeynep"
            ]
          },
          {
            "kind": "person",
            "userId": "user-Zeynep",
            "id": "id-5",
            "start": 24,
            "end": 32,
            "nickname": "",
            "mentionCode": "CODE-Zeynep",
            "authorDeleted": true,
            "recipientIds": [
              "user-Zeynep"
            ]
          },
          {
            "kind": "person",
            "userId": "user-Ahmet",
            "id": "id-6",
            "start": 37,
            "end": 42,
            "nickname": "Ahmo",
            "mentionCode": "CODE-Ahmet",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet"
            ]
          }
        ],
        "reactionState": {
          "version": 5,
          "reactions": [
            {
              "emoji": "❤️",
              "userIds": [
                "user-Ahmet"
              ]
            },
            {
              "emoji": "👍",
              "userIds": [
                "user-Ahmet",
                "user-Owner",
                "user-Zeynep"
              ]
            },
            {
              "emoji": "😂",
              "userIds": [
                "user-Owner"
              ]
            }
          ]
        },
        "pinnedAt": "<time>",
        "id": "id-7",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 3,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "ok   @Owner\n\nsee   you",
        "mentions": [
          {
            "kind": "person",
            "userId": "user-Owner",
            "id": "id-8",
            "start": 5,
            "end": 11,
            "nickname": "Owner",
            "mentionCode": "CODE-Owner",
            "authorDeleted": false,
            "recipientIds": [
              "user-Owner"
            ]
          }
        ],
        "reactionState": {
          "version": 1,
          "reactions": [
            {
              "emoji": "🔥",
              "userIds": [
                "user-Zeynep"
              ]
            }
          ]
        },
        "pinnedAt": null,
        "id": "id-9",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 4,
        "userId": "user-Ahmet",
        "nickname": "Ahmo",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-7",
        "replyTo": {
          "kind": "message",
          "messageId": "id-7",
          "userId": "user-Owner",
          "nickname": "Owner",
          "authorDeleted": false,
          "body": "hi @Ahmo and @everyone, @#CODE-Zeynep too @Ahmo",
          "mentions": [
            {
              "kind": "person",
              "userId": "user-Ahmet",
              "id": "id-3",
              "start": 3,
              "end": 8,
              "nickname": "Ahmo",
              "mentionCode": "CODE-Ahmet",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet"
              ]
            },
            {
              "kind": "everyone",
              "id": "id-4",
              "start": 13,
              "end": 22,
              "nickname": "",
              "mentionCode": "",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet",
                "user-Owner",
                "user-Zeynep"
              ]
            },
            {
              "kind": "person",
              "userId": "user-Zeynep",
              "id": "id-5",
              "start": 24,
              "end": 32,
              "nickname": "",
              "mentionCode": "CODE-Zeynep",
              "authorDeleted": true,
              "recipientIds": [
                "user-Zeynep"
              ]
            },
            {
              "kind": "person",
              "userId": "user-Ahmet",
              "id": "id-6",
              "start": 37,
              "end": 42,
              "nickname": "Ahmo",
              "mentionCode": "CODE-Ahmet",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet"
              ]
            }
          ]
        }
      },
      {
        "kind": "message",
        "body": "second draft @here @Ahmo",
        "mentions": [
          {
            "kind": "here",
            "id": "id-10",
            "start": 13,
            "end": 18,
            "nickname": "",
            "mentionCode": "",
            "authorDeleted": false,
            "recipientIds": []
          },
          {
            "kind": "person",
            "userId": "user-Ahmet",
            "id": "id-11",
            "start": 19,
            "end": 24,
            "nickname": "Ahmo",
            "mentionCode": "CODE-Ahmet",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet"
            ]
          }
        ],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-12",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 5,
        "userId": "user-Zeynep",
        "nickname": "",
        "authorDeleted": true,
        "createdAt": "<time>",
        "editedAt": "<time>",
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "pin me",
        "mentions": [],
        "reactionState": {
          "version": 2,
          "reactions": []
        },
        "pinnedAt": "<time>",
        "id": "id-13",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 6,
        "userId": "user-Ahmet",
        "nickname": "Ahmo",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-9",
        "replyTo": {
          "kind": "message",
          "messageId": "id-9",
          "userId": "user-Ahmet",
          "nickname": "Ahmo",
          "authorDeleted": false,
          "body": "ok @Owner see you",
          "mentions": [
            {
              "kind": "person",
              "userId": "user-Owner",
              "id": "id-8",
              "start": 3,
              "end": 9,
              "nickname": "Owner",
              "mentionCode": "CODE-Owner",
              "authorDeleted": false,
              "recipientIds": [
                "user-Owner"
              ]
            }
          ]
        }
      },
      {
        "kind": "messagePinned",
        "body": "",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-14",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 7,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-13",
        "replyTo": {
          "kind": "message",
          "messageId": "id-13",
          "userId": "user-Ahmet",
          "nickname": "Ahmo",
          "authorDeleted": false,
          "body": "pin me",
          "mentions": []
        }
      },
      {
        "kind": "messagePinned",
        "body": "",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-15",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 8,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-7",
        "replyTo": {
          "kind": "message",
          "messageId": "id-7",
          "userId": "user-Owner",
          "nickname": "Owner",
          "authorDeleted": false,
          "body": "hi @Ahmo and @everyone, @#CODE-Zeynep too @Ahmo",
          "mentions": [
            {
              "kind": "person",
              "userId": "user-Ahmet",
              "id": "id-3",
              "start": 3,
              "end": 8,
              "nickname": "Ahmo",
              "mentionCode": "CODE-Ahmet",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet"
              ]
            },
            {
              "kind": "everyone",
              "id": "id-4",
              "start": 13,
              "end": 22,
              "nickname": "",
              "mentionCode": "",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet",
                "user-Owner",
                "user-Zeynep"
              ]
            },
            {
              "kind": "person",
              "userId": "user-Zeynep",
              "id": "id-5",
              "start": 24,
              "end": 32,
              "nickname": "",
              "mentionCode": "CODE-Zeynep",
              "authorDeleted": true,
              "recipientIds": [
                "user-Zeynep"
              ]
            },
            {
              "kind": "person",
              "userId": "user-Ahmet",
              "id": "id-6",
              "start": 37,
              "end": 42,
              "nickname": "Ahmo",
              "mentionCode": "CODE-Ahmet",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet"
              ]
            }
          ]
        }
      },
      {
        "kind": "message",
        "body": "replying to nothing soon",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-16",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 10,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-17",
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "no reactions, no mentions",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-18",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 11,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      }
    ],
    "readThroughSequence": 11
  },
  "pins": {
    "messages": [
      {
        "kind": "message",
        "body": "hi @Ahmo and @everyone, @#CODE-Zeynep too @Ahmo",
        "mentions": [
          {
            "kind": "person",
            "userId": "user-Ahmet",
            "id": "id-3",
            "start": 3,
            "end": 8,
            "nickname": "Ahmo",
            "mentionCode": "CODE-Ahmet",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet"
            ]
          },
          {
            "kind": "everyone",
            "id": "id-4",
            "start": 13,
            "end": 22,
            "nickname": "",
            "mentionCode": "",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet",
              "user-Owner",
              "user-Zeynep"
            ]
          },
          {
            "kind": "person",
            "userId": "user-Zeynep",
            "id": "id-5",
            "start": 24,
            "end": 32,
            "nickname": "",
            "mentionCode": "CODE-Zeynep",
            "authorDeleted": true,
            "recipientIds": [
              "user-Zeynep"
            ]
          },
          {
            "kind": "person",
            "userId": "user-Ahmet",
            "id": "id-6",
            "start": 37,
            "end": 42,
            "nickname": "Ahmo",
            "mentionCode": "CODE-Ahmet",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet"
            ]
          }
        ],
        "reactionState": {
          "version": 5,
          "reactions": [
            {
              "emoji": "❤️",
              "userIds": [
                "user-Ahmet"
              ]
            },
            {
              "emoji": "👍",
              "userIds": [
                "user-Ahmet",
                "user-Owner",
                "user-Zeynep"
              ]
            },
            {
              "emoji": "😂",
              "userIds": [
                "user-Owner"
              ]
            }
          ]
        },
        "pinnedAt": "<time>",
        "id": "id-7",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 3,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "pin me",
        "mentions": [],
        "reactionState": {
          "version": 2,
          "reactions": []
        },
        "pinnedAt": "<time>",
        "id": "id-13",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 6,
        "userId": "user-Ahmet",
        "nickname": "Ahmo",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-9",
        "replyTo": {
          "kind": "message",
          "messageId": "id-9",
          "userId": "user-Ahmet",
          "nickname": "Ahmo",
          "authorDeleted": false,
          "body": "ok @Owner see you",
          "mentions": [
            {
              "kind": "person",
              "userId": "user-Owner",
              "id": "id-8",
              "start": 3,
              "end": 9,
              "nickname": "Owner",
              "mentionCode": "CODE-Owner",
              "authorDeleted": false,
              "recipientIds": [
                "user-Owner"
              ]
            }
          ]
        }
      }
    ]
  },
  "context": {
    "messages": [
      {
        "kind": "memberJoined",
        "body": "",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-1",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 1,
        "userId": "user-Ahmet",
        "nickname": "Ahmo",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "memberJoined",
        "body": "",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-2",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 2,
        "userId": "user-Zeynep",
        "nickname": "",
        "authorDeleted": true,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "hi @Ahmo and @everyone, @#CODE-Zeynep too @Ahmo",
        "mentions": [
          {
            "kind": "person",
            "userId": "user-Ahmet",
            "id": "id-3",
            "start": 3,
            "end": 8,
            "nickname": "Ahmo",
            "mentionCode": "CODE-Ahmet",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet"
            ]
          },
          {
            "kind": "everyone",
            "id": "id-4",
            "start": 13,
            "end": 22,
            "nickname": "",
            "mentionCode": "",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet",
              "user-Owner",
              "user-Zeynep"
            ]
          },
          {
            "kind": "person",
            "userId": "user-Zeynep",
            "id": "id-5",
            "start": 24,
            "end": 32,
            "nickname": "",
            "mentionCode": "CODE-Zeynep",
            "authorDeleted": true,
            "recipientIds": [
              "user-Zeynep"
            ]
          },
          {
            "kind": "person",
            "userId": "user-Ahmet",
            "id": "id-6",
            "start": 37,
            "end": 42,
            "nickname": "Ahmo",
            "mentionCode": "CODE-Ahmet",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet"
            ]
          }
        ],
        "reactionState": {
          "version": 5,
          "reactions": [
            {
              "emoji": "❤️",
              "userIds": [
                "user-Ahmet"
              ]
            },
            {
              "emoji": "👍",
              "userIds": [
                "user-Ahmet",
                "user-Owner",
                "user-Zeynep"
              ]
            },
            {
              "emoji": "😂",
              "userIds": [
                "user-Owner"
              ]
            }
          ]
        },
        "pinnedAt": "<time>",
        "id": "id-7",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 3,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "ok   @Owner\n\nsee   you",
        "mentions": [
          {
            "kind": "person",
            "userId": "user-Owner",
            "id": "id-8",
            "start": 5,
            "end": 11,
            "nickname": "Owner",
            "mentionCode": "CODE-Owner",
            "authorDeleted": false,
            "recipientIds": [
              "user-Owner"
            ]
          }
        ],
        "reactionState": {
          "version": 1,
          "reactions": [
            {
              "emoji": "🔥",
              "userIds": [
                "user-Zeynep"
              ]
            }
          ]
        },
        "pinnedAt": null,
        "id": "id-9",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 4,
        "userId": "user-Ahmet",
        "nickname": "Ahmo",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-7",
        "replyTo": {
          "kind": "message",
          "messageId": "id-7",
          "userId": "user-Owner",
          "nickname": "Owner",
          "authorDeleted": false,
          "body": "hi @Ahmo and @everyone, @#CODE-Zeynep too @Ahmo",
          "mentions": [
            {
              "kind": "person",
              "userId": "user-Ahmet",
              "id": "id-3",
              "start": 3,
              "end": 8,
              "nickname": "Ahmo",
              "mentionCode": "CODE-Ahmet",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet"
              ]
            },
            {
              "kind": "everyone",
              "id": "id-4",
              "start": 13,
              "end": 22,
              "nickname": "",
              "mentionCode": "",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet",
                "user-Owner",
                "user-Zeynep"
              ]
            },
            {
              "kind": "person",
              "userId": "user-Zeynep",
              "id": "id-5",
              "start": 24,
              "end": 32,
              "nickname": "",
              "mentionCode": "CODE-Zeynep",
              "authorDeleted": true,
              "recipientIds": [
                "user-Zeynep"
              ]
            },
            {
              "kind": "person",
              "userId": "user-Ahmet",
              "id": "id-6",
              "start": 37,
              "end": 42,
              "nickname": "Ahmo",
              "mentionCode": "CODE-Ahmet",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet"
              ]
            }
          ]
        }
      },
      {
        "kind": "message",
        "body": "second draft @here @Ahmo",
        "mentions": [
          {
            "kind": "here",
            "id": "id-10",
            "start": 13,
            "end": 18,
            "nickname": "",
            "mentionCode": "",
            "authorDeleted": false,
            "recipientIds": []
          },
          {
            "kind": "person",
            "userId": "user-Ahmet",
            "id": "id-11",
            "start": 19,
            "end": 24,
            "nickname": "Ahmo",
            "mentionCode": "CODE-Ahmet",
            "authorDeleted": false,
            "recipientIds": [
              "user-Ahmet"
            ]
          }
        ],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-12",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 5,
        "userId": "user-Zeynep",
        "nickname": "",
        "authorDeleted": true,
        "createdAt": "<time>",
        "editedAt": "<time>",
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "pin me",
        "mentions": [],
        "reactionState": {
          "version": 2,
          "reactions": []
        },
        "pinnedAt": "<time>",
        "id": "id-13",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 6,
        "userId": "user-Ahmet",
        "nickname": "Ahmo",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-9",
        "replyTo": {
          "kind": "message",
          "messageId": "id-9",
          "userId": "user-Ahmet",
          "nickname": "Ahmo",
          "authorDeleted": false,
          "body": "ok @Owner see you",
          "mentions": [
            {
              "kind": "person",
              "userId": "user-Owner",
              "id": "id-8",
              "start": 3,
              "end": 9,
              "nickname": "Owner",
              "mentionCode": "CODE-Owner",
              "authorDeleted": false,
              "recipientIds": [
                "user-Owner"
              ]
            }
          ]
        }
      },
      {
        "kind": "messagePinned",
        "body": "",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-14",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 7,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-13",
        "replyTo": {
          "kind": "message",
          "messageId": "id-13",
          "userId": "user-Ahmet",
          "nickname": "Ahmo",
          "authorDeleted": false,
          "body": "pin me",
          "mentions": []
        }
      },
      {
        "kind": "messagePinned",
        "body": "",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-15",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 8,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-7",
        "replyTo": {
          "kind": "message",
          "messageId": "id-7",
          "userId": "user-Owner",
          "nickname": "Owner",
          "authorDeleted": false,
          "body": "hi @Ahmo and @everyone, @#CODE-Zeynep too @Ahmo",
          "mentions": [
            {
              "kind": "person",
              "userId": "user-Ahmet",
              "id": "id-3",
              "start": 3,
              "end": 8,
              "nickname": "Ahmo",
              "mentionCode": "CODE-Ahmet",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet"
              ]
            },
            {
              "kind": "everyone",
              "id": "id-4",
              "start": 13,
              "end": 22,
              "nickname": "",
              "mentionCode": "",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet",
                "user-Owner",
                "user-Zeynep"
              ]
            },
            {
              "kind": "person",
              "userId": "user-Zeynep",
              "id": "id-5",
              "start": 24,
              "end": 32,
              "nickname": "",
              "mentionCode": "CODE-Zeynep",
              "authorDeleted": true,
              "recipientIds": [
                "user-Zeynep"
              ]
            },
            {
              "kind": "person",
              "userId": "user-Ahmet",
              "id": "id-6",
              "start": 37,
              "end": 42,
              "nickname": "Ahmo",
              "mentionCode": "CODE-Ahmet",
              "authorDeleted": false,
              "recipientIds": [
                "user-Ahmet"
              ]
            }
          ]
        }
      },
      {
        "kind": "message",
        "body": "replying to nothing soon",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-16",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 10,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": "id-17",
        "replyTo": null
      },
      {
        "kind": "message",
        "body": "no reactions, no mentions",
        "mentions": [],
        "reactionState": {
          "version": 0,
          "reactions": []
        },
        "pinnedAt": null,
        "id": "id-18",
        "roomId": "general",
        "serverId": "the-basement",
        "sequence": 11,
        "userId": "user-Owner",
        "nickname": "Owner",
        "authorDeleted": false,
        "createdAt": "<time>",
        "editedAt": null,
        "suppressedEmbedKeys": [],
        "replyToMessageId": null,
        "replyTo": null
      }
    ]
  },
  "single": {
    "message": {
      "kind": "message",
      "body": "replying to nothing now",
      "mentions": [],
      "reactionState": {
        "version": 0,
        "reactions": []
      },
      "pinnedAt": null,
      "id": "id-16",
      "roomId": "general",
      "serverId": "the-basement",
      "sequence": 10,
      "userId": "user-Owner",
      "nickname": "Owner",
      "authorDeleted": false,
      "createdAt": "<time>",
      "editedAt": "<time>",
      "suppressedEmbedKeys": [],
      "replyToMessageId": "id-17",
      "replyTo": null
    }
  }
}`;
