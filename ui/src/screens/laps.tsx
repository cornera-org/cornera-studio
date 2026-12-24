import { useEffect } from "react";
import { lapTime, signed } from "../i18n/format.ts";
import { addTile, configureTile } from "../layout/edit.ts";
import { tiles } from "../layout/tree.ts";
import { useTileDrag, Workbench } from "../layout/workbench.tsx";
import { choose } from "../parts/chooser.tsx";
import { Icon } from "../parts/icons.tsx";
import { openMenu } from "../parts/menu.tsx";
import { lapColour } from "../plot/colours.ts";
import { ahead } from "../service/ahead.ts";
import { ask, saveAs } from "../service/client.ts";
import type { SessionInfo } from "../service/types.ts";
import { bestLap, duration, type LapRef, sameLap } from "../state/laps.ts";
import {
  attempt,
  currentWorkbook,
  load,
  show,
  text,
  toggleLap,
  useStudio,
  useText,
} from "../state/studio.ts";
import { channelChoices } from "../tiles/channels.ts";
import { useLaps } from "../tiles/hooks.ts";
import { type KindName, kindNames, kindOf } from "../tiles/registry.ts";
import { dayText, sessionTitle } from "./names.ts";

export async function exportCsv(lap: LapRef) {
  const path = await saveAs(`${lap.session}-${lap.lap}.csv`);
  if (!path) return;
  const channels = channelChoices(false).map((it): [string, string] => [it.id, it.text]);
  await attempt(ask({ do: "export_csv", id: lap.session, lap: lap.lap, channels, path }));
}

/** The best lap of every session on the same track, to compare with. */
export async function chooseReference() {
  const { sessions, session } = useStudio.getState();
  const track = session && sessions[session]?.track;
  const words = text();
  const others = Object.values(sessions).filter((it) => it.track === track && it.laps.length > 0);
  const best = (it: SessionInfo) => Math.min(...it.laps);
  const choices = others
    .sort((a, b) => best(a) - best(b))
    .map((it) => ({
      id: it.id,
      text: `${lapTime(best(it))}  ${sessionTitle(it)}`,
      hint: dayText(it.created),
    }));
  const id = await choose(words.laps.compareWith, choices);
  if (!id) return;
  const detail = await attempt(load(id));
  const lap = bestLap(detail);
  if (lap !== null) useStudio.setState({ reference: { session: id, lap } });
}

function LapPanel() {
  const words = useText();
  const session = useStudio((state) => (state.session ? state.sessions[state.session] : undefined));
  const detail = useStudio((state) => (state.session ? state.details[state.session] : undefined));
  const reference = useStudio((state) => state.reference);
  const chosen = useStudio((state) => state.laps);
  const shown = useLaps();
  if (!session) return null;
  const best = bestLap(detail);
  const bestTime = detail?.laps.find((it) => it.number === best);
  const other = reference && reference.session !== session.id;
  const whole: LapRef = { session: session.id, lap: 0 };
  return (
    <aside className="panel">
      <div>
        <h2>{sessionTitle(session)}</h2>
        <p className="quiet">{dayText(session.created)}</p>
      </div>
      <div className="laplist">
        <button
          type="button"
          aria-pressed={chosen.some((it) => sameLap(it, whole))}
          onClick={() => show([whole])}
        >
          <i className="mark" />
          <span style={{ gridColumn: "span 2" }}>{words.laps.whole}</span>
          <span className="off">{lapTime(session.duration, 0)}</span>
        </button>
        {detail?.laps.map((lap) => {
          const ref = { session: session.id, lap: lap.number };
          const on = shown.find((it) => sameLap(it, ref));
          const colour = on && `var(--${lapColour(on.colour)})`;
          const off = bestTime ? duration(lap) - duration(bestTime) : 0;
          return (
            <button
              key={lap.number}
              type="button"
              aria-pressed={on !== undefined}
              onPointerEnter={() => ahead.lap(ref)}
              // One lap against the reference is what people want most. The
              // mark, or Ctrl, adds one more.
              onClick={(event) => {
                const more = event.ctrlKey || event.metaKey || event.shiftKey;
                const mark = (event.target as Element).classList.contains("mark");
                if (more || mark) toggleLap(ref);
                else show([ref]);
              }}
              onContextMenu={(event) => {
                event.preventDefault();
                openMenu(event, [
                  {
                    text: words.laps.useAsReference,
                    do: () => useStudio.setState({ reference: ref }),
                  },
                  { text: words.laps.exportCsv, do: () => void exportCsv(ref) },
                ]);
              }}
            >
              <i className="mark" style={{ background: colour, borderColor: colour }} />
              <span className="off">{lap.number}</span>
              <span style={{ color: lap.number === best ? "var(--lap-0)" : undefined }}>
                {lapTime(duration(lap))}
              </span>
              <span className="off">{lap.number === best ? words.laps.best : signed(off, 2)}</span>
            </button>
          );
        })}
      </div>
      <div className="field">
        <span>{words.laps.compareWith}</span>
        <button
          type="button"
          className="button"
          onClick={(event) =>
            openMenu(event.currentTarget, [
              {
                text: words.laps.sessionBest,
                do: () => useStudio.setState({ reference: null }),
              },
              { text: `${words.laps.otherSessions}…`, do: () => void chooseReference() },
            ])
          }
        >
          {reference
            ? `${other ? `${dayText(reference.session.slice(0, 10))} · ` : ""}${words.common.lap} ${reference.lap}`
            : words.laps.sessionBest}
          <Icon name="down" size={13} />
        </button>
      </div>
    </aside>
  );
}

function KindButton({ name }: { name: KindName }) {
  const words = useText();
  const drag = useTileDrag({ kind: name });
  const icon = kindOf(name)?.icon;
  return (
    <button
      type="button"
      className="button"
      style={{ justifyContent: "flex-start", touchAction: "none" }}
      {...drag.handlers}
      onClick={() => !drag.wasDragged() && addTile(name)}
    >
      {icon && <Icon name={icon} size={16} />} {words.tiles[name]}
    </button>
  );
}

function EditPanel() {
  const words = useText();
  const selected = useStudio((state) => {
    const { sheets } = currentWorkbook(state);
    const sheet = sheets.find((it) => it.id === state.sheet) ?? sheets[0];
    return tiles(sheet?.layout ?? null).find((it) => it.id === state.selected);
  });
  const kind = selected && kindOf(selected.type);
  return (
    <aside className="panel">
      <span className="label">{words.layout.addTile}</span>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 6 }}>
        {kindNames.map((it) => (
          <KindButton key={it} name={it} />
        ))}
      </div>
      {selected && kind ? (
        <>
          <span className="label">{words.tiles[selected.type as KindName]}</span>
          {kind.Options && (
            <kind.Options
              key={selected.id}
              settings={selected.settings}
              configure={(change) => configureTile(selected.id, change)}
            />
          )}
        </>
      ) : (
        <p className="quiet">{words.layout.selectHint}</p>
      )}
    </aside>
  );
}

export function LapsScreen() {
  const words = useText();
  const session = useStudio((state) => state.session);
  const loaded = useStudio((state) => (session ? state.details[session] !== undefined : false));
  const editing = useStudio((state) => state.editing);
  const layout = useStudio((state) => {
    const { sheets } = currentWorkbook(state);
    return (sheets.find((it) => it.id === state.sheet) ?? sheets[0])?.layout ?? null;
  });
  useEffect(() => ahead.watch(), []);
  if (!session) {
    return (
      <div className="empty">
        <span>{words.laps.choose}</span>
        <button
          type="button"
          className="button main"
          onClick={() => useStudio.setState({ screen: "library" })}
        >
          {words.screens.library}
        </button>
      </div>
    );
  }
  return (
    <div className={editing ? "laps editing" : "laps"}>
      {!editing && <LapPanel />}
      {loaded ? <Workbench layout={layout} /> : <div />}
      {editing && <EditPanel />}
    </div>
  );
}
