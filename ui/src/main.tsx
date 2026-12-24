import "./theme.css";
import "./app.css";
import { createRoot } from "react-dom/client";
import { App } from "./app.tsx";
import { ahead } from "./service/ahead.ts";
import { start } from "./state/studio.ts";

const started = start();
// Or the texts change their shape once people already read them.
await Promise.allSettled([...document.fonts].map((it) => it.load()));
const root = document.getElementById("root");
if (root) createRoot(root).render(<App />);
await started;
ahead.newest();
