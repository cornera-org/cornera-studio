// Writes the notices of everything that is built into the program, which their
// licences ask for: node tools/notices.mjs <file> [crate] [target]

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = join(import.meta.dirname, "..");
const [file, program = "cornera-studio", target] = process.argv.slice(2);

/** Crates that the program needs to run, on any system or that one. Not the ones to build or test it. */
function crates() {
  const only = target ? ["--filter-platform", target] : [];
  const text = execFileSync("cargo", ["metadata", "--format-version", "1", "--locked", ...only], {
    cwd: root,
    maxBuffer: 1 << 28,
    stdio: ["ignore", "pipe", "inherit"],
  });
  const { packages, resolve } = JSON.parse(text);
  const nodes = new Map(resolve.nodes.map((it) => [it.id, it]));
  const wanted = new Set(packages.filter((it) => it.name === program).map((it) => it.id));
  for (const id of wanted) {
    for (const { pkg, dep_kinds } of nodes.get(id).deps) {
      if (dep_kinds.some((it) => it.kind === null)) wanted.add(pkg);
    }
  }
  return packages
    .filter((it) => wanted.has(it.id) && it.source)
    .map((it) => ({ ...it, folder: dirname(it.manifest_path) }));
}

function modules() {
  const lock = JSON.parse(readFileSync(join(root, "ui/package-lock.json"), "utf8"));
  return Object.entries(lock.packages)
    .filter(([path, it]) => path && !it.dev && !it.optional)
    .map(([path]) => {
      const folder = join(root, "ui", path);
      const about = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
      return { ...about, repository: about.repository?.url ?? about.repository, folder };
    });
}

const texts = new Map();
const without = [];
for (const it of [...crates(), ...modules()]) {
  const name = `${it.name} ${it.version}`;
  const files = readdirSync(it.folder, { withFileTypes: true })
    .filter((file) => file.isFile() && /^(licen[cs]e|copying|copyright|notice|unlicense)/i.test(file.name))
    .map((file) => readFileSync(join(it.folder, file.name), "utf8").replaceAll("\r", "").trim());
  for (const text of files) texts.set(text, [...(texts.get(text) ?? []), name]);
  if (files.length === 0) {
    without.push([name, it.license, it.authors?.join(", "), it.repository].filter(Boolean).join(" · "));
  }
}

const line = "=".repeat(80);
const parts = [
  "Cornera Studio is under the GPL, version 3 or later: see LICENSE.txt. Its code:\nhttps://github.com/cornera-org/studio",
  "It is made with the following software, fonts and data.",
  "The line of the example's circuit: © OpenStreetMap contributors, ODbL,\nhttps://www.openstreetmap.org/copyright",
  ...(without.length ? [`Without a notice of their own:\n\n${without.sort().join("\n")}`] : []),
  ...[...texts].map(([text, names]) => `${names.sort().join(", ")}\n\n${text}`),
];
if (!existsSync(dirname(file))) mkdirSync(dirname(file), { recursive: true });
writeFileSync(file, `${parts.join(`\n\n${line}\n\n`)}\n`);
console.log(`${texts.size} notices, ${without.length} without one`);
