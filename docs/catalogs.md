# Catalogs

A catalog tells what the fields of recordings mean, how channels are shown, and
which devices and file formats there are. The built-in ones are in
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
  "converters": [
    {
      "extensions": ["xrk", "xrz"],
      "command": ["my-converter", "{input}", "{output}"],
      "output": "csv"
    }
  ]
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
The stream is the name of the Avro schema, or `csv`, `gpx` or `vbo`. Names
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

## converters

Programs that turn a closed format into one that the app reads. The original is
kept next to the result. `{input}` and `{output}` are the paths of the files.
