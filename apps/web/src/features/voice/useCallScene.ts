import { useCallback, useEffect, useRef, useState } from "react";

const idleAfterMs = 3_000;

/** Fullscreen and resting-pointer state for the area holding a call's tiles. */
export function useCallScene(enlarged: boolean) {
  const sceneRef = useRef<HTMLElement | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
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
    const sync = () => setFullscreen(isOurs());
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

  // The scene outlives any one stream, so a stream that ends must not leave a
  // member in fullscreen in front of a plain grid.
  useEffect(() => {
    if (fullscreen && !enlarged) void document.exitFullscreen?.().catch(() => undefined);
  }, [enlarged, fullscreen]);

  const toggleFullscreen = () => {
    if (fullscreen) void document.exitFullscreen?.().catch(() => undefined);
    else void sceneRef.current?.requestFullscreen?.().catch(() => undefined);
  };
  return { sceneRef, fullscreen, idle: enlarged && idle, wake, toggleFullscreen };
}
