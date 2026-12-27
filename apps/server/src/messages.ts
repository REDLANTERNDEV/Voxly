/**
 * Text-room messages: history, composition, mentions, reactions, pins, rich
 * previews and deletion share the same authorization and public shape.
 *
 * They are one module because they read the same message row. `messageById`
 * and the history query are the same columns over the same joins, `publicMessages`
 * is the only thing that turns either into a `ChatMessage`, and the reply
 * excerpt exists solely so a quote can be carried inside that shape. Splitting
 * the handlers from the helpers would leave the two SQL statements free to
 * drift, and the drift that matters — the nickname join, the room-scoped reply
 * join — is a disclosure rule rather than a formatting detail.
 *
 * Nothing outside message code reads any of this: no other module emits
 * `message:new`, `message:updated` or `message:deleted`, and none of them needs
 * a message row. So unlike `rooms.ts` and `users.ts` this is a route group with
 * its private helpers, not a leaf everyone may import. The one exception is the
 * Welcome notice: invite acceptance asks this module to write one inside its
 * transaction and to publish it afterwards, so `message:new` keeps one owner.
 *
 * This module registers its own routes; `app.ts` composes it and hands it a
 * `RouteContext`. See
 * `docs/adr/0013-route-modules-register-their-own-routes.md`.
 */

import type { DatabaseSync } from "node:sqlite";
import type { FastifyReply, FastifyRequest } from "fastify";
import { z } from "zod";
import {
  chatEmojiSet,
  maxMessageReactionKinds,
  validMentionRanges,
  rewriteMentionLabels,
  maxRoleMentionsPerMessage,
  seededRoleNames,
  replyExcerptMaxLength,
  welcomeWaveBody,
  type ChatMessage,
  type ChatMessageKind,
  type MessageMention,
  type MessageMentionInput,
  type MessageReactionState,
  type RoleSummary,
  type RoomSummary
} from "@voxly/shared";
import { requireUser } from "./auth/sessions.js";
import { all, one, run, type VoxlyDatabase } from "./db/database.js";
import {
  hasPermission,
  permissionsFor,
  requireRoomAccess,
  serverRoles,
  roomReaderIds,
  serverPresenceUser,
  visiblyOnlineUserIds
} from "./members.js";
import { audit, auditRoom } from "./audit.js";
import { roomById } from "./rooms.js";
import { messageLimit, roomIdParam, type RouteContext } from "./http.js";

/** The message row as it is read back, in the spelling the two queries select. */
export type MessageRow = {
  /** The stored spelling; `publicMessage` turns it into a `ChatMessageKind`. */
  kind?: string;
  replyToKind?: string | null;
  mentionsJson?: string;
  reactionVersion?: number;
  pinnedAt?: string | null;
  replyToMentionsJson?: string;
  id: string;
  roomId: string;
  serverId: string;
  sequence: number;
  userId: string;
  nickname: string;
  authorDeleted: number;
  body: string;
  createdAt: string;
  editedAt: string | null;
  suppressedEmbedKeysJson: string | null;
  replyToMessageId: string | null;
  replyToUserId: string | null;
  replyToNickname: string | null;
  replyToAuthorDeleted: number | null;
  replyToBody: string | null;
};

/**
 * How many rich-preview keys one message may carry.
 *
 * Enforced twice and deliberately named once: the embeds route refuses the key
 * past the ceiling with a 409, and `publicMessage` clamps whatever is already
 * stored. A row written before the ceiling existed, or by a future migration,
 * still reads back bounded.
 */
const maxSuppressedEmbedKeys = 16;

/** How each kind of message is spelled in `messages.kind`. */
const storedMessageKinds: Record<ChatMessageKind, string> = {
  message: "message",
  memberJoined: "member_joined",
  messagePinned: "message_pinned"
};

/**
 * How far one message's Mentions may multiply. Each collective label freezes a
 * copy of the server's recipients into the stored message and every broadcast
 * of it, so collective labels are the tighter bound.
 */
const maxMentionsPerMessage = 50;
const maxCollectiveMentionsPerMessage = 2;

/** The bounds on a message body, shared by posting one and editing one. */
const mentionSchema = z.discriminatedUnion("kind", [
  z.object({
    kind: z.literal("person"),
    userId: z.string().uuid(),
    id: z.string().uuid().optional(),
    start: z.number().int().nonnegative(),
    end: z.number().int().positive()
  }),
  z.object({
    kind: z.literal("everyone"),
    id: z.string().uuid().optional(),
    start: z.number().int().nonnegative(),
    end: z.number().int().positive()
  }),
  z.object({
    kind: z.literal("here"),
    id: z.string().uuid().optional(),
    start: z.number().int().nonnegative(),
    end: z.number().int().positive()
  }),
  z.object({
    kind: z.literal("role"),
    roleId: z.string().uuid(),
    id: z.string().uuid().optional(),
    start: z.number().int().nonnegative(),
    end: z.number().int().positive()
  })
]);
const messageBodySchema = z.string().trim().min(1).max(2000);

/** Path parameters for the three routes that address one message. */
const messageParamsSchema = z.object({ roomId: roomIdParam, messageId: z.string().uuid() });

export function registerMessageRoutes(context: RouteContext) {
  const { fastify, database, io, secureCookies } = context;

  fastify.get("/api/rooms/:roomId/pins", async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) return;
    const { roomId } = z.object({ roomId: roomIdParam }).parse(request.params);
    if (!requireTextRoom(database, roomId, user.id, "read", reply)) return;
    const rows = all<MessageRow>(
      database.sqlite,
      `select ${messageColumns} ${messageSources}
      where messages.room_id = ? and messages.deleted_at is null and messages.pinned_at is not null
      order by messages.pinned_at desc, messages.sequence desc`,
      [roomId]
    );
    return { messages: publicMessages(database.sqlite, rows) };
  });

  fastify.get("/api/rooms/:roomId/messages/:messageId/context", async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) return;
    const { roomId, messageId } = messageParamsSchema.parse(request.params);
    if (!requireTextRoom(database, roomId, user.id, "read", reply)) return;
    const target = messageById(database.sqlite, roomId, messageId);
    if (!target) return reply.code(404).send({ error: "message_not_found" });
    const before = all<MessageRow>(
      database.sqlite,
      `select ${messageColumns} ${messageSources}
      where messages.room_id = ? and messages.deleted_at is null and messages.sequence < ?
      order by messages.sequence desc limit 50`,
      [roomId, target.sequence]
    ).reverse();
    const after = all<MessageRow>(
      database.sqlite,
      `select ${messageColumns} ${messageSources}
      where messages.room_id = ? and messages.deleted_at is null and messages.sequence > ?
      order by messages.sequence asc limit 50`,
      [roomId, target.sequence]
    );
    // This is an old window, never a watermark for marking the latest history read.
    const neighbours = publicMessages(database.sqlite, [...before, ...after]);
    return { messages: [...neighbours.slice(0, before.length), target, ...neighbours.slice(before.length)] };
  });

  for (const method of ["PUT", "DELETE"] as const) {
    fastify.route({
      method,
      url: "/api/rooms/:roomId/messages/:messageId/pin",
      config: messageLimit,
      handler: async (request, reply) => {
        const user = requireUser(database, request, reply, secureCookies);
        if (!user) return;
        const { roomId, messageId } = messageParamsSchema.parse(request.params);
        const room = requireTextRoom(database, roomId, user.id, "enter", reply);
        if (!room) return;
        if (!hasPermission(database.sqlite, room.serverId, user.id, "manageMessages"))
          return reply.code(403).send({ error: "forbidden" });
        const before = messageById(database.sqlite, roomId, messageId);
        if (!before) return reply.code(404).send({ error: "message_not_found" });
        const pinning = method === "PUT";
        // The line saying something was pinned is not itself something to keep.
        if (before.kind === "messagePinned") return reply.code(400).send({ error: "message_not_pinnable" });
        // Only a change is news: pinning a pinned message does nothing.
        const changed = Boolean(before.pinnedAt) !== pinning;
        const now = new Date().toISOString();
        let notice: ChatMessage | null = null;
        database.sqlite.exec("begin immediate");
        try {
          run(
            database.sqlite,
            pinning
              ? "update messages set pinned_at = coalesce(pinned_at, ?) where id = ?"
              : "update messages set pinned_at = ? where id = ?",
            [pinning ? now : null, messageId]
          );
          if (changed && pinning) notice = writePinNotice(database.sqlite, room, user.id, messageId, now);
          if (changed)
            audit(
              database,
              user.id,
              pinning ? "message.pinned" : "message.unpinned",
              before.userId,
              room.serverId,
              null,
              auditRoom(room)
            );
          database.sqlite.exec("commit");
        } catch (cause) {
          database.sqlite.exec("rollback");
          throw cause;
        }
        database.save();
        const message = messageById(database.sqlite, roomId, messageId)!;
        io.to(`room:${roomId}`).emit("message:updated", message);
        io.to(`room:${roomId}`).emit("message:pinsChanged", { serverId: room.serverId, roomId });
        if (notice) emitNewMessage(io, database.sqlite, room, notice);
        return { message };
      }
    });
  }

  function changeReactions(mode: "add" | "remove" | "clearEmoji" | "clearAll") {
    return async (request: FastifyRequest, reply: FastifyReply) => {
      const user = requireUser(database, request, reply, secureCookies);
      if (!user) return;
      const { roomId, messageId } = messageParamsSchema.parse(request.params);
      const emoji =
        mode === "clearAll"
          ? null
          : z.object({ emoji: z.string().refine((value) => chatEmojiSet.has(value)) }).parse(request.params).emoji;
      const room = requireTextRoom(database, roomId, user.id, "enter", reply);
      if (!room) return;
      if (
        (mode === "clearAll" || mode === "clearEmoji") &&
        !hasPermission(database.sqlite, room.serverId, user.id, "manageMessages")
      )
        return reply.code(403).send({ error: "forbidden" });
      database.sqlite.exec("BEGIN IMMEDIATE");
      let state: MessageReactionState;
      try {
        if (!messageById(database.sqlite, roomId, messageId)) {
          database.sqlite.exec("ROLLBACK");
          return reply.code(404).send({ error: "message_not_found" });
        }
        const before = reactionState(database.sqlite, messageId);
        if (mode === "add") {
          if (
            !before.reactions.some((reaction) => reaction.emoji === emoji) &&
            before.reactions.length >= maxMessageReactionKinds
          ) {
            database.sqlite.exec("ROLLBACK");
            return reply.code(409).send({ error: "reaction_limit" });
          }
          run(
            database.sqlite,
            "insert or ignore into message_reactions (message_id, user_id, emoji) values (?, ?, ?)",
            [messageId, user.id, emoji]
          );
        } else if (mode === "remove") {
          run(database.sqlite, "delete from message_reactions where message_id = ? and user_id = ? and emoji = ?", [
            messageId,
            user.id,
            emoji
          ]);
        } else if (mode === "clearEmoji") {
          run(database.sqlite, "delete from message_reactions where message_id = ? and emoji = ?", [messageId, emoji]);
        } else {
          run(database.sqlite, "delete from message_reactions where message_id = ?", [messageId]);
        }
        const after = reactionState(database.sqlite, messageId);
        if (JSON.stringify(before.reactions) !== JSON.stringify(after.reactions))
          run(database.sqlite, "update messages set reaction_version = reaction_version + 1 where id = ?", [messageId]);
        state = reactionState(database.sqlite, messageId);
        database.sqlite.exec("COMMIT");
      } catch (cause) {
        database.sqlite.exec("ROLLBACK");
        throw cause;
      }
      database.save();
      const event = { ...state, serverId: room.serverId, roomId, messageId };
      io.to(`room:${roomId}`).emit("message:reactions", event);
      return event;
    };
  }
  fastify.put(
    "/api/rooms/:roomId/messages/:messageId/reactions/:emoji",
    { config: messageLimit },
    changeReactions("add")
  );
  fastify.delete(
    "/api/rooms/:roomId/messages/:messageId/reactions/:emoji",
    { config: messageLimit },
    changeReactions("remove")
  );
  fastify.delete(
    "/api/rooms/:roomId/messages/:messageId/reactions/:emoji/all",
    { config: messageLimit },
    changeReactions("clearEmoji")
  );
  fastify.delete(
    "/api/rooms/:roomId/messages/:messageId/reactions",
    { config: messageLimit },
    changeReactions("clearAll")
  );

  fastify.get("/api/rooms/:roomId/messages", async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) {
      return;
    }
    const { roomId } = z.object({ roomId: roomIdParam }).parse(request.params);
    if (!requireTextRoom(database, roomId, user.id, "read", reply)) return;
    const { limit } = z
      .object({
        limit: z.coerce.number().int().positive().max(200).default(100)
      })
      .parse(request.query ?? {});

    const messages = publicMessages(
      database.sqlite,
      all<MessageRow>(
        database.sqlite,
        `select ${messageColumns}
         ${messageSources}
         where messages.room_id = ?
          and messages.deleted_at is null
         order by messages.created_at desc, messages.rowid desc
         limit ?`,
        [roomId, limit]
      ).reverse()
    );

    return {
      messages,
      readThroughSequence: one<{ sequence: number }>(
        database.sqlite,
        "select message_sequence as sequence from rooms where id = ?",
        [roomId]
      )!.sequence
    };
  });

  fastify.post("/api/rooms/:roomId/messages", { config: messageLimit }, async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) {
      return;
    }
    const { roomId } = z.object({ roomId: roomIdParam }).parse(request.params);
    const body = z
      .object({
        body: messageBodySchema,
        mentions: z.array(mentionSchema).max(maxMentionsPerMessage).default([]),
        replyToMessageId: z.string().min(1).max(64).optional()
      })
      .parse(request.body);
    // Spelled out rather than using `requireTextRoom`, and the order is the
    // answer rather than an accident. Posting into a voice room is a request
    // that names a real room and is refused for what it asks, so it is a 400
    // and it comes last: a caller with no business in the server learns the
    // room exists and nothing more. The four routes that only ever read or
    // amend an existing message have no such distinction to draw, so a wrong
    // room kind is indistinguishable from a missing room to them. The body is
    // parsed first here for the same reason it is in the two edits — a
    // malformed request is answered before anything is looked up.
    const room = roomById(database.sqlite, roomId);
    if (!room) {
      return reply.code(404).send({ error: "room_not_found" });
    }
    if (!requireRoomAccess(database, room, user.id, "enter", reply)) return;
    if (room.kind !== "text") {
      return reply.code(400).send({ error: "messages_require_text_room" });
    }

    // Scoped to this room, so a reply can never quote a message the author
    // could not otherwise read.
    const replyTarget = body.replyToMessageId ? messageById(database.sqlite, roomId, body.replyToMessageId) : null;
    if (body.replyToMessageId && !replyTarget) {
      return reply.code(404).send({ error: "reply_target_not_found" });
    }

    const sender = serverPresenceUser(database.sqlite, room.serverId, user.id);
    if (!sender) return reply.code(403).send({ error: "server_forbidden" });
    const mentions = prepareMentions(database.sqlite, io, room, user.id, body.body, body.mentions);
    if (!mentions) return reply.code(400).send({ error: "invalid_mentions" });
    const message: ChatMessage = {
      kind: "message",
      ...rewriteMentionLabels(body.body, mentions),
      reactionState: { version: 0, reactions: [] },
      pinnedAt: null,
      id: crypto.randomUUID(),
      serverId: room.serverId,
      sequence: 0,
      roomId,
      userId: user.id,
      nickname: sender.nickname,
      authorDeleted: false,
      createdAt: new Date().toISOString(),
      editedAt: null,
      suppressedEmbedKeys: [],
      replyToMessageId: replyTarget?.id ?? null,
      replyTo: replyTarget
        ? {
            kind: replyTarget.kind,
            messageId: replyTarget.id,
            userId: replyTarget.userId,
            nickname: replyTarget.nickname,
            authorDeleted: replyTarget.authorDeleted,
            ...quotedContent(replyTarget.body, replyTarget.mentions)
          }
        : null
    };

    database.sqlite.exec("BEGIN IMMEDIATE");
    try {
      writeMessageRow(database.sqlite, message, mentions);
      database.sqlite.exec("COMMIT");
    } catch (error) {
      database.sqlite.exec("ROLLBACK");
      throw error;
    }
    database.save();
    // Every active server member needs the lightweight notification so clients
    // can maintain unread counts for text rooms they have not opened yet.
    emitNewMessage(io, database.sqlite, room, message);

    return reply.code(201).send({ message });
  });

  // Waving posts the shared wave as a reply to a Welcome notice. It is its own
  // route rather than a body the client sends to the ordinary post, so the
  // once-per-member rule is checked in the same transaction that writes it.
  fastify.post("/api/rooms/:roomId/messages/:messageId/wave", { config: messageLimit }, async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) {
      return;
    }
    const { roomId, messageId } = messageParamsSchema.parse(request.params);
    // The same order as posting, for the same reason: membership first, then a
    // real room refused for its kind.
    const room = roomById(database.sqlite, roomId);
    if (!room) {
      return reply.code(404).send({ error: "room_not_found" });
    }
    if (!requireRoomAccess(database, room, user.id, "enter", reply)) return;
    if (room.kind !== "text") {
      return reply.code(400).send({ error: "messages_require_text_room" });
    }
    const notice = messageById(database.sqlite, roomId, messageId);
    if (!notice) {
      return reply.code(404).send({ error: "message_not_found" });
    }
    if (notice.kind !== "memberJoined") {
      return reply.code(400).send({ error: "not_a_welcome_notice" });
    }
    if (notice.userId === user.id) {
      return reply.code(400).send({ error: "cannot_wave_at_self" });
    }
    const sender = serverPresenceUser(database.sqlite, room.serverId, user.id);
    if (!sender) return reply.code(403).send({ error: "server_forbidden" });
    const message: ChatMessage = {
      kind: "message",
      body: welcomeWaveBody,
      mentions: [],
      reactionState: { version: 0, reactions: [] },
      pinnedAt: null,
      id: crypto.randomUUID(),
      serverId: room.serverId,
      sequence: 0,
      roomId,
      userId: user.id,
      nickname: sender.nickname,
      authorDeleted: false,
      createdAt: new Date().toISOString(),
      editedAt: null,
      suppressedEmbedKeys: [],
      replyToMessageId: notice.id,
      replyTo: {
        kind: notice.kind,
        messageId: notice.id,
        userId: notice.userId,
        nickname: notice.nickname,
        authorDeleted: notice.authorDeleted,
        ...quotedContent(notice.body, notice.mentions)
      }
    };
    database.sqlite.exec("BEGIN IMMEDIATE");
    try {
      const waved = one<{ id: string }>(
        database.sqlite,
        `select id from messages
         where reply_to_message_id = ? and user_id = ? and body = ? and deleted_at is null
         limit 1`,
        [notice.id, user.id, welcomeWaveBody]
      );
      if (waved) {
        database.sqlite.exec("ROLLBACK");
        return reply.code(409).send({ error: "already_waved" });
      }
      writeMessageRow(database.sqlite, message, []);
      database.sqlite.exec("COMMIT");
    } catch (error) {
      database.sqlite.exec("ROLLBACK");
      throw error;
    }
    database.save();
    emitNewMessage(io, database.sqlite, room, message);
    return reply.code(201).send({ message });
  });

  fastify.patch("/api/rooms/:roomId/messages/:messageId", { config: messageLimit }, async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) {
      return;
    }
    const { roomId, messageId } = messageParamsSchema.parse(request.params);
    const body = z
      .object({ body: messageBodySchema, mentions: z.array(mentionSchema).max(maxMentionsPerMessage).default([]) })
      .parse(request.body);
    if (!requireTextRoom(database, roomId, user.id, "enter", reply)) return;
    const current = messageById(database.sqlite, roomId, messageId);
    if (!current) {
      return reply.code(404).send({ error: "message_not_found" });
    }
    // Editing is authorship, not moderation: Manage messages may delete someone
    // else's message but never rewrite it.
    if (current.userId !== user.id) {
      return reply.code(403).send({ error: "forbidden" });
    }
    // A notice has no body of its author's to rewrite.
    if (current.kind !== "message") {
      return reply.code(400).send({ error: "message_not_editable" });
    }

    const room = roomById(database.sqlite, roomId)!;
    const mentions = prepareMentions(database.sqlite, io, room, user.id, body.body, body.mentions, current);
    if (!mentions) return reply.code(400).send({ error: "invalid_mentions" });
    const editedAt = new Date().toISOString();
    run(database.sqlite, "update messages set body = ?, edited_at = ?, mentions = ? where id = ?", [
      body.body,
      editedAt,
      JSON.stringify(mentions),
      messageId
    ]);
    database.save();
    const message = messageById(database.sqlite, roomId, messageId);
    if (!message) {
      return reply.code(404).send({ error: "message_not_found" });
    }
    io.to(`room:${roomId}`).emit("message:updated", message);
    return { message };
  });

  fastify.patch("/api/rooms/:roomId/messages/:messageId/embeds", { config: messageLimit }, async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) return;
    const { roomId, messageId } = messageParamsSchema.parse(request.params);
    const { embedKey } = z
      .object({
        embedKey: z
          .string()
          .min(3)
          .max(160)
          .regex(/^(youtube|x|vimeo|spotify):[A-Za-z0-9:_-]+$/u)
      })
      .parse(request.body);
    const room = requireTextRoom(database, roomId, user.id, "enter", reply);
    if (!room) return;
    const current = messageById(database.sqlite, roomId, messageId);
    if (!current) return reply.code(404).send({ error: "message_not_found" });
    if (current.userId !== user.id && !hasPermission(database.sqlite, room.serverId, user.id, "manageMessages")) {
      return reply.code(403).send({ error: "forbidden" });
    }

    if (!current.suppressedEmbedKeys.includes(embedKey)) {
      if (current.suppressedEmbedKeys.length >= maxSuppressedEmbedKeys) {
        return reply.code(409).send({ error: "embed_suppression_limit" });
      }
      run(database.sqlite, "update messages set suppressed_embed_keys = ? where id = ?", [
        JSON.stringify([...current.suppressedEmbedKeys, embedKey]),
        messageId
      ]);
      database.save();
    }
    const message = messageById(database.sqlite, roomId, messageId);
    if (!message) return reply.code(404).send({ error: "message_not_found" });
    io.to(`room:${roomId}`).emit("message:updated", message);
    return { message };
  });

  fastify.delete("/api/rooms/:roomId/messages/:messageId", { config: messageLimit }, async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) {
      return;
    }
    const { roomId, messageId } = messageParamsSchema.parse(request.params);
    const room = requireTextRoom(database, roomId, user.id, "enter", reply);
    if (!room) return;
    const current = messageById(database.sqlite, roomId, messageId);
    if (!current) {
      return reply.code(404).send({ error: "message_not_found" });
    }
    if (current.userId !== user.id && !hasPermission(database.sqlite, room.serverId, user.id, "manageMessages")) {
      return reply.code(403).send({ error: "forbidden" });
    }

    database.sqlite.exec("BEGIN IMMEDIATE");
    try {
      run(database.sqlite, "delete from message_reactions where message_id = ?", [messageId]);
      run(
        database.sqlite,
        "update messages set deleted_at = ?, deleted_by_user_id = ?, pinned_at = null where id = ?",
        [new Date().toISOString(), user.id, messageId]
      );
      // Deleting one's own message is not moderation; deleting someone
      // else's is, and that is the line Discord's log keeps too. What the
      // message said is never written down.
      if (current.userId !== user.id)
        audit(database, user.id, "message.deleted", current.userId, room.serverId, null, auditRoom(room));
      database.sqlite.exec("COMMIT");
    } catch (cause) {
      database.sqlite.exec("ROLLBACK");
      throw cause;
    }
    database.save();
    io.to(`room:${roomId}`).emit("message:deleted", { roomId, messageId });
    io.to(`room:${roomId}`).emit("message:pinsChanged", { serverId: room.serverId, roomId });
    io.to(`server:${room.serverId}`).emit("notifications:changed", { serverId: room.serverId });
    return reply.code(204).send();
  });
}

/**
 * The text room a message route addresses, or `null` when the caller has
 * already been answered — 404 for a room that is missing or is not a text
 * room, 403 for a caller with no active membership of its server.
 *
 * `http.ts`'s `requireJoinedServer` does not fit: these routes are room-scoped
 * and take the server from the room row rather than from a `:serverId` path
 * parameter, so the room lookup has to happen before the membership check
 * rather than after it.
 *
 * A missing room and a voice room answer alike here on purpose. Reading,
 * editing, suppressing a preview on and deleting a message are all operations
 * on a message that a voice room can never hold, so "no such message here" is
 * the whole truth; only `POST` has a request worth refusing on its own terms,
 * and it says so where it spells its own steps out.
 */
function requireTextRoom(
  database: VoxlyDatabase,
  roomId: string,
  userId: string,
  need: "read" | "enter",
  reply: FastifyReply
) {
  const room = roomById(database.sqlite, roomId);
  if (!room || room.kind !== "text") {
    reply.code(404).send({ error: "room_not_found" });
    return null;
  }
  // Reading needs `canRead`; writing, reacting and editing need `canEnter`
  // (ADR-0037). A Hidden channel answers like a missing one.
  if (!requireRoomAccess(database, room, userId, need, reply)) return null;
  return room;
}

/**
 * The insert every message takes, inside its caller's transaction: posting
 * opens its own, while a Welcome notice joins the invite acceptance that
 * activated the Membership. Assigns the room's next sequence.
 */
function writeMessageRow(sqlite: DatabaseSync, message: ChatMessage, mentions: MessageMention[]) {
  message.sequence = insertMessageRow(sqlite, message, mentions);
}

function insertMessageRow(
  sqlite: DatabaseSync,
  message: Pick<ChatMessage, "id" | "roomId" | "userId" | "body" | "createdAt" | "replyToMessageId" | "kind">,
  mentions: MessageMention[]
) {
  run(sqlite, "update rooms set message_sequence = message_sequence + 1 where id = ?", [message.roomId]);
  const sequence = one<{ sequence: number }>(sqlite, "select message_sequence as sequence from rooms where id = ?", [
    message.roomId
  ])!.sequence;
  run(
    sqlite,
    "insert into messages (id, room_id, user_id, body, created_at, reply_to_message_id, sequence, mentions, kind) values (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    [
      message.id,
      message.roomId,
      message.userId,
      message.body,
      message.createdAt,
      message.replyToMessageId,
      sequence,
      JSON.stringify(mentions),
      storedMessageKinds[message.kind]
    ]
  );
  return sequence;
}

/**
 * Where a Welcome notice goes: the owner's chosen text channel while it is one
 * of this server's, otherwise the top text channel in sidebar order. Null when
 * the server has no text channel at all.
 */
export function welcomeRoomId(sqlite: DatabaseSync, serverId: string, chosen: string | null) {
  const room = chosen ? roomById(sqlite, chosen) : null;
  if (room && room.serverId === serverId && room.kind === "text" && !room.isPrivate) return room.id;
  // Mirrors the client's channel groups: the uncategorized group sits at
  // `servers.uncategorized_position` and wins a tie with a category.
  return (
    one<{ id: string }>(
      sqlite,
      `select rooms.id
       from rooms
       join servers on servers.id = rooms.server_id
       left join categories on categories.id = rooms.category_id
       where rooms.server_id = ? and rooms.kind = 'text' and coalesce(rooms.is_private, 0) = 0
       order by coalesce(categories.position, servers.uncategorized_position) asc,
         rooms.category_id is not null asc, rooms.position asc, rooms.id asc
       limit 1`,
      [serverId]
    )?.id ?? null
  );
}

/**
 * Writes the Welcome notice for a member who has just joined, inside the invite
 * acceptance transaction and after their Membership is active, so the notice
 * lands past their read baseline and is unread only for everyone else. Returns
 * the notice to publish once that transaction commits, or null when the server
 * has notices switched off or no text channel.
 */
export function writeWelcomeNotice(sqlite: DatabaseSync, serverId: string, userId: string, createdAt: string) {
  const settings = one<{ welcomeNotices: number; welcomeRoomId: string | null }>(
    sqlite,
    "select welcome_notices as welcomeNotices, welcome_room_id as welcomeRoomId from servers where id = ?",
    [serverId]
  );
  if (!settings?.welcomeNotices) return null;
  const roomId = welcomeRoomId(sqlite, serverId, settings.welcomeRoomId);
  const member = serverPresenceUser(sqlite, serverId, userId);
  if (!roomId || !member) return null;
  const notice: ChatMessage = {
    kind: "memberJoined",
    body: "",
    mentions: [],
    reactionState: { version: 0, reactions: [] },
    pinnedAt: null,
    id: crypto.randomUUID(),
    serverId,
    sequence: 0,
    roomId,
    userId,
    nickname: member.nickname,
    authorDeleted: false,
    createdAt,
    editedAt: null,
    suppressedEmbedKeys: [],
    replyToMessageId: null,
    replyTo: null
  };
  writeMessageRow(sqlite, notice, []);
  return notice;
}

/**
 * Writes the Pin notice, inside the pin's own transaction: whoever pinned is its
 * author, so the ordinary delete rule lets them and any Manage messages holder
 * remove it. It answers the pinned message, which is how a reader finds it, and
 * says so when that message is later deleted. Deleting the notice unpins
 * nothing, and unpinning leaves it as the record of what happened.
 */
function writePinNotice(
  sqlite: DatabaseSync,
  room: RoomSummary,
  userId: string,
  pinnedMessageId: string,
  createdAt: string
) {
  const id = crypto.randomUUID();
  const notice = {
    kind: "messagePinned",
    body: "",
    id,
    roomId: room.id,
    userId,
    createdAt,
    replyToMessageId: pinnedMessageId
  } as const;
  insertMessageRow(sqlite, notice, []);
  // Read back rather than assembled: the quoted message is resolved by the join.
  return messageById(sqlite, room.id, id);
}

/**
 * `message:new` carries the whole message to every socket in the Server, so
 * unread counts work without joining each text channel. A Hidden channel's
 * message must reach only those who may read it (ADR-0037); a Listed one is
 * readable by every member, so it goes to all of them as a public one does.
 */
export function emitNewMessage(io: RouteContext["io"], sqlite: DatabaseSync, room: RoomSummary, message: ChatMessage) {
  if (!room.isPrivate || room.listed) {
    io.to(`server:${room.serverId}`).emit("message:new", message);
    return;
  }
  const readers = roomReaderIds(sqlite, room);
  for (const socket of io.sockets.sockets.values()) {
    const socketUser = socket.data.user as { userId?: string } | undefined;
    if (socketUser?.userId && readers.has(socketUser.userId) && socket.rooms.has(`server:${room.serverId}`)) {
      socket.emit("message:new", message);
    }
  }
}

/** Announced like any new message, so unread counts include it. */
export function publishWelcomeNotice(io: RouteContext["io"], notice: ChatMessage) {
  io.to(`server:${notice.serverId}`).emit("message:new", notice);
}

export function messageById(sqlite: DatabaseSync, roomId: string, messageId: string) {
  const row = one<MessageRow>(
    sqlite,
    `select ${messageColumns}
     ${messageSources}
     where messages.room_id = ?
      and messages.id = ?
      and messages.deleted_at is null`,
    [roomId, messageId]
  );
  return row ? publicMessages(sqlite, [row])[0] : null;
}

/**
 * Everything a caller may learn about a message, and deliberately nothing else.
 *
 * Without a database the stored Mentions and the row's reaction version are
 * returned as they are, unresolved; every route passes one, through
 * `publicMessages`.
 */
export function publicMessage(row: MessageRow, sqlite?: DatabaseSync): ChatMessage {
  return sqlite ? publicMessages(sqlite, [row])[0] : messageFromRow(row, null);
}

/**
 * A page of rows as messages, with every lookup made once for the whole page:
 * one read of the page's reactions and one of the people its Mentions and
 * quoted Mentions name. A history of a hundred messages is two statements
 * rather than a few per message, and a single message is the same code with a
 * page of one, so the two can never answer differently.
 */
export function publicMessages(sqlite: DatabaseSync, rows: MessageRow[]): ChatMessage[] {
  if (!rows.length) return [];
  const reactions = reactionGroups(
    sqlite,
    rows.map((row) => row.id)
  );
  const parsed = rows.map((row) => ({
    mentions: storedMentions(row.mentionsJson),
    replyToMentions: storedMentions(row.replyToMentionsJson)
  }));
  const people = new Map<string, Set<string>>();
  rows.forEach((row, index) => {
    for (const mention of [...parsed[index].mentions, ...parsed[index].replyToMentions]) {
      if (mention.kind !== "person") continue;
      const named = people.get(row.serverId) ?? new Set<string>();
      named.add(mention.userId);
      people.set(row.serverId, named);
    }
  });
  const targets = new Map(
    [...people].map(([serverId, userIds]) => [serverId, mentionTargets(sqlite, serverId, [...userIds])])
  );
  // A Server's Roles are read once per page, and only when a Role is mentioned.
  const roleTargets = new Map<string, Map<string, RoleSummary>>();
  rows.forEach((row, index) => {
    if (roleTargets.has(row.serverId)) return;
    if (![...parsed[index].mentions, ...parsed[index].replyToMentions].some((mention) => mention.kind === "role"))
      return;
    roleTargets.set(row.serverId, new Map(serverRoles(sqlite, row.serverId).map((role) => [role.id, role])));
  });
  return rows.map((row, index) => {
    const serverTargets = targets.get(row.serverId) ?? new Map<string, MentionTarget>();
    const serverRoleTargets = roleTargets.get(row.serverId) ?? new Map<string, RoleSummary>();
    return messageFromRow(row, {
      mentions: resolveMentions(parsed[index].mentions, serverTargets, serverRoleTargets),
      replyToMentions: resolveMentions(parsed[index].replyToMentions, serverTargets, serverRoleTargets),
      reactions: reactions.get(row.id) ?? []
    });
  });
}

type ResolvedParts = {
  mentions: MessageMention[];
  replyToMentions: MessageMention[];
  reactions: MessageReactionState["reactions"];
};

/**
 * The stored suppression list is whatever JSON is on the row, so it is parsed
 * defensively: a value that is not an array, or not JSON at all, reads back as
 * an empty list rather than turning every read of that room's history into a
 * 500.
 */
function messageFromRow(row: MessageRow, resolved: ResolvedParts | null): ChatMessage {
  let suppressedEmbedKeys: string[] = [];
  try {
    const parsed = JSON.parse(row.suppressedEmbedKeysJson ?? "[]") as unknown;
    if (Array.isArray(parsed)) {
      suppressedEmbedKeys = parsed
        .filter((key): key is string => typeof key === "string")
        .slice(0, maxSuppressedEmbedKeys);
    }
  } catch {
    suppressedEmbedKeys = [];
  }
  return {
    kind: messageKind(row.kind),
    ...rewriteMentionLabels(row.body, resolved?.mentions ?? storedMentions(row.mentionsJson)),
    // The row's own `reaction_version`, read in the same statement as the row.
    reactionState: { version: row.reactionVersion ?? 0, reactions: resolved?.reactions ?? [] },
    pinnedAt: row.pinnedAt ?? null,
    id: row.id,
    roomId: row.roomId,
    serverId: row.serverId,
    sequence: row.sequence,
    userId: row.userId,
    nickname: row.nickname,
    authorDeleted: Boolean(row.authorDeleted),
    createdAt: row.createdAt,
    editedAt: row.editedAt,
    suppressedEmbedKeys,
    replyToMessageId: row.replyToMessageId,
    // Null while `replyToMessageId` is set means the quoted message has since
    // been deleted. The reply itself stays; only the excerpt goes.
    replyTo:
      row.replyToMessageId !== null && row.replyToUserId !== null
        ? {
            kind: messageKind(row.replyToKind),
            messageId: row.replyToMessageId,
            userId: row.replyToUserId,
            nickname: row.replyToNickname ?? "",
            authorDeleted: Boolean(row.replyToAuthorDeleted),
            ...quotedContent(
              row.replyToBody ?? "",
              resolved?.replyToMentions ?? storedMentions(row.replyToMentionsJson)
            )
          }
        : null
  };
}

/**
 * The quote strip is one line. Trimming server-side keeps a 2,000-character
 * message from being sent in full behind every reply to it.
 *
 * `replyExcerptMaxLength` comes from `@voxly/shared` because the web client
 * lays the same strip out and has to agree on where it ends.
 */
/** Anything unrecognised reads as an ordinary message rather than failing history. */
function messageKind(stored: string | null | undefined): ChatMessageKind {
  if (stored === storedMessageKinds.memberJoined) return "memberJoined";
  return stored === storedMessageKinds.messagePinned ? "messagePinned" : "message";
}

export function replyExcerpt(body: string) {
  const collapsed = body.replace(/\s+/g, " ").trim();
  return collapsed.length > replyExcerptMaxLength ? `${collapsed.slice(0, replyExcerptMaxLength)}…` : collapsed;
}

/**
 * A reply may only quote a live message in the same room, so the join is scoped
 * to the room rather than trusting the stored id. A quote that escaped its room
 * would disclose another room's content to someone who cannot read it.
 */
const replyJoinColumns = `quoted.user_id as replyToUserId, quoted.kind as replyToKind,
      case when quoted_users.deleted_at is null then coalesce(quoted_members.nickname, quoted_users.nickname) else '' end as replyToNickname,
      quoted_users.deleted_at is not null as replyToAuthorDeleted,
      quoted.body as replyToBody, quoted.mentions as replyToMentionsJson`;

const replyJoinClause = `left join messages quoted
       on quoted.id = messages.reply_to_message_id
      and quoted.room_id = messages.room_id
      and quoted.deleted_at is null
     left join users quoted_users on quoted_users.id = quoted.user_id
     left join server_members quoted_members
       on quoted_members.server_id = rooms.server_id
      and quoted_members.user_id = quoted.user_id`;

/**
 * The columns and the joins behind them, written once so the history query and
 * the single-row lookup cannot come to disagree about what a message is. Only
 * the where clause and the ordering differ between the two.
 */
const messageColumns = `rooms.server_id as serverId, messages.sequence, messages.id, messages.kind, messages.room_id as roomId, messages.user_id as userId,
      case when users.deleted_at is null then coalesce(server_members.nickname, users.nickname) else '' end as nickname,
      users.deleted_at is not null as authorDeleted,
      messages.mentions as mentionsJson, messages.reaction_version as reactionVersion, messages.pinned_at as pinnedAt,
      messages.body, messages.created_at as createdAt,
      messages.edited_at as editedAt,
      messages.suppressed_embed_keys as suppressedEmbedKeysJson,
      messages.reply_to_message_id as replyToMessageId,
      ${replyJoinColumns}`;

/**
 * The inner join to `server_members` is load-bearing, not incidental: it is
 * what lets a message carry the author's per-server nickname rather than their
 * account name. Kicking sets `removed_at` and leaves the row, so every author
 * of a live message still has one and the join is total. Loosening it to a left
 * join would silently change the fallback for every message in every room.
 */
const messageSources = `from messages
     join rooms on rooms.id = messages.room_id
     join server_members
       on server_members.server_id = rooms.server_id
      and server_members.user_id = messages.user_id
     join users on users.id = messages.user_id
     ${replyJoinClause}`;

const storedMentionsSchema = z
  .array(
    z.intersection(
      mentionSchema,
      z.object({
        id: z.string().uuid(),
        nickname: z.string(),
        mentionCode: z.string(),
        authorDeleted: z.boolean(),
        recipientIds: z.array(z.string())
      })
    )
  )
  .max(1000);

function storedMentions(json = "[]"): MessageMention[] {
  try {
    const parsed: unknown = JSON.parse(json);
    const result = storedMentionsSchema.safeParse(parsed);
    return result.success ? result.data : [];
  } catch {
    return [];
  }
}

type MentionTarget = { userId: string; nickname: string; mentionCode: string; authorDeleted: number };

/**
 * The people a page's Mentions name, in one lookup per Server rather than one
 * per message or per label: history reads every message's Mentions, and a
 * label repeated many times would otherwise be a query each.
 */
function mentionTargets(sqlite: DatabaseSync, serverId: string, userIds: string[]) {
  return new Map(
    userIds.length
      ? all<MentionTarget>(
          sqlite,
          `select users.id as userId,
            case when users.deleted_at is null then coalesce(server_members.nickname, users.nickname) else '' end as nickname,
            server_members.mention_code as mentionCode, users.deleted_at is not null as authorDeleted
           from server_members join users on users.id = server_members.user_id
           where server_members.server_id = ? and users.id in (${userIds.map(() => "?").join(", ")})`,
          [serverId, ...userIds]
        ).map((target) => [target.userId, target])
      : []
  );
}

/** Names resolve on read, so a rename or a Deleted account is reflected without rewriting the message. */
function resolveMentions(
  mentions: MessageMention[],
  targets: Map<string, MentionTarget>,
  roles: Map<string, RoleSummary>
): MessageMention[] {
  return mentions.map((mention) => {
    if (mention.kind === "role") {
      const role = roles.get(mention.roleId);
      return {
        ...mention,
        roleName: role?.name ?? null,
        roleColor: role?.color ?? null,
        roleKind: role?.kind ?? null,
        roleDeleted: !role
      };
    }
    if (mention.kind !== "person") return mention;
    const target = targets.get(mention.userId);
    return {
      ...mention,
      nickname: target?.nickname ?? "",
      mentionCode: target?.mentionCode ?? "",
      authorDeleted: !target || Boolean(target.authorDeleted)
    };
  });
}

/**
 * Every label a Role Mention may carry: `@` and the Role's name. A Role still
 * unnamed is worded by each client in its own language, as `roleDisplayName`
 * does on the web, so any of those wordings is its name.
 */
function roleMentionLabels(role: RoleSummary): string[] {
  if (role.name !== null) return [`@${role.name}`];
  const names: readonly string[] = role.kind === "admin" ? seededRoleNames.admin : seededRoleNames.recruiter;
  return names.map((name) => `@${name}`);
}

function prepareMentions(
  sqlite: DatabaseSync,
  io: RouteContext["io"],
  room: RoomSummary,
  authorId: string,
  body: string,
  inputs: MessageMentionInput[],
  previous?: ChatMessage
): MessageMention[] | null {
  if (!validMentionRanges(body, inputs)) return null;
  if (
    inputs.filter((input) => input.kind === "everyone" || input.kind === "here").length >
    maxCollectiveMentionsPerMessage
  )
    return null;
  if (inputs.filter((input) => input.kind === "role").length > maxRoleMentionsPerMessage) return null;
  const occurrenceIds = inputs.flatMap((input) => (input.id ? [input.id] : []));
  if (new Set(occurrenceIds).size !== occurrenceIds.length) return null;
  // An invisible member is reported to everyone else as offline, so @here
  // passes them by exactly as it passes by someone who is.
  const onlineIds = visiblyOnlineUserIds(sqlite, io.sockets.sockets.values());
  const members = all<{ userId: string; nickname: string; mentionCode: string }>(
    sqlite,
    `select users.id as userId, coalesce(server_members.nickname, users.nickname) as nickname, server_members.mention_code as mentionCode
     from server_members join users on users.id = server_members.user_id where server_members.server_id = ?
       and server_members.banned_at is null and server_members.removed_at is null
       and users.banned_at is null and users.deleted_at is null and users.is_bot = 0`,
    [room.serverId]
  );
  // In a Private channel a Mention reaches only those who may read it — its
  // entrants, and in a Listed one every member, who reads it view-only — so
  // nobody is told about a conversation they cannot read (ADR-0037).
  const readers = room.isPrivate ? roomReaderIds(sqlite, room) : null;
  const people = readers ? members.filter((person) => readers.has(person.userId)) : members;
  const result: MessageMention[] = [];
  let roles: RoleSummary[] | undefined;
  let mayMentionAll: boolean | undefined;
  for (const input of inputs) {
    const retained = input.id
      ? previous?.mentions.find(
          (mention) =>
            mention.id === input.id &&
            mention.kind === input.kind &&
            (mention.kind !== "person" || (input.kind === "person" && mention.userId === input.userId)) &&
            (mention.kind !== "role" || (input.kind === "role" && mention.roleId === input.roleId))
        )
      : undefined;
    if (retained) {
      // What a read resolved about a Role is not stored: it is resolved again on every read.
      const { roleName: _name, roleColor: _color, roleKind: _kind, roleDeleted: _deleted, ...stored } = retained;
      result.push({ ...stored, start: input.start, end: input.end });
      continue;
    }
    if (input.kind === "role") {
      const role = (roles ??= serverRoles(sqlite, room.serverId)).find((candidate) => candidate.id === input.roleId);
      // `@everyone` has its own label; any other Role needs its switch on, or
      // Manage roles, which may Mention every Role.
      if (!role || role.kind === "everyone") return null;
      if (
        !role.mentionable &&
        !(mayMentionAll ??= permissionsFor(sqlite, room.serverId, authorId).includes("manageRoles"))
      )
        return null;
      // The label is the Role's name, or a seeded Role's name in any language.
      if (!roleMentionLabels(role).includes(body.slice(input.start, input.end))) return null;
      const holders = new Set(
        all<{ userId: string }>(sqlite, "select user_id as userId from member_roles where role_id = ?", [role.id]).map(
          (row) => row.userId
        )
      );
      result.push({
        ...input,
        id: input.id ?? crypto.randomUUID(),
        nickname: "",
        mentionCode: "",
        authorDeleted: false,
        recipientIds: people.filter((person) => holders.has(person.userId)).map((person) => person.userId)
      });
      continue;
    }
    if (input.kind === "person") {
      const target = people.find((person) => person.userId === input.userId);
      // A nickname can change while a draft waits in the outbox. The stable
      // Membership identity must remain active; readback canonicalizes the label.
      // Accept legacy code-bearing drafts as well as nickname-only labels.
      const label = body.slice(input.start, input.end);
      if (!target || !label.startsWith("@") || label.length < 2) return null;
      if (label.includes(" · #") && !label.endsWith(` · #${target.mentionCode}`)) return null;
      result.push({
        ...input,
        id: input.id ?? crypto.randomUUID(),
        nickname: target.nickname,
        mentionCode: target.mentionCode,
        authorDeleted: false,
        recipientIds: [target.userId]
      });
    } else {
      result.push({
        ...input,
        id: input.id ?? crypto.randomUUID(),
        nickname: "",
        mentionCode: "",
        authorDeleted: false,
        recipientIds: people
          .filter((person) => input.kind === "everyone" || onlineIds.has(person.userId))
          .map((person) => person.userId)
      });
    }
  }
  return result;
}

function reactionState(sqlite: DatabaseSync, messageId: string): MessageReactionState {
  return {
    version:
      one<{ version: number }>(sqlite, "select reaction_version as version from messages where id = ?", [messageId])
        ?.version ?? 0,
    reactions: reactionGroups(sqlite, [messageId]).get(messageId) ?? []
  };
}

/** Each message's reactions grouped by emoji, for a whole page in one read. */
function reactionGroups(sqlite: DatabaseSync, messageIds: string[]) {
  const grouped = new Map<string, Map<string, string[]>>();
  for (const row of all<{ messageId: string; emoji: string; userId: string }>(
    sqlite,
    `select message_id as messageId, emoji, user_id as userId from message_reactions
     where message_id in (${messageIds.map(() => "?").join(", ")})
     order by message_id, emoji, user_id`,
    messageIds
  )) {
    const emojis = grouped.get(row.messageId) ?? new Map<string, string[]>();
    emojis.set(row.emoji, [...(emojis.get(row.emoji) ?? []), row.userId]);
    grouped.set(row.messageId, emojis);
  }
  return new Map(
    [...grouped].map(([messageId, emojis]) => [messageId, [...emojis].map(([emoji, userIds]) => ({ emoji, userIds }))])
  );
}

/** Rebase ranges through whitespace collapse so reply excerpts keep their identity. */
function quotedContent(body: string, mentions: MessageMention[]) {
  const normalized = rewriteMentionLabels(body, mentions);
  body = normalized.body;
  mentions = normalized.mentions;
  const excerpt = replyExcerpt(body);
  const prefixLength = (end: number) => body.slice(0, end).replace(/\s+/g, " ").trimStart().length;
  return {
    body: excerpt,
    mentions: mentions
      .map((mention) => ({ ...mention, start: prefixLength(mention.start), end: prefixLength(mention.end) }))
      .filter((mention) => mention.end <= replyExcerptMaxLength && mention.end > mention.start)
  };
}
