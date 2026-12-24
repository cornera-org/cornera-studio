import { currentWorkbook, saveWorkbook, text, useStudio } from "../state/studio.ts";
import { defaultWorkbook, type Sheet, type Workbook } from "../state/workbook.ts";
import { kindOf } from "../tiles/registry.ts";
import { configure, insert, type Node, newId, remove, type Side, tile, tiles } from "./tree.ts";

/** Changes to workbooks, each of which can be taken back. */

const LONGEST = 50;
const past: Workbook[] = [];

const now = () => currentWorkbook(useStudio.getState());

export function currentSheet(): Sheet | undefined {
  const { sheet } = useStudio.getState();
  const { sheets } = now();
  return sheets.find((it) => it.id === sheet) ?? sheets[0];
}

function change(next: Workbook) {
  past.push(now());
  if (past.length > LONGEST) past.shift();
  saveWorkbook(next);
}

export function undo() {
  const before = past.pop();
  if (!before) return;
  saveWorkbook(before);
  if (!before.sheets.some((it) => it.id === useStudio.getState().sheet)) {
    useStudio.setState({ sheet: before.sheets[0]?.id ?? "" });
  }
}

export function setLayout(layout: Node | null) {
  const sheet = currentSheet();
  if (!sheet) return;
  const book = now();
  change({ ...book, sheets: book.sheets.map((it) => (it === sheet ? { ...it, layout } : it)) });
}

export function configureTile(id: string, settings: Record<string, unknown>) {
  const layout = currentSheet()?.layout;
  if (layout) setLayout(configure(layout, id, settings));
}

/** Adds a tile beside the selected one, on its longer side. */
export function addTile(kind: string, target?: { id: string; side: Side }) {
  const settings = kindOf(kind)?.settings;
  if (!settings) return;
  const layout = currentSheet()?.layout ?? null;
  const added = tile(kind, settings);
  const { selected } = useStudio.getState();
  const all = tiles(layout);
  const beside = all.find((it) => it.id === selected) ?? all.at(-1);
  const box = document.querySelector(`[data-tile="${beside?.id}"]`);
  const wide = !box || box.clientWidth > box.clientHeight;
  const at = target ?? { id: beside?.id ?? "", side: wide ? "right" : "bottom" };
  setLayout(insert(layout, at.id, at.side, added));
  useStudio.setState({ selected: added.id });
}

export function removeTile(id: string) {
  const layout = currentSheet()?.layout;
  if (layout) setLayout(remove(layout, id));
}

export function addSheet(copy?: Sheet) {
  const book = now();
  const names = text();
  const id = newId();
  const sheet = copy
    ? { ...copy, id, name: `${names.workbook.duplicate} ${copy.name}` }
    : { id, name: names.sheets.new, layout: null };
  change({ ...book, sheets: [...book.sheets, sheet] });
  useStudio.setState({ sheet: id, editing: true, selected: null });
}

export function renameSheet(id: string, name: string) {
  const book = now();
  change({ ...book, sheets: book.sheets.map((it) => (it.id === id ? { ...it, name } : it)) });
}

export function moveSheet(id: string, by: 1 | -1) {
  const book = now();
  const sheets = [...book.sheets];
  const at = sheets.findIndex((it) => it.id === id);
  if (sheets[at] && sheets[at + by]) {
    sheets.splice(at + by, 0, ...sheets.splice(at, 1));
    change({ ...book, sheets });
  }
}

export function deleteSheet(id: string) {
  const book = now();
  const sheets = book.sheets.filter((it) => it.id !== id);
  if (sheets.length === 0) return;
  change({ ...book, sheets });
  if (useStudio.getState().sheet === id) useStudio.setState({ sheet: sheets[0]?.id ?? "" });
}

export function restoreDefault() {
  const book = now();
  const { sheets } = defaultWorkbook(text());
  change({ ...book, sheets });
  useStudio.setState({ sheet: sheets[0]?.id ?? "" });
}
