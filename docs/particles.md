# Particle effects

`geomeshy fx <effect.rhai> [--out DIR]` runs a Rhai file whose `fn build()` returns
`particles(...)`, a list of them, or `effect(name, [particles...], flipbook)`. It writes, by
default into `out/` next to the file:

| file | what |
| --- | --- |
| `<file>.tscn` | Godot 4 scene: a `Node3D` with one `GPUParticles3D` per emitter |
| `<file>_<i>_<emitter>.png` | each emitter's pixel texture, referenced by the scene by relative path |
| `<file>_flipbook.png` | the effect baked into a pixel sprite sheet (one row of frames) |
| `<file>_flipbook_xN.png` | the flipbook zoomed on a dark background, for review |

Copy the `.tscn` with its PNGs into a Godot project and instance it; the textures use the
nearest filter, billboard quads and the emitter's blend mode. The desktop app previews the
same effect in 3D and as a flipbook.

```rhai
fn build() {
    let spark = sprite(4, 4);
    spark.rect(1, 0, 2, 4, 0xffffff);
    spark.rect(0, 1, 4, 2, 0xffffff);
    effect("sparks", [
        particles(#{ name: "sparks", amount: 30, lifetime: 0.6, spread: 35,
                     velocity: [2, 4], gravity: 9, size: 0.15,
                     size_curve: [[0, 1], [1, 0.2]],
                     color: [[0, 0xfff2b0, 1], [0.6, 0xffc45c, 1], [1, 0xe86c4a, 0]],
                     texture: spark, blend: "add" }),
    ], #{ frames: 8, size: 64, view: "hd2d" })
}
```

## Emitter keys

Every key is optional. Units are meters, seconds and degrees; `y` is up. A range is a number
or `[min, max]`, and each particle draws its own value in between.

| key | meaning (Godot property) |
| --- | --- |
| `name` | node name |
| `amount`, `lifetime` | particles per cycle, seconds each lives (`amount`, `lifetime`) |
| `one_shot`, `explosiveness` | play one cycle; 0 spreads births, 1 releases all at once |
| `lifetime_random` | shortens some lives, 0..1 (`lifetime_randomness`) |
| `shape` | `"point"`, `"sphere"`, `"sphere_surface"`, `"box"`, `"ring"` with `radius`, `extents [x,y,z]`, `inner`, `height` |
| `offset` | emitter position `[x, y, z]` |
| `direction`, `spread` | launch direction and cone half-angle (180 = all around) |
| `velocity`, `damping`, `radial` | initial speed, speed lost per second, push away from the emitter (range) |
| `gravity` | a number `g` (meaning `[0, -g, 0]`) or `[x, y, z]` |
| `angle`, `spin` | starting rotation and degrees per second (range) |
| `size`, `scale`, `size_curve` | quad side in meters, random scale (range), size over life `[[t, k], ...]` |
| `color` | `0xRRGGBB` or stops `[[t, 0xRRGGBB, alpha], ...]` over life (`color_ramp`) |
| `texture`, `frames`, `anim_speed` | a sprite; its `[columns, rows]` of frames; plays per life (0 = each particle keeps one random frame) |
| `blend` | `"mix"` or `"add"` (light) |
| `seed` | changes the random draws |

`e.copy(#{...})` returns a copy of emitter `e` with some keys changed. A size that matches the
HD-2D sprites is `pixels * 0.0375` meters.

## Flipbook keys

`frames` (default 8), `size` (`n` or `[w, h]` pixels, default 64), `ppm` (pixels per meter,
default 26.67 like the sprites), `view` (`"hd2d"`, `"front"`, `"top"`), `anchor` (where the
emitter origin lands, as a fraction of the frame, default `[0.5, 0.75]`), `columns` (frames per
row, 0 = one row) and `dither` (on/off alpha with ordered dithering, default true).

## How it loops

Each particle keeps the same random draws every cycle, so a looping emitter repeats exactly
once per `lifetime` and its preview and flipbook loop without a seam. Give looping emitters
lifetimes that divide each other (for example 1.0 and 0.5) so the whole effect loops on a
common period. The simulation follows Godot's model (linear damping, cone spread, linear
curves); the game's frame-by-frame result is close to the preview but not pixel-identical.
