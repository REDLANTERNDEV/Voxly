import { createContext, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { ShellActions, ShellModel } from "../../app/types.js";
import { ChatDialog } from "../../features/chat/ChatDialog.js";
import { MusicPanel } from "../../features/voice/MusicPanel.js";
import type { TranslationKey } from "../../lib/i18n.js";
import { musicBotIn, musicErrorKey, musicQueueFor, musicTransport, type MusicCommand } from "../../lib/musicBot.js";
import { isViewingOwnCall } from "../../lib/viewedCall.js";

/** How long an answer nobody saw in the window stays up elsewhere. */
export const missedRefusalMs = 5_200;

interface MusicWindowControl {
  /** The server's snapshot confirms this Device is in the call. */
  available: boolean;
  playing: boolean;
  open: boolean;
  /** A refusal that came back after the window was closed, while it is news. */
  missedRefusal: TranslationKey | null;
  onOpen(): void;
}

/** What every Music button reads, so the dock's and the call area's agree. */
export const MusicWindowContext = createContext<MusicWindowControl | null>(null);

/**
 * The Music window and the state its buttons share. It belongs to the call
 * rather than to a screen, so it opens from any channel and acts on the voice
 * channel this Device is in, whatever is being looked at.
 */
export function MusicWindow({
  activeVoiceRoomId,
  voiceSnapshots,
  musicQueues,
  socketState,
  user,
  onMusicControl,
  onMissedRefusal,
  t,
  children
}: Pick<ShellModel, "activeVoiceRoomId" | "voiceSnapshots" | "musicQueues" | "socketState" | "t"> &
  Pick<ShellActions, "onMusicControl"> & {
    user: { id: string };
    /** A refusal that came back after the window it would have been read in was closed. */
    onMissedRefusal(messageKey: TranslationKey): void;
    children: ReactNode;
  }) {
  const [openFor, setOpenFor] = useState<string | null>(null);
  // Cleared rather than ignored: a window left open must not return with the
  // next call.
  if (openFor && openFor !== activeVoiceRoomId) setOpenFor(null);
  const snapshot = activeVoiceRoomId ? voiceSnapshots[activeVoiceRoomId] : undefined;
  const available = isViewingOwnCall(activeVoiceRoomId, activeVoiceRoomId, snapshot, user.id);
  const members = snapshot?.members ?? [];
  const bot = musicBotIn(members);
  const { playing } = musicTransport(bot, musicQueueFor(musicQueues, activeVoiceRoomId, bot));
  const open = Boolean(openFor && openFor === activeVoiceRoomId);

  // Kept here and not in the panel, because an answer can take longer than the
  // window it was asked from stays open.
  const [lastRefusal, setLastRefusal] = useState<{ roomId: string; messageKey: TranslationKey } | null>(null);
  const refusal = lastRefusal?.roomId === activeVoiceRoomId ? lastRefusal.messageKey : null;
  const close = useCallback(() => {
    setOpenFor(null);
    setLastRefusal(null);
  }, []);

  // The window is drawn inside whatever is fullscreen, so it cannot outlive a
  // change of that.
  useEffect(() => {
    if (!open) return;
    document.addEventListener("fullscreenchange", close);
    return () => document.removeEventListener("fullscreenchange", close);
  }, [open, close]);

  // The dialog gives focus back to the button that opened it. That one may be
  // gone by now: a stream that ends redraws the call area's, leaving fullscreen
  // on a narrow screen hides it, and a call that ends takes every one of them.
  const wasOpen = useRef(false);
  useEffect(() => {
    const closed = wasOpen.current && !open;
    wasOpen.current = open;
    if (!closed) return;
    const timer = setTimeout(() => {
      if (document.activeElement && document.activeElement !== document.body) return;
      const page = document.fullscreenElement ?? document;
      for (const selector of [".music-button", ".call-bar-controls button, .dock-controls button", "#main-content"])
        for (const element of Array.from(page.querySelectorAll<HTMLElement>(selector))) {
          if (element.id === "main-content") element.tabIndex = -1;
          // A disabled or hidden one takes no focus, and the next is tried.
          element.focus();
          if (document.activeElement === element) return;
        }
    }, 0);
    return () => clearTimeout(timer);
  }, [open]);

  useEffect(() => {
    if (open || !lastRefusal) return;
    const timer = setTimeout(() => setLastRefusal(null), missedRefusalMs);
    return () => clearTimeout(timer);
  }, [open, lastRefusal]);

  const shown = useRef({ openFor, activeVoiceRoomId });
  useEffect(() => {
    shown.current = { openFor, activeVoiceRoomId };
  }, [openFor, activeVoiceRoomId]);
  const request = async (roomId: string, command: MusicCommand) => {
    setLastRefusal(null);
    const response = await onMusicControl(roomId, command);
    const now = shown.current;
    if (!response.ok && now.activeVoiceRoomId === roomId) {
      const messageKey = musicErrorKey(response.error);
      setLastRefusal({ roomId, messageKey });
      if (now.openFor !== roomId) onMissedRefusal(messageKey);
    }
    return response;
  };

  const control = useMemo(
    () => ({
      available,
      playing,
      open,
      missedRefusal: open ? null : refusal,
      onOpen: () => setOpenFor(activeVoiceRoomId)
    }),
    [available, playing, open, refusal, activeVoiceRoomId]
  );
  return (
    <MusicWindowContext.Provider value={control}>
      {children}
      {open ? (
        <ChatDialog title={t("music.title")} t={t} onClose={close}>
          <MusicPanel
            members={members}
            queues={musicQueues}
            roomId={activeVoiceRoomId}
            connected={available && socketState === "live"}
            refusal={refusal ? t(refusal) : ""}
            onClearRefusal={() => setLastRefusal(null)}
            onMusicControl={request}
            t={t}
          />
        </ChatDialog>
      ) : null}
    </MusicWindowContext.Provider>
  );
}
