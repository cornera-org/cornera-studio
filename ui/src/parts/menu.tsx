import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { create } from "zustand";

export type MenuItem =
  | { text: string; do: () => void; key?: string; off?: boolean; colour?: string }
  | { title: string }
  | "line";

const useMenu = create<{ at: [number, number]; items: MenuItem[] } | { items: null }>(() => ({
  items: null,
}));

/** Opens a menu at a place, or under what was pressed. */
export function openMenu(at: { clientX: number; clientY: number } | Element, items: MenuItem[]) {
  const box = at instanceof Element ? at.getBoundingClientRect() : null;
  const place: [number, number] =
    at instanceof Element ? [box?.left ?? 0, (box?.bottom ?? 0) + 4] : [at.clientX, at.clientY];
  useMenu.setState({ at: place, items });
}

function closeMenu() {
  useMenu.setState({ items: null });
}

export function MenuLayer() {
  const menu = useMenu();
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<[number, number]>([0, 0]);

  useLayoutEffect(() => {
    if (!menu.items || !box.current) return;
    const { width, height } = box.current.getBoundingClientRect();
    setPlace([
      Math.max(6, Math.min(menu.at[0], window.innerWidth - width - 6)),
      Math.max(6, Math.min(menu.at[1], window.innerHeight - height - 6)),
    ]);
    box.current.querySelector("button")?.focus();
  }, [menu]);

  useEffect(() => {
    if (!menu.items) return;
    const outside = (event: Event) => {
      if (!box.current?.contains(event.target as Element)) closeMenu();
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("blur", closeMenu);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("blur", closeMenu);
    };
  }, [menu]);

  if (!menu.items) return null;

  const move = (step: number) => {
    const buttons = [...(box.current?.querySelectorAll("button:enabled") ?? [])] as HTMLElement[];
    const now = buttons.indexOf(document.activeElement as HTMLElement);
    buttons[(now + step + buttons.length) % buttons.length]?.focus();
  };
  const key = (event: React.KeyboardEvent) => {
    event.stopPropagation();
    if (event.key === "Escape") closeMenu();
    else if (event.key === "ArrowDown") move(1);
    else if (event.key === "ArrowUp") move(-1);
    else return;
    event.preventDefault();
  };
  const seen = new Map<string, number>();
  const unique = (name: string) => {
    seen.set(name, (seen.get(name) ?? 0) + 1);
    return `${name}/${seen.get(name)}`;
  };
  return (
    <div
      ref={box}
      className="menu"
      role="menu"
      tabIndex={-1}
      style={{ left: place[0], top: place[1] }}
      onKeyDown={key}
    >
      {menu.items.map((item) => {
        if (item === "line") return <hr key={unique("line")} />;
        if ("title" in item) {
          return (
            <div key={unique(item.title)} className="label">
              {item.title}
            </div>
          );
        }
        return (
          <button
            key={unique(item.text)}
            type="button"
            role="menuitem"
            disabled={item.off}
            style={{ color: item.colour }}
            onClick={() => {
              closeMenu();
              item.do();
            }}
          >
            {item.text}
            {item.key && <kbd>{item.key}</kbd>}
          </button>
        );
      })}
    </div>
  );
}

/** A window over the others, closed with Escape or beside it. */
export function Dialog({
  title,
  children,
  onClose,
  className = "dialog",
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  className?: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    const first = box.current?.querySelector<HTMLElement>("[autofocus], input, .button.main");
    if (first?.closest(".wide-dialog") && first.tagName !== "INPUT") {
      box.current?.focus();
    } else {
      first?.focus();
    }
    return () => before?.focus();
  }, []);
  return (
    <div
      className="shade"
      role="presentation"
      onPointerDown={(event) => event.target === event.currentTarget && onClose()}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === "Escape") onClose();
      }}
    >
      <div
        ref={box}
        className={className}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        tabIndex={-1}
      >
        <h2>{title}</h2>
        {children}
      </div>
    </div>
  );
}
