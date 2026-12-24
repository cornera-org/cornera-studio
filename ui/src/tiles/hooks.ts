import { useEffect, useMemo, useState } from "react";
import { decimalsFor } from "../i18n/format.ts";
import { channelName } from "../i18n/index.ts";
import type { Line } from "../plot/line.ts";
import { useSignal } from "../plot/signal.ts";
import { ask } from "../service/client.ts";
import { DELTA, lineOf, onLines } from "../service/lines.ts";
import type { ReplyTo } from "../service/replies.ts";
import type { Request, Style } from "../service/types.ts";
import type { Axis, ShownLap } from "../state/laps.ts";
import {
  findChannel,
  languageOf,
  revision,
  type Studio,
  shownAxis,
  shownLaps,
  text,
  useStudio,
} from "../state/studio.ts";

export function useLaps(): ShownLap[] {
  return useStudio(shownLaps);
}

export function useAxis(): Axis {
  return useStudio(shownAxis);
}

/** The lap that is looked at, and the one it is compared with. */
export function usePair(): { own: ShownLap | undefined; reference: ShownLap | undefined } {
  const laps = useLaps();
  const reference = laps.find((it) => it.colour === 0);
  const own = laps.find((it) => it.colour !== 0);
  return { own: own ?? reference, reference: own && reference };
}

export interface ChannelLook {
  id: string;
  name: string;
  unit: string;
  decimals: number;
  step: boolean;
  min: number | undefined;
  max: number | undefined;
  /** Any of the laps on the screen has it. */
  there: boolean;
}

export function lookOf(state: Studio, id: string): ChannelLook {
  const words = text(state);
  if (id === DELTA) {
    return {
      id,
      name: words.tile.delta,
      unit: "s",
      decimals: 3,
      step: false,
      min: undefined,
      max: undefined,
      there: shownLaps(state).length > 1,
    };
  }
  const channel = findChannel(state, id);
  const style: Style | undefined = state.catalog.channels[id];
  const span = channel?.max != null && channel.min != null ? channel.max - channel.min : 0;
  return {
    id,
    name: channelName(state.catalog, id, languageOf(state), channel?.name),
    unit: channel?.unit ?? style?.unit ?? "",
    decimals: style?.decimals ?? decimalsFor(span),
    step: channel?.step ?? false,
    min: style?.min ?? undefined,
    max: style?.max ?? undefined,
    there: channel !== undefined,
  };
}

/** What a channel is called, and how its values are written. */
export function useLook(id: string): ChannelLook {
  const key = useStudio((state) => JSON.stringify(lookOf(state, id)));
  return useMemo(() => JSON.parse(key) as ChannelLook, [key]);
}

export function useLooks(ids: string[]): ChannelLook[] {
  const wanted = JSON.stringify(ids);
  const key = useStudio((state) =>
    JSON.stringify((JSON.parse(wanted) as string[]).map((it) => lookOf(state, it))),
  );
  return useMemo(() => JSON.parse(key) as ChannelLook[], [key]);
}

/** Lines of the laps on the screen: a list of laps for each channel. Comes
 * again when one arrives. */
export function useLines(
  laps: ShownLap[],
  axis: Axis,
  channels: string[],
): (Line | null | undefined)[][] {
  const [arrived, setArrived] = useState(0);
  const now = useSignal(revision);
  const wanted = JSON.stringify(channels);
  // biome-ignore lint/correctness/useExhaustiveDependencies: lines come and go with these two
  const lines = useMemo(() => {
    const reference = laps.find((it) => it.colour === 0);
    return (JSON.parse(wanted) as string[]).map((channel) =>
      laps.map((lap) =>
        channel === DELTA && lap === reference
          ? null
          : lineOf(lap, axis, channel, reference ?? laps[0]),
      ),
    );
  }, [laps, axis, wanted, arrived, now]);
  const waiting = lines.some((it) => it.includes(undefined));
  useEffect(() => {
    if (waiting) return onLines(() => setArrived((it) => it + 1));
  }, [waiting]);
  return lines;
}

/** Asks the service some questions, again whenever they change. The last
 * answers stay until the next ones are there. */
export function useAnswers<R extends Request>(requests: R[]): (ReplyTo<R> | null)[] {
  const [answers, setAnswers] = useState<(ReplyTo<R> | null)[]>([]);
  const now = useSignal(revision);
  const key = JSON.stringify(requests);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new revision has other answers
  useEffect(() => {
    let current = true;
    const asked = (JSON.parse(key) as R[]).map((it) => ask(it).catch(() => null));
    void Promise.all(asked).then((it) => current && setAnswers(it));
    return () => {
      current = false;
    };
  }, [key, now]);
  return answers;
}

export function useAnswer<R extends Request>(request: R | null): ReplyTo<R> | null {
  return useAnswers(request ? [request] : [])[0] ?? null;
}
