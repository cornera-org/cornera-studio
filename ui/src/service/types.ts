// Made by `just types` from the Rust code. Do not edit.

export type JsonValue = unknown;

export type Request = { "do": "start" } | { "do": "save_session", id: string, name: string, notes: string, vehicle: string | null, } | { "do": "delete_sessions", ids: Array<string>, } | { "do": "import", paths: Array<string>, } | { "do": "add_car", id: string, car: number, } | { "do": "add_example" } | { "do": "export_csv", id: string, lap: number, channels: Array<[string, string]>, path: string, } | { "do": "export_sessions", ids: Array<string>, path: string, } | { "do": "open", id: string, } | { "do": "series", id: string, part: Part, channels: Array<string>, } | { "do": "stats", id: string, parts: Array<Part>, channels: Array<string>, condition: string | null, } | { "do": "corners", id: string, lap: number, other: string, reference: number, } | { "do": "save_maths", formulas: Array<Formula>, } | { "do": "check_formula", id: string, name: string, text: string, } | { "do": "save_track", track: Track, } | { "do": "move_finish", id: string, metres: number, } | { "do": "delete_track", id: string, } | { "do": "save_vehicle", vehicle: Vehicle, } | { "do": "delete_vehicle", id: string, } | { "do": "save_workbook", id: string, workbook: JsonValue, } | { "do": "delete_workbook", id: string, } | { "do": "save_settings", settings: JsonValue, } | { "do": "newer_version" } | { "do": "save_style", id: string, style: Style, } | { "do": "find_imagery", lat: number, lon: number, } | { "do": "image", source: string, square: Square, } | { "do": "save_key", source: string, key: string, } | { "do": "watch_devices", on: boolean, } | { "do": "pair_device", name: string, address: string, protocol: string, } | { "do": "forget_device", name: string, } | { "do": "list_recordings", name: string, } | { "do": "copy_recordings", name: string, ids: Array<string>, } | { "do": "stop_copy" } | { "do": "receive", on: boolean, };

export type Event = { "is": "sessions", sessions: Array<SessionInfo>, } | { "is": "tracks", tracks: Array<Track>, } | { "is": "devices", devices: Array<DeviceInfo>, } | { "is": "code", name: string, code: string, } | { "is": "progress", name: string, progress: Progress, } | { "is": "receiver", receiver: ReceiverInfo, };

export type Error = { "kind": "not_found" } | { "kind": "not_a_recording" } | { "kind": "no_distance" } | { "kind": "other_track" } | { "kind": "converter" } | { "kind": "formula", "detail": Mistake } | { "kind": "device", "detail": string } | { "kind": "file", "detail": string } | { "kind": "request", "detail": string };

export type Start = { sessions: Array<SessionInfo>, tracks: Array<Track>, vehicles: Array<Vehicle>, workbooks: Array<JsonValue>, formulas: Array<Formula>,
/**
 * Names of functions and their arguments.
 */
functions: Array<[string, string]>, catalog: Catalog, settings: JsonValue, devices: Array<DeviceInfo>,
/**
 * Nothing if no device can send anything.
 */
receiver: ReceiverInfo | null,
/**
 * Endings of the files that can be imported.
 */
extensions: Array<string>,
/**
 * The servers of images that the user has a key for.
 */
keys: Array<string>,
/**
 * Where all data is. Nothing in a browser, which keeps it somewhere.
 */
folder: string | null, };

export type SessionInfo = { id: string, name: string, notes: string, vehicle: string | null, device: string | null, track: string | null,
/**
 * Unix time in seconds.
 */
created: number,
/**
 * Then it is the time of day at the place, as if that was UTC.
 */
local_time: boolean,
/**
 * In seconds.
 */
duration: number,
/**
 * In metres, if the recording has places.
 */
distance: number | null,
/**
 * In the unit of the speed channel.
 */
top_speed: number | null,
/**
 * In seconds.
 */
laps: Array<number>,
/**
 * Driven in a game.
 */
simulated: boolean,
/**
 * All that its replay has, and which one this is.
 */
cars: Array<string>, car: number, };

export type Vehicle = { id: string, name: string, constants: Array<Constant>, };

export type Imported = { added: Array<string>,
/**
 * Already in the library.
 */
known: Array<string>,
/**
 * Of the added ones, those that are probably in the library twice now.
 */
alike: Array<string>,
/**
 * Names of the others, and why.
 */
failed: Array<[string, Error]>, };

export type DeviceInfo = { name: string, address: string, protocol: string,
/**
 * It lets this computer in.
 */
known: boolean,
/**
 * It announces itself. Some networks do not pass that on.
 */
near: boolean, };

export type RemoteInfo = { id: string, name: string, created: number, active: boolean, laps: number, best: number | null,
/**
 * In metres.
 */
distance: number,
/**
 * How much of it is not on this computer yet. One that is still recording
 * always has something new.
 */
missing: number,
/**
 * The session in the library, if it is there.
 */
copied: string | null, };

export type Progress = { done: number, total: number, };

export type ReceiverInfo = { on: boolean,
/**
 * Why nothing can arrive.
 */
problem: Error | null, port: number,
/**
 * For the phone app of the logger, as a code to scan. It is a secret.
 */
link: string | null,
/**
 * The last one that asked, since this program started.
 */
device: string | null, };

export type Release = { version: string,
/**
 * Where to get it.
 */
page: string, };

export type Part = {
/**
 * 0 is the whole session, which only has a time axis.
 */
lap: number, axis: Axis,
/**
 * Along the axis. Nothing is all of it.
 */
range: [number, number] | null, };

export type LapInfo = { number: number, start: number, end: number,
/**
 * In seconds each.
 */
sectors: Array<number>, };

export type ChannelInfo = { id: string,
/**
 * What the recording calls it, if it is not a standard channel.
 */
name: string | null, unit: string,
/**
 * Others that it can be shown in.
 */
units: Array<string>,
/**
 * Holds its value until the next one.
 */
step: boolean,
/**
 * In samples per second.
 */
rate: number,
/**
 * Of the whole session.
 */
min: number | null, max: number | null, };

export type SessionDetail = { id: string,
/**
 * In seconds.
 */
end: number, laps: Array<LapInfo>, channels: Array<ChannelInfo>, track: Track | null,
/**
 * Of the track, in metres.
 */
length: number | null,
/**
 * Latitude and longitude of where `lap.x` and `lap.y` are 0.
 */
origin: [number, number] | null,
/**
 * Formulas that do not work with this session.
 */
mistakes: Array<[string, Mistake]>, };

export type Lap = {
/**
 * From 1. The whole session is 0.
 */
number: number, start: number, end: number, };

export type Axis = "distance" | "time";

export type Stats = { min: number, max: number,
/**
 * Over the time, so that it does not depend on the sample rate.
 */
mean: number, deviation: number, };

export type CornerReport = { name: string,
/**
 * In metres along the track, like the next two.
 */
from: number, at: number, to: number,
/**
 * In seconds. Positive is slower than the reference.
 */
lost: number,
/**
 * The slowest speed in m/s, and the one of the reference.
 */
speed: number, reference_speed: number,
/**
 * How many metres before the reference it braked.
 */
brakes_early: number | null, cause: Cause, };

export type Cause = "level" | "faster" | "early_braking" | "slow_corner" | "slow_exit";

export type Track = { id: string, name: string,
/**
 * Latitude and longitude. It begins at the finish line and ends just
 * before it.
 */
line: Array<[number, number]>, corners: Array<Corner>,
/**
 * Where one sector ends and the next begins, in metres.
 */
sectors: Array<number>,
/**
 * Learned from a game. The first real session there replaces it.
 */
simulated: boolean, };

export type Corner = { name: string, from: number,
/**
 * The slowest place.
 */
at: number, };

export type Formula = {
/**
 * How other formulas call it. Its channel is "math." and this.
 */
name: string, text: string, };

export type Constant = { name: string, value: number, unit: string, };

export type Mistake = { at: number, problem: Problem, };

export type Problem = { "kind": "empty" } | { "kind": "unexpected", text: string, } | { "kind": "unfinished" } | { "kind": "unknown_unit", text: string, } | { "kind": "unknown_function", name: string, } | { "kind": "missing_channel", name: string, } | { "kind": "circle", name: string, } | { "kind": "arguments", function: string, wanted: string, } | { "kind": "units", left: string, right: string, } | { "kind": "wants_unit", function: string, wanted: string, found: string, } | { "kind": "not_a_channel" } | { "kind": "not_a_number", function: string, };

export type Catalog = {
/**
 * How channels are shown, by their ID.
 */
channels: { [key in string]: Style },
/**
 * What recordings call them: "stream.field", or "*.field" for any stream.
 */
fields: { [key in string]: Field }, devices: Array<Device>, receiver: Receiver | null, converters: Array<Converter>, imagery: Array<Imagery>,
/**
 * Where the tracks of games are on earth: "format.track", or
 * "format.track/layout" for a layout that is somewhere else.
 */
worlds: { [key in string]: World }, };

export type Style = {
/**
 * By language, such as "en".
 */
name: { [key in string]: string },
/**
 * To show it in. The recording may have another one.
 */
unit?: string, decimals?: number,
/**
 * Ends of the scale, or what the values need.
 */
min?: number, max?: number,
/**
 * Holds its value until the next one, like a gear.
 */
hold: boolean, };

export type Field = {
/**
 * The ID that it gets.
 */
channel?: string,
/**
 * If the recording does not tell, and it is not the usual one.
 */
unit?: string, };

export type Device = {
/**
 * What it announces on the network (mDNS).
 */
service: string, port: number, protocol: string, };

export type Receiver = {
/**
 * What this computer announces on the network (mDNS).
 */
service: string, port: number, protocol: string, };

export type Converter = {
/**
 * Of the files it takes, in lower case.
 */
extensions: Array<string>,
/**
 * The program and its arguments. {input} and {output} are the files.
 */
command: Array<string>,
/**
 * Of the file it makes, such as "csv".
 */
output: string, };

export type Imagery = { id: string, name: string,
/**
 * {z}, {x} and {y} are the level and the place of an image. {key} is what
 * the server gave to the user.
 */
url: string,
/**
 * Shown with the images.
 */
credit: string,
/**
 * The last level that it has.
 */
finest: number,
/**
 * Its licence allows to keep the images, for places without a network.
 */
keep: boolean,
/**
 * South, west, north and east of it, in degrees. Nothing is everywhere.
 */
area: [number, number, number, number] | null, };

export type Square = { z: number, x: number, y: number, };

export type World = { lat: number, lon: number, rotation: number, };
