# GeoMeshy

**3D models as code for AI agents.** GeoMeshy combines a Rust geometry engine,
a compact declarative language for static assemblies, Rhai for computed models,
fixed-view CPU renders, geometry checks and GLB/OBJ/STL exports. It needs no GPU,
Blender or image-generation service.

![A seeded island](docs/img/island.png)

## Why GeoMeshy

- **Reviewable:** each model is a readable `.geo` declaration or `.rhai` script with named parts.
- **Repeatable:** a fixed seed produces the same mesh and measurements.
- **Visual feedback:** front, side, back and three-quarter renders ship with
  dimensions and topology reports.
- **Portable:** the workspace builds with stable Rust and runs on CPU.
- **Interoperable:** every build writes GLB, OBJ, STL and an HTML orbit viewer.

## Desktop app

[GeoMeshy Studio](apps/desktop/README.md) edits scripts and previews models, sprites and particle effects live,
with sliders for top-level numeric constants and one-click export. No terminal needed.

## Pixel sprites

`geomeshy sprite` draws pixel art from Rhai, with animations exported as a Godot `SpriteFrames`
resource and palettes as `.gpl`; see [docs/sprites.md](docs/sprites.md) and [`examples/sprites/`](examples/sprites/).

## Skeletal animation

Return `rig(mesh, skeleton, clips)` to get a skinned, animated GLB that Godot imports as a
`Skeleton3D` with an `AnimationPlayer`; see [docs/animation.md](docs/animation.md) and
[`examples/rigged/`](examples/rigged/).

## Particle effects

`geomeshy fx` turns a Rhai effect into a Godot 4 `GPUParticles3D` scene and a pixel flipbook;
see [docs/particles.md](docs/particles.md) and [`examples/fx/`](examples/fx/).

## Quick start

Install Rust stable, then build a model from the repository root:

```bash
cargo run --offline -p geomeshy-cli -- build examples/robot_arm/robot.geo
```

The CLI writes a PNG preview, JSON checks, GLB, OBJ, STL and HTML viewer under
`out/`.

Start from an example close to the requested asset:

| request | example |
| --- | --- |
| articulated robot | [`examples/robot_arm/robot.geo`](examples/robot_arm/robot.geo) |
| detailed robot arm | [`examples/robot_arm/robot_detail.geo`](examples/robot_arm/robot_detail.geo) |
| mechanical creature, iterative workflow | [`examples/crab/`](examples/crab/) |
| stylized hero and swappable gear | [`examples/paladin/`](examples/paladin/) |
| animal mascots | [`examples/animals/`](examples/animals/) |
| organic guardian | [`examples/guardian/guardiao.rhai`](examples/guardian/guardiao.rhai) |
| building | [`examples/pagoda/pagoda.rhai`](examples/pagoda/pagoda.rhai) |
| terrain and islands | [`examples/island/island.rhai`](examples/island/island.rhai) |
| four biome diorama | [`examples/diorama/`](examples/diorama/) |

For each model, render, inspect the image and JSON report, then improve the
silhouette, materials and details. A passing size check does not prove visual
quality. The [modeling method](METHOD.md) and [agent checklist](SKILL.md)
describe the review loop.

## Gallery

### Articulated robot arm

![Detailed articulated robot arm](docs/img/robot_arm_detail.png)

Rounded links, metallic joints and separate gripper fingers show the compact
language's static-assembly detail controls.

### Mechanical crab

![Mechanical crab](docs/img/crab.png)

Four saved iterations show the blockout, shell, claws and glowing details.
The glow, attachment hierarchy and fixed camera are all part of the asset.

### Paladin of the Order

![Paladin](docs/img/paladin.png)

The hero is built from separate armor, cloth and weapon parts. Equipment can
also be built as a separate attachable set.

### Animal mascots

![Mascots](docs/img/animals.png)

Fox, owl, turtle and frog share swept forms, surface markings and a restrained
palette, while keeping distinct silhouettes.

### Island and village

![Island](docs/img/island.png)

The seeded layout places paths, buildings, vegetation, ponds and water before
the terrain and dressing are built.

### One generator, four biomes

![Dioramas](docs/img/dioramas.png)

A terrain block with soil strata and a river that becomes a waterfall where the
plateau ends. Props are chosen by biome, with spring, autumn, winter and desert
entry points in the Rhai example.

## CLI

```text
geomeshy build <model.geo|model.rhai>... [--out DIR]
geomeshy render <model.geo|model.rhai> -o <file.png> [--view NAME|YAW,PITCH]
geomeshy beauty <model.geo|model.rhai> -o <file.png>
geomeshy sprite <sprites.rhai> [--out DIR] [--zoom N] [--bg 0xRRGGBB]
geomeshy eval <expression> -o <file.glb|obj|stl>
geomeshy run <dir> init|candidate|accept|reject|finish|studio ...
geomeshy compare <before.json> <after.json> [--allow-change PART]
geomeshy critic <reference.png> <candidate.png> [--view NAME]
geomeshy mcp --workspace <dir> [--allow-build]
```

Run locally with `cargo run --offline -p geomeshy-cli -- <command>`, or install
the CLI from this checkout with `cargo install --path crates/geomeshy-cli`.
`.geo` is GeoMeshy's compact declarative language for static assemblies.
Use `.rhai` when a model needs formulas, repetition, imports or procedural
generation; both file types build into the same geometry and validation
pipeline. The Rust core is split into mesh, SDF, procedural geometry, rendering,
validation, export and workflow crates under [`crates/`](crates/). See the
[`.geo` language reference](docs/geo-language.md) for syntax and current limits.

`geomeshy sprite` builds pixel-art sprites (see [`docs/sprites.md`](docs/sprites.md)): a `.rhai` file whose `build()` returns a sprite, a list or a map of sprites, written as PNGs with transparency plus a zoomed preview.

Imported Rhai modules have one known naming restriction: a local function with
the same name and arity as an imported function can interfere with closures in
that module. Give local helpers distinct names; see the example workaround in
[`examples/crab/iter_03_claws.rhai`](examples/crab/iter_03_claws.rhai).

## Benchmarks and migration

The migration and Forma comparisons are in
[`benchmarks/migration.md`](benchmarks/migration.md). The report records
end-to-end build baselines, mesh counts, tokenizer-backed source counts and a
matched robot task. Source-token counts do not include prompts, retries or API
usage; those require generation traces from the model that produced each file.

The Rust workspace test suite runs with:

```bash
cargo test --offline --workspace
```

## License

MIT
