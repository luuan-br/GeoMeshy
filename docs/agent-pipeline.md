# GeoMeshy agent pipeline

The geometry engine is Rust. Use `.geo` for compact static assemblies and
trusted `.rhai` scripts for computed geometry. Builds render, measure, compare
and export models locally without a GPU or Blender.

## Local build and review

```bash
cargo build --offline -p geomeshy-cli
cargo run --offline -p geomeshy-cli -- build examples/robot_arm/robot.geo
```

Open the generated PNG, inspect the JSON report and review the GLB in a glTF
viewer or game engine. A passing geometry gate is not a substitute for visual
critique.

## Guarded revisions

```bash
cargo run --offline -p geomeshy-cli -- run runs/robot init examples/robot_arm/plan.json
cargo run --offline -p geomeshy-cli -- run runs/robot candidate examples/robot_arm/robot.geo
cargo run --offline -p geomeshy-cli -- run runs/robot status
cargo run --offline -p geomeshy-cli -- run runs/robot studio
```

Inspect `runs/robot/studio.html`. Accept only after the model meets the visual
goal:

```bash
cargo run --offline -p geomeshy-cli -- run runs/robot accept "Front and side proportions checked"
cargo run --offline -p geomeshy-cli -- run runs/robot finish
```

For incremental edits, pass `--change PART` for every intentionally changed
part and `--remove PART` for each intentional deletion. Keep baselines and
candidates in separate directories. The run records artifacts, source
snapshots, decisions and evidence; imported modules are not snapshotted.

## Reference diagnostics

```bash
cargo run --offline -p geomeshy-cli -- critic reference.png candidate.png --view front
```

Optional landmark JSON reports normalized point distances. Inputs must already
be aligned. Segmentation and artistic review remain the caller's responsibility.

## Game assets

The Rust exporter supports named parts, material factors, parent-child pivots,
rigid rotation tracks, skinned skeletal animation (see `animation.md`), authored
LODs and collision meshes. LODs are authored, not automatically simplified. The
current pipeline does not generate UVs or physics simulation.

## MCP

Launch the local stdio server with:

```bash
geomeshy mcp --workspace /absolute/path/to/workspace [--allow-build]
```

The installed GeoMeshy Studio app serves the same tools without Rust or a build:
`geomeshy-studio.exe mcp --workspace <dir> [--allow-build]` (its **Usar com MCP** button prints the
commands for the open folder).

For example, to add it to Claude Code (use a release build: `cargo build --release -p geomeshy-cli`):

```bash
claude mcp add geomeshy -- /path/to/GeoMeshy/target/release/geomeshy mcp --workspace /path/to/art --allow-build
```

Tools, with paths relative to the workspace:

| tool | needs `--allow-build` | what it does |
| --- | --- | --- |
| `api_reference` | no | guides and the list of every script function; `topic`: all, guide, functions, geo, sprites, particles, animation |
| `list_scripts`, `read_script` | no | find and read `.rhai` / `.geo` scripts |
| `run_status`, `inspect_revision` | no | inspect modeling runs |
| `write_script` | yes | create or replace a script with its complete text |
| `build` | yes | run a script of any kind (model, animated model, sprites, particles); returns a summary and a PNG preview image; `params` overrides numeric top-level constants |
| `export` | yes | write the final files to `out/` next to the script (GLB, Godot `.tscn` / `.tres`, PNGs, palette) |
| `init_run`, `build_candidate`, `decide_candidate`, `finish_run`, `open_studio` | yes | versioned modeling runs for one model |

The GeoMeshy Studio desktop app reloads a script open in it when the file changes, so a client
can write through MCP while the app shows the result.

By default the server is read-only. Add `--allow-build` only for trusted local model
scripts. This is not a sandbox; Rhai scripts run with the process's local permissions.
Do not expose the server as a public service.

## Verification

```bash
cargo test --offline --workspace
cargo run --offline -p geomeshy-cli -- build examples/robot_arm/robot.geo
```

Check the GLB in a target engine before claiming engine compatibility. The
static Studio reads saved files; the orbit viewer requires its Three.js CDN.
