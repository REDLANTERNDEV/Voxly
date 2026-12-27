import {
  autoUpdate,
  flip,
  FloatingFocusManager,
  FloatingPortal,
  offset,
  shift,
  size,
  useDismiss,
  useFloating,
  useInteractions,
  useRole,
  type Placement
} from "@floating-ui/react";
import { useEffect, useLayoutEffect, useRef, useSyncExternalStore, type ReactNode, type RefObject } from "react";

/**
 * What a popover hangs from: the control that opened it, or where a menu stood.
 * A menu row is gone by the time the popover closes, so a point may name the
 * control focus goes back to instead.
 */
export type PopoverAnchor = HTMLElement | { x: number; y: number; returnFocus?: HTMLElement | null };

/** Where focus goes once what hangs from this anchor is put away. */
export function anchorReturnFocus(anchor: PopoverAnchor): HTMLElement | null {
  if (!(anchor instanceof HTMLElement)) return anchor.returnFocus ?? null;
  if (anchor.tabIndex >= 0) return anchor;
  // A row or an avatar takes no focus itself; the control in it or beside it does.
  return anchor.querySelector("button") ?? anchor.parentElement?.querySelector<HTMLElement>(".person-button") ?? null;
}

const sheetQuery = "(max-width: 900px)";
function watchSheet(listener: () => void) {
  const query = window.matchMedia(sheetQuery);
  query.addEventListener("change", listener);
  return () => query.removeEventListener("change", listener);
}

/** Surfaces opened from a popover and drawn over it; using one is not leaving the popover. */
const layersAbove = ".context-menu, .confirm-backdrop";

/**
 * The one popover for the Profile card, the pinned messages and the emoji
 * picker: it opens beside what was pressed, stays inside the window, and leaves
 * on Escape or a press outside. On a narrow screen, where there is no beside,
 * it is a sheet at the foot of the window over a scrim, and Tab stays inside it.
 *
 * The anchor's last place is remembered, because it may go while the popover is
 * open: a message's toolbar hides, and a menu row closes with its menu.
 */
export function AnchoredPopover({
  anchor,
  placement,
  label,
  labelledBy,
  className,
  initialFocus,
  onClose,
  children
}: {
  anchor: PopoverAnchor;
  placement: Placement;
  label?: string;
  labelledBy?: string;
  className: string;
  initialFocus?: RefObject<HTMLElement | null>;
  onClose(): void;
  children: ReactNode;
}) {
  const sheet = useSyncExternalStore(
    watchSheet,
    () => window.matchMedia(sheetQuery).matches,
    () => false
  );
  const returnTo = anchorReturnFocus(anchor);
  const returnFocus = useRef(returnTo);
  const close = useRef(onClose);
  useLayoutEffect(() => {
    close.current = onClose;
    returnFocus.current = returnTo;
  });
  const { refs, floatingStyles, context, isPositioned } = useFloating({
    open: true,
    onOpenChange: (open) => {
      if (!open) onClose();
    },
    placement,
    strategy: "fixed",
    whileElementsMounted: autoUpdate,
    middleware: [
      offset(8),
      // Only the side flips; near an edge the popover slides along it instead (shift, below).
      flip({ padding: 8, crossAxis: false, fallbackAxisSideDirection: "end" }),
      shift({ padding: 8, crossAxis: true }),
      size({
        padding: 8,
        apply({ availableHeight, elements }) {
          elements.floating.style.setProperty("--popover-room", `${Math.max(180, availableHeight)}px`);
        }
      })
    ]
  });
  const { setPositionReference } = refs;
  useLayoutEffect(() => {
    let last = anchor instanceof Element ? anchor.getBoundingClientRect() : new DOMRect(anchor.x, anchor.y, 0, 0);
    setPositionReference({
      getBoundingClientRect: () => {
        if (anchor instanceof Element && anchor.isConnected) {
          const rect = anchor.getBoundingClientRect();
          if (rect.width || rect.height) last = rect;
        }
        return last;
      },
      contextElement: anchor instanceof Element ? anchor : undefined
    });
  }, [anchor, setPositionReference]);

  const dismiss = useDismiss(context, {
    escapeKey: false,
    // The opener answers its own press, so pressing it again closes what it opened.
    // Behind a sheet there is only the scrim, which closes it on the click: gone
    // any sooner, the same tap would land on what it covered.
    outsidePress: (event) =>
      !sheet &&
      !(event.target instanceof Element && event.target.closest(layersAbove)) &&
      !(anchor instanceof Element && event.target instanceof Node && anchor.contains(event.target))
  });
  const { getFloatingProps } = useInteractions([dismiss, useRole(context, { role: "dialog" })]);
  // Escape belongs to whatever is on top: a menu or a confirmation opened from
  // here answers it first and leaves this standing.
  useEffect(() => {
    const keydown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || document.querySelector(layersAbove)) return;
      event.preventDefault();
      close.current();
    };
    document.addEventListener("keydown", keydown, true);
    return () => document.removeEventListener("keydown", keydown, true);
  }, []);

  return (
    // Fullscreen covers the body, so a popover opened from it is drawn inside it.
    <FloatingPortal root={(document.fullscreenElement as HTMLElement | null) ?? undefined}>
      {sheet ? <div className="anchored-scrim" aria-hidden="true" onClick={onClose} /> : null}
      <FloatingFocusManager
        context={context}
        modal={sheet}
        closeOnFocusOut={false}
        initialFocus={initialFocus ?? 0}
        returnFocus={returnTo ? returnFocus : true}
      >
        <section
          ref={refs.setFloating}
          className={`anchored-popover ${sheet ? "is-sheet " : ""}${className}`}
          style={sheet ? undefined : { ...floatingStyles, visibility: isPositioned ? undefined : "hidden" }}
          {...getFloatingProps({
            // A portal still bubbles through React: nothing here is a press on the row behind it.
            onClick: (event) => event.stopPropagation(),
            onContextMenu: (event) => event.stopPropagation()
          })}
          aria-label={labelledBy ? undefined : label}
          aria-labelledby={labelledBy}
        >
          {children}
        </section>
      </FloatingFocusManager>
    </FloatingPortal>
  );
}
