# Catalogs

A catalog tells what the fields of recordings mean, how channels are shown, and
which devices, file formats and aerial images there are, and where the tracks of
games lie. The built-in ones are in
[`crates/studio-engine/catalog`](../crates/studio-engine/catalog). Put your own
JSON files into the `catalog` folder of the app's data. They go over the built-in
ones, in the order of their names, so a new logger or format needs no new version
of the app.

```json
{
  "channels": {
    "ride_height": {
      "name": { "en": "Ride height", "fr": "Hauteur de caisse" },
      "unit": "mm", "decimals": 1, "min": 0, "max": 80
    }
  },
  "fields": {
    "*.rh_front": { "channel": "ride_height", "unit": "mm" },
    "gps.spd": { "channel": "speed", "unit": "km/h" }
  },
  "devices": [
    { "service": "_my-logger._tcp", "port": 8443, "protocol": "cornera-lan-1" }
  ],
  "receiver": { "service": "_cornera-upload._tcp", "port": 9000, "protocol": "cornera-upload-1" },
  "converters": [
    {
      "extensions": ["ld"],
      "command": ["my-converter", "{input}", "{output}"],
      "output": "csv"
    }
  ],
  "imagery": [
    {
      "id": "my-photos",
      "name": "My photos",
      "url": "https://example.org/{z}/{x}/{y}.jpg?key={key}",
      "credit": "© Example",
      "finest": 20,
      "keep": true,
      "area": [46.8, 3.1, 46.9, 3.2]
    }
  ],
  "worlds": {
    "acreplay.my_track": { "lat": 46.8642, "lon": 3.1636, "rotation": 12.5 }
  }
}
```

## channels

How a channel is shown, by its ID. All parts are optional.

- `unit`: what it is shown in. Values are converted if the recording has another
  unit of the same kind.
- `decimals`, `min`, `max`: for numbers and scales.
- `hold`: it keeps its value until the next one, like a gear.

The app itself only knows a few IDs: `latitude`, `longitude`, `speed` and
`heading` for laps and maps, `accel_x`… and `turn_x`… (three each) to work out
`lean`. Everything else is up to the catalog.

## fields

What a recording calls a channel: `stream.field`, or `*.field` for any stream.
The stream is the name of the Avro schema, or `aim`, `alfano`, `csv`, `gpx`,
`vbo` or `acreplay`. Names
are in lower case with `_` for everything else, so "Oil Temp" is `oil_temp`. A
field that is called like a channel is that channel.

- `channel`: its ID.
- `unit`: used if the recording does not tell. Avro schemas can: a field may have
  a `"unit"` next to its `"name"`.

A channel nobody knows is still there, with the ID `stream.field`.

## devices

What a logger announces on the network (mDNS), and the protocol it speaks.
`cornera-lan-1` is the only one so far: HTTPS with a certificate that is
remembered from pairing, and the logger's list of recordings.

## receiver

How loggers send recordings to this computer by themselves: what it announces on
the network (mDNS), its port, and the protocol. `cornera-upload-1` is the only one
so far: HTTPS with a certificate and a key that the logger learns from a code. The
last one counts, so this is how to use another port.

## converters

Programs that turn a closed format into one that the app reads. The original is
kept next to the result. `{input}` and `{output}` are the paths of the files.

## imagery

Servers with aerial images for maps, as squares of 256 pixels in web Mercator
(the usual `z`, `x` and `y`). The last one in the list that has the place is
used, so your own go before the built-in ones.

- `credit`: shown with the images. Most licences ask for it.
- `finest`: the last level that it has.
- `keep`: only if its licence allows to keep the images. They are then also there
  without a network. Without it, they are kept for as long as the server says.
- `area`: south, west, north and east, in degrees. Without it, it is everywhere.
- `{key}` in `url`: what the server gave to you. Settings asks for it.

## worlds

Where the tracks of games are on earth, so that their laps lie on the real one:
`format.track`, or `format.track/layout` for a layout that is somewhere else. For
Assetto Corsa the format is `acreplay`, and the track is the name of its folder,
in lower case.

- `lat`, `lon`: the origin of the game's coordinates.
- `rotation`: how far the game's east is turned to the left of the real one, in
  degrees.

A track that is not here is found by its shape, if a real session on it is in the
library. Until then its laps can only be compared with each other.
