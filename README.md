# Elevator Mod

Elevator Mod adds 16 colored elevator blocks to Horizon 26.4.1. Install
`elevator.hmod` in the Horizon client and server mod lists. Single-player uses
the same package.

1. Surround an ender pearl with eight white wool blocks in a crafting table
   to make a white elevator. Combine any elevator with a dye to recolor it.
2. Place two or more elevators at the same X and Z in one dimension.
3. Stand on an elevator and press Jump to go up or Sneak to go down. Release
   the key before taking another trip.

The elevator selects the nearest eligible floor in that direction, centers
you on it, and preserves your view direction. Leave two air blocks above
each destination. A blocked floor is skipped. Walls and floors between the
endpoints are allowed.

## Server settings

Horizon creates `config/elevator-server.toml` when the world starts.
Changes apply on the next configuration load.

| Setting | Default | Effect |
| --- | --- | --- |
| `range` | `384` | Maximum vertical distance in blocks. Values are clamped to 3–4064. |
| `same_color` | `false` | Set to `true` to connect only elevators with the same dye color. |

The WASM mod uses the `elevator` namespace. Existing blocks and settings from
the native `elevatorid` mod require separate migration. Camouflage, directional
floor settings and XP charges are outside this version's scope.

## Build and verify

With Rust 1.99.1 and `cargo-horizon-mod` installed, run from this directory.

```sh
cargo horizon-mod update --horizon 32847fd831fbc510add5a2596e3350a8df2d0790
CARGO_BUILD_JOBS=1 cargo +1.99.1 test --locked
CARGO_BUILD_JOBS=1 cargo +1.99.1 clippy --locked --all-targets -- -D warnings
CARGO_BUILD_JOBS=1 CARGO_PROFILE_HORIZON_WASM_OPT_LEVEL=2 \
  CARGO_PROFILE_HORIZON_WASM_CODEGEN_UNITS=16 cargo +1.99.1 horizon-mod build --wasm
CARGO_BUILD_JOBS=1 cargo +1.99.1 horizon-mod check target/horizon-mod/elevator.hmod
```

The packaged mod is at `target/horizon-mod/elevator.hmod`. The assets and
data are checked in. To regenerate them from the hand-drawn pixel patterns,
run `python3 tools/generate_assets.py`.

To verify on a real Horizon client, run
`tools/verify-runtime.sh HORIZON_SERVER HORIZON_CLIENT RESOURCES NEW_RUN_DIR`
in a graphical session. Use an empty run directory. The script runs an
isolated server on loopback port 25612 and preserves the showcase save.
The crafting station and supply chest are at `(0, 64, 2)` and
`(2, 64, 2)`. The main shaft is at X/Z `(0, 0)`.
For the same-color and range checks, run the script with a separate run
directory and append `same-color` as its fifth argument.
