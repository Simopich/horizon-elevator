#!/usr/bin/env bash
# Populate a new flat test world. Usage: showcase.sh HORIZON_SERVER SERVER_DIR
set -euo pipefail

server=$1
server_dir=$2
cmd() { "$server" --dir "$server_dir" cmd "$*"; }

cmd forceload add -16 -16 16 16
cmd time set 6000
cmd weather clear
cmd fill -8 63 -6 15 63 12 minecraft:smooth_stone
cmd setworldspawn 0 64 5 180 0
cmd setblock 0 64 2 minecraft:crafting_table
cmd setblock 2 64 2 'minecraft:chest[facing=south]'
cmd item replace block 2 64 2 container.0 with minecraft:white_wool 64
cmd item replace block 2 64 2 container.1 with minecraft:ender_pearl 8
cmd item replace block 2 64 2 container.2 with minecraft:blue_dye 16
cmd item replace block 2 64 2 container.3 with minecraft:red_dye 16

# Three open floors. The middle floor is blue.
cmd setblock 0 64 0 elevator:white_elevator
cmd setblock 0 71 0 elevator:blue_elevator
cmd setblock 0 78 0 elevator:white_elevator

# The shorter column includes an obstructed intermediate floor.
cmd setblock 4 64 0 elevator:red_elevator
cmd setblock 4 71 0 elevator:red_elevator
cmd setblock 4 73 0 minecraft:glass
cmd setblock 4 78 0 elevator:red_elevator

# A separate column has no paired floor.
cmd setblock -4 64 0 elevator:lime_elevator

# Samples of all colors.
colors=(white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black)
for i in "${!colors[@]}"; do
    cmd setblock "$((i - 7))" 64 -3 "elevator:${colors[i]}_elevator"
    cmd item replace block 2 64 2 "container.$((i + 9))" with "elevator:${colors[i]}_elevator" 4
done

cmd save-all flush
