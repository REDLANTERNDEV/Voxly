import type {
  AuditLogAction,
  AuditLogPage,
  MessageMentionInput,
  MessageReactionsEvent,
  RoleChange,
  RoleSummary,
  RoomAccessUpdate,
  RoomCreateRequest,
  ServerRolesResponse
} from "@voxly/shared";
import type {
  AppConfigResponse,
  CategorySummary,
  CurrentUserResponse,
  InviteResponse,
  InviteExpiryMinutes,
  InviteMaxUses,
  MessageResponse,
  MessagesResponse,
  OwnerInvite,
  PresenceUser,
  PublicUser,
  RoomSummary,
  RoomsResponse,
  RtcConfigResponse,
  ServerMember,
  ServerSummary,
  ServersResponse,
  AccountDeletionRequest,
  OwnerAccount,
  OwnerAccountMembership,
  OwnerInvitedGroup,
  OwnerDeletionRequest
} from "./types.js";
import type {
  DeviceSummary,
  InvitePreview,
  ServerRoomLayout,
  ServerWelcomeSettings,
  VoiceModerationState
} from "@voxly/shared";

type JsonBody = Record<string, unknown>;
type AccessClaimResponse = CurrentUserResponse & { serverId: string };
type InviteAcceptResponse = CurrentUserResponse & { serverId: string };

export class ApiError extends Error {
  constructor(
    message: string,
    public readonly status: number,
    public readonly code?: string,
    public readonly data?: Record<string, unknown>
  ) {
    super(message);
  }
}

const ownerClaimRequests = new Map<string, Promise<CurrentUserResponse>>();
const accessClaimRequests = new Map<string, Promise<AccessClaimResponse>>();
const inviteAcceptRequests = new Map<string, Promise<InviteAcceptResponse>>();
const sessionRotatedHeaderName = "X-Voxly-Session-Rotated";
/** Just past the server's persistence window (ADR-0033); a sooner echo confirms nothing. */
const sessionConfirmationDelayMs = 5 * 60 * 1000 + 10_000;
let sessionConfirmation: ReturnType<typeof setTimeout> | null = null;

export async function apiGet<T>(path: string): Promise<T> {
  return request<T>(path);
}

export async function apiPost<T>(path: string, body?: JsonBody): Promise<T> {
  return request<T>(path, {
    method: "POST",
    body: body ? JSON.stringify(body) : undefined
  });
}

export async function apiDelete<T>(path: string, body?: JsonBody): Promise<T> {
  return request<T>(path, {
    method: "DELETE",
    body: body ? JSON.stringify(body) : undefined
  });
}

export async function fetchAccountDeletionRequest() {
  return apiGet<{ request: AccountDeletionRequest | null }>("/api/account/deletion-request");
}

export async function requestAccountDeletion(nickname: string) {
  return apiPost<{ request: AccountDeletionRequest }>("/api/account/deletion-request", { nickname });
}

export async function cancelAccountDeletionRequest() {
  await apiDelete<void>("/api/account/deletion-request");
}

export async function fetchOwnerDeletionRequests() {
  return apiGet<{ requests: OwnerDeletionRequest[] }>("/api/owner/deletion-requests");
}

export async function decideAccountDeletionRequest(requestId: string, decision: "approve" | "reject") {
  await apiPost<void>(`/api/owner/deletion-requests/${encodeURIComponent(requestId)}/${decision}`);
}

export async function fetchOwnerAccounts(query = "") {
  return apiGet<{ accounts: OwnerAccount[] }>(`/api/owner/accounts?query=${encodeURIComponent(query)}`);
}

export async function fetchOwnerAccount(userId: string) {
  return apiGet<{
    account: OwnerAccount & { memberships: OwnerAccountMembership[]; invited: OwnerInvitedGroup[] };
  }>(`/api/owner/accounts/${encodeURIComponent(userId)}`);
}

export async function deleteOwnerAccount(userId: string, nickname: string) {
  await apiDelete<void>(`/api/owner/accounts/${encodeURIComponent(userId)}`, { nickname, permanent: true });
}

/**
 * The member's own Devices. Deliberately not the owner's session console, which
 * answers an operator's question about everybody; this one answers "what is
 * signed in as me, and how do I get rid of it?" (`devices.ts`).
 */
export async function fetchDevices() {
  return apiGet<{ devices: DeviceSummary[] }>("/api/devices");
}

export async function signOutDevice(deviceId: string) {
  await request<void>(`/api/devices/${encodeURIComponent(deviceId)}`, { method: "DELETE" });
}

/**
 * Linking a second Device. Four calls because there are four moments, and the
 * middle one is the point: claiming asks, and only approval on the Device that
 * minted the code turns that into a session (ADR-0014).
 */
export async function createDeviceLink() {
  return apiPost<{ code: string; expiresAt: string; expiresInSeconds: number; linkId: string }>("/api/devices/links");
}

/**
 * Retires one code by id, never "whatever is outstanding". A client that mints
 * twice in quick succession would otherwise have its live code killed by the
 * previous one's cleanup.
 */
export async function cancelDeviceLink(linkId: string) {
  await request<void>(`/api/devices/links/${encodeURIComponent(linkId)}`, { method: "DELETE" });
}

export async function fetchWaitingDeviceLink() {
  return apiGet<{ waiting: { confirmation: string; label: string; expiresAt: string } | null }>(
    "/api/devices/links/waiting"
  );
}

export async function answerDeviceLink(approve: boolean) {
  return apiPost<{ ok: boolean }>("/api/devices/links/approve", { approve });
}

export async function claimDeviceLink(code: string, turnstileToken?: string) {
  return apiPost<{ claimToken: string; confirmation: string }>("/api/devices/links/claim", { code, turnstileToken });
}

export type DeviceLinkOutcome = "pending" | "approved" | "refused" | "expired";

export async function collectDeviceLink(claimToken: string) {
  return apiPost<{ status: DeviceLinkOutcome; user?: PublicUser }>("/api/devices/links/collect", { claimToken });
}

export interface DesktopAuthorization {
  id: string;
  secret: string;
  confirmation: string;
  expiresInSeconds: number;
}

/** Always from a launch: the server refuses a request no signed-in browser started. */
export async function createDesktopAuthorization(launchId: string) {
  return apiPost<DesktopAuthorization>("/api/devices/desktop-authorizations", { launchId });
}

export function createDesktopLaunch() {
  return apiPost<{ id: string; account: string }>("/api/devices/desktop-launches");
}

export function fetchDesktopLaunch(id: string) {
  return apiGet<{ authorizationId: string | null }>(`/api/devices/desktop-launches/${encodeURIComponent(id)}`);
}

export function cancelDesktopLaunch(id: string) {
  return request<{ ok: boolean }>(`/api/devices/desktop-launches/${encodeURIComponent(id)}/cancel`, {
    method: "POST",
    body: "{}",
    keepalive: true
  });
}

export async function fetchDesktopAuthorization(id: string) {
  return apiGet<{ confirmation: string; label: string; origin: string; expiresAt: string }>(
    `/api/devices/desktop-authorizations/${encodeURIComponent(id)}`
  );
}

export async function answerDesktopAuthorization(id: string, approve: boolean) {
  return apiPost<{ ok: boolean }>(`/api/devices/desktop-authorizations/${encodeURIComponent(id)}/decision`, {
    approve
  });
}

export async function collectDesktopAuthorization(id: string, secret: string) {
  return apiPost<{ status: DeviceLinkOutcome; user?: PublicUser }>(
    `/api/devices/desktop-authorizations/${encodeURIComponent(id)}/collect`,
    { secret }
  );
}

export async function cancelDesktopAuthorization(id: string, secret: string) {
  return request<{ ok: boolean }>(`/api/devices/desktop-authorizations/${encodeURIComponent(id)}/cancel`, {
    method: "POST",
    body: JSON.stringify({ secret }),
    keepalive: true
  });
}

/**
 * The Recovery code. `present` never carries the value — it is shown once when
 * it is created and nothing can read it back, which is what stops every session
 * from being a way to steal it.
 */
export async function fetchRecoveryStatus() {
  return apiGet<{ present: boolean }>("/api/recovery");
}

export async function createRecoveryCode() {
  return apiPost<{ code: string; signedOutOthers: boolean }>("/api/recovery");
}

export async function redeemRecoveryCode(code: string, turnstileToken?: string) {
  return apiPost<{ user: PublicUser }>("/api/recovery/redeem", { code, turnstileToken });
}

export async function fetchMe() {
  return request<CurrentUserResponse>("/api/me", { cache: "no-store" });
}

export async function fetchConfig(init: RequestInit = {}) {
  return request<AppConfigResponse>("/api/config", init);
}

export async function fetchRtcConfig() {
  return apiGet<RtcConfigResponse>("/api/rtc/config");
}

export async function fetchRooms() {
  return apiGet<RoomsResponse>("/api/rooms");
}

export async function fetchServers() {
  return apiGet<ServersResponse>("/api/servers");
}

export async function createServer(name: string) {
  return apiPost<{ server: ServerSummary }>("/api/servers", { name });
}

export async function updateServerAfkTimeout(serverId: string, afkTimeoutMinutes: number) {
  return request<{ afkTimeoutMinutes: number }>(`/api/servers/${encodeURIComponent(serverId)}/afk`, {
    method: "PATCH",
    body: JSON.stringify({ afkTimeoutMinutes })
  });
}

export async function updateServerWelcome(serverId: string, settings: ServerWelcomeSettings) {
  return request<ServerWelcomeSettings>(`/api/servers/${encodeURIComponent(serverId)}/welcome`, {
    method: "PATCH",
    body: JSON.stringify(settings)
  });
}

export async function updateServer(serverId: string, name: string) {
  return request<{ server: ServerSummary }>(`/api/servers/${encodeURIComponent(serverId)}`, {
    method: "PATCH",
    body: JSON.stringify({ name })
  });
}

export async function fetchServerRooms(serverId: string) {
  return apiGet<RoomsResponse>(`/api/servers/${encodeURIComponent(serverId)}/rooms`);
}

export async function fetchServerDirectory(serverId: string) {
  return apiGet<{ members: PresenceUser[] }>(`/api/servers/${encodeURIComponent(serverId)}/directory`);
}

export async function createServerRoom(
  serverId: string,
  name: string,
  kind: "text" | "voice",
  categoryId: string | null = null,
  access?: RoomAccessUpdate
) {
  const body = { name, kind, categoryId, ...(access ? { access } : {}) } satisfies RoomCreateRequest;
  return apiPost<{ room: RoomSummary }>(`/api/servers/${encodeURIComponent(serverId)}/rooms`, body);
}

export async function createServerCategory(serverId: string, name: string) {
  return apiPost<{ category: CategorySummary }>(`/api/servers/${encodeURIComponent(serverId)}/categories`, { name });
}

export async function renameServerCategory(serverId: string, categoryId: string, name: string) {
  return request<{ category: CategorySummary }>(
    `/api/servers/${encodeURIComponent(serverId)}/categories/${encodeURIComponent(categoryId)}`,
    {
      method: "PATCH",
      body: JSON.stringify({ name })
    }
  );
}

export async function deleteServerCategory(serverId: string, categoryId: string) {
  await request<void>(`/api/servers/${encodeURIComponent(serverId)}/categories/${encodeURIComponent(categoryId)}`, {
    method: "DELETE"
  });
}

export async function updateServerRoomLayout(serverId: string, layout: ServerRoomLayout) {
  return request<RoomsResponse>(`/api/servers/${encodeURIComponent(serverId)}/layout`, {
    method: "PATCH",
    body: JSON.stringify(layout)
  });
}

/** Replace one channel's privacy and Channel access (owners only; ADR-0037). */
export async function updateServerRoomAccess(serverId: string, roomId: string, access: RoomAccessUpdate) {
  return request<{ room: RoomSummary }>(
    `/api/servers/${encodeURIComponent(serverId)}/rooms/${encodeURIComponent(roomId)}/access`,
    { method: "PUT", body: JSON.stringify(access) }
  );
}

export async function renameServerRoom(serverId: string, roomId: string, name: string) {
  return request<{ room: RoomSummary }>(
    `/api/servers/${encodeURIComponent(serverId)}/rooms/${encodeURIComponent(roomId)}`,
    {
      method: "PATCH",
      body: JSON.stringify({ name })
    }
  );
}

export async function deleteServerRoom(serverId: string, roomId: string) {
  await request<void>(`/api/servers/${encodeURIComponent(serverId)}/rooms/${encodeURIComponent(roomId)}`, {
    method: "DELETE"
  });
}

export async function deleteServer(serverId: string) {
  await request<void>(`/api/servers/${encodeURIComponent(serverId)}`, { method: "DELETE" });
}

export async function fetchServerMembers(serverId: string) {
  return apiGet<{ members: ServerMember[] }>(`/api/servers/${encodeURIComponent(serverId)}/members`);
}

export async function fetchMessages(roomId: string, limit = 100) {
  return apiGet<MessagesResponse>(`/api/rooms/${roomId}/messages?limit=${encodeURIComponent(String(limit))}`);
}

export async function sendMessage(
  roomId: string,
  body: string,
  replyToMessageId?: string | null,
  mentions: MessageMentionInput[] = []
) {
  return apiPost<MessageResponse>(
    `/api/rooms/${roomId}/messages`,
    replyToMessageId ? { body, replyToMessageId, mentions } : { body, mentions }
  );
}

export async function updateMessage(
  roomId: string,
  messageId: string,
  body: string,
  mentions: MessageMentionInput[] = []
) {
  return request<MessageResponse>(`/api/rooms/${roomId}/messages/${messageId}`, {
    method: "PATCH",
    body: JSON.stringify({ body, mentions })
  });
}

export async function deleteMessage(roomId: string, messageId: string) {
  await request<void>(`/api/rooms/${roomId}/messages/${messageId}`, {
    method: "DELETE"
  });
}

/** Posts the wave as a reply to a Welcome notice; a second wave is refused with 409. */
export async function waveAtWelcomeNotice(roomId: string, messageId: string) {
  return apiPost<MessageResponse>(
    `/api/rooms/${encodeURIComponent(roomId)}/messages/${encodeURIComponent(messageId)}/wave`,
    {}
  );
}

export async function suppressMessageEmbed(roomId: string, messageId: string, embedKey: string) {
  return request<MessageResponse>(`/api/rooms/${roomId}/messages/${messageId}/embeds`, {
    method: "PATCH",
    body: JSON.stringify({ embedKey })
  });
}

/**
 * An Invite is named by its token or, in the desktop app, by the public id of
 * the hand-off a browser made (ADR-0036). The app never holds the token.
 */
export type InviteReference = { inviteToken: string } | { inviteLaunchId: string };

function inviteReferenceKey(reference: InviteReference) {
  return "inviteToken" in reference ? `token:${reference.inviteToken}` : `launch:${reference.inviteLaunchId}`;
}

/**
 * One accept in flight per Invite: a double press, or a card and a reload
 * racing, shares the request rather than spending a second use. Only the
 * in-flight request is shared, so a later deliberate retry asks again.
 */
export async function acceptInvite(reference: InviteReference, nickname: string, turnstileToken?: string) {
  const key = inviteReferenceKey(reference);
  const existingRequest = inviteAcceptRequests.get(key);
  if (existingRequest) return existingRequest;
  const requestPromise = apiPost<InviteAcceptResponse>("/api/invites/accept", {
    ...reference,
    nickname: nickname || undefined,
    turnstileToken
  }).finally(() => inviteAcceptRequests.delete(key));
  inviteAcceptRequests.set(key, requestPromise);
  return requestPromise;
}

export async function previewInvite(reference: InviteReference) {
  return apiPost<InvitePreview>("/api/invites/preview", { ...reference });
}

/** Starts handing an Invite to the desktop app; the returned id is all the `voxly://` link carries. */
export async function createInviteLaunch(inviteToken: string) {
  return apiPost<{ id: string }>("/api/invite-launches", { inviteToken });
}

/** Whether the desktop app picked a hand-off up; an unknown or spent id is a 404. */
export async function fetchInviteLaunch(launchId: string) {
  return apiGet<{ status: "waiting" | "opened" | "joined" }>(`/api/invite-launches/${encodeURIComponent(launchId)}`);
}

export function claimAccessLink(token: string) {
  const existingRequest = accessClaimRequests.get(token);
  if (existingRequest) {
    return existingRequest;
  }

  const requestPromise = apiPost<AccessClaimResponse>("/api/access/claim", { token }).catch((error: unknown) => {
    accessClaimRequests.delete(token);
    throw error;
  });
  accessClaimRequests.set(token, requestPromise);
  return requestPromise;
}

export async function claimOwnerSession(claimToken: string) {
  const existingRequest = ownerClaimRequests.get(claimToken);
  if (existingRequest) {
    return existingRequest;
  }

  const requestPromise = apiPost<CurrentUserResponse>("/api/setup/owner/claim", { claimToken }).catch(
    (error: unknown) => {
      ownerClaimRequests.delete(claimToken);
      throw error;
    }
  );
  ownerClaimRequests.set(claimToken, requestPromise);
  return requestPromise;
}

export async function logout() {
  await apiPost<void>("/api/logout");
}

export async function createInvite(label: string, expiresInMinutes: InviteExpiryMinutes, maxUses: InviteMaxUses) {
  return apiPost<InviteResponse>("/api/owner/invites", { label, expiresInMinutes, maxUses });
}

export async function createServerInvite(
  serverId: string,
  label: string,
  expiresInMinutes: InviteExpiryMinutes,
  maxUses: InviteMaxUses
) {
  return apiPost<InviteResponse>(`/api/servers/${encodeURIComponent(serverId)}/invites`, {
    label,
    expiresInMinutes,
    maxUses
  });
}

export async function revokeServerInvite(serverId: string, inviteId: string) {
  await apiPost<void>(`/api/servers/${encodeURIComponent(serverId)}/invites/${encodeURIComponent(inviteId)}/revoke`);
}

/** A Server's active Invites and who made each, on Manage invites (ADR-0042). */
export async function fetchServerInvites(serverId: string) {
  return apiGet<{ invites: OwnerInvite[] }>(`/api/servers/${encodeURIComponent(serverId)}/invites`);
}

export async function fetchAuditLog(
  serverId: string,
  query: { before?: string | null; actorId?: string | null; action?: AuditLogAction | null } = {}
) {
  const params = new URLSearchParams();
  if (query.before) params.set("before", query.before);
  if (query.actorId) params.set("actorId", query.actorId);
  if (query.action) params.set("action", query.action);
  const search = params.toString();
  return apiGet<AuditLogPage>(`/api/servers/${encodeURIComponent(serverId)}/audit-log${search ? `?${search}` : ""}`);
}

export async function fetchServerOwnerData(serverId: string) {
  const [members, invites] = await Promise.all([
    fetchServerMembers(serverId),
    apiGet<{ invites: OwnerInvite[] }>(`/api/servers/${encodeURIComponent(serverId)}/invites`)
  ]);
  return { users: members.members, invites: invites.invites };
}

export async function banUser(userId: string) {
  await apiPost<void>(`/api/owner/users/${userId}/ban`);
}

export async function moderateServerMember(serverId: string, userId: string, action: "ban" | "unban" | "kick") {
  await apiPost<void>(`/api/servers/${encodeURIComponent(serverId)}/members/${encodeURIComponent(userId)}/${action}`);
}

/** `null` clears the server nickname, so the Account's own nickname shows through. */
export async function updateServerMemberNickname(serverId: string, userId: string, nickname: string | null) {
  return request<{ user: PresenceUser }>(
    `/api/servers/${encodeURIComponent(serverId)}/members/${encodeURIComponent(userId)}/nickname`,
    {
      method: "PATCH",
      body: JSON.stringify({ nickname })
    }
  );
}

export async function fetchServerRoles(serverId: string) {
  return request<ServerRolesResponse>(`/api/servers/${encodeURIComponent(serverId)}/roles`);
}

export async function createServerRole(serverId: string, name: string) {
  return request<{ role: RoleSummary }>(`/api/servers/${encodeURIComponent(serverId)}/roles`, {
    method: "POST",
    body: JSON.stringify({ name })
  });
}

export async function updateServerRole(serverId: string, roleId: string, change: RoleChange) {
  return request<{ role: RoleSummary }>(
    `/api/servers/${encodeURIComponent(serverId)}/roles/${encodeURIComponent(roleId)}`,
    { method: "PATCH", body: JSON.stringify(change) }
  );
}

/** The movable Roles, top first; Admin and `@everyone` never move. */
export async function reorderServerRoles(serverId: string, roleIds: string[]) {
  return request<{ roles: RoleSummary[] }>(`/api/servers/${encodeURIComponent(serverId)}/roles/order`, {
    method: "PUT",
    body: JSON.stringify({ roleIds })
  });
}

export async function deleteServerRole(serverId: string, roleId: string) {
  await request<void>(`/api/servers/${encodeURIComponent(serverId)}/roles/${encodeURIComponent(roleId)}`, {
    method: "DELETE"
  });
}

/** Gives (`true`) or removes (`false`) one Role; the answer is the member as they now are. */
export async function setServerMemberRole(serverId: string, userId: string, roleId: string, give: boolean) {
  return request<{ user: PresenceUser }>(
    `/api/servers/${encodeURIComponent(serverId)}/members/${encodeURIComponent(userId)}/roles/${encodeURIComponent(roleId)}`,
    { method: give ? "PUT" : "DELETE" }
  );
}

export async function updateVoiceModeration(
  serverId: string,
  userId: string,
  moderation: Partial<VoiceModerationState>
) {
  return request<{ moderation: VoiceModerationState }>(
    `/api/servers/${encodeURIComponent(serverId)}/members/${encodeURIComponent(userId)}/voice-moderation`,
    {
      method: "PATCH",
      body: JSON.stringify(moderation)
    }
  );
}

export async function createAccessLink(serverId: string, userId: string) {
  return apiPost<{ token: string; expiresAt: string }>(
    `/api/servers/${encodeURIComponent(serverId)}/members/${encodeURIComponent(userId)}/access-links`
  );
}

export async function disconnectVoiceMember(serverId: string, roomId: string, userId: string) {
  await apiPost<void>(
    `/api/servers/${encodeURIComponent(serverId)}/voice/${encodeURIComponent(roomId)}/members/${encodeURIComponent(userId)}/disconnect`
  );
}

export async function moveVoiceMember(serverId: string, userId: string, roomId: string) {
  await apiPost<void>(`/api/servers/${encodeURIComponent(serverId)}/voice/members/${encodeURIComponent(userId)}/move`, {
    roomId
  });
}

export async function revokeSession(sessionId: string) {
  await apiPost<void>(`/api/owner/sessions/${sessionId}/revoke`);
}

export async function revokeInvite(inviteId: string) {
  await apiPost<void>(`/api/owner/invites/${inviteId}/revoke`);
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = new Headers(init.headers);
  if (init.body !== undefined && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }

  const response = await fetch(path, {
    ...init,
    credentials: "include",
    headers
  });

  if (response.headers.get(sessionRotatedHeaderName) === "1") {
    scheduleSessionConfirmation();
  }

  if (!response.ok) {
    let code: string | undefined;
    let data: Record<string, unknown> | undefined;
    try {
      const body = (await response.json()) as Record<string, unknown>;
      data = body;
      if (typeof body.error === "string") {
        code = body.error;
      }
    } catch {
      code = undefined;
    }
    throw new ApiError(response.status === 401 ? "Unauthorized" : "Request failed", response.status, code, data);
  }

  if (response.status === 204) {
    return undefined as T;
  }

  return (await response.json()) as T;
}

/**
 * Prove that the browser received a rotated httpOnly cookie without exposing
 * its value to JavaScript, once the browser has had time to write it to disk:
 * the server ignores a sooner echo (ADR-0033). Failure is deliberately
 * recoverable: the next ordinary request can confirm it, or the server can
 * retry an unconfirmed rotation instead of signing the member out.
 */
function scheduleSessionConfirmation() {
  // A newer rotation restarts the wait: its replacement is the one to confirm.
  if (sessionConfirmation !== null) clearTimeout(sessionConfirmation);
  sessionConfirmation = setTimeout(() => {
    sessionConfirmation = null;
    void fetch("/api/session/confirm", { method: "POST", credentials: "include" }).catch(() => undefined);
  }, sessionConfirmationDelayMs);
}

export function fetchNotificationState() {
  return apiGet<import("@voxly/shared").NotificationStateResponse>("/api/notifications");
}
export function advanceRoomReadState(roomId: string, throughSequence: number) {
  return request<{ throughSequence: number }>(`/api/rooms/${encodeURIComponent(roomId)}/read-state`, {
    method: "PUT",
    body: JSON.stringify({ throughSequence })
  });
}
export function updateServerNotificationSettings(
  serverId: string,
  setting: import("@voxly/shared").ServerNotificationSettingsRequest
) {
  return request<import("@voxly/shared").NotificationStateResponse>(
    `/api/servers/${encodeURIComponent(serverId)}/notification-settings`,
    {
      method: "PATCH",
      body: JSON.stringify(setting)
    }
  );
}
export function updateRoomNotificationSettings(
  roomId: string,
  setting: import("@voxly/shared").RoomNotificationSettingsRequest
) {
  return request<import("@voxly/shared").NotificationStateResponse>(
    `/api/rooms/${encodeURIComponent(roomId)}/notification-settings`,
    { method: "PATCH", body: JSON.stringify(setting) }
  );
}

export function fetchMemberProfile(serverId: string, userId: string) {
  return apiGet<{ profile: import("@voxly/shared").MemberProfile }>(
    `/api/servers/${encodeURIComponent(serverId)}/members/${encodeURIComponent(userId)}/profile`
  );
}
export function fetchPinnedMessages(roomId: string) {
  return apiGet<{ messages: import("@voxly/shared").ChatMessage[] }>(`/api/rooms/${encodeURIComponent(roomId)}/pins`);
}
export function fetchMessageContext(roomId: string, messageId: string) {
  return apiGet<{ messages: import("@voxly/shared").ChatMessage[] }>(
    `/api/rooms/${encodeURIComponent(roomId)}/messages/${encodeURIComponent(messageId)}/context`
  );
}
export function setMessagePinned(roomId: string, messageId: string, pinned: boolean) {
  return request<MessageResponse>(
    `/api/rooms/${encodeURIComponent(roomId)}/messages/${encodeURIComponent(messageId)}/pin`,
    { method: pinned ? "PUT" : "DELETE" }
  );
}
export function setMessageReaction(roomId: string, messageId: string, emoji: string, add: boolean) {
  return request<MessageReactionsEvent>(
    `/api/rooms/${encodeURIComponent(roomId)}/messages/${encodeURIComponent(messageId)}/reactions/${encodeURIComponent(emoji)}`,
    { method: add ? "PUT" : "DELETE" }
  );
}
export function clearMessageReactions(roomId: string, messageId: string, emoji?: string) {
  return request<MessageReactionsEvent>(
    `/api/rooms/${encodeURIComponent(roomId)}/messages/${encodeURIComponent(messageId)}/reactions${emoji ? `/${encodeURIComponent(emoji)}/all` : ""}`,
    { method: "DELETE" }
  );
}
