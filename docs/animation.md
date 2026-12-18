# Skeletal animation

A Rhai model can return `rig(mesh, skeleton, clips, options)` instead of a mesh. `geomeshy build`
then writes a skinned, animated GLB (Godot imports it as a `Skeleton3D` with an
`AnimationPlayer`; three.js plays it with an `AnimationMixer`) and `<name>_anim.png`, one row of
poses per clip. The desktop app plays the clips and can show the bones.

```rhai
fn build() {
    let corpo = join([ ... ]);                       // any mesh; one smooth mesh bends best
    let sk = skeleton();
    sk.bone("quadril", "", [0, 0.5, 0]);             // name, parent ("" = root), head
    sk.bone("coxa_e", "quadril", [0.07, 0.48, 0]);
    sk.bone("canela_e", "coxa_e", [0.07, 0.27, 0]);
    sk.bone("pe_e", "canela_e", [0.08, 0.06, 0], [0.08, 0.03, 0.1]);   // optional tail
    sk.mirror_x("_e", "_d");                         // copy *_e bones to *_d at -x
    let andar = clip("andar", 1.0);                  // loops; clip(name, length, false) plays once
    andar.rot("coxa_e", [[0, -25, 0, 0], [0.5, 25, 0, 0]]);           // [t, x°, y°, z°]
    andar.pos("quadril", [[0, 0, 0, 0], [0.25, 0, 0.02, 0]]);        // [t, dx, dy, dz]
    rig(corpo, sk, [andar], #{ bind: #{ sapato_e: "pe_e" } })
}
```

- **Bones** are placed in the rest pose with no rest rotation. A bone's tail points at the
  average head of its children, or along its parent's direction for a leaf (or where given).
  Parents must be added before their children.
- **Rotation keys** are degrees about X, then Y, then Z, relative to the rest pose, in the
  parent's frame: joints add up along a chain. With +y up and the model facing +z, a negative X
  rotation swings a hanging leg forward.
- **Position keys** offset a bone from its rest position (usually the root, for a bob or a step).
- A looping clip whose last key is before its end gets its first key repeated at the end, so it
  wraps without a jump. Interpolation is linear (rotations slerp).
- **Weights** are automatic: each vertex follows up to four bones, weighted by distance to each
  bone's segment (`power`, default 4: higher = sharper joints). Parts named in `bind` follow one
  bone rigidly (eyes, shoes, a sword in a hand).

## Export details

- Each mesh color becomes its own material (when there are at most 32 colors), because Godot
  ignores vertex colors on import; `metal` and `glow` layers get metallic and emissive materials.
- Looping clips are named `<clip>-loop` in the GLB: Godot imports them looping and drops the
  suffix.
- Linear blend skinning pinches or stretches at extreme rotations (an arm raised 150°); keep
  joints near the rotation range they need, or add an extra bone.
