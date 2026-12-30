#!/usr/bin/env bash
# Run in a graphical session (a headless Wayland compositor also works).
set -euo pipefail

server=$(realpath "$1")
client=$(realpath "$2")
resources=$(realpath "$3")
run_dir=$(realpath "$4")
port=25612
mode=${5:-default}
player=ElevatorTester
root=$(cd "$(dirname "$0")/.." && pwd)
server_dir="$run_dir/server"
client_dir="$run_dir/client"
socket="$run_dir/control.sock"
ctl_bin="$(dirname "$client")/horizon-ctl"
package="$root/target/horizon-mod/elevator.hmod"
if [[ -e "$server_dir/server.toml" ]]; then
    echo "Use a fresh run directory: $run_dir" >&2
    exit 1
fi
mkdir -p "$server_dir/horizon-mods" "$client_dir/horizon-mods"
cp "$package" "$server_dir/horizon-mods/elevator.hmod"
cp "$package" "$client_dir/horizon-mods/elevator.hmod"
printf 'mod.elevator:true\n' | tee "$server_dir/horizon-mods.txt" > "$client_dir/horizon-mods.txt"
export HORIZON_HOME="$run_dir/home"

cleanup() {
    if [[ -v client_pid ]]; then
        ctl quit >/dev/null 2>&1 || kill "$client_pid" 2>/dev/null || true
        wait "$client_pid" || true
    fi
    "$server" --dir "$server_dir" stop || true
}
trap cleanup EXIT

"$server" --dir "$server_dir" init --eula --world elevator_showcase --seed 1389 \
    --level-type minecraft:flat --port "$port" --offline --no-whitelist --yes
"$server" --dir "$server_dir" config set \
    "engine.path=$(dirname "$server")/horizon-engine" "engine.resources=$resources" \
    server.bind=127.0.0.1 server.view_distance=4 server.simulation_distance=4 \
    world.generate_structures=false engine.restart_on_crash=false backups.every=0 panel.bind= properties.spawn-protection=0
if [[ "$mode" == same-color ]]; then
    mkdir -p "$server_dir/config"
    printf 'range = 15\nsame_color = true\n' > "$server_dir/config/elevator-server.toml"
fi
"$server" --dir "$server_dir" start

cmd() { "$server" --dir "$server_dir" cmd "$*"; }
ctl() { "$ctl_bin" --socket "$socket" --timeout 20 "$@"; }

for attempt in {1..120}; do
    if cmd "list" >/dev/null 2>&1; then
        break
    fi
    sleep 0.5
done
bash "$root/tools/showcase.sh" "$server" "$server_dir"
cmd gamerule respawn_radius 0
cmd gamerule spawn_mobs false

"$client" --resources "$resources" --game-dir "$client_dir" --server "127.0.0.1:$port" \
    --name "$player" --render-distance 4 --width 960 --height 540 --control --control-socket "$socket" \
    > "$run_dir/client.log" 2>&1 &
client_pid=$!
for attempt in {1..120}; do
    if [[ -S "$socket" ]]; then
        break
    fi
    if ! kill -0 "$client_pid" 2>/dev/null; then
        tail -40 "$run_dir/client.log" >&2
        exit 1
    fi
    sleep 0.5
done
"$ctl_bin" --socket "$socket" --timeout 60 wait-ready > "$run_dir/ready.json"
cmd gamemode survival "$player"

stand() {
    cmd tp "$player" "$1" "$2" "$3" 180 20 >/dev/null
    ctl wait 15 >/dev/null
}

verify_pos() {
    local expected="$1"
    local result
    result=$(cmd data get entity "$player" Pos)
    python3 - "$expected" "$result" <<'PY'
import ast
import re
import sys
expected = tuple(map(float, sys.argv[1].split()))
actual = tuple(ast.literal_eval(re.search(r"\[(?:[-0-9.d]+, ){2}[-0-9.d]+\]", sys.argv[2])[0].replace("d", "")))
assert all(abs(a - b) < 0.01 for a, b in zip(actual, expected)), (actual, expected)
print("Position verified", actual)
PY
}

press() {
    ctl key "$1" down >/dev/null
    ctl wait "${2:-4}" >/dev/null
    ctl key "$1" up >/dev/null
    ctl wait 15 >/dev/null
}

if [[ "$mode" == same-color ]]; then
    echo 'Matching mode skips a closer elevator of a different color.'
    stand 0.5 65 0.5
    press space
    verify_pos "0.5 79 0.5"
    press shift
    verify_pos "0.5 65 0.5"

    echo 'Matching mode ignores a destination beyond the configured range.'
    cmd setblock -4 80 0 elevator:lime_elevator
    stand -3.5 65 0.5
    press space
    ctl wait 20 >/dev/null
    verify_pos "-3.5 65 0.5"
    echo 'Elevator color matching and range verification passed.'
    exit 0
fi

echo 'Jump arrives at the nearest floor, including a different color by default.'
stand 0.25 65 0.75
press space
verify_pos "0.5 72 0.5"

echo 'Sneak arrives at the floor below. Holding sneak does not chain trips.'
stand 0.5 79 0.5
press shift 35
verify_pos "0.5 72 0.5"
press shift
verify_pos "0.5 65 0.5"

echo 'Blocked headroom is skipped. Intermediate blocks do not block vertical travel.'
stand 4.5 65 0.5
press space
verify_pos "4.5 79 0.5"
press shift
verify_pos "4.5 65 0.5"

echo 'An isolated elevator leaves vanilla movement in place.'
stand -3.5 65 0.5
press space
ctl wait 20 >/dev/null
verify_pos "-3.5 65 0.5"

echo 'A standard crafting table crafts an elevator from wool and a pearl.'
stand 0.5 64 4.5
cmd clear "$player"
cmd give "$player" minecraft:white_wool 8
cmd give "$player" minecraft:ender_pearl 1
ctl wait 10 >/dev/null
ctl interact 0 64 2 >/dev/null
ctl menu > "$run_dir/craft-menu-open.json"
ctl click-slot 0 >/dev/null
for index in 100 101 102 103 105 106 107 108; do
    ctl click-slot "$index" right >/dev/null
done
ctl click-slot 1 >/dev/null
ctl click-slot 104 >/dev/null
ctl click-slot 200 shift >/dev/null
ctl close >/dev/null
ctl wait 10 >/dev/null
inventory=$(ctl inventory)
printf '%s\n' "$inventory" > "$run_dir/craft-inventory.json"
[[ "$inventory" == *'elevator:white_elevator'* ]]
[[ "$inventory" != *'minecraft:white_wool'* && "$inventory" != *'minecraft:ender_pearl'* ]]

echo 'A crafted elevator can be placed in Survival.'
ctl place 1 64 4 --item elevator:white_elevator
result=$(cmd execute if block 1 64 4 elevator:white_elevator)
[[ "$result" == *'Test passed'* ]]

echo 'A dye recolors an elevator in the 2x2 inventory grid.'
cmd give "$player" elevator:white_elevator 1
cmd give "$player" minecraft:red_dye 1
ctl wait 10 >/dev/null
ctl open-inventory >/dev/null
ctl click-slot 0 >/dev/null
ctl click-slot 100 >/dev/null
ctl click-slot 1 >/dev/null
ctl click-slot 101 >/dev/null
ctl click-slot 200 shift >/dev/null
ctl close >/dev/null
inventory=$(ctl inventory)
printf '%s\n' "$inventory" > "$run_dir/dye-inventory.json"
[[ "$inventory" == *'elevator:red_elevator'* ]]
[[ "$inventory" != *'elevator:white_elevator'* && "$inventory" != *'minecraft:red_dye'* ]]

stand 0.5 64 5.5
ctl look-at 0.5 65.2 0.5 >/dev/null
ctl screenshot "$run_dir/showcase.png" >/dev/null
ctl camera pose 9 83 14 150 44 >/dev/null
ctl wait 5 >/dev/null
ctl screenshot "$run_dir/overview.png" >/dev/null
ctl camera off >/dev/null
cmd save-all flush
echo 'Elevator runtime verification passed.'
