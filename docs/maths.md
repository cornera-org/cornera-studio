# Formulas

A formula makes a new channel from others. Its channel is called `math.` and its
name; other formulas just use the name.

```
# Lean angle from the GPS alone
turning = lowpass(derivative(unwrap(heading)), 2 Hz)
lean = atan(speed * turning / g)
result lean in deg
```

- A line `name = …` names a part. The last line is the result; the word `result`
  is optional.
- `in` at the end chooses the unit of the result.
- `#` begins a comment.

## Values

- Channels by their IDs, such as `speed`, `gps.sat` or `long_g`.
- Constants of the session's vehicle, such as `mass`.
- `g` (9.80665 m/s²) and `pi`.
- Numbers, with a unit if they have one: `100 km/h`, `2 Hz`, `0.3 s`, `50 %`.

Units are checked: `speed + rpm` is an error, `speed / 1 s` is an acceleration.
Angles count as plain numbers in radians, so use `in deg` for degrees.

## Signs

`+ - * / ^`, comparisons `< <= > >= == !=`, and `and`, `or`, `not`. A comparison
gives 1 or 0.

## Functions

| | |
|---|---|
| `abs(x)` `sign(x)` `sqrt(x)` `exp(x)` `ln(x)` | |
| `min(a, b, …)` `max(a, b, …)` `clamp(x, low, high)` | |
| `sin(angle)` `cos` `tan` `asin(x)` `acos` `atan` `atan2(y, x)` | |
| `if(condition, then, else)` | |
| `gate(x, condition)` | x where the condition holds, and nothing elsewhere |
| `interp(x, x1, y1, x2, y2, …)` | Reads a table, such as a sensor's calibration |
| `lowpass(x, frequency)` `highpass(x, frequency)` | Without a delay |
| `smooth(x, time)` `median(x, time)` | Over this long around each moment |
| `delay(x, time)` | |
| `derivative(x)` `integrate(x)` | Over time |
| `unwrap(angle)` | An angle that goes on after a full turn |
| `lap_min(x)` `lap_max(x)` `lap_mean(x)` | Of each lap |

A part of a formula with a missing channel makes the whole one missing in that
session. It comes back with one that has the channel.
