---
name: geoforge
description: Build 3D models with GeoMeshy's Rust engine, using compact .geo declarations or Rhai scripts. Use for characters, creatures, props, buildings, terrain, maps and dioramas when the user has not required a different tool.
---

# GeoMeshy modeling checklist

Write static assemblies in the compact `.geo` language and computed models in
`.rhai`; build through the Rust CLI, inspect the fixed-view render and report,
then improve one visible issue at a time. Read `METHOD.md` once for the
reasoning behind the loop.

## Compact declarative models

Use `.geo` for named boxes, rounded boxes, spheres, cylinders, cones, capsules
and tori with placement, rotation, color and finish modifiers:

```text
model "Robot arm"
style toon
expect height 0.8..1.2
box base 0.6 0.2 0.5 #b8b8b8 0 0.1 0
box arm 0.2 0.6 0.2 #4d80cc 0 0.5 0
```

Each part line is `<shape> <name> <dimensions> <#RRGGBB> <x> <y> <z>`;
append three Euler angles in degrees for local rotation and any `metal`,
`smooth` or `glow` modifiers. Capsule and torus primitives make rounded
mechanical links and finished joints without SDF meshing. Use `mirror source
new_name x` for symmetric components.
Use `.rhai` when loops, formulas, imported modules or procedural generators
make a model shorter and clearer.

## Setup

```bash
cargo build --offline -p geomeshy-cli
cargo run --offline -p geomeshy-cli -- build examples/paladin/paladin.rhai
```

The CLI writes PNG, JSON checks, GLB, OBJ, STL and an HTML viewer under `out/`.

## Model shape

```rhai
const TITLE = "Lantern · 02";
const EXPECT = #{ height: [0.4, 0.6] }; // meters
const STYLE = "studio";
const VIEWS = ["front", "side", "three_quarter"];

fn build() {
    join([
        cylinder(0.12, 0.32, 24, hx(0x64503a)).named("base"),
        sphere(1, 24, 16, hx(0xf1c85a)).scale(0.12, 0.12, 0.12)
            .move(0, 0.32, 0).glowing().named("light")
    ])
}
```

Use one file per iteration (`iter_NN_<change>.rhai`). Import the preceding
iteration and change only the parts called out by the critique. Keep units in
meters, Y up and the model's front facing +Z. Give independently editable
parts unique `.named("...")` names.

## Review loop

1. Read the previous PNG and JSON report.
2. Write the worst visible or measured issue in the next file's opening comment.
3. Build the candidate into its own directory.
4. Compare the fixed views at the same scale and check the JSON results.
5. Keep iterating until remaining changes are cosmetic.

```bash
cargo run --offline -p geomeshy-cli -- build examples/crab/iter_03_claws.rhai --out out/candidate
cargo run --offline -p geomeshy-cli -- compare out/baseline/model.json out/candidate/model.json --allow-change claw
```

A passing geometry check does not establish visual quality. Inspect proportions,
silhouette, material separation, attachments and the intended game camera.

## Pick geometry by form

| need | API |
| --- | --- |
| hard surface | `box`, `roundbox`, `cylinder`, `cone`, `lathe`, `tube` |
| organic volumes | `sdf::ellipsoid`, `sdf::capsule`, `sdf::smooth`, `sdf::mesh` |
| repeatable scenery | `scenery::tree`, `scenery::pine`, `scenery::rocks`, `scenery::island` |
| surface markings | `paint_where`, projected mesh patches |
| presentation | `render` for sheets, `beauty` for a PBR shot |

Use meshes and SDFs for structural forms. Keep trims, emblems and small color
areas on the surface when they do not change the silhouette.

## Known Rhai module caveat

Do not define a top-level function with the same name and argument count as a
function from an imported module: Rhai can then break closures inside that
module. Use distinct helper names, as in `iter_03_claws.rhai`. This is
documented here; the current loader does not detect the collision.

## Structured runs and MCP

For guarded revisions, use the `geomeshy run` commands and inspect the generated
Studio before accepting a candidate. See
[`docs/agent-pipeline.md`](docs/agent-pipeline.md). The MCP server is local and
can be launched with `geomeshy mcp --workspace <dir>`.

## Pixel sprites

For small 2D characters and props use `geomeshy sprite file.rhai --zoom 8` and look at the `_x8.png` preview. The API and the shading conventions are in `docs/sprites.md`. Same rule as models: every pixel comes from code.

## Rules

- All generated geometry must come from code; do not use image or 3D generators.
- Never rewrite a prior iteration to conceal its history.
- A failing check must be fixed or its range corrected with an explanation.
- Treat model scripts as executable code and only run trusted files.
