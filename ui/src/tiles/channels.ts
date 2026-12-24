import { channelName } from "../i18n/index.ts";
import { type Choice, choose } from "../parts/chooser.tsx";
import { DELTA } from "../service/lines.ts";
import { languageOf, shownLaps, text, useStudio } from "../state/studio.ts";

/** Every channel of the laps on the screen, by name. */
export function channelChoices(withDelta: boolean): Choice[] {
  const state = useStudio.getState();
  const language = languageOf(state);
  const found = new Map<string, Choice>();
  for (const { session } of shownLaps(state)) {
    for (const { id, name, unit } of state.details[session]?.channels ?? []) {
      if (!found.has(id)) {
        found.set(id, { id, text: channelName(state.catalog, id, language, name), hint: unit });
      }
    }
  }
  const all = [...found.values()].sort((a, b) => a.text.localeCompare(b.text));
  return withDelta ? [{ id: DELTA, text: text(state).tile.delta, hint: "s" }, ...all] : all;
}

export function chooseChannel(withDelta = false): Promise<string | null> {
  return choose(text().tile.addChannel, channelChoices(withDelta));
}
