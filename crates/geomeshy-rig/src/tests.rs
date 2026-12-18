use super::*;

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A vertical arm: shoulder at y=1, elbow at y=0.5, hand at y=0.
fn arm() -> Rig {
    let mut s = Skeleton::default();
    s.add("ombro", "", v(0.0, 1.0, 0.0), None).unwrap();
    s.add("cotovelo", "ombro", v(0.0, 0.5, 0.0), None).unwrap();
    s.add("mao", "cotovelo", v(0.0, 0.0, 0.0), None).unwrap();
    s.finish(&[false; 3]);
    let bend = Clip {
        name: "dobra".into(),
        length: 1.0,
        looped: true,
        tracks: vec![Track { bone: 1, channel: Channel::Rotation, keys: vec![(0.0, Vec3::ZERO), (0.5, v(0.0, 0.0, 90.0))] }],
    };
    Rig { skeleton: s, clips: vec![bend], bind: vec![], power: 4.0 }
}

#[test]
fn tails_point_at_children() {
    let mut r = arm();
    assert!((r.skeleton.bones[0].tail - v(0.0, 0.5, 0.0)).length() < 1e-9);
    // leaf continues the parent direction
    assert!((r.skeleton.bones[2].tail - v(0.0, -0.2, 0.0)).length() < 1e-9);
    assert!(r.skeleton.add("x", "nada", Vec3::ZERO, None).unwrap_err().contains("no parent"));
}

#[test]
fn euler_and_rotation() {
    let q = euler(v(0.0, 0.0, 90.0));
    let p = rotate(q, v(1.0, 0.0, 0.0));
    assert!((p - v(0.0, 1.0, 0.0)).length() < 1e-9, "{p:?}");
    // X first, then Y: (0,1,0) -> X 90 -> (0,0,1) -> Y 90 -> (1,0,0)
    let p = rotate(euler(v(90.0, 90.0, 0.0)), v(0.0, 1.0, 0.0));
    assert!((p - v(1.0, 0.0, 0.0)).length() < 1e-9, "{p:?}");
}

#[test]
fn weights_follow_the_nearest_bones() {
    let r = arm();
    let w = r.weights(v(0.02, 0.25, 0.0), "");
    assert_eq!(w[0].0, 1, "{w:?}");
    assert!(w[0].1 > 0.8);
    assert!((w.iter().map(|x| x.1).sum::<f64>() - 1.0).abs() < 1e-9);
    let rigid = Rig { bind: vec![("espada".into(), 2)], ..arm() };
    assert_eq!(rigid.weights(v(0.0, 0.9, 0.0), "espada")[0], (2, 1.0));
}

#[test]
fn pose_bends_the_forearm_and_loops() {
    let r = arm();
    let m = Mesh::new(vec![v(0.0, 0.75, 0.0), v(0.0, 0.0, 0.0), v(0.0, 0.1, 0.0)], vec![[0, 1, 2]], [1.0, 1.0, 1.0]);
    let p = r.pose(&m, 0, 0.5);
    // the upper arm stays; the hand swings 90 degrees about z around the elbow (y=0.5)
    assert!((p.v[0] - m.v[0]).length() < 0.02, "{:?}", p.v[0]);
    assert!((p.v[1] - v(0.5, 0.5, 0.0)).length() < 0.02, "{:?}", p.v[1]);
    // the loop wraps back to the rest pose
    let end = r.pose(&m, 0, 1.0);
    assert!((end.v[1] - m.v[1]).length() < 1e-6);
    // first key repeated at the end for a looping clip
    let c = &r.clips[0];
    assert_eq!(c.keys(&c.tracks[0]).last().unwrap().0, 1.0);
}

#[test]
fn checks() {
    let mut r = arm();
    r.clips[0].tracks[0].keys = vec![(0.5, Vec3::ZERO), (0.2, Vec3::ZERO)];
    assert!(r.check().unwrap_err().contains("increase"));
}
