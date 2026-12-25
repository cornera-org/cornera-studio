# Cornera Studio

Analysis of recordings from data loggers, for motorcycles and cars: laps, traces,
track map, corner by corner comparison and calculated channels. For Linux,
Windows and macOS, with a mouse or a touch screen, and as a web page:
**[studio.cornera.net](https://studio.cornera.net)**.

- Reads the recordings of Cornera's loggers as they are, over the network or
  from a folder, and also AiM's XRK and XRZ files, Alfano exports (zip and
  CSV), CSV (such as from RaceStudio, with its laps), GPX and VBO.
- Replays of Assetto Corsa lie on the real track, next to real laps. They are
  marked, and never count as the best. A track of a mod is found by its shape,
  once you drove the real one.
- Copies a ride while the logger still records it, and then only what is new. Or
  loggers send their rides here by themselves: turn on *Automatic copy* in the
  library, and scan the code with the logger's phone app. The computer's firewall
  has to let port 8445 in.
- In English, French, German, Italian and Spanish.
- Nothing about a logger is built in. What its channels are called, which units
  they have and how to find it on the network is data: see
  [docs/catalogs.md](docs/catalogs.md).
- Aerial images under the track. Those of France, Spain, Switzerland, the
  Netherlands and the USA are free, and stay on the computer for tracks without a
  network. Settings takes a key of Esri for the rest of the world, and a catalog
  can add other servers.
- Formulas know their units: see [docs/maths.md](docs/maths.md).

## Install

From the [releases](https://github.com/cornera-org/studio/releases):

| | |
|---|---|
| Windows | `…x64-setup.exe`. The installer is not signed: choose *More info*, then *Run anyway*. |
| macOS 13.1 or later | `…universal.dmg`. The app is not notarized: open it once, then allow it in *System Settings → Privacy & Security*. |
| Debian, Ubuntu | `…amd64.deb` |
| Fedora | `…x86_64.rpm` |
| Other Linux | `…amd64.AppImage`. Make it executable, then start it. |

### As a web page

[studio.cornera.net](https://studio.cornera.net) needs no installation. There is no
server behind it: recordings are analysed and kept in the browser and go nowhere
else. Once it was open, it also opens without a network, and on a phone or tablet
it can be put on the home screen.

It does all that the app does, except for what needs the local network: finding
loggers and copying from them. A browser may delete what a page keeps, so export
what matters.

`just page` puts it into `ui/dist-web`: files that any web server can offer, in any
folder, over HTTPS.

## Data

Everything is plain files in the app's data folder (Settings shows where):

| | |
|---|---|
| `library/<session>/files/` | The recording, exactly as it came. |
| `library/<session>/session.json` | Name, notes, vehicle, and a summary for the list. |
| `tracks/`, `vehicles/`, `workbooks/` | A JSON file for each. |
| `maths.json`, `settings.json` | Formulas and settings. |
| `catalog/` | Your additions to the built-in catalogs. |
| `imagery/` | Aerial images that were on the screen. Can be deleted. |
| `devices.json`, `receiver.json`, `keys.json` | Loggers that let this computer in, what lets loggers in here, and keys of image servers. Keep them to yourself. |
| `versions.json` | The newest version of the app. It asks GitHub once a day, unless Settings says not to. |

## Build

Needs Rust, Node.js 24, [just](https://just.systems), [pre-commit](https://pre-commit.com),
and on Linux the web view: `sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev`.

```sh
just setup   # once
just dev     # run it
just test    # all tests that need no logger
just lint    # what CI checks
just build   # installers for this system
just page    # the web page, or `just show-page` to try it
```

`tools/simulator.sh` tests pairing, copying and receiving with a
[virtual Mako](https://github.com/cornera-org/mako-sim), which runs the software of
a real one. CI does that, too.

## Parts

| | |
|---|---|
| `crates/studio-engine` | Reads files, cuts laps, lines them up along the track, statistics, formulas. No network, no screen. |
| `crates/studio-link` | Everything on a network: finds loggers, pairs with them, copies or receives recordings, gets aerial images. |
| `crates/studio-service` | The library, open sessions, documents. Takes requests, gives replies. |
| `ui/` | The interface: React, with plots on canvas. |
| `app/` | The window (Tauri) that connects the two. |
| `crates/studio-web`, `ui/web/` | The web page that connects the two: the same service as WebAssembly, and the small system it runs on. |

A tag such as `v0.1.0` builds the installers and puts them into a draft release.
Publishing that also puts the version on studio.cornera.net.

## Sources

The line of the example's circuit is from [OpenStreetMap](https://www.openstreetmap.org/copyright)
(© OpenStreetMap contributors, ODbL), the names of circuits are from
[Wikidata](https://www.wikidata.org) (CC0). Where the tracks of games are on earth
(`worlds.json`) was worked out from OpenStreetMap, too, and is under the same license.
What is known about AiM's files comes from [libxrk](https://github.com/m3rlin45/libxrk)
(MIT), and about Alfano's exports from
[OpenSourceRacingAnalytics](https://github.com/henrikingo/OpenSourceRacingAnalytics)
(Apache-2.0) and
[DovesDataViewer](https://github.com/TheAngryRaven/DovesDataViewer) (GPL-3.0).
The credits of aerial images are shown with them.

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). The installers contain the notices of the
libraries and fonts, which `tools/notices.mjs` collects.
