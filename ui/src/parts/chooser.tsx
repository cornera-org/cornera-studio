import { useEffect, useMemo, useRef, useState } from "react";
import { create } from "zustand";
import { useText } from "../state/studio.ts";
import { Icon } from "./icons.tsx";

export interface Choice {
  id: string;
  text: string;
  /** What kind of thing it is, or its unit. */
  hint?: string;
  key?: string;
}

/** The choices that have every word of the search, the best ones first. */
export function search<T extends Choice>(choices: T[], query: string): T[] {
  const plain = (it: string) => it.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const words = plain(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return choices;
  const rated = choices.flatMap((choice) => {
    const text = plain(choice.text);
    const all = `${text} ${plain(choice.hint ?? "")} ${plain(choice.id)}`;
    if (!words.every((it) => all.includes(it))) return [];
    const first = words[0] ?? "";
    const place = text.startsWith(first) ? 0 : text.includes(` ${first}`) ? 1 : 2;
    // What it is called counts more than what is written behind it.
    const rank = place + (words.every((it) => text.includes(it)) ? 0 : 3);
    return [{ choice, rank }];
  });
  return rated.sort((a, b) => a.rank - b.rank).map((it) => it.choice);
}

/** More than this nobody scrolls through. */
const MOST = 60;

interface Asked {
  title: string;
  choices: Choice[];
  answer: (id: string | null) => void;
}

const useAsked = create<{ asked: Asked | null }>(() => ({ asked: null }));

/** Lets people search for one of many things. Nothing if they gave up. */
export function choose(title: string, choices: Choice[]): Promise<string | null> {
  useAsked.getState().asked?.answer(null);
  return new Promise((resolve) => {
    const answer = (id: string | null) => {
      useAsked.setState({ asked: null });
      resolve(id);
    };
    useAsked.setState({ asked: { title, choices, answer } });
  });
}

export function isChoosing() {
  return useAsked.getState().asked !== null;
}

export function closeChooser() {
  useAsked.getState().asked?.answer(null);
}

function List({ asked }: { asked: Asked }) {
  const text = useText();
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLUListElement>(null);
  const found = useMemo(() => search(asked.choices, query).slice(0, MOST), [asked, query]);
  useEffect(() => {
    list.current?.children[at]?.scrollIntoView({ block: "nearest" });
  }, [at]);
  const key = (event: React.KeyboardEvent) => {
    event.stopPropagation();
    const count = Math.max(1, found.length);
    if (event.key === "ArrowDown") setAt((at + 1) % count);
    else if (event.key === "ArrowUp") setAt((at + count - 1) % count);
    else if (event.key === "Enter") asked.answer(found[at]?.id ?? null);
    else if (event.key === "Escape") asked.answer(null);
    else return;
    event.preventDefault();
  };
  return (
    <div
      className="shade"
      role="presentation"
      onPointerDown={(event) => event.target === event.currentTarget && asked.answer(null)}
    >
      <div className="palette" role="dialog" aria-modal="true" aria-label={asked.title}>
        <div className="palette-head">
          <Icon name="search" size={16} />
          <input
            // biome-ignore lint/a11y/noAutofocus: people opened it to type
            autoFocus
            value={query}
            placeholder={asked.title}
            aria-label={asked.title}
            onChange={(event) => {
              setQuery(event.target.value);
              setAt(0);
            }}
            onKeyDown={key}
          />
          <kbd>Esc</kbd>
        </div>
        {/* The search field keeps the focus, and its keys move through the list. */}
        <ul ref={list} role="listbox" aria-label={asked.title}>
          {found.map((it, index) => (
            // biome-ignore lint/a11y/useKeyWithClickEvents: the search field has the keys
            <li
              key={it.id}
              role="option"
              tabIndex={-1}
              aria-selected={index === at}
              onPointerMove={() => setAt(index)}
              onClick={() => asked.answer(it.id)}
            >
              <span>{it.text}</span>
              {it.hint && <span className="quiet">{it.hint}</span>}
              {it.key && <kbd>{it.key}</kbd>}
            </li>
          ))}
          {found.length === 0 && <li className="quiet">{text.palette.nothing}</li>}
        </ul>
      </div>
    </div>
  );
}

export function ChooserLayer() {
  const { asked } = useAsked();
  return asked && <List asked={asked} />;
}
