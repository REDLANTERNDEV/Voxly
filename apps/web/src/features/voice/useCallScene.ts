import { useCallback, useEffect, useRef, useState } from "react";

const idleAfterMs = 3_000;

/** Fullscreen and resting-pointer state for the area holding a call's tiles. */
export function useCallScene(enlarged: boolean) {
  const sceneRef = useRef<HTMLElement | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const callBarRef = useRef<HTMLDivElement | null>(null);
  const focusedControl = useRef(-1);
  const [fullscreen, setFullscreen] = useState(false);
  const [idle, setIdle] = useState(false);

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
      const controls = Array.from(callBarRef.current?.querySelectorAll("button") ?? []);
      focusedControl.current = controls.findIndex((control) => control === document.activeElement);
      setFullscreen(isOurs());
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

  // Fullscreen draws the call bar in another place, which drops the focus it
  // held. A narrow room has no bar of its own, so the picture takes it there.
  useEffect(() => {
    if (focusedControl.current < 0) return;
    const control = callBarRef.current?.querySelectorAll("button")[focusedControl.current];
    focusedControl.current = -1;
    control?.focus();
    if (!control || document.activeElement !== control)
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
    idle: enlarged && idle,
    wake,
    /** Absent where the browser cannot show an element fullscreen, as on iPhone. */
    toggleFullscreen: globalThis.document?.fullscreenEnabled ? toggleFullscreen : undefined
  };
}
