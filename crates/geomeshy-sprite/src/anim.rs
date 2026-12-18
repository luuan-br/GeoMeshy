//! Animated sprite sheets and their export: frame grid metadata, a Godot 4 `SpriteFrames`
//! resource (for `AnimatedSprite2D`/`AnimatedSprite3D`) and a JSON description.

use std::fmt::Write;
use std::path::Path;

use crate::{palette, Canvas};

/// How a sheet splits into an animation: frames of `frame` pixels, left to right; each row
/// is one variant (for example a facing direction) named by `rows`.
#[derive(Clone, Debug, PartialEq)]
pub struct Anim {
    pub frame: [usize; 2],
    pub fps: f64,
    pub looped: bool,
    pub rows: Vec<String>,
}

impl Anim {
    pub fn columns(&self, c: &Canvas) -> usize {
        (c.w / self.frame[0].max(1)).max(1)
    }

    pub fn row_count(&self, c: &Canvas) -> usize {
        (c.h / self.frame[1].max(1)).max(1)
    }

    /// Name of row `r` (its label, or its number when unnamed).
    pub fn row_name(&self, r: usize) -> String {
        self.rows.get(r).cloned().unwrap_or_else(|| r.to_string())
    }

    pub fn check(&self, c: &Canvas) -> Result<(), String> {
        let [w, h] = self.frame;
        if w == 0 || h == 0 || c.w % w != 0 || c.h % h != 0 {
            return Err(format!("a {}x{} sheet does not split into {w}x{h} frames", c.w, c.h));
        }
        if !self.rows.is_empty() && self.rows.len() != c.h / h {
            return Err(format!("{} row names for {} rows of frames", self.rows.len(), c.h / h));
        }
        if !(self.fps > 0.0 && self.fps <= 120.0) {
            return Err("fps must be in (0, 120]".into());
        }
        Ok(())
    }
}

/// One sprite a script built: a still image or an animated sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct SpriteItem {
    pub name: String,
    pub canvas: Canvas,
    pub anim: Option<Anim>,
}

impl SpriteItem {
    pub fn still(name: &str, canvas: Canvas) -> SpriteItem {
        SpriteItem { name: name.into(), canvas, anim: None }
    }

    /// File base name for an item of a file saved as `stem`.
    pub fn base(&self, stem: &str) -> String {
        if self.name.is_empty() { stem.into() } else { format!("{stem}_{}", self.name) }
    }

    /// Godot animation names, one per row.
    fn anim_names(&self, stem: &str) -> Vec<String> {
        let base = if self.name.is_empty() { stem.to_string() } else { self.name.clone() };
        match &self.anim {
            Some(a) if a.row_count(&self.canvas) > 1 => {
                (0..a.row_count(&self.canvas)).map(|r| format!("{base}_{}", a.row_name(r))).collect()
            }
            _ => vec![base],
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn num(x: f64) -> String {
    let s = format!("{}", (x * 1000.0).round() / 1000.0);
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// Godot 4 `SpriteFrames` `.tres` for the animated items. Each sheet is referenced by a path
/// relative to the resource (`<stem>_<name>.png`), and each row becomes one animation.
pub fn sprite_frames(items: &[SpriteItem], stem: &str) -> String {
    let mut ext = String::new();
    let mut subs = String::new();
    let mut anims = vec![];
    let mut n = 0;
    for (i, it) in items.iter().enumerate() {
        let Some(a) = &it.anim else { continue };
        let _ = writeln!(ext, "[ext_resource type=\"Texture2D\" path=\"{}.png\" id=\"sheet_{i}\"]\n", it.base(stem));
        let [fw, fh] = a.frame;
        for (r, name) in it.anim_names(stem).iter().enumerate() {
            let mut frames = vec![];
            for c in 0..a.columns(&it.canvas) {
                n += 1;
                let id = format!("AtlasTexture_{n}");
                let _ = writeln!(
                    subs,
                    "[sub_resource type=\"AtlasTexture\" id=\"{id}\"]\natlas = ExtResource(\"sheet_{i}\")\nregion = Rect2({}, {}, {fw}, {fh})\n",
                    c * fw,
                    r * fh
                );
                frames.push(format!("{{\n\"duration\": 1.0,\n\"texture\": SubResource(\"{id}\")\n}}"));
            }
            anims.push(format!(
                "{{\n\"frames\": [{}],\n\"loop\": {},\n\"name\": &\"{}\",\n\"speed\": {}\n}}",
                frames.join(", "),
                a.looped,
                esc(name),
                num(a.fps)
            ));
        }
    }
    let sheets = items.iter().filter(|i| i.anim.is_some()).count();
    format!(
        "[gd_resource type=\"SpriteFrames\" load_steps={} format=3]\n\n{ext}{subs}[resource]\nanimations = [{}]\n",
        sheets + n + 1,
        anims.join(", ")
    )
}

/// JSON description of every item: file, size and, for sheets, the frame grid.
pub fn json(items: &[SpriteItem], stem: &str) -> String {
    let mut parts = vec![];
    for it in items {
        let mut s = format!(
            "    {{ \"name\": \"{}\", \"file\": \"{}.png\", \"w\": {}, \"h\": {}",
            esc(&it.name),
            esc(&it.base(stem)),
            it.canvas.w,
            it.canvas.h
        );
        if let Some(a) = &it.anim {
            let rows: Vec<String> = (0..a.row_count(&it.canvas))
                .map(|r| format!("\"{}\"", esc(&a.row_name(r))))
                .collect();
            let names: Vec<String> = it.anim_names(stem).iter().map(|n| format!("\"{}\"", esc(n))).collect();
            let _ = write!(
                s,
                ", \"frame\": [{}, {}], \"columns\": {}, \"rows\": [{}], \"animations\": [{}], \"fps\": {}, \"loop\": {}",
                a.frame[0],
                a.frame[1],
                a.columns(&it.canvas),
                rows.join(", "),
                names.join(", "),
                num(a.fps),
                a.looped
            );
        }
        s.push_str(" }");
        parts.push(s);
    }
    format!("{{\n  \"sprites\": [\n{}\n  ]\n}}\n", parts.join(",\n"))
}

/// Write every item (`<base>.png` and a zoomed `<base>_xN.png` on `bg`), the palette
/// (`<stem>_paleta.gpl` and `.png`), and when any item is animated, `<stem>.tres`
/// (Godot `SpriteFrames`) and `<stem>.json`. Returns the file names.
pub fn write_all(items: &[SpriteItem], dir: &Path, stem: &str, zoom: usize, bg: u32) -> std::io::Result<Vec<String>> {
    std::fs::create_dir_all(dir)?;
    let mut files = vec![];
    for it in items {
        let base = it.base(stem);
        it.canvas.save(&dir.join(format!("{base}.png")))?;
        it.canvas.on_background(bg).zoom(zoom).save(&dir.join(format!("{base}_x{zoom}.png")))?;
        files.push(format!("{base}.png"));
    }
    let pal = palette::of(&items.iter().map(|i| &i.canvas).collect::<Vec<_>>());
    std::fs::write(dir.join(format!("{stem}_paleta.gpl")), palette::gpl(stem, &pal))?;
    palette::strip(&pal).save(&dir.join(format!("{stem}_paleta.png")))?;
    files.push(format!("{stem}_paleta.gpl"));
    if items.iter().any(|i| i.anim.is_some()) {
        std::fs::write(dir.join(format!("{stem}.tres")), sprite_frames(items, stem))?;
        files.push(format!("{stem}.tres"));
    }
    std::fs::write(dir.join(format!("{stem}.json")), json(items, stem))?;
    files.push(format!("{stem}.json"));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> SpriteItem {
        SpriteItem {
            name: "andar".into(),
            canvas: Canvas::new(64, 32),
            anim: Some(Anim { frame: [16, 16], fps: 10.0, looped: true, rows: vec!["S".into(), "N".into()] }),
        }
    }

    #[test]
    fn godot_sprite_frames_has_one_animation_per_row() {
        let s = sprite_frames(&[sheet(), SpriteItem::still("icone", Canvas::new(8, 8))], "heroi");
        assert!(s.starts_with("[gd_resource type=\"SpriteFrames\" load_steps=10 format=3]"));
        assert!(s.contains("path=\"heroi_andar.png\""));
        assert_eq!(s.matches("type=\"AtlasTexture\"").count(), 8);
        assert!(s.contains("\"name\": &\"andar_S\""));
        assert!(s.contains("\"name\": &\"andar_N\""));
        assert!(s.contains("region = Rect2(48, 16, 16, 16)"));
        assert!(s.contains("\"speed\": 10.0"));
        assert!(!s.contains("icone"));
    }

    #[test]
    fn json_and_checks() {
        let j = json(&[sheet()], "heroi");
        assert!(j.contains("\"columns\": 4") && j.contains("\"rows\": [\"S\", \"N\"]"));
        let a = sheet().anim.unwrap();
        assert!(a.check(&Canvas::new(64, 32)).is_ok());
        assert!(a.check(&Canvas::new(60, 32)).unwrap_err().contains("does not split"));
        let three = Anim { rows: vec!["a".into(); 3], ..a };
        assert!(three.check(&Canvas::new(64, 32)).unwrap_err().contains("row names"));
    }
}
