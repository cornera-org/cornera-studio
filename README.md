# Cornera Studio

Analysis of recordings from data loggers, for motorcycles and cars: laps, traces,
track map, corner by corner comparison and calculated channels. For Linux,
Windows and macOS, with a mouse or a touch screen.

- Reads the recordings of Cornera's loggers as they are, over the network or
  from a folder, and also CSV (such as from AiM RaceStudio), GPX and VBO files.
- Nothing about a logger is built in. What its channels are called, which units
  they have and how to find it on the network is data: see
  [docs/catalogs.md](docs/catalogs.md).
- Formulas know their units: see [docs/maths.md](docs/maths.md).

## Data

Everything is plain files in the app's data folder (Settings shows where):

| | |
|---|---|
| `library/<session>/files/` | The recording, exactly as it came. |
| `library/<session>/session.json` | Name, notes, vehicle, and a summary for the list. |
| `tracks/`, `vehicles/`, `workbooks/` | A JSON file for each. |
| `maths.json`, `settings.json` | Formulas and settings. |
| `catalog/` | Your additions to the built-in catalogs. |
| `devices.json` | Loggers that let this computer in. It has their keys: keep it to yourself. |

## Build

Needs Rust, Node.js 24, [just](https://just.systems), [pre-commit](https://pre-commit.com),
and on Linux the web view: `sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev`.

```sh
just setup   # once
just dev     # run it
just test    # all tests
just lint    # what CI checks
just build   # installers for this system
```

## Parts

| | |
|---|---|
| `crates/studio-engine` | Reads files, cuts laps, lines them up along the track, statistics, formulas. No network, no screen. |
| `crates/studio-link` | Finds loggers, pairs with them, copies recordings. |
| `crates/studio-service` | The library, open sessions, documents. Takes requests, gives replies. |
| `ui/` | The interface: React, with plots on canvas. |
| `app/` | The window (Tauri) that connects the two. |

A tag such as `v0.1.0` builds the installers and puts them into a draft release.
