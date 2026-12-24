import type { SessionInfo } from "../service/types.ts";
import { languageOf, text, useStudio } from "../state/studio.ts";

const dateOf = (when: number | string) => new Date(typeof when === "number" ? when * 1000 : when);

/** 24 Dec 2026. */
export function dayText(when: number | string): string {
  const options = { day: "numeric", month: "short", year: "numeric" } as const;
  return dateOf(when).toLocaleDateString(languageOf(useStudio.getState()), options);
}

export function clockText(when: number): string {
  const options = { hour: "2-digit", minute: "2-digit" } as const;
  return dateOf(when).toLocaleTimeString(languageOf(useStudio.getState()), options);
}

export function trackName(id: string | null | undefined): string {
  const words = text();
  if (!id) return words.library.noTrack;
  return useStudio.getState().tracks[id]?.name || words.tracks.unnamed;
}

/** What people called it, or else where it was. */
export function sessionTitle(session: SessionInfo): string {
  return session.name || trackName(session.track);
}
