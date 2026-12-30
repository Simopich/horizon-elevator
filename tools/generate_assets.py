#!/usr/bin/env python3
"""Materialize the hand-drawn elevator pixel patterns and registry data."""
import json
from pathlib import Path
import struct
import zlib

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets/elevator"
DATA = ROOT / "data/elevator"
COLORS = {
    "white": (229, 233, 228), "orange": (237, 129, 55),
    "magenta": (205, 87, 181), "light_blue": (110, 179, 230),
    "yellow": (230, 202, 69), "lime": (155, 204, 74),
    "pink": (239, 157, 184), "gray": (106, 115, 123),
    "light_gray": (166, 177, 182), "cyan": (66, 165, 171),
    "purple": (137, 99, 210), "blue": (91, 122, 219),
    "brown": (159, 111, 77), "green": (88, 152, 88),
    "red": (212, 87, 84), "black": (64, 69, 82),
}

# Dyed wool with a stitched edge and two embroidered direction marks.
PLATE = (
    "ddhddhddhddhddhd",
    "dhbhlbhhblhbhbhd",
    "hblbshblhsbblbhd",
    "dbhsblhbblhshlbd",
    "dlbhslbccblbshbh",
    "hblbhbcsscbhlbdh",
    "dbshbccbhlcchsbd",
    "dblhbhblbhbsblhd",
    "hbhblbhsblhblbhd",
    "dbhlbccblhccbhsd",
    "dlbsblcsscbhblbh",
    "hblbhblcchlbhbdh",
    "dbshlbhblbbhbsbd",
    "dblbhbshlbhblbbd",
    "hhsbhsbbhsbhsbhd",
    "ddhddhddhddhddhd",
)

# The side repeats the wool texture and carries a small pearlescent inset.
SIDE = (
    "ddhddhddhddhddhd",
    "dhbhlbhhblhbhbhd",
    "hblbshblhsbblbhd",
    "dbhsblhbblhshlbd",
    "dlbhslbhdblbshbh",
    "hblbhbpggpbhlbdh",
    "dbshbpsaappbhsbd",
    "dblhbgaaappdblhd",
    "hbhblgappdpdlbhd",
    "dbhlbpppddpbshsd",
    "dlbsblpddpbhblbh",
    "hblbhblddhblhbdh",
    "dbshlbhblbbhbsbd",
    "dblbhbshlbhblbbd",
    "hhsbhsbbhsbhsbhd",
    "ddhddhddhddhddhd",
)


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def png_chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


def write_png(path, grid, palette):
    assert len(grid) == 16 and all(len(row) == 16 for row in grid)
    rows = b"".join(b"\x00" + bytes(channel for pixel in row for channel in palette[pixel]) for row in grid)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 16, 16, 8, 2, 0, 0, 0))
        + png_chunk(b"IDAT", zlib.compress(rows, 9))
        + png_chunk(b"IEND", b"")
    )


def main():
    ids = []
    names = {}
    for color, base in COLORS.items():
        name = f"{color}_elevator"
        block = f"elevator:{name}"
        model = f"elevator:block/{name}"
        ids.append(block)
        names[f"block.elevator.{name}"] = f"{color.replace('_', ' ').title()} Elevator"
        wool = {
            "b": base,
            "h": tuple(min(255, v + 13) for v in base),
            "s": tuple(min(255, v + 23) for v in base),
            "l": tuple(max(0, v - 13) for v in base),
            "d": tuple(max(0, v - 38) for v in base),
        }
        luminance = sum(channel * weight for channel, weight in zip(base, (3, 6, 1))) // 10
        thread = (39, 72, 65) if luminance >= 140 else (214, 242, 219)
        write_png(ASSETS / f"textures/block/{name}.png", PLATE, {**wool, "c": thread})
        write_png(ASSETS / f"textures/block/{name}_side.png", SIDE, {
            **wool, "p": (29, 101, 86), "a": (109, 211, 166), "g": (166, 236, 191),
        })
        write_json(ASSETS / f"blockstates/{name}.json", {"variants": {"": {"model": model}}})
        write_json(ASSETS / f"items/{name}.json", {"model": {"type": "minecraft:model", "model": model}})
        write_json(ASSETS / f"models/block/{name}.json", {
            "parent": "minecraft:block/cube_bottom_top",
            "textures": {"top": model, "side": f"{model}_side", "bottom": model},
        })
        write_json(DATA / f"loot_table/blocks/{name}.json", {
            "type": "minecraft:block",
            "pools": [{
                "rolls": 1,
                "entries": [{"type": "minecraft:item", "name": block}],
                "conditions": [{"condition": "minecraft:survives_explosion"}],
            }],
        })
        write_json(DATA / f"recipe/{name}_from_dye.json", {
            "type": "minecraft:crafting_shapeless",
            "group": "elevator",
            "ingredients": ["#elevator:elevators", f"minecraft:{color}_dye"],
            "result": {"id": block, "count": 1},
        })
    write_json(DATA / "recipe/white_elevator.json", {
        "type": "minecraft:crafting_shaped",
        "category": "building",
        "pattern": ["WWW", "WEW", "WWW"],
        "key": {"W": "minecraft:white_wool", "E": "minecraft:ender_pearl"},
        "result": {"id": "elevator:white_elevator", "count": 1},
    })
    for name in ("item", "block"):
        write_json(DATA / f"tags/{name}/elevators.json", {"values": ids})
    write_json(ASSETS / "lang/en_us.json", names)


if __name__ == "__main__":
    main()
