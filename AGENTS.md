# AGENTS.md — studio

Desktop analysis of logger recordings. Rust workspace with a React interface in a
Tauri window, or in a web page without a server; see `README.md` for the parts and the data folder.

## Build and check

```sh
just setup   # once: npm packages and Git hooks
just test    # Rust and interface tests; no device needed
just lint    # rustfmt, clippy, Biome and tsc, as in CI
just types   # after changing a Rust type that the interface sees
just web     # the interface in a browser, with the app's service behind it
just show-page   # the web page, with the service as WebAssembly inside of it
just test-device ../mako-sim   # pairing, copying and receiving with a virtual Mako
```

The pre-commit hooks run the same checks.

## Rules

- **Nothing about a product in the code.** Channel names, units, services, ports
  and formats of loggers go into `crates/studio-engine/catalog/*.json`
  (`docs/catalogs.md`). The interface says "device" or "logger".
- **Recordings stay as they came.** Files are copied into the library and never
  converted or changed. What is worked out goes into `session.json`, and has to
  be possible to work out again (`SUMMARY` in `library.rs`).
- `studio-engine` has no network, no interface and no global state. Behaviour
  goes there or into `studio-service`, not into `app/` or React.
- The service is the only thing that the interface talks to. Requests and
  replies are Rust types; `ui/src/service/types.ts` is generated, never edited.
- Values in SI or in the recording's unit stay inside of Rust. The service sends
  what is shown, so the interface never converts units.
- Images of maps only come from servers whose licence allows it, with their
  credit on the screen. `keep` in the catalog is for licences that let people
  store them. No tiles of Google: its terms forbid keeping them, and accounts in
  the European Economic Area get no satellite tiles at all.
- Compare laps by place along the track's line (`track.rs`), not by the distance
  that each lap drove.
- Lap times must match those of the loggers: `tests/laps.rs` has the values of
  mako-logger for the same recording.

## In a web page

- The same code, built for `wasm32-wasip1`: files, clocks and randomness work as
  everywhere, because `ui/web/system.ts` plays the system. What the target lacks
  is threads (`parallel.rs` does one after the other) and the network
  (`studio-link/src/browser.rs` instead of `network/`). Do not add other
  `cfg(target_family = "wasm")` if one of these can do it.
- `Start.folder` is `null` there. The interface hides what needs the local
  network because the service sends no kinds of devices and no receiver.
- An image from the internet cannot be waited for: reading `/web/<address>`
  fails, the page gets it, and asks the same again. So a request that reads the
  internet must not change anything before.
- All that a request changed is kept, or nothing of it (`ui/web/files.ts`).
- Below 900 pixels the panels are under one another and fingers scroll up and
  down over the plots. Check both widths after changing a screen.

## Speed

- The interface gets a whole lap of a channel once and keeps it. Zoom, pan and
  the cursor never ask the service.
- Draw a canvas only when something on it changed, through
  `ui/src/plot/frame.ts`. The cursor is a DOM element of its own and must not
  redraw plots. Only the open worksheet is mounted.
- Get what is likely to be next while nothing else happens (`ui/src/service/ahead.ts`).

## Text

Short and precise, in every language of `ui/src/i18n`; the built-in catalog has
the names of channels in the same ones. Values are larger than words. A formula mistake tells where and what, not that something failed.
