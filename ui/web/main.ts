/** Studio as a page, without the app. */

import program from "../../target/wasm32-wasip1/release/studio_web.wasm?url";
import { dictionaries, systemLanguage } from "../src/i18n/index.ts";
import { runWith } from "../src/service/client.ts";
import { notify, text, useStudio } from "../src/state/studio.ts";
import { page } from "./host.ts";

const wait = document.getElementById("wait");
let forgets = false;

runWith(
  page(program, (what) => {
    // The language that somebody chose is in what cannot be read yet.
    if (what === "forgets") forgets = true;
    else if (wait) wait.textContent = dictionaries[systemLanguage()].browser[what];
  }),
);

const stop = useStudio.subscribe(({ ready }) => {
  if (!ready) return;
  stop();
  wait?.remove();
  if (forgets) notify(text().browser.forgets, true);
});

await import("../src/main.tsx");

// It also opens without a network from now on, unless the browser refuses that.
if (import.meta.env.PROD) {
  try {
    await navigator.serviceWorker?.register("offline.js");
  } catch {}
}
