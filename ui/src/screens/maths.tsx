import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { hasOverlay, typing } from "../commands.ts";
import { decimalsFor, number } from "../i18n/format.ts";
import { problemText } from "../i18n/index.ts";
import { newId } from "../layout/tree.ts";
import { askSure, askText } from "../parts/ask.tsx";
import { NumberInput, TextInput } from "../parts/fields.tsx";
import { Icon } from "../parts/icons.tsx";
import { MAC } from "../parts/shortcuts.tsx";
import { colours, FONT, lapColour } from "../plot/colours.ts";
import { trace } from "../plot/draw.ts";
import { niceRange } from "../plot/scale.ts";
import { type Paint, Surface } from "../plot/surface.tsx";
import { ask, reasonOf } from "../service/client.ts";
import type { ChannelInfo, Constant, Formula, Mistake, Vehicle } from "../service/types.ts";
import {
  deleteVehicle,
  saveFormulas,
  saveVehicle,
  shownLaps,
  text,
  useStudio,
  useText,
} from "../state/studio.ts";
import { useAxis, useLaps, useLines } from "../tiles/hooks.ts";

/** What formulas can be called: how other formulas write it. */
export function formulaName(name: string): string {
  const plain = name.trim().toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
  const slug = plain.replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "");
  return /^\d/.test(slug) ? `x_${slug}` : slug;
}

type Verdict = { good: ChannelInfo } | { mistake: Mistake } | { other: string } | null;

function useVerdict(session: string | null, name: string, formula: string): Verdict {
  const [verdict, setVerdict] = useState<Verdict>(null);
  useEffect(() => {
    if (!session) return;
    let current = true;
    const check = async () => {
      let found: Verdict;
      try {
        found = { good: await ask({ do: "check_formula", id: session, name, text: formula }) };
      } catch (error) {
        const reason = reasonOf(error);
        found = reason.kind === "formula" ? { mistake: reason.detail } : { other: reason.kind };
      }
      if (current) setVerdict(found);
    };
    const timer = window.setTimeout(() => void check(), 180);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [session, name, formula]);
  return verdict;
}

/** The formula over the laps on the screen, as people write it. */
function Preview({ formula, unit }: { formula: string; unit: string }) {
  const laps = useLaps();
  const axis = useAxis();
  const [lines] = useLines(laps, axis, [`=${formula}`]);
  const paint = useCallback<Paint>(
    (context, width, height) => {
      const theme = colours.get();
      const there = (lines ?? []).flatMap((it) => it ?? []);
      if (there.length === 0) return;
      const [low, high] = niceRange(
        Math.min(...there.map((it) => it.min)),
        Math.max(...there.map((it) => it.max)),
      );
      const to = Math.max(...there.map((it) => it.length));
      const area = { x: 0, y: 8, width, height: height - 16, from: 0, to, low, high };
      if (low < 0 && high > 0) {
        context.fillStyle = theme.line;
        context.fillRect(0, area.y + (high / (high - low)) * area.height, width, 1);
      }
      lines?.forEach((line, index) => {
        if (!line) return;
        context.beginPath();
        trace(context, line, area);
        context.strokeStyle = theme[lapColour(laps[index]?.colour ?? 0)];
        context.lineWidth = 1.6;
        context.stroke();
      });
      const decimals = decimalsFor(high - low);
      context.font = FONT;
      context.fillStyle = theme.muted;
      context.textBaseline = "top";
      context.fillText(`${number(high, decimals)} ${unit}`, 10, 10);
      context.textBaseline = "bottom";
      context.fillText(`${number(low, decimals)} ${unit}`, 10, height - 10);
    },
    [lines, laps, unit],
  );
  return <Surface paint={paint} />;
}

function Editor({ formula }: { formula: Formula }) {
  const words = useText();
  const functions = useStudio((state) => state.functions);
  const shown = useStudio(shownLaps);
  const session = shown[0]?.session ?? null;
  const [draft, setDraft] = useState(formula.text);
  const [name, setName] = useState(formula.name);
  const field = useRef<HTMLTextAreaElement>(null);
  const verdict = useVerdict(session, formulaName(name), draft);
  const changed = draft !== formula.text || formulaName(name) !== formula.name;

  const save = async () => {
    const { formulas } = useStudio.getState();
    const next = { name: formulaName(name) || formula.name, text: draft };
    await saveFormulas(formulas.map((it) => (it.name === formula.name ? next : it)));
    chosenFormula = next.name;
  };
  const insert = (function_: string) => {
    const area = field.current;
    if (!area) return;
    const { selectionStart: from, selectionEnd: to } = area;
    const inside = draft.slice(from, to);
    setDraft(`${draft.slice(0, from)}${function_}(${inside})${draft.slice(to)}`);
    requestAnimationFrame(() => {
      area.focus();
      const caret = from + function_.length + 1 + inside.length;
      area.setSelectionRange(caret, caret);
    });
  };
  const show = (at: number) => {
    field.current?.focus();
    const word = /^[\w.]+/.exec(draft.slice(at))?.[0].length ?? 1;
    field.current?.setSelectionRange(at, at + word);
  };
  const message = () => {
    if (!session) return <span className="quiet">{words.maths.noSession}</span>;
    if (!verdict) return <span>&nbsp;</span>;
    if ("good" in verdict) {
      const { min, max, unit } = verdict.good;
      const decimals = decimalsFor((max ?? 0) - (min ?? 0));
      return (
        <span className="good">
          {words.maths.works}: {number(min, decimals)} … {number(max, decimals)} {unit}
        </span>
      );
    }
    if ("other" in verdict) return <span className="bad">{verdict.other}</span>;
    const { mistake } = verdict;
    const line = draft.slice(0, mistake.at).split("\n").length;
    return (
      <button type="button" className="button bad" onClick={() => show(mistake.at)}>
        {draft.includes("\n") && `${line}: `}
        {problemText(mistake.problem, words)}
      </button>
    );
  };
  return (
    <section className="panel">
      <div className="surface-card wide">
        <div className="row">
          <input
            className="input figure"
            style={{ width: 260 }}
            aria-label={words.common.name}
            value={name}
            onChange={(event) => setName(event.target.value)}
            onKeyDown={(event) => {
              if ((event.ctrlKey || event.metaKey) && event.key === "s") {
                event.preventDefault();
                void save();
              }
            }}
          />
          <span className="grow" />
          <button
            type="button"
            className="button bad"
            onClick={async () => {
              const { formulas } = useStudio.getState();
              const { maths, common } = text();
              if (await askSure(maths.delete, formula.name, common.delete)) {
                await saveFormulas(formulas.filter((it) => it.name !== formula.name));
              }
            }}
          >
            {words.common.delete}
          </button>
          <button
            type="button"
            className="button main"
            disabled={!changed}
            title={`${words.common.save} (${MAC ? "⌘ S" : "Ctrl S"})`}
            onClick={() => void save()}
          >
            {words.common.save}
            {changed && <kbd className="on-accent-kbd">{MAC ? "⌘ S" : "Ctrl S"}</kbd>}
          </button>
        </div>
        <textarea
          ref={field}
          className="input formula"
          spellCheck={false}
          aria-label={words.maths.add}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            event.stopPropagation();
            if ((event.ctrlKey || event.metaKey) && event.key === "s") {
              event.preventDefault();
              void save();
            }
          }}
        />
        <div className="row" style={{ minHeight: "var(--press)" }}>
          {message()}
        </div>
      </div>
      <div className="plotbox wide">
        {verdict && "good" in verdict && <Preview formula={draft} unit={verdict.good.unit} />}
      </div>
      <span className="label">{words.maths.functions}</span>
      <div className="functions wide">
        {functions.map(([it, wanted]) => (
          <button key={it} type="button" title={`${it}(${wanted})`} onClick={() => insert(it)}>
            {it}
          </button>
        ))}
      </div>
    </section>
  );
}

function Constants({ vehicle }: { vehicle: Vehicle }) {
  const words = useText();
  const change = (constants: Constant[]) => void saveVehicle({ ...vehicle, constants });
  const { constants } = vehicle;
  const edit = (index: number, part: Partial<Constant>) =>
    change(constants.map((it, at) => (at === index ? { ...it, ...part } : it)));
  return (
    <section className="panel">
      <div className="surface-card wide">
        <div className="row">
          <TextInput
            value={vehicle.name}
            aria-label={words.common.name}
            onCommit={(name) => void saveVehicle({ ...vehicle, name })}
          />
          <button
            type="button"
            className="button bad"
            onClick={async () => {
              const { common } = text();
              if (await askSure(vehicle.name, common.delete, common.delete)) {
                await deleteVehicle(vehicle.id);
              }
            }}
          >
            {words.common.delete}
          </button>
        </div>
        <p className="quiet">{words.maths.constantsHint}</p>
        <table>
          <thead>
            <tr>
              <th>{words.common.name}</th>
              <th className="left">{words.common.value}</th>
              <th className="left">{words.common.unit}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {constants.map((it, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: names change while people type
              <tr key={index}>
                <td>
                  <TextInput
                    className="input figure"
                    value={it.name}
                    aria-label={words.common.name}
                    onCommit={(name) => edit(index, { name: formulaName(name) || it.name })}
                  />
                </td>
                <td>
                  <NumberInput
                    value={it.value}
                    aria-label={words.common.value}
                    onCommit={(value) => value !== undefined && edit(index, { value })}
                  />
                </td>
                <td>
                  <TextInput
                    value={it.unit}
                    aria-label={words.common.unit}
                    onCommit={(unit) => edit(index, { unit })}
                  />
                </td>
                <td>
                  <button
                    type="button"
                    className="button plain"
                    aria-label={words.common.delete}
                    onClick={() => change(constants.filter((one) => one !== it))}
                  >
                    <Icon name="close" size={14} />
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <div>
          <button
            type="button"
            className="button"
            onClick={() => {
              const name = constants.length === 0 ? "mass" : `constant_${constants.length + 1}`;
              change([
                ...constants,
                { name, value: 200, unit: constants.length === 0 ? "kg" : "" },
              ]);
            }}
          >
            <Icon name="plus" size={14} /> {words.common.add}
          </button>
        </div>
      </div>
    </section>
  );
}

/** Stays when people look at something else in between. */
let chosenFormula: string | null = null;

export function MathsScreen() {
  const words = useText();
  const formulas = useStudio((state) => state.formulas);
  const vehicles = useStudio((state) => state.vehicles);
  const detail = useStudio((state) => (state.session ? state.details[state.session] : undefined));
  const [chosen, setChosen] = useState(chosenFormula);
  const [vehicle, setVehicle] = useState<string | null>(null);
  const missing = useMemo(() => new Set(detail?.mistakes.map(([name]) => name)), [detail]);
  const formula =
    formulas.find((it) => it.name === (chosenFormula ?? chosen)) ?? formulas[0] ?? null;
  const select = useCallback((name: string) => {
    chosenFormula = name;
    setChosen(name);
    setVehicle(null);
  }, []);
  const add = useCallback(async () => {
    const { maths, common } = text();
    const name = formulaName((await askText(maths.add, "", common.add)) ?? "");
    if (!name) return;
    const current = useStudio.getState().formulas;
    if (!current.some((it) => it.name === name)) {
      await saveFormulas([...current, { name, text: "speed" }]);
    }
    select(name);
  }, [select]);
  useEffect(() => {
    const onMathsKey = (event: KeyboardEvent) => {
      if (hasOverlay() || typing(event.target) || event.ctrlKey || event.metaKey || event.altKey) {
        return;
      }
      if (event.key.toLowerCase() === "n") {
        event.preventDefault();
        void add();
      }
    };
    window.addEventListener("keydown", onMathsKey);
    return () => window.removeEventListener("keydown", onMathsKey);
  }, [add]);
  const addVehicle = async () => {
    const { maths, common } = text();
    const name = await askText(maths.newVehicle, "", common.add);
    if (!name) return;
    const id = newId();
    await saveVehicle({ id, name, constants: [] });
    setVehicle(id);
  };
  const shown = vehicles.find((it) => it.id === vehicle);
  return (
    <div className="pair">
      <aside className="panel">
        <div className="list">
          {formulas.map((it) => (
            <button
              key={it.name}
              type="button"
              aria-current={!shown && it === formula}
              onClick={() => select(it.name)}
            >
              <span className="figure">{it.name}</span>
              {missing.has(it.name) && <small>{words.maths.notHere}</small>}
            </button>
          ))}
        </div>
        <button type="button" className="button" onClick={() => void add()}>
          <Icon name="plus" size={14} /> {words.maths.add}
        </button>
        <span className="label">{words.settings.vehicles}</span>
        <div className="list">
          {vehicles.map((it) => (
            <button
              key={it.id}
              type="button"
              aria-current={it === shown}
              onClick={() => setVehicle(it.id)}
            >
              {it.name}
              <small>{it.constants.length}</small>
            </button>
          ))}
        </div>
        <button type="button" className="button" onClick={() => void addVehicle()}>
          <Icon name="plus" size={14} /> {words.maths.newVehicle}
        </button>
      </aside>
      {shown ? (
        <Constants key={shown.id} vehicle={shown} />
      ) : (
        formula && <Editor key={`${formula.name}/${formula.text}`} formula={formula} />
      )}
    </div>
  );
}
