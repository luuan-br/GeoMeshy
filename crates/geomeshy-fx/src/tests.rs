use super::*;

fn sparks() -> Emitter {
    Emitter {
        name: "faíscas".into(),
        amount: 30,
        lifetime: 0.8,
        spread: 40.0,
        velocity: [2.0, 3.0],
        gravity: [0.0, -6.0, 0.0],
        color: Gradient(vec![(0.0, [1.0, 0.9, 0.5, 1.0]), (1.0, [0.9, 0.3, 0.2, 0.0])]),
        size_curve: Curve(vec![(0.0, 1.0), (1.0, 0.2)]),
        ..Emitter::default()
    }
}

#[test]
fn looping_emitters_repeat_every_lifetime() {
    let fx = Effect::new("x", vec![sparks()]);
    assert!((fx.duration() - 0.8).abs() < 1e-9);
    let a = fx.sample(0.13);
    let b = fx.sample(0.13 + 0.8 * 3.0);
    assert_eq!(a[0].len(), b[0].len());
    for (p, q) in a[0].iter().zip(&b[0]) {
        for i in 0..3 {
            assert!((p.pos[i] - q.pos[i]).abs() < 1e-6);
        }
    }
    // a looping emitter is full from the first frame
    assert_eq!(fx.sample(0.0)[0].len(), 30);
}

#[test]
fn one_shot_bursts_then_ends() {
    let e = Emitter { one_shot: true, explosiveness: 1.0, ..sparks() };
    let fx = Effect::new("x", vec![e]);
    assert!((fx.duration() - 0.8).abs() < 1e-9);
    assert_eq!(fx.sample(0.0)[0].len(), 30);
    assert_eq!(fx.sample(0.81)[0].len(), 0);
    assert!(fx.sample(-0.1)[0].is_empty());
}

#[test]
fn gravity_pulls_and_damping_slows() {
    let e = Emitter { spread: 0.0, velocity: [2.0, 2.0], one_shot: true, explosiveness: 1.0, ..sparks() };
    let free = &Effect::new("x", vec![e.clone()]).sample(0.4)[0][0];
    // y = 2*0.4 - 0.5*6*0.16
    assert!((free.pos[1] - 0.32).abs() < 1e-9, "{:?}", free.pos);
    let damped = Emitter { damping: [3.0, 3.0], ..e };
    let d = &Effect::new("x", vec![damped]).sample(0.4)[0][0];
    assert!(d.pos[1] < free.pos[1]);
}

#[test]
fn mixed_lifetimes_loop_on_a_common_period() {
    let a = sparks();
    let b = Emitter { lifetime: 0.4, ..sparks() };
    let c = Emitter { lifetime: 0.3, ..sparks() };
    assert!((Effect::new("x", vec![a.clone(), b]).duration() - 0.8).abs() < 1e-9);
    assert!((Effect::new("x", vec![a, c]).duration() - 2.4).abs() < 1e-9);
}

#[test]
fn bake_draws_frames_with_crisp_alpha() {
    let mut fx = Effect::new("x", vec![sparks()]);
    fx.bake.frames = 4;
    let sheet = fx.bake();
    assert_eq!((sheet.w, sheet.h), (256, 64));
    let lit = sheet.px.iter().filter(|p| p[3] > 0).count();
    assert!(lit > 50, "{lit} pixels drawn");
    assert!(sheet.px.iter().all(|p| p[3] == 0 || p[3] == 255));
}

#[test]
fn godot_scene_lists_every_emitter() {
    let fx = Effect::new("Faísca", vec![sparks(), Emitter { name: "fumaça".into(), blend: Blend::Add, ..sparks() }]);
    let s = godot::scene(&fx, "faisca");
    assert!(s.starts_with("[gd_scene load_steps=15 format=3]"));
    assert_eq!(s.matches("type=\"GPUParticles3D\"").count(), 2);
    assert!(s.contains("path=\"faisca_0_fa_scas.png\""));
    assert!(s.contains("blend_mode = 1"));
    assert!(s.contains("preprocess = 0.8"));
    assert!(s.contains("[node name=\"fa_sca\" type=\"Node3D\"]"));
}

#[test]
fn checks_catch_bad_frames() {
    let mut e = sparks();
    e.texture = Some(geomeshy_sprite::Canvas::new(10, 8));
    e.frames = [3, 1];
    assert!(e.check().unwrap_err().contains("does not split"));
}
