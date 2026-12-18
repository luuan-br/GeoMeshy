//! Compact, line-oriented GeoMeshy language for static assemblies.
//!
//! It deliberately covers the common declarative case without a general-purpose
//! scripting runtime. Rhai remains available for generated repetition, formulas,
//! imports, procedural terrain and other computed geometry.

use std::collections::HashSet;

use geomeshy_mesh::{prims, Axis, Mesh};
use serde_json::json;

use crate::{Meta, Model};

fn number(s: &str, line: usize) -> Result<f64, String> {
    let n: f64 = s
        .parse()
        .map_err(|_| format!("line {line}: expected a number, got `{s}`"))?;
    if !n.is_finite() {
        return Err(format!("line {line}: numbers must be finite"));
    }
    Ok(n)
}

fn color(s: &str, line: usize) -> Result<[f64; 3], String> {
    let raw = s
        .strip_prefix('#')
        .ok_or_else(|| format!("line {line}: expected a #RRGGBB color"))?;
    if raw.len() != 6 {
        return Err(format!("line {line}: expected a #RRGGBB color"));
    }
    let rgb =
        u32::from_str_radix(raw, 16).map_err(|_| format!("line {line}: invalid color `{s}`"))?;
    Ok([
        ((rgb >> 16) & 255) as f64 / 255.0,
        ((rgb >> 8) & 255) as f64 / 255.0,
        (rgb & 255) as f64 / 255.0,
    ])
}

fn count(s: &str, line: usize, what: &str) -> Result<usize, String> {
    let n: usize = s
        .parse()
        .map_err(|_| format!("line {line}: {what} must be an integer"))?;
    if !(3..=512).contains(&n) {
        return Err(format!("line {line}: {what} must be between 3 and 512"));
    }
    Ok(n)
}

/// Evaluate the small static-assembly language into the same model contract as Rhai.
pub(super) fn run(src: &str) -> Result<Model, String> {
    let mut title = None;
    let mut style = None;
    let mut expect = None;
    let mut names = HashSet::new();
    let mut parts: Vec<Mesh> = Vec::new();

    for (i, raw) in src.lines().enumerate() {
        let line = i + 1;
        let text = raw.split_once("//").map_or(raw, |(code, _)| code).trim();
        if text.is_empty() {
            continue;
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        match words[0] {
            "mirror" => {
                if words.len() != 4 || words[3] != "x" {
                    return Err(format!("line {line}: expected `mirror source new_name x`"));
                }
                let source_name = words[1];
                let name = words[2];
                if !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    || name.is_empty()
                {
                    return Err(format!(
                        "line {line}: part names use letters, numbers, `_` or `-`"
                    ));
                }
                if !names.insert(name.to_string()) {
                    return Err(format!("line {line}: duplicate part name `{name}`"));
                }
                let source = parts
                    .iter()
                    .find(|part| part.name == source_name)
                    .cloned()
                    .ok_or_else(|| {
                        format!("line {line}: mirror source `{source_name}` not found")
                    })?;
                let mut mirrored = source.mirror_x().named(name);
                for (flags, set_flag) in [
                    (&source.metal, &mut mirrored.metal),
                    (&source.smooth, &mut mirrored.smooth),
                    (&source.glow, &mut mirrored.glow),
                ] {
                    if flags.contains(source_name) {
                        set_flag.remove(source_name);
                        set_flag.insert(name.to_string());
                    }
                }
                parts.push(mirrored);
            }
            "model" if title.is_none() => {
                let value = text.strip_prefix("model").unwrap().trim();
                if !value.starts_with('"') || !value.ends_with('"') || value.len() < 3 {
                    return Err(format!("line {line}: model title must be quoted"));
                }
                title = Some(value[1..value.len() - 1].to_string());
                if title.as_ref().is_some_and(String::is_empty) {
                    return Err(format!("line {line}: model title cannot be empty"));
                }
            }
            "style" if words.len() == 2 && style.is_none() => {
                if !matches!(words[1], "studio" | "toon") {
                    return Err(format!("line {line}: style must be `studio` or `toon`"));
                }
                style = Some(words[1].to_string());
            }
            "expect" if words.len() == 3 && expect.is_none() => {
                if words[1] != "height" {
                    return Err(format!(
                        "line {line}: only `expect height min..max` is supported"
                    ));
                }
                let (lo, hi) = words[2]
                    .split_once("..")
                    .ok_or_else(|| format!("line {line}: expected `min..max`"))?;
                let range = [number(lo, line)?, number(hi, line)?];
                if range[0] < 0.0 || range[1] < range[0] {
                    return Err(format!(
                        "line {line}: expected height range must be ordered and non-negative"
                    ));
                }
                expect = Some(json!({"height": range}));
            }
            "box" | "roundbox" | "sphere" | "cylinder" | "cone" | "capsule" | "torus" => {
                let dimension_count = match words[0] {
                    "roundbox" | "capsule" | "torus" => 4,
                    _ => 3,
                };
                let color_index = 2 + dimension_count;
                if words.len() < color_index + 4 {
                    return Err(format!(
                        "line {line}: expected `<shape> name dimensions color x y z [rx ry rz]`"
                    ));
                }
                let name = words[1];
                if !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    || name.is_empty()
                {
                    return Err(format!(
                        "line {line}: part names use letters, numbers, `_` or `-`"
                    ));
                }
                if !names.insert(name.to_string()) {
                    return Err(format!("line {line}: duplicate part name `{name}`"));
                }
                let c = color(words[color_index], line)?;
                let p = [
                    number(words[color_index + 1], line)?,
                    number(words[color_index + 2], line)?,
                    number(words[color_index + 3], line)?,
                ];
                let mut mesh = match words[0] {
                    "box" => {
                        let dims = [
                            number(words[2], line)?,
                            number(words[3], line)?,
                            number(words[4], line)?,
                        ];
                        if dims.iter().any(|n| *n <= 0.0) {
                            return Err(format!("line {line}: dimensions must be positive"));
                        }
                        prims::box_(dims[0], dims[1], dims[2], c)
                    }
                    "roundbox" => {
                        let dims = [
                            number(words[2], line)?,
                            number(words[3], line)?,
                            number(words[4], line)?,
                        ];
                        let bevel = number(words[5], line)?;
                        if dims.iter().any(|n| *n <= 0.0)
                            || bevel <= 0.0
                            || bevel > dims.into_iter().fold(f64::INFINITY, f64::min) / 2.0
                        {
                            return Err(format!(
                                "line {line}: roundbox dimensions must be positive and bevel at most half the smallest dimension"
                            ));
                        }
                        prims::roundbox(dims[0], dims[1], dims[2], bevel, c)
                    }
                    "sphere" => {
                        let r = number(words[2], line)?;
                        if r <= 0.0 {
                            return Err(format!("line {line}: radius must be positive"));
                        }
                        prims::sphere(
                            r,
                            count(words[3], line, "segments")?,
                            count(words[4], line, "rings")?,
                            c,
                        )
                    }
                    "cylinder" => {
                        let r = number(words[2], line)?;
                        let h = number(words[3], line)?;
                        if r <= 0.0 || h <= 0.0 {
                            return Err(format!("line {line}: radius and height must be positive"));
                        }
                        let cylinder = prims::cylinder(r, h, count(words[4], line, "segments")?, c)
                            .move_by(0.0, -h / 2.0, 0.0);
                        cylinder
                    }
                    "cone" => {
                        let r = number(words[2], line)?;
                        let h = number(words[3], line)?;
                        if r <= 0.0 || h <= 0.0 {
                            return Err(format!("line {line}: radius and height must be positive"));
                        }
                        prims::cone(r, h, count(words[4], line, "segments")?, c).move_by(
                            0.0,
                            -h / 2.0,
                            0.0,
                        )
                    }
                    "capsule" => {
                        let r = number(words[2], line)?;
                        let h = number(words[3], line)?;
                        if r <= 0.0 || h < 2.0 * r {
                            return Err(format!(
                                "line {line}: capsule height must be at least twice its positive radius"
                            ));
                        }
                        prims::capsule(
                            r,
                            h,
                            count(words[4], line, "segments")?,
                            count(words[5], line, "rings")?,
                            c,
                        )
                        .move_by(0.0, -h / 2.0, 0.0)
                    }
                    "torus" => {
                        let major = number(words[2], line)?;
                        let minor = number(words[3], line)?;
                        if major <= minor || minor <= 0.0 {
                            return Err(format!(
                                "line {line}: torus major radius must exceed its positive minor radius"
                            ));
                        }
                        prims::torus(
                            major,
                            minor,
                            count(words[4], line, "segments")?,
                            count(words[5], line, "sides")?,
                            c,
                        )
                    }
                    _ => unreachable!(),
                };
                let mut suffix = color_index + 4;
                if words.len() >= suffix + 3
                    && words[suffix..suffix + 3]
                        .iter()
                        .all(|word| word.parse::<f64>().is_ok())
                {
                    mesh = mesh
                        .rotate(Axis::X, number(words[suffix], line)?)
                        .rotate(Axis::Y, number(words[suffix + 1], line)?)
                        .rotate(Axis::Z, number(words[suffix + 2], line)?);
                    suffix += 3;
                }
                mesh = mesh.move_by(p[0], p[1], p[2]).named(name);
                for modifier in &words[suffix..] {
                    mesh = match *modifier {
                        "metal" => mesh.metallic(),
                        "smooth" => mesh.shade_smooth(),
                        "glow" => mesh.glowing(),
                        _ => {
                            return Err(format!(
                                "line {line}: unknown part modifier `{modifier}` (use metal, smooth or glow)"
                            ));
                        }
                    };
                }
                parts.push(mesh);
            }
            other => {
                return Err(format!(
                    "line {line}: unknown or malformed declaration `{other}`"
                ));
            }
        }
    }

    if parts.is_empty() {
        return Err("model must declare at least one part".into());
    }
    let mesh = Mesh::join(parts.iter());
    Ok(Model {
        mesh,
        meta: Meta {
            title,
            style,
            expect,
            ..Meta::default()
        },
        lods: Vec::new(),
        collision: None,
        extra: None,
        rig: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_named_static_assembly() {
        let model = run(
            "model \"Arm\"\nstyle toon\nexpect height 0.8..1.2\nbox base 0.6 0.2 0.5 #cccccc 0 0.1 0\nbox arm 0.2 0.6 0.2 #4d80cc 0 0.5 0",
        )
        .unwrap();
        assert_eq!(model.meta.title.as_deref(), Some("Arm"));
        assert_eq!(model.meta.style.as_deref(), Some("toon"));
        assert_eq!(model.mesh.grp().len(), 2);
        assert_eq!(model.mesh.f.len(), 24);
        assert!((model.mesh.bounds().1.y - 0.8).abs() < 1e-12);
        assert_eq!(model.meta.expect.unwrap()["height"][1], json!(1.2));
    }

    #[test]
    fn rejects_bad_and_duplicate_parts() {
        assert!(run("box base 1 1 1 red 0 0 0")
            .unwrap_err()
            .contains("#RRGGBB"));
        assert!(
            run("box base 1 1 1 #ffffff 0 0 0\nbox base 1 1 1 #ffffff 0 0 0")
                .unwrap_err()
                .contains("duplicate")
        );
        assert!(run("box base 0 1 1 #ffffff 0 0 0")
            .unwrap_err()
            .contains("positive"));
    }

    #[test]
    fn supports_centered_cones_and_local_rotation() {
        let model = run("cone tip 0.2 0.6 16 #ff0000 1 0.3 0 0 0 90").unwrap();
        let (lo, hi) = model.mesh.bounds();
        assert!((lo.x - 0.7).abs() < 1e-12 && (hi.x - 1.3).abs() < 1e-12);
        assert!((lo.y - 0.1).abs() < 1e-12 && (hi.y - 0.5).abs() < 1e-12);
        assert_eq!(model.mesh.f.len(), 48);
    }

    #[test]
    fn supports_capsules_and_tori_as_static_detail() {
        let model = run(
            "capsule handle 0.1 0.8 16 6 #336699 0 0.4 0\ntorus collar 0.2 0.04 24 8 #ddaa44 0 0.4 0",
        )
        .unwrap();
        assert_eq!(model.mesh.grp().len(), 2);
        let (lo, hi) = model.mesh.bounds();
        assert!((lo.y - 0.0).abs() < 1e-12);
        assert!((hi.y - 0.8).abs() < 1e-12);
    }

    #[test]
    fn validates_capsule_and_torus_dimensions() {
        assert!(run("capsule bad 0.2 0.3 12 4 #ffffff 0 0 0")
            .unwrap_err()
            .contains("at least twice"));
        assert!(run("torus bad 0.1 0.1 12 6 #ffffff 0 0 0")
            .unwrap_err()
            .contains("major radius must exceed"));
    }

    #[test]
    fn supports_visual_modifiers_after_optional_rotation() {
        let model = run(
            "torus ring 0.2 0.03 24 8 #ddaa44 0 0 0 metal smooth\nsphere lamp 0.05 16 8 #ffdd44 0 1 0 glow",
        )
        .unwrap();
        assert!(model.mesh.metal.contains("ring"));
        assert!(model.mesh.smooth.contains("ring"));
        assert!(model.mesh.glow.contains("lamp"));
        assert!(run("box bad 1 1 1 #ffffff 0 0 0 shiny")
            .unwrap_err()
            .contains("unknown part modifier"));
    }

    #[test]
    fn builds_rounded_boxes_with_checked_bevels() {
        let model = run("roundbox base 0.8 0.2 0.6 0.04 #536d86 0 0.1 0").unwrap();
        let (lo, hi) = model.mesh.bounds();
        assert!((lo.x + 0.4).abs() < 0.005 && (hi.x - 0.4).abs() < 0.005);
        assert!((lo.y - 0.0).abs() < 0.005 && (hi.y - 0.2).abs() < 0.005);
        assert!(run("roundbox base 0.1 0.1 0.1 0.06 #ffffff 0 0 0")
            .unwrap_err()
            .contains("bevel at most half"));
    }

    #[test]
    fn mirrors_named_parts_and_carries_visual_flags() {
        let model =
            run("torus left 0.2 0.03 24 8 #ddaa44 -0.5 0 0 metal\nmirror left right x").unwrap();
        assert_eq!(model.mesh.grp().len(), 2);
        assert!(model.mesh.metal.contains("left"));
        assert!(model.mesh.metal.contains("right"));
        let (lo, hi) = model.mesh.bounds();
        assert!((lo.x + hi.x).abs() < 1e-12);
        assert!(run("mirror missing copy x")
            .unwrap_err()
            .contains("source `missing` not found"));
    }
}
