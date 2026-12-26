import { useCallback, useEffect, useRef, useState } from "react";

const idleAfterMs = 3_000;

/** Fullscreen and resting-pointer state for the area holding a call's tiles. */
export function useCallScene(enlarged: boolean) {
  const sceneRef = useRef<HTMLElement | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const callBar = useRef<HTMLDivElement | null>(null);
  const barHeldFocus = useRef(false);
  const movedFocus = useRef(-1);
  const [fullscreen, setFullscreen] = useState(false);
  const [idle, setIdle] = useState(false);
  // Fullscreen starts with the picture alone, whatever the window shows.
  const [fullscreenPeople, setFullscreenPeople] = useState(false);

  const wake = useCallback(() => {
    clearTimeout(timer.current);
    setIdle(false);
    timer.current = setTimeout(() => setIdle(true), idleAfterMs);
  }, []);

  useEffect(() => {
    if (!enlarged) return;
    wake();
    return () => {
      clearTimeout(timer.current);
      setIdle(false);
    };
  }, [enlarged, fullscreen, wake]);

  useEffect(() => {
    const isOurs = () => Boolean(sceneRef.current) && document.fullscreenElement === sceneRef.current;
    const sync = () => {
      barHeldFocus.current = Boolean(callBar.current?.contains(document.activeElement));
      setFullscreen(isOurs());
      setFullscreenPeople(false);
    };
    const exitOnEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented && isOurs()) void document.exitFullscreen?.();
    };
    document.addEventListener("fullscreenchange", sync);
    document.addEventListener("keydown", exitOnEscape);
    return () => {
      document.removeEventListener("fullscreenchange", sync);
      document.removeEventListener("keydown", exitOnEscape);
    };
  }, []);

  // The bar sits on the enlarged picture or under the tiles, so a stream that
  // ends redraws it elsewhere, which would drop the focus one of its buttons
  // held. A ref is released before its element goes, while the focus is still there.
  const callBarRef = useCallback((bar: HTMLDivElement) => {
    callBar.current = bar;
    bar.querySelectorAll("button")[movedFocus.current]?.focus();
    return () => {
      movedFocus.current = Array.from(bar.querySelectorAll("button")).findIndex(
        (button) => button === document.activeElement
      );
      callBar.current = null;
    };
  }, []);
  // Only for a bar redrawn in the same commit: one that comes back later, after
  // rejoining, must not take focus from whatever the member is doing by then.
  useEffect(() => {
    movedFocus.current = -1;
  });

  // A narrow screen shows the bar only in fullscreen. Leaving hides it along
  // with any focus it held, so the picture takes that focus over.
  useEffect(() => {
    if (fullscreen || !barHeldFocus.current) return;
    barHeldFocus.current = false;
    if (callBar.current?.getClientRects().length) return;
    sceneRef.current?.querySelector<HTMLElement>(".is-enlarged .voice-stream-watch")?.focus();
  }, [fullscreen]);

  // The scene outlives any one stream, so a stream that ends must not leave a
  // member in fullscreen in front of a plain grid.
  useEffect(() => {
    if (fullscreen && !enlarged) void document.exitFullscreen?.().catch(() => undefined);
  }, [enlarged, fullscreen]);

  const toggleFullscreen = () => {
    if (fullscreen) void document.exitFullscreen?.().catch(() => undefined);
    else void sceneRef.current?.requestFullscreen?.().catch(() => undefined);
  };
  return {
    sceneRef,
    callBarRef,
    fullscreen,
    fullscreenPeople,
    setFullscreenPeople,
    idle: enlarged && idle,
    wake,
    /** Absent where the browser cannot show an element fullscreen, as on iPhone. */
    toggleFullscreen: globalThis.document?.fullscreenEnabled ? toggleFullscreen : undefined
  };
}
