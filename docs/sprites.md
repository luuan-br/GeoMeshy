# Pixel sprites

`geomeshy sprite <file.rhai> [--out DIR] [--zoom N] [--bg 0xRRGGBB]` runs a Rhai file whose
`fn build()` returns one sprite or animation, a list of them (named `00`, `01`, ...) or a map
`name -> sprite`. For each one it writes `<file>[_name].png` (native size, transparent) and
`<file>[_name]_xN.png` (zoomed, on a background, for review). It also writes the palette of all
of them (`<file>_paleta.gpl` for Aseprite/GIMP/Krita and `<file>_paleta.png`, one pixel per
color), a JSON index `<file>.json`, and, when any is an animation, a Godot 4 `SpriteFrames`
resource `<file>.tres`. `--out` defaults to `out/` next to the file.

Colors are `0xRRGGBB` integers. `-1` erases. A shape can also be painted with a 3-tone
`[light, mid, dark]` list (`ramp(c)` makes one with warm lights and cool shadows); the light comes
from the top-left.

```rhai
fn build() {
    let s = sprite(16, 16);
    s.ellipse(8, 8, 5, 5, ramp(0xf4a97c));
    s.px(6, 7, 0x181425);
    s.outline_sel(0x181425, 0.2);   // outline tinted by the neighbouring pixels
    s
}
```

Sprites are shared handles, so a helper `fn arm(s, x) { s.rect(x, 0, 2, 4, 0xff0000); }` draws on
the caller's sprite; use `s.copy()` for an independent clone.

| Draw | `px(x,y,c)` `rect(x,y,w,h,c)` `hline` `vline` `line(x0,y0,x1,y1,c)` `ellipse(cx,cy,rx,ry,c)` `poly([[x,y],...],c)` |
|---|---|
| Round shapes | `ball(cx,cy,rx,ry,c)` (ellipsoid) and `limb(x0,y0,x1,y1,r0,r1,c)` (tapered tube with round ends): with a `ramp(c)` the shading follows the form, lit from the top-left |
| Edit | `outline(ink)` `outline_sel(ink, amount)` `paste(src,x,y)` `recolor(from,to)` `clear()` |
| Read | `get(x,y)` (-1 if transparent) `colors()` `w` `h` |
| New sprite | `copy()` `mirror_x()` `shift(dx,dy)` `crop(x,y,w,h)` `zoom(n)` `sheet([[a,b],[c]])` |
| Colors | `ramp(c)` `lighten(c,t)` `darken(c,t)` `mixc(a,b,t)` |
| Palettes | `palette("pico8")` / `palette("sweetie16")` (lists of colors) `s.quantize(pal)` (snap every pixel to the nearest color) `s.swap([from...], [to...])` (palette swap) |

Rhai functions cannot see top-level `let` values: keep a palette in a function returning a map
and pass it to helpers.

## Animations

`anim(frames, options)` turns frames into an animated sheet. `frames` is a list of sprites (one
row) or a list of rows; each row is one variant, for example a facing direction.
`sheet.anim(options)` does the same for a sheet that is already drawn.

| option | meaning |
| --- | --- |
| `fps` | frames per second (default 8) |
| `repeat` | loop (default `true`); `false` plays once |
| `rows` | names of the rows, for example `["S", "E", "N", "O"]` |
| `frame` | frame size `[w, h]` or `n` (default: the largest frame, or for `sheet.anim` square frames as tall as one row) |

```rhai
fn build() {
    let quadros = [];
    for i in 0..4 { let s = sprite(16, 16); s.ball(8, 10 - i, 5, 5, ramp(0x38b764)); quadros.push(s); }
    #{ pulo: anim(quadros, #{ fps: 10, repeat: false }) }
}
```

The Godot `.tres` has one animation per row, named `<name>_<row>` (`pulo` when there is a single
row), each frame an `AtlasTexture` region of `<file>_<name>.png`. Copy the `.tres` with the
PNGs into a project and assign it to an `AnimatedSprite2D` or `AnimatedSprite3D`.

In the desktop app, animations show a timeline (frame thumbnails, row buttons, play and step,
arrow keys), onion skin (previous frame in coral, next in blue), a pixel grid, a pixel
inspector with the frame coordinates and color under the mouse, a 3x3 tiled preview to check
that a tile wraps, and the sprite's palette (click a color to copy `0xRRGGBB`).
