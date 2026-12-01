import { useLayoutEffect, type RefObject } from "react";

/**
 * Keeps a text field as tall as what it holds, up to `maxLines` lines and
 * `viewportShare` of the visible screen, after which it scrolls inside.
 */
export function useAutoHeight(
  fieldRef: RefObject<HTMLTextAreaElement | null>,
  value: string,
  { active = true, maxLines = Infinity, viewportShare }: { active?: boolean; maxLines?: number; viewportShare: number }
) {
  useLayoutEffect(() => {
    const field = fieldRef.current;
    if (!field || !active) return;
    const resize = () => {
      // Measuring collapses the field for a moment, which would pull a list it
      // sits in back up from its end.
      const list = field.closest(".message-list");
      const top = list?.scrollTop;
      field.style.height = "0px";
      const style = getComputedStyle(field);
      const line = parseFloat(style.lineHeight) || 21;
      const padding = parseFloat(style.paddingTop) + parseFloat(style.paddingBottom);
      const visible = window.visualViewport?.height ?? window.innerHeight;
      const limit = Math.min(line * maxLines + padding, visible * viewportShare);
      field.style.height = `${Math.min(field.scrollHeight, limit)}px`;
      field.style.overflowY = field.scrollHeight > limit ? "auto" : "hidden";
      if (list && top !== undefined) list.scrollTop = top;
    };
    resize();
    window.addEventListener("resize", resize);
    window.visualViewport?.addEventListener("resize", resize);
    return () => {
      window.removeEventListener("resize", resize);
      window.visualViewport?.removeEventListener("resize", resize);
    };
  }, [fieldRef, value, active, maxLines, viewportShare]);
}
