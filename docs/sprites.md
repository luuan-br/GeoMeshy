# Pixel sprites

`geomeshy sprite <file.rhai> [--out DIR] [--zoom N] [--bg 0xRRGGBB]` runs a Rhai file whose
`fn build()` returns one sprite, a list of sprites (named `00`, `01`, ...) or a map
`name -> sprite`. For each sprite it writes `<file>[_name].png` (native size, transparent) and
`<file>[_name]_xN.png` (zoomed, on a background, for review). `--out` defaults to `out/` next to the file.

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

Rhai functions cannot see top-level `let` values: keep a palette in a function returning a map
and pass it to helpers.
