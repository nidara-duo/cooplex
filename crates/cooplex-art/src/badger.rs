//! Барсуки: одна 3D-фигура, которую поворачиваем и двигаем для всех кадров.

use crate::sdf::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq)]
pub enum Pose {
    Idle,
    Walk,
    Climb,
    Push,
    Joy,
    Sleep,
}

/// `mum` — мама (красный шарф и цветок), иначе сын (бирюзовая шапка с помпоном).
/// `t` — доля цикла 0..1.
pub fn badger(p: V, mum: bool, pose: Pose, t: f32) -> Hit {
    let a = t * TAU;
    let yaw = match pose {
        Pose::Idle => 0.35 * (a).sin() * 0.6,
        Pose::Walk | Pose::Push => 0.95,
        Pose::Climb => PI,
        Pose::Joy => 0.15 * a.sin(),
        Pose::Sleep => 0.3,
    };
    let walking = matches!(pose, Pose::Walk | Pose::Push | Pose::Climb);
    let bob = match pose {
        Pose::Walk | Pose::Push | Pose::Climb => (2.0 * a).cos() * 0.014,
        Pose::Joy => a.sin().abs() * 0.07,
        Pose::Sleep => a.sin() * 0.004 - 0.03,
        Pose::Idle => a.sin() * 0.006,
    };
    let lean = if pose == Pose::Push { 0.28 } else if pose == Pose::Walk { 0.08 } else { 0.0 };
    let q = (p - V(0.0, bob - 0.02, 0.0)).ry(yaw).rx(-lean);
    // Сын чуть меньше мамы.
    let size = if mum { 1.0 } else { 0.93 };
    let q = V(q.0, q.1 + 0.44, q.2) * (1.0 / size) - V(0.0, 0.44, 0.0);

    let fur = mat(0x6d7486, 0.05).soft(0.6);
    let dark = mat(0x2c303c, 0.15).soft(0.3);
    let white = mat(0xf4f1ea, 0.05).soft(0.8);
    let belly = mat(0xc9ccd6, 0.05).soft(0.7);
    let scarf = if mum { mat(0xd8323c, 0.08) } else { mat(0x1fa7a0, 0.08) }.soft(0.4);

    // Туловище со светлым животом.
    let body_mat = if q.2 > 0.05 && q.0.abs() < 0.13 { belly } else { fur };
    let mut h: Hit = (ell(q, V(0.0, -0.235, 0.0), V(0.215, 0.205, 0.185)), body_mat);

    // Лапы.
    let swing = if walking { a.sin() } else { 0.0 };
    for side in [-1.0f32, 1.0] {
        let s = swing * side;
        let lift = if walking { (a + if side > 0.0 { 0.0 } else { PI }).cos().max(0.0) * 0.05 } else { 0.0 };
        let foot = V(0.105 * side, -0.425 + lift, 0.05 + s * 0.12);
        h = su(h, (ell(q, foot, V(0.075, 0.05, 0.11)), dark), 0.03);
        let shoulder = V(0.185 * side, -0.13, 0.02);
        let hand = match pose {
            Pose::Joy => V(0.31 * side, 0.12 + 0.03 * (a * 2.0).sin(), 0.08),
            Pose::Push => V(0.12 * side, -0.06 + 0.02 * s, 0.31),
            Pose::Climb => V(0.24 * side, 0.03 - s * 0.13, 0.2),
            Pose::Walk => V(0.235 * side, -0.27, 0.04 - s * 0.15),
            Pose::Sleep => V(0.13 * side, -0.25, 0.17),
            Pose::Idle => V(0.245 * side, -0.27, 0.07),
        };
        h = su(h, (cap(q, shoulder, hand, 0.062, 0.055), dark), 0.02);
    }
    // Хвостик.
    h = su(h, (ell(q, V(0.0, -0.3, -0.21), V(0.05, 0.05, 0.08)), white), 0.03);

    // Голова: белая, с двумя тёмными полосами через глаза.
    let nod = if pose == Pose::Sleep { 0.25 } else { 0.0 };
    let r = (q - V(0.0, 0.08, 0.02)).rx(nod);
    let stripe = {
        let x = r.0.abs();
        let c = 0.118 - 0.028 * (r.2 * 3.0).clamp(0.0, 1.0);
        x > c - 0.05 && x < c + 0.052 && r.1 > -0.12 && r.2 > -0.22
    };
    let head_mat = if stripe { dark } else if r.2 < -0.06 { fur } else { white };
    let mut head: Hit = (ell(r, V(0.0, 0.03, 0.0), V(0.272, 0.222, 0.215)), head_mat);
    head = su(head, (cap(r, V(0.0, -0.02, 0.12), V(0.0, -0.045, 0.255), 0.115, 0.068), head_mat), 0.05);
    for side in [-1.0f32, 1.0] {
        head = su(head, (sphere(r, V(0.205 * side, 0.2, -0.02), 0.072), dark), 0.02);
        head = u(head, (sphere(r, V(0.205 * side, 0.205, 0.028), 0.045), mat(0xe9b9b4, 0.05).soft(0.6)));
        let eye = V(0.108 * side, 0.045, 0.192);
        if pose == Pose::Sleep || (pose == Pose::Idle && (0.86..0.98).contains(&t)) {
            head = u(head, (cap(r, eye + V(-0.03, -0.008, 0.018), eye + V(0.03, -0.008, 0.018), 0.009, 0.009), white));
        } else {
            head = u(head, (sphere(r, eye, 0.05), mat(0xffffff, 0.5)));
            head = u(head, (sphere(r, eye + V(0.0, -0.002, 0.026), 0.034), mat(0x14141c, 0.95)));
            head = u(head, (sphere(r, eye + V(-0.012, 0.016, 0.052), 0.011), mat(0xffffff, 0.2).glow(0.8)));
        }
        head = u(head, (ell(r, V(0.165 * side, -0.045, 0.165), V(0.036, 0.022, 0.02)), mat(0xf3a59c, 0.0).soft(1.0)));
    }
    head = u(head, (ell(r, V(0.0, -0.022, 0.322), V(0.042, 0.032, 0.03)), mat(0x1a1a22, 0.9)));
    if pose == Pose::Joy {
        head = u(head, (ell(r, V(0.0, -0.105, 0.262), V(0.045, 0.034, 0.03)), mat(0x9d3540, 0.3)));
    }

    if mum {
        // Цветок у ушка.
        let c = V(0.185, 0.2, 0.1);
        for k in 0..5 {
            let b = k as f32 * TAU / 5.0;
            head = u(head, (sphere(r, c + V(b.cos() * 0.045, b.sin() * 0.045, 0.0), 0.032), mat(0xff6f91, 0.15).soft(0.6)));
        }
        head = u(head, (sphere(r, c + V(0.0, 0.0, 0.026), 0.026), mat(0xffd34d, 0.2)));
    } else {
        // Вязаная шапка с помпоном.
        let rib = 0.006 * (r.0.atan2(r.2 + 0.001) * 14.0).sin();
        let dome = ell(r, V(0.0, 0.1, -0.01), V(0.262, 0.2, 0.225)) + rib;
        let cut = 0.13 - r.1;
        head = u(head, (dome.max(cut), mat(0x1fa7a0, 0.03).soft(0.5)));
        head = u(head, (hoop(r, V(0.0, 0.135, -0.005), 0.232, 0.036) + rib, mat(0xf2f5f4, 0.03).soft(0.8)));
        head = u(head, (sphere(r, V(0.0, 0.33, -0.01), 0.068) + 0.01 * noise(r * 40.0, 0), white));
    }
    h = su(h, head, 0.025);

    // Шарф с концом, который колышется на ходу.
    let knit = 0.004 * (q.0.atan2(q.2 + 0.001) * 18.0).sin();
    h = u(h, (hoop(q, V(0.0, -0.105, 0.01), 0.165, 0.052) + knit, scarf));
    let wave = if walking { 0.05 * (a * 2.0).sin() } else { 0.01 * a.sin() };
    h = u(h, (cap(q, V(0.08, -0.13, 0.17), V(0.115 + wave, -0.29, 0.2), 0.036, 0.044) + knit, scarf));
    h
}
