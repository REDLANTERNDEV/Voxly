import type { RoomSummary } from "@voxly/shared";
import { landingRoom } from "./serverChannels.js";

export interface InitialRouteInput {
  isAuthenticated: boolean;
  inviteToken: string | null;
}

export type PathRoute =
  | { name: "landing" }
  | { name: "invite"; token: string; launchId?: string }
  | { name: "owner-claim" }
  | { name: "link-device" }
  | { name: "desktop-verify"; id: string }
  | { name: "desktop-start" }
  | { name: "recover" }
  | { name: "access-claim"; token: string }
  | { name: "text"; serverId: string; roomId: string }
  | { name: "voice"; serverId: string; roomId: string }
  | { name: "owner"; serverId: string };

export const defaultServerId = "the-basement";

export function firstServerRoomPath(serverId: string, rooms: RoomSummary[], rememberedTextRoomId?: string) {
  const target = landingRoom({ rooms }, rememberedTextRoomId);
  return target ? `/app/server/${encodeURIComponent(serverId)}/${target.kind}/${encodeURIComponent(target.id)}` : "/";
}

export function resolveInitialRoute(input: InitialRouteInput) {
  if (input.isAuthenticated) {
    return `/app/server/${defaultServerId}/text/general`;
  }

  if (input.inviteToken) {
    return `/invite#${encodeURIComponent(input.inviteToken)}`;
  }

  return "/";
}

export function parsePathRoute(pathname: string, hash = ""): PathRoute {
  if (pathname === "/") return { name: "landing" };
  if (pathname === "/invite") {
    // Inside the desktop app a browser's hand-off arrives by its public id, never the token (ADR-0036).
    const launch = /^#launch=([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/.exec(hash);
    if (launch) return { name: "invite", token: "", launchId: launch[1] };
    return { name: "invite", token: getInviteToken(pathname, hash) };
  }
  if (pathname.startsWith("/owner")) return { name: "owner", serverId: defaultServerId };
  if (pathname === "/setup/owner") return { name: "owner-claim" };
  // The arriving Device has no session, so this route must resolve before any
  // authenticated one. It is the only screen a signed-out member reaches on
  // purpose that is not an invite.
  // `/link-device` says what it is; `/link` alone reads like a hyperlink. The
  // short form stays valid because it may have been written down or scanned
  // before the rename, and an address that used to work should keep working.
  if (pathname === "/link-device" || pathname === "/link") return { name: "link-device" };
  const desktopVerification = pathname.match(/^\/desktop\/verify\/([^/]+)$/);
  if (desktopVerification) return { name: "desktop-verify", id: decodeURIComponent(desktopVerification[1]) };
  // Where a desktop window sends its member to begin a sign-in: their browser,
  // where the launch that binds the approval to them is created.
  if (pathname === "/desktop/sign-in") return { name: "desktop-start" };
  if (pathname === "/recover") return { name: "recover" };
  if (pathname === "/access/claim")
    return { name: "access-claim", token: getAccessClaimTokenFromHash(window.location.hash) };
  const serverRoute = pathname.match(/^\/app\/server\/([^/]+)\/(text|voice)\/([^/]+)$/);
  if (serverRoute) {
    return {
      name: serverRoute[2] as "text" | "voice",
      serverId: decodeURIComponent(serverRoute[1]),
      roomId: decodeURIComponent(serverRoute[3])
    };
  }
  const ownerRoute = pathname.match(/^\/app\/server\/([^/]+)\/owner$/);
  if (ownerRoute) return { name: "owner", serverId: decodeURIComponent(ownerRoute[1]) };
  if (pathname.startsWith("/app/voice/"))
    return {
      name: "voice",
      serverId: defaultServerId,
      roomId: decodeURIComponent(pathname.slice("/app/voice/".length)) || "lobby"
    };
  if (pathname.startsWith("/app/text/"))
    return {
      name: "text",
      serverId: defaultServerId,
      roomId: decodeURIComponent(pathname.slice("/app/text/".length)) || "general"
    };
  if (pathname.startsWith("/invite/")) return { name: "invite", token: getInviteTokenFromPath(pathname) };
  return { name: "landing" };
}

/** An invite token from the fragment (current links) or the path (older links). */
export function getInviteToken(pathname: string, hash: string) {
  if (pathname === "/invite" && hash.length > 1) {
    try {
      return decodeURIComponent(hash.slice(1));
    } catch {
      return "";
    }
  }
  return getInviteTokenFromPath(pathname);
}

export function getInviteTokenFromPath(pathname: string) {
  const match = pathname.match(/^\/invite\/(.+)$/);
  return match ? decodeURIComponent(match[1]) : "";
}

export function getOwnerClaimTokenFromHash(hash: string) {
  const params = new URLSearchParams(hash.startsWith("#") ? hash.slice(1) : hash);
  return params.get("claim") ?? "";
}

export function getAccessClaimTokenFromHash(hash: string) {
  const params = new URLSearchParams(hash.startsWith("#") ? hash.slice(1) : hash);
  return params.get("token") ?? "";
}
