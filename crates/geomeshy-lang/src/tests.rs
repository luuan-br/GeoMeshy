use super::*;

fn mesh(src: &str) -> Mesh {
    eval_mesh(src).unwrap_or_else(|e| panic!("{src}\n{e}"))
}

#[test]
fn ints_and_floats_both_work() {
    assert_eq!(mesh("box(1, 0.6, 0.08)").f.len(), 12);
    assert_eq!(mesh("cylinder(0.5, 1, 8, [1, 0, 0])").c[0], [1.0, 0.0, 0.0]);
    assert_eq!(mesh("sphere(1, 8, 6, 0xff0000)").c[0], [1.0, 0.0, 0.0]);
}

#[test]
fn parametric_roundbox_is_available_to_rhai() {
    let m = mesh("roundbox(0.64, 0.12, 0.52, 0.025, hx(0x28394b))");
    assert_eq!(m.f.len(), 588);
    assert!(m.volume() > 0.0);
}

#[test]
fn transforms_and_names() {
    let m = mesh("join([box(1, 1, 1).move(0, 0.5, 0).named(\"a\"), box(1, 1, 1).move([2, 0, 0]).named(\"b\").metallic()])");
    assert_eq!(m.grp().len(), 2);
    assert!(m.metal.contains("b"));
    let r = mesh("box(1, 2, 3).rotate(\"y\", 90).scale(2)");
    assert!((r.volume() - 48.0).abs() < 1e-9);
    assert!(eval_mesh("box(1, 1, 1).rotate(\"w\", 90)")
        .unwrap_err()
        .contains("axis"));
}

#[test]
fn callbacks() {
    let m = mesh("box(1, 1, 1).paint_where(|p| p.y > 0.4, [1, 0, 0])");
    assert_eq!(m.c.iter().filter(|c| **c == [1.0, 0.0, 0.0]).count(), 2);
    assert_eq!(mesh("box(1, 1, 1).drop_where(|p| p.y > 0.4)").f.len(), 10);
    let k = 0.25;
    let s = mesh(&format!(
        "let k = {k}; box(1, 1, 1).map_vertices(|p| p * 2.0 + vec3(0, k, 0))"
    ));
    assert!((s.bounds().0.y - (-1.0 + k)).abs() < 1e-12);
    let c =
        mesh("box(1, 1, 1).paint_by(|c, n| if n.y > 0.5 { 0x00ff00 } else { [0.1, 0.1, 0.1] })");
    assert_eq!(c.c.iter().filter(|c| **c == [0.0, 1.0, 0.0]).count(), 2);
}

#[test]
fn sdf_scene_mesh() {
    let m = mesh(
        r#"let body = sdf::scene([sdf::part(sdf::sphere([0, 0.5, 0], 0.2), [1, 0, 0], "a"),
                                    sdf::part(sdf::capsule([0, 0.5, 0], [0.3, 0.5, 0], 0.08), [0, 0, 1], "b")], 0.02);
           sdf::mesh(body, #{ res: 0.02 })"#,
    );
    assert!(m.f.len() > 300);
    assert!(m.c.contains(&[1.0, 0.0, 0.0]) && m.c.contains(&[0.0, 0.0, 1.0]));
    assert!(
        eval_mesh("sdf::mesh(sdf::sphere([0,0,0], 1), #{ resolution: 1 })")
            .unwrap_err()
            .contains("unknown option")
    );
}

#[test]
fn procedural_and_noise() {
    assert!(mesh("arch::wall(12)").f.len() == 1458);
    assert!(!mesh("scenery::tree(3, true)").is_empty());
    assert!(!mesh(
        "let i = scenery::island(1, 20, 20, 60); i.add_pond(3, 3, 2); i.ground() + i.water()"
    )
    .is_empty());
    let e = engine(None);
    let v: f64 = e.eval("fbm(0.4, 0.9, 3)").unwrap();
    assert!((v - 0.6547940164676604).abs() < 1e-12);
    let r: f64 = e.eval("let r = rng(5); r.range(2, 3)").unwrap();
    assert!((2.0..3.0).contains(&r));
}

#[test]
fn model_contract() {
    let src = r#"
        const TITLE = "Robot";
        const EXPECT = #{ height: [0.8, 1.2] };
        const RULER = 0.1;
        const NOTES = ["a", "b"];
        const VIEWS = ["front", "side"];
        const STYLE = "toon";
        const MATERIALS = #{ base: #{ metallic: 0.7 } };
        const H = 1.0;
        fn build() { box(0.6, global::H, 0.5).move(0, 0.5, 0).named("base") }
        fn build_lods() { #{ "10": box(1, 1, 1), "2": box(1, 1, 1) } }
        fn build_collision() { box(1, 1, 1).named("collision") }
        fn extra_checks(m) { #{ tris: m.triangles } }
    "#;
    let m = run_model(src, None).unwrap();
    assert_eq!(m.meta.title.as_deref(), Some("Robot"));
    assert_eq!(m.meta.ruler, Some(0.1));
    assert_eq!(m.meta.notes, vec!["a", "b"]);
    assert_eq!(m.meta.expect.unwrap()["height"][1], serde_json::json!(1.2));
    assert_eq!(
        m.meta.materials.unwrap()["base"]["metallic"],
        serde_json::json!(0.7)
    );
    assert_eq!(
        m.lods.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        vec!["2", "10"]
    );
    assert!(m.collision.is_some());
    assert_eq!(m.extra.unwrap()["tris"], serde_json::json!(12));
    assert!((m.mesh.bounds().1.y - 1.0).abs() < 1e-12);
}

#[test]
fn errors_are_helpful() {
    assert!(run_model("fn nope() { 1 }", None)
        .unwrap_err()
        .contains("fn build()"));
    assert!(run_model("fn build() { 1 }", None)
        .unwrap_err()
        .contains("must return a mesh"));
    assert!(run_model("fn build() { box(1, 1) }", None)
        .unwrap_err()
        .contains("box"));
    let e = run_model("const RULER = \"x\"; fn build() { box(1,1,1) }", None).unwrap_err();
    assert!(e.contains("RULER"), "{e}");
}

#[test]
fn sandbox_has_no_imports_without_base() {
    assert!(run_model("import \"x\" as x; fn build() { box(1,1,1) }", None).is_err());
}

#[test]
fn imports_resolve_next_to_the_model() {
    let dir = std::env::temp_dir().join(format!("gm-lang-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("base.rhai"),
        "export const W = 2.0;\nfn part() { box(global::W, 1, 1) }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("model.rhai"),
        "import \"base\" as b;\nfn build() { b::part().named(\"p\") }\n",
    )
    .unwrap();
    let m = load_model(&dir.join("model.rhai")).unwrap();
    assert!((m.mesh.bounds().1.x - 1.0).abs() < 1e-12);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn time_limit_stops_runaway_scripts() {
    let e = run_model_limited(
        "fn build() { loop { } }",
        None,
        Some(Duration::from_millis(50)),
    )
    .unwrap_err();
    assert!(e.contains("time limit"), "{e}");
}

// --- pixel sprites ---

fn sprites(src: &str) -> Vec<(String, Canvas)> {
    run_sprites(src, None).unwrap_or_else(|e| panic!("{src}\n{e}"))
}

#[test]
fn sprite_draws_shades_and_outlines() {
    let s = sprites(
        "fn build() {
            let s = sprite(16, 16);
            s.ellipse(8, 8, 5, 5, ramp(0xf5c49c));
            s.px(8, 8, 0x102030);
            s.outline(0x181425);
            s
        }",
    );
    assert_eq!(s.len(), 1);
    let c = &s[0].1;
    assert_eq!((c.w, c.h), (16, 16));
    assert_eq!(c.get(8, 8), Some([0x10, 0x20, 0x30, 255]));
    assert_eq!(c.get(8, 2), Some([0x18, 0x14, 0x25, 255])); // outline above the disc
    assert!(c.colors().len() >= 4); // light, mid, dark, pixel and outline
}

#[test]
fn sprite_helpers_share_the_canvas_and_copy_is_independent() {
    let s = sprites(
        "fn dot(s, x) { s.px(x, 0, 0xff0000); }
         fn build() {
            let a = sprite(4, 1);
            dot(a, 1);
            let b = a.copy();
            dot(a, 2);
            #{ a: a, b: b, flip: a.mirror_x() }
        }",
    );
    let by = |n: &str| s.iter().find(|(k, _)| k == n).unwrap().1.clone();
    assert_eq!(by("a").colors().len(), 1);
    assert!(by("a").is_opaque(1, 0) && by("a").is_opaque(2, 0));
    assert!(by("b").is_opaque(1, 0) && !by("b").is_opaque(2, 0));
    assert!(by("flip").is_opaque(2, 0) && by("flip").is_opaque(1, 0));
}

#[test]
fn sprite_sheet_erase_and_errors() {
    let s = sprites(
        "fn build() {
            let a = sprite(4, 4);
            a.rect(0, 0, 4, 4, 0xffffff);
            a.rect(1, 1, 2, 2, -1);
            sheet([[a, a.mirror_x()], [a]])
        }",
    );
    let c = &s[0].1;
    assert_eq!((c.w, c.h), (8, 8));
    assert!(!c.is_opaque(1, 1) && c.is_opaque(0, 0) && !c.is_opaque(6, 6));
    assert!(run_sprites("fn build() { sprite(4, 4).rect(0, 0, 2, 2, 1.5) }", None).is_err());
    assert!(run_sprites("fn build() { 5 }", None).unwrap_err().contains("sprite"));
    assert!(run_sprites("let x = 1;", None).unwrap_err().contains("build"));
}

#[test]
fn run_any_tells_models_from_sprites() {
    let m = crate::run_any("fn build() { box(1, 1, 1) }", None, false, None).unwrap();
    assert!(matches!(m, crate::Output::Model(_)));
    let s = crate::run_any("fn build() { sprite(4, 4) }", None, false, None).unwrap();
    assert!(matches!(s, crate::Output::Sprites(ref v) if v.len() == 1));
    let e = crate::run_any("fn build() { 3 }", None, false, None).unwrap_err();
    assert!(e.contains("must return"), "{e}");
}

#[test]
fn particle_effects_from_scripts() {
    let src = r#"
        fn build() {
            let t = sprite(4, 2);
            t.rect(0, 0, 4, 2, 0xffffff);
            let a = particles(#{ name: "a", amount: 12, lifetime: 0.5, spread: 30, velocity: [1, 2],
                                 gravity: 9.8, color: [[0, 0xffc45c, 1], [1, 0xe86c4a, 0]],
                                 size_curve: [[0, 1], [1, 0]], texture: t, frames: [2, 1],
                                 blend: "add", shape: "sphere", radius: 0.2 });
            effect("teste", [a, a.copy(#{ name: "b", lifetime: 0.25 })], #{ frames: 4, size: 32 })
        }
    "#;
    let out = crate::run_any(src, None, false, None).unwrap();
    let crate::Output::Effect(fx) = out else { panic!("not an effect") };
    assert_eq!(fx.emitters.len(), 2);
    assert_eq!(fx.emitters[0].frames, [2, 1]);
    assert_eq!(fx.emitters[0].gravity, [0.0, -9.8, 0.0]);
    assert!((fx.duration() - 0.5).abs() < 1e-9);
    assert_eq!(fx.bake().w, 128);
    // a bare list of particles is an effect too
    let one = crate::run_any("fn build() { [particles()] }", None, false, None).unwrap();
    assert!(matches!(one, crate::Output::Effect(_)));
    let e = crate::run_any("fn build() { particles(#{ amout: 3 }) }", None, false, None).unwrap_err();
    assert!(e.contains("unknown key `amout`"), "{e}");
    let e = crate::run_any(
        "fn build() { let t = sprite(5, 4); particles(#{ texture: t, frames: [2, 1] }) }",
        None, false, None,
    )
    .unwrap_err();
    assert!(e.contains("does not split"), "{e}");
}

#[test]
fn animations_and_palettes() {
    let src = r#"
        fn quadro(i) { let s = sprite(8, 8); s.rect(i, 0, 2, 8, 0xff0000); s }
        fn build() {
            let andar = anim([[quadro(0), quadro(2), quadro(4)], [quadro(1), quadro(3), quadro(5)]],
                             #{ fps: 10, repeat: true, rows: ["S", "N"] });
            let folha = sheet([[quadro(0), quadro(1)]]).anim(#{ frame: 8, fps: 4, repeat: false });
            let p = quadro(0);
            p.quantize("pico8");
            p.swap([0xff004d], [0x29adff]);
            #{ andar: andar, folha: folha, icone: p }
        }
    "#;
    let items = crate::run_sprite_items(src, None).unwrap();
    let get = |n: &str| items.iter().find(|i| i.name == n).unwrap();
    let a = get("andar").anim.clone().unwrap();
    assert_eq!((a.frame, a.rows.len(), a.fps), ([8, 8], 2, 10.0));
    assert_eq!(get("andar").canvas.w, 24);
    assert!(!get("folha").anim.as_ref().unwrap().looped);
    assert!(get("icone").anim.is_none());
    assert_eq!(get("icone").canvas.colors(), vec![0x29adff]);
    let e = crate::run_sprite_items("fn build() { sprite(10, 8).anim(#{ frame: 4 }) }", None).unwrap_err();
    assert!(e.contains("does not split"), "{e}");
    let e = crate::run_sprite_items("fn build() { let s = sprite(4, 4); s.quantize(\"nes\"); s }", None).unwrap_err();
    assert!(e.contains("unknown palette"), "{e}");
}

#[test]
fn api_signatures_cover_every_kind_of_asset() {
    let api = crate::api_signatures().join("\n");
    for f in ["sphere(", "join(", "sprite(", "anim(", "particles(", "effect(", "quantize("] {
        assert!(api.contains(f), "missing {f}");
    }
    assert!(!api.contains("get$"));
}

#[test]
fn rigged_models_from_scripts() {
    let src = r#"
        fn build() {
            let corpo = join([box(0.2, 0.6, 0.2).move(0, 0.3, 0).named("perna"),
                              box(0.05, 0.3, 0.05).move(0.1, 0.5, 0).named("espada")]);
            let sk = skeleton();
            sk.bone("quadril", "", [0, 0.6, 0]);
            sk.bone("coxa_e", "quadril", [0.1, 0.55, 0]);
            sk.bone("canela_e", "coxa_e", [0.1, 0.3, 0]);
            sk.mirror_x("_e", "_d");
            let andar = clip("andar", 1.0);
            andar.rot("coxa_e", [[0, 20, 0, 0], [0.5, -20, 0, 0]]);
            andar.pos("quadril", [[0, 0, 0, 0], [0.25, 0, 0.02, 0]]);
            rig(corpo, sk, [andar, clip("parado", 2.0, false)], #{ bind: #{ espada: "canela_d" } })
        }
    "#;
    let m = crate::run_model(src, None).unwrap();
    let r = m.rig.expect("rig");
    let names: Vec<&str> = r.skeleton.bones.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["quadril", "coxa_e", "canela_e", "coxa_d", "canela_d"]);
    assert_eq!(r.skeleton.bones[3].head.x, -0.1);
    assert_eq!(r.skeleton.bones[3].parent, Some(0));
    assert_eq!(r.skeleton.bones[4].parent, Some(3));
    assert_eq!(r.clips.len(), 2);
    assert!(!r.clips[1].looped);
    assert_eq!(r.bind, vec![("espada".to_string(), 4)]);
    let any = crate::run_any(src, None, false, None).unwrap();
    assert!(matches!(any, crate::Output::Model(ref m) if m.rig.is_some()));
    let e = crate::run_model("fn build() { let s = skeleton(); s.bone(\"a\", \"\", [0,0,0]); let c = clip(\"x\", 1.0); c.rot(\"b\", [[0,0,0,0]]); rig(box(1,1,1), s, [c]) }", None).unwrap_err();
    assert!(e.contains("no bone named `b`"), "{e}");
}

#[test]
fn empty_starting_points_run() {
    let m = crate::run_any("fn build() { join([]) }", None, false, None).unwrap();
    assert!(matches!(m, crate::Output::Model(ref m) if m.mesh.is_empty()));
    let fx = crate::run_any("fn build() { effect(\"efeito\", [], #{ frames: 8 }) }", None, false, None).unwrap();
    assert!(matches!(fx, crate::Output::Effect(ref f) if f.emitters.is_empty()));
    let s = crate::run_any("fn build() { sprite(32, 32) }", None, false, None).unwrap();
    assert!(matches!(s, crate::Output::Sprites(ref v) if v.len() == 1));
}
