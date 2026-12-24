import "./theme.css";
import "./app.css";
import { createRoot } from "react-dom/client";
import { App } from "./app.tsx";
import { ahead } from "./service/ahead.ts";
import { start } from "./state/studio.ts";

const root = document.getElementById("root");
if (root) createRoot(root).render(<App />);
await start();
ahead.newest();
