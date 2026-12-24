import { readFileSync } from "node:fs";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// `just web` runs the service at this address, for a browser instead of the app.
const service = "http://127.0.0.1:1421";

// Of all parts.
const about = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8");
const value = (name: string) => new RegExp(`^${name} = "(.+)"`, "m").exec(about)?.[1] ?? "";

export default defineConfig({
  define: {
    __VERSION__: JSON.stringify(value("version")),
    __REPOSITORY__: JSON.stringify(value("repository")),
  },
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    proxy: { "/call": service, "/events": service },
  },
  // The web views of the systems that the app runs on.
  build: { target: ["es2022", "safari16"], chunkSizeWarningLimit: 800 },
});
