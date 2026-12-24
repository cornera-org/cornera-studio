import { createHash } from "node:crypto";
import { copyFileSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { defineConfig, mergeConfig, type Plugin } from "vite";
import common from "../vite.config.ts";

const here = import.meta.dirname;

/** Tells `offline.js` which files there are. */
function offline(): Plugin {
  return {
    name: "offline",
    apply: "build",
    writeBundle({ dir = "" }) {
      copyFileSync(join(here, "../../app/icons/128x128@2x.png"), join(dir, "icon.png"));
      const files = readdirSync(dir, { recursive: true, withFileTypes: true })
        .filter((it) => it.isFile() && !/\.woff$|^index\.html$/.test(it.name))
        .map((it) =>
          join(it.parentPath, it.name)
            .slice(dir.length + 1)
            .replaceAll("\\", "/"),
        )
        .sort();
      const hash = createHash("sha256");
      for (const it of ["index.html", ...files]) hash.update(readFileSync(join(dir, it)));
      const text = readFileSync(join(here, "offline.js"), "utf8")
        .replace('["__FILES__"]', JSON.stringify(["./", ...files]))
        .replace("__VERSION__", hash.digest("hex").slice(0, 12));
      writeFileSync(join(dir, "offline.js"), text);
    },
  };
}

export default defineConfig(
  mergeConfig(common, {
    root: here,
    // It works in any folder of a server.
    base: "./",
    plugins: [offline()],
    server: { proxy: undefined, fs: { allow: ["../.."] } },
    worker: { format: "es" },
    build: { outDir: "../dist-web", emptyOutDir: true },
  }),
);
