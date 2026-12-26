import { createContext, useEffect, useMemo, useState, type ReactNode } from "react";
import type { ShellActions, ShellModel } from "../../app/types.js";
import { ChatDialog } from "../../features/chat/ChatDialog.js";
import { MusicPanel } from "../../features/voice/MusicPanel.js";
import { musicBotIn, musicQueueFor, musicTransport } from "../../lib/musicBot.js";
import { isViewingOwnCall } from "../../lib/viewedCall.js";

interface MusicWindowControl {
  /** The server's snapshot confirms this Device is in the call. */
  available: boolean;
  playing: boolean;
  open: boolean;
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
  t,
  children
}: Pick<ShellModel, "activeVoiceRoomId" | "voiceSnapshots" | "musicQueues" | "socketState" | "t"> &
  Pick<ShellActions, "onMusicControl"> & { user: { id: string }; children: ReactNode }) {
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

  // The window is drawn inside whatever is fullscreen, so it cannot outlive a
  // change of that.
  useEffect(() => {
    if (!open) return;
    const close = () => setOpenFor(null);
    document.addEventListener("fullscreenchange", close);
    return () => document.removeEventListener("fullscreenchange", close);
  }, [open]);

  const control = useMemo(
    () => ({ available, playing, open, onOpen: () => setOpenFor(activeVoiceRoomId) }),
    [available, playing, open, activeVoiceRoomId]
  );
  return (
    <MusicWindowContext.Provider value={control}>
      {children}
      {open ? (
        <ChatDialog title={t("music.title")} t={t} onClose={() => setOpenFor(null)}>
          <MusicPanel
            members={members}
            queues={musicQueues}
            roomId={activeVoiceRoomId}
            connected={socketState === "live"}
            onMusicControl={onMusicControl}
            t={t}
          />
        </ChatDialog>
      ) : null}
    </MusicWindowContext.Provider>
  );
}
