#!/usr/bin/env bash
# Tests Studio with a virtual Mako: pairing, copying and receiving.
#
#   tools/simulator.sh <folder of mako-sim> [<Mako release>]
#
# The folder is a checkout of https://github.com/cornera-org/mako-sim after its
# kernel/build.sh and bootstage/build.sh. This works on a copy with its own disk
# and ports, so another virtual Mako can run at the same time. It needs what
# mako-sim needs, and btvirt of BlueZ, a virtual Bluetooth adapter without which
# a Mako does not turn on pairing mode (bluez-test-tools in Debian and Ubuntu).
set -euo pipefail

sim=$(realpath "$1")
release=${2:-0.1.0-rc.68}
cd "$(dirname "$0")/.."
work=$PWD/target/simulator
port=18543
export SSH_PORT=10222 API_PORT=18200 MQTT_PORT=11993 RIDE_PORT=12105 MCU=none

rm -rf "$work"
mkdir -p "$work/build/hub"
cp -r "$sim/tools" "$work/tools"
mkdir -p "$sim/build/releases"
for part in kernel bootstage.zst releases; do
  ln -s "$sim/build/$part" "$work/build/$part"
done
# The port that programs on the same network use.
sed -i "s/-netdev user,id=n0,/&hostfwd=tcp:127.0.0.1:$port-:8443,/" "$work/tools/unit"
grep -q "$port" "$work/tools/unit"
(cd "$work" && tools/mkdisk "$release")

${BTVIRT:-btvirt} -s &
bluetooth=$!
end() {
  "$work/tools/unit" stop || true
  kill "$bluetooth"
  rm -r "$work"
}
trap end EXIT
ln -s /tmp/bt-server-bredr "$work/build/hub/bt.sock"

"$work/tools/unit" start
"$work/tools/unit" wait 300
STUDIO_UNIT=127.0.0.1:$port STUDIO_UNIT_TOOL=$work/tools/unit \
  cargo test -p studio-service --test device -- --ignored --nocapture || {
  "$work/tools/unit" ssh 'tail -n 60 /var/log/hub.log' || true
  exit 1
}
