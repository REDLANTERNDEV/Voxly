import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useState,
  useRef,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode
} from "react";
import { createPortal } from "react-dom";
import { autoUpdate, shift, size, useFloating } from "@floating-ui/react";
import type { ContextMenuDescriptor } from "../lib/contextMenu.js";

const MenuOverlays = createContext<Set<HTMLElement> | null>(null);
export function useMenuOverlays() {
  return useContext(MenuOverlays);
}

/**
 * Lets a popover that is not a ContextMenu — the dock's account card — treat
 * the submenu panels it portals out as part of itself for outside clicks.
 */
export function MenuOverlayScope({ overlays, children }: { overlays: Set<HTMLElement>; children: ReactNode }) {
  return <MenuOverlays.Provider value={overlays}>{children}</MenuOverlays.Provider>;
}

/**
 * Up and down go from row to row, and a strip of small buttons counts as one of
 * them; left and right move along the strip.
 */
function nextMenuItem(menu: HTMLElement, current: Element | null, key: string) {
  const all = Array.from(menu.querySelectorAll<HTMLElement>("[role^='menuitem']:not(:disabled)"));
  const strip = current?.closest(".context-menu-strip");
  const along = strip && (key === "ArrowLeft" || key === "ArrowRight");
  if (!along && !["ArrowDown", "ArrowUp", "Home", "End"].includes(key)) return null;
  const rows = along
    ? all.filter((item) => strip.contains(item))
    : all.filter((item) => {
        const ownStrip = item.closest(".context-menu-strip");
        if (!ownStrip) return true;
        return ownStrip === strip ? item === current : item === all.find((other) => ownStrip.contains(other));
      });
  if (key === "Home") return rows[0] ?? null;
  if (key === "End") return rows.at(-1) ?? null;
  const step = key === "ArrowDown" || key === "ArrowRight" ? 1 : -1;
  return rows[(rows.indexOf(current as HTMLElement) + step + rows.length) % rows.length] ?? null;
}

export function ContextMenu({
  descriptor,
  label,
  role = "dialog",
  onClose,
  children
}: {
  descriptor: ContextMenuDescriptor;
  label: string;
  /** "menu" where every row is a `menuitem`, moved between with the arrow keys; sliders and checkboxes need a dialog. */
  role?: "dialog" | "menu";
  onClose: () => void;
  children: ReactNode;
}) {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [overlays] = useState(() => new Set<HTMLElement>());
  const { refs, floatingStyles, isPositioned } = useFloating({
    placement: descriptor.above ? "top-start" : "bottom-start",
    strategy: "fixed",
    whileElementsMounted: autoUpdate,
    middleware: [
      shift({ padding: 8, crossAxis: true }),
      size({
        padding: 8,
        apply({ elements }) {
          Object.assign(elements.floating.style, { maxWidth: "calc(100vw - 16px)", maxHeight: "calc(100dvh - 16px)" });
        }
      })
    ]
  });
  const { setFloating, setPositionReference } = refs;
  const setMenuRef = useCallback(
    (node: HTMLDivElement | null) => {
      menuRef.current = node;
      setFloating(node);
    },
    [setFloating]
  );
  useLayoutEffect(() => {
    const point = descriptor.anchor ?? descriptor.position;
    setPositionReference({ getBoundingClientRect: () => new DOMRect(point.x, point.y, 0, 0) });
  }, [descriptor, setPositionReference]);
  useEffect(() => {
    menuRef.current?.querySelector<HTMLElement>("button:not([disabled]), input:not([disabled])")?.focus();
    const outside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (descriptor.toggles && descriptor.trigger?.contains(target)) return;
      if (!menuRef.current?.contains(target) && ![...overlays].some((node) => node.contains(target))) onClose();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      onClose();
      window.setTimeout(() => descriptor.trigger?.focus(), 0);
    };
    document.addEventListener("pointerdown", outside);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("keydown", escape);
    };
  }, [descriptor, onClose, overlays, isPositioned]);
  const moveMenuFocus = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Tab") {
      event.preventDefault();
      onClose();
      descriptor.trigger?.focus();
      return;
    }
    const next = nextMenuItem(event.currentTarget, document.activeElement, event.key);
    if (!next) return;
    event.preventDefault();
    next.focus();
  };
  return createPortal(
    <MenuOverlays.Provider value={overlays}>
      <div
        ref={setMenuRef}
        className="context-menu sidebar-context-menu"
        role={role}
        aria-label={label}
        onKeyDown={role === "menu" ? moveMenuFocus : undefined}
        style={{ ...floatingStyles, visibility: isPositioned ? undefined : "hidden" }}
      >
        {children}
      </div>
    </MenuOverlays.Provider>,
    document.fullscreenElement ?? document.body
  );
}
