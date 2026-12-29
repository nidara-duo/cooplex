//! Рисует всю графику игры и кладёт её в `crates/cooplex/assets/`.
//! Запуск: `cargo run --release -p cooplex-art`. Нужен, только если хочется что-то перерисовать.

mod badger;
mod sdf;

use badger::{badger, Pose};
use rayon::prelude::*;
use sdf::*;
use std::f32::consts::{PI, TAU};
use std::path::Path;

/// Клетка атласа, рисунок внутри неё и сколько точек приходится на одну клетку поля.
const SLOT: usize = 128;
const ART: usize = 120;
const TILE: f32 = 96.0;
const COLS: usize = 16;
const SMALL: usize = 24;

type Px = Vec<[f32; 4]>;

struct Sprite {
    name: String,
    draw: Box<dyn Fn(f32, f32) -> [f32; 4] + Send + Sync>,
}

/// Рисует картинку w×h: `f` получает координаты в клетках поля (центр — ноль, y вверх).
fn paint(w: usize, h: usize, per_tile: f32, ss: usize, f: impl Fn(f32, f32) -> [f32; 4] + Sync) -> Px {
    let mut out = vec![[0.0f32; 4]; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        for (i, px) in row.iter_mut().enumerate() {
            for s in 0..ss * ss {
                let sx = (i as f32 + ((s % ss) as f32 + 0.5) / ss as f32 - w as f32 / 2.0) / per_tile;
                let sy = (h as f32 / 2.0 - j as f32 - ((s / ss) as f32 + 0.5) / ss as f32) / per_tile;
                let c = f(sx, sy);
                for k in 0..4 {
                    px[k] += c[k] / (ss * ss) as f32;
                }
            }
        }
    });
    out
}

/// Из «умноженных на прозрачность» линейных цветов в обычные байты PNG.
fn bytes(px: &Px) -> Vec<u8> {
    let enc = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
    px.iter()
        .flat_map(|c| {
            let a = c[3].clamp(0.0, 1.0);
            let k = if a > 0.0 { 1.0 / a } else { 0.0 };
            [enc(c[0] * k), enc(c[1] * k), enc(c[2] * k), (a * 255.0 + 0.5) as u8]
        })
        .collect()
}

fn save(path: &Path, w: usize, h: usize, px: &Px) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("не создать файл"));
    let mut e = png::Encoder::new(file, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::High);
    e.write_header().unwrap().write_image_data(&bytes(px)).unwrap();
}

fn solid(name: &str, plane: Option<f32>, s: impl Fn(V) -> Hit + Send + Sync + 'static) -> Sprite {
    let draw = move |x: f32, y: f32| {
        let mut c = look(&s, x, y, plane);
        if c[3] < 1.0 {
            // Тень тает к краю картинки, иначе она обрезалась бы квадратом.
            c[3] *= step(0.61, 0.46, x.abs().max(y.abs()));
        }
        c
    };
    Sprite { name: name.into(), draw: Box::new(draw) }
}
fn flat(name: &str, f: impl Fn(f32, f32) -> [f32; 4] + Send + Sync + 'static) -> Sprite {
    Sprite { name: name.into(), draw: Box::new(f) }
}
fn over(c: [f32; 3], a: f32) -> [f32; 4] {
    [c[0] * a, c[1] * a, c[2] * a, a]
}
fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Силуэт клетки грунта. Биты маски: 1 — сосед сверху, 2 — справа, 4 — снизу, 8 — слева.
/// В сторону соседа фигура продолжается за край клетки, а на открытой стороне закругляется.
fn ground(p: V, mask: usize, bump: f32) -> f32 {
    let open = 0.47;
    let far = 1.4;
    let e = |bit: usize| if mask & bit != 0 { far } else { open };
    let (up, right, down, left) = (e(1), e(2), e(4), e(8));
    let c = V((right - left) / 2.0, (up - down) / 2.0, -0.2);
    boxr(p, c, V((right + left) / 2.0, (up + down) / 2.0, 0.36), 0.17) - bump
}

fn sprites() -> Vec<Sprite> {
    let mut v: Vec<Sprite> = Vec::new();
    let back = Some(-0.42);

    for m in 0..16usize {
        v.push(solid(&format!("snow{m}"), None, move |p| {
            // Шум с периодом в клетку: соседние клетки стыкуются без шва.
            let b = fbm(V(p.0 * 4.0 + 40.0, p.1 * 4.0 + 40.0, p.2 * 3.0 + 9.0), 4);
            let lumps = noise(V(p.0 * 2.0 + 20.0, p.1 * 2.0 + 20.0, 3.5), 2);
            let k = (b - 0.45) * 0.07 + (lumps - 0.5) * 0.05;
            let c = mat(0x9fb9de, 0.12).mix(mat(0xd9e8fb, 0.2), step(0.35, 0.7, b)).soft(0.9);
            (ground(p, m, k) * 0.8, c)
        }));
    }
    for m in 0..16usize {
        v.push(solid(&format!("stone{m}"), None, move |p| {
            // Камни в кладке: ячейки со швами, тоже с периодом в клетку.
            let (gx, gy) = (p.0 + 10.5, p.1 + 10.5);
            let row = (gy * 2.0).floor();
            let sx = gx * 2.0 + if row as i32 % 2 == 0 { 0.5 } else { 0.0 };
            let (cx, cy) = (sx - sx.floor() - 0.5, gy * 2.0 - row - 0.5);
            let seam = (cx.abs().max(cy.abs()) - 0.34).max(0.0) * 0.45;
            let b = fbm(V(p.0 * 5.0 + 40.0, p.1 * 5.0 + 40.0, p.2 * 3.0 + 5.0), 5);
            let body = ground(p, m, (b - 0.5) * 0.05 - seam) + 0.01;
            let tone = noise(V((sx.floor() as i32).rem_euclid(2) as f32 * 3.3, (row as i32).rem_euclid(2) as f32 * 5.1, 0.5), 0);
            let stone = mat(0x3d4768, 0.12).mix(mat(0x5d6a92, 0.2), tone * 0.7 + b * 0.4);
            let mut h = (body * 0.8, stone);
            if m & 1 == 0 {
                // Снежная шапка на открытом верхе.
                let l = if m & 8 != 0 { 1.2 } else { 0.43 };
                let r = if m & 2 != 0 { 1.2 } else { 0.43 };
                let drip = 0.05 * noise(V(p.0 * 5.0 + 40.0, 0.0, 1.0), 5);
                let cap = boxr(p, V((r - l) / 2.0, 0.44 - drip * 0.5, -0.1), V((r + l) / 2.0, 0.07 + drip, 0.34), 0.07);
                h = u(h, (cap * 0.8, mat(0xe6effc, 0.15).soft(0.9)));
            }
            h
        }));
    }

    for f in 0..12 {
        let a = f as f32 / 12.0 * TAU;
        v.push(solid(&format!("rock{f}"), back, move |p| {
            let q = p.rz(a);
            let b = fbm(q * 3.2 + V(7.0, 3.0, 1.0), 0);
            let dents = fbm(q * 7.0 + V(1.0, 8.0, 4.0), 0);
            let d = sphere(p, V(0.0, -0.02, 0.0), 0.425) - (b - 0.5) * 0.12 - (dents - 0.5) * 0.03;
            let lichen = step(0.6, 0.72, noise(q * 5.0 + V(3.0, 1.0, 9.0), 0));
            let m = mat(0x7a6f6a, 0.12).mix(mat(0xa99a8c, 0.18), b).mix(mat(0x7f9a78, 0.05), lichen * 0.6);
            (d * 0.75, m)
        }));
    }
    for f in 0..12 {
        let a = f as f32 / 12.0 * TAU;
        v.push(solid(&format!("mandarin{f}"), back, move |p| {
            let q = p.rz(a) + V(0.0, 0.05, 0.0);
            let pores = noise(q * 34.0, 0);
            let mut d = ell(q, V(0.0, 0.0, 0.0), V(0.365, 0.33, 0.34)) + pores * 0.007;
            d += 0.05 * (-((q.0 * q.0 + (q.1 - 0.33).powi(2)) * 60.0)).exp();
            let mut h = (d * 0.9, mat(0xff8a12, 0.5).mix(mat(0xffa726, 0.5), pores).soft(0.35));
            h = u(h, (cap(q, V(0.0, 0.28, 0.05), V(0.02, 0.37, 0.05), 0.022, 0.018), mat(0x5b7a34, 0.1)));
            let l = (q - V(0.13, 0.355, 0.07)).rz(-0.35);
            let vein = 0.006 * (l.1.abs() * 90.0).min(1.0);
            h = u(h, (ell(l, V(0.0, 0.0, 0.0), V(0.13, 0.055, 0.025)) - vein, mat(0x4f9a3a, 0.45)));
            h
        }));
    }

    v.push(solid("log", back, |p| {
        let mut h: Hit = (9.0, mat(0, 0.0));
        for y in [-0.235f32, 0.235] {
            let q = p - V(0.0, y, -0.05);
            let r = (q.1 * q.1 + q.2 * q.2).sqrt();
            let bark = fbm(V(q.0 * 3.0, q.1.atan2(q.2) * 4.0 + 20.0, y * 9.0 + 5.0), 0);
            let d = (r - 0.235 - (bark - 0.5) * 0.045).max(q.0.abs() - 0.485);
            h = u(h, (d * 0.7, mat(0x6b442c, 0.08).mix(mat(0xa8774c, 0.1), step(0.35, 0.65, bark))));
        }
        for x in [-0.27f32, 0.27] {
            h = u(h, (boxr(p, V(x, 0.0, 0.17), V(0.045, 0.47, 0.03), 0.02), mat(0x4a5268, 0.6)));
        }
        u(h, (ell(p, V(0.08, 0.47, 0.0), V(0.34, 0.06, 0.2)), mat(0xe6effc, 0.1).soft(0.9)))
    }));
    v.push(solid("ice", back, |p| {
        let crack = (noise(p * 6.0 + V(2.0, 7.0, 0.0), 0) - 0.5).abs();
        let inner = fbm(p * 3.0 + V(5.0, 1.0, 2.0), 0);
        let m = mat(0x49b4e6, 1.0).mix(mat(0xc8f3ff, 1.0), step(0.4, 0.75, inner)).mix(mat(0xffffff, 0.8), step(0.03, 0.0, crack) * 0.7);
        (boxr(p, V(0.0, -0.01, -0.05), V(0.465, 0.465, 0.33), 0.19) - inner * 0.02, m.glow(0.12).soft(0.6))
    }));

    for open in [false, true] {
        v.push(solid(if open { "exit1" } else { "exit0" }, back, move |p| {
            let r = (p.0 * p.0 + p.1 * p.1).sqrt();
            let wood = fbm(V(p.0 * 14.0, p.1 * 1.6 + 9.0, 2.0), 0);
            let mut h = (ring(p, V(0.0, 0.0, 0.0), 0.405, 0.085) - (fbm(p * 8.0, 0) - 0.5) * 0.03, mat(0x4d5877, 0.2));
            if open {
                h = u(h, ((p.2 + 0.18).max(r - 0.4).max(-0.24 - p.2), mat(0xffc961, 0.0).mix(mat(0xfff0b8, 0.0), step(0.4, 0.0, r)).glow(1.0)));
                let q = (p - V(-0.36, 0.0, 0.06)).ry(1.15);
                let rr = ((q.0 - 0.33).powi(2) + q.1 * q.1).sqrt();
                h = u(h, ((rr - 0.33).max(q.2.abs() - 0.03) * 0.8, mat(0x9a5a30, 0.15).mix(mat(0xc98248, 0.15), wood)));
            } else {
                let plank = ((p.0 * 7.0).fract().abs() - 0.5).abs();
                let d = (r - 0.36).max((p.2 - 0.05).abs() - 0.05) + step(0.44, 0.5, plank) * 0.012;
                h = u(h, (d * 0.8, mat(0x9a5a30, 0.15).mix(mat(0xc98248, 0.15), wood)));
                h = u(h, (sphere(p, V(0.24, -0.06, 0.13), 0.042), mat(0xffc94d, 0.9)));
                // Венок с ягодами.
                let a = p.1.atan2(p.0);
                let leaf = 0.018 * (a * 22.0).sin() * (a * 9.0).cos();
                h = u(h, (ring(p, V(0.0, 0.05, 0.13), 0.17, 0.052) + leaf, mat(0x2f7d46, 0.12).mix(mat(0x58ad60, 0.12), noise(p * 30.0, 0))));
                for k in 0..5 {
                    let b = k as f32 * TAU / 5.0 + 0.3;
                    h = u(h, (sphere(p, V(b.cos() * 0.17, 0.05 + b.sin() * 0.17, 0.18), 0.026), mat(0xe33a3a, 0.8)));
                }
            }
            h
        }));
    }

    for f in 0..8 {
        let t = f as f32 / 8.0;
        v.push(solid(&format!("thorn{f}"), back, move |p| {
            let puff = 0.02 * (t * TAU).sin();
            let ice = mat(0x7fd0f2, 0.9).soft(0.5).glow(0.1);
            let mut h = (sphere(p, V(0.0, 0.0, 0.0), 0.24), mat(0x5a8fd6, 0.5).soft(0.4));
            for k in 0..10 {
                let a = k as f32 * TAU / 10.0 + t * TAU / 10.0;
                let l = 0.42 + puff + if k % 2 == 0 { 0.03 } else { 0.0 };
                let dir = V(a.cos(), a.sin(), 0.12);
                h = su(h, (cap(p, dir * 0.2, dir * l, 0.075, 0.006), ice), 0.03);
            }
            for k in 0..5 {
                let a = k as f32 * TAU / 5.0 - t * TAU / 5.0;
                h = su(h, (cap(p, V(0., 0., 0.1), V(a.cos() * 0.27, a.sin() * 0.27, 0.3), 0.07, 0.006), ice), 0.02);
            }
            for s in [-1.0f32, 1.0] {
                h = u(h, (sphere(p, V(0.095 * s, 0.03, 0.235), 0.068), mat(0xffffff, 0.5)));
                h = u(h, (sphere(p, V(0.08 * s, 0.022, 0.285), 0.036), mat(0x1a1430, 0.9)));
                // Сердитые брови.
                h = u(h, (cap(p, V(0.03 * s, 0.075, 0.3), V(0.16 * s, 0.135, 0.27), 0.02, 0.022), mat(0x27407d, 0.2)));
            }
            u(h, (cap(p, V(-0.04, -0.09, 0.27), V(0.04, -0.09, 0.27), 0.014, 0.014), mat(0x1a1430, 0.2)))
        }));
    }
    for f in 0..8 {
        let a = f as f32 / 8.0 * TAU;
        v.push(solid(&format!("spark{f}"), None, move |p| {
            let sway = 0.05 * (a + p.1 * 5.0).sin() * (p.1 + 0.3).max(0.0) * 2.0;
            let q = p - V(sway, 0.0, 0.0);
            let hot = step(0.4, -0.3, p.1);
            let m = mat(0xff5a1f, 0.1).mix(mat(0xffe27a, 0.1), hot).glow(0.85);
            let mut h = (sphere(q, V(0.0, -0.1, 0.0), 0.27), m);
            h = su(h, (cap(q, V(0.0, 0.0, 0.0), V(0.0, 0.36 + 0.03 * (a * 2.0).sin(), 0.0), 0.17, 0.015), m), 0.1);
            for s in [-1.0f32, 1.0] {
                h = su(h, (cap(q, V(0.14 * s, 0.0, 0.0), V(0.23 * s, 0.2 + 0.04 * (a * 2.0 + s).cos(), 0.0), 0.09, 0.012), m), 0.06);
                h = u(h, (ell(p, V(0.09 * s, -0.08, 0.25), V(0.036, 0.052, 0.03)), mat(0x3a1408, 0.9)));
                h = u(h, (sphere(p, V(0.08 * s, -0.06, 0.285), 0.012), mat(0xffffff, 0.0).glow(1.0)));
            }
            u(h, (ell(p, V(0.0, -0.175, 0.255), V(0.035, 0.022, 0.02)), mat(0x7a1c0c, 0.3)))
        }));
    }

    let popper = |p: V| -> Hit {
        let q = p.rz(-0.5);
        let stripe = ((q.0 * 9.0 + q.1 * 5.0).floor() as i32).rem_euclid(2) == 0;
        let m = if stripe { mat(0xe0384a, 0.35) } else { mat(0xffd95c, 0.45) };
        let r = (q.1 * q.1 + q.2 * q.2).sqrt();
        let body = (r - 0.145).max(q.0.abs() - 0.21) - 0.015;
        let mut h = (body, m);
        for s in [-1.0f32, 1.0] {
            let x = q.0 * s;
            let flare = 0.05 + (x - 0.24).max(0.0) * 0.95 + 0.015 * (q.1.atan2(q.2) * 9.0).sin();
            h = u(h, (((r - flare).max(x - 0.4).max(0.22 - x)) * 0.6, m));
        }
        h
    };
    v.push(solid("cracker", back, popper));
    for f in 0..4 {
        v.push(solid(&format!("lit{f}"), back, move |p| {
            let k = 1.0 + 0.05 * (f as f32 * PI / 2.0).sin();
            let mut h = popper(p * (1.0 / k));
            h.1 = h.1.glow(0.25 + 0.15 * (f % 2) as f32);
            let c = V(0.3, 0.31, 0.12);
            for i in 0..7 {
                let a = i as f32 * TAU / 7.0 + f as f32 * 0.7;
                let l = 0.09 + 0.05 * ((i * 3 + f) % 4) as f32 / 3.0;
                h = u(h, (cap(p, c, c + V(a.cos() * l, a.sin() * l, 0.02), 0.02, 0.004), mat(0xfff3a8, 0.0).glow(1.0)));
            }
            h
        }));
    }

    for (c, hex) in [(0, 0xe8404au32), (1, 0x3f7df0)] {
        v.push(solid(&format!("key{c}"), back, move |p| {
            let m = mat(hex, 0.85);
            let q = p.rz(0.65);
            let mut h = (ring(q, V(-0.19, 0.0, 0.0), 0.12, 0.05), m);
            h = u(h, (cap(q, V(-0.06, 0.0, 0.0), V(0.32, 0.0, 0.0), 0.045, 0.045), m));
            h = u(h, (boxr(q, V(0.2, -0.09, 0.0), V(0.035, 0.08, 0.035), 0.015), m));
            u(h, (boxr(q, V(0.3, -0.1, 0.0), V(0.035, 0.1, 0.035), 0.015), m))
        }));
        v.push(solid(&format!("door{c}"), back, move |p| {
            let wood = fbm(V(p.0 * 12.0, p.1 * 1.5 + 3.0, 7.0), 0);
            let mut h = (boxr(p, V(0.0, 0.0, -0.1), V(0.45, 0.485, 0.2), 0.04), mat(hex, 0.25).mix(mat(0xffffff, 0.2), wood * 0.3));
            for y in [-0.3f32, 0.3] {
                h = u(h, (boxr(p, V(0.0, y, 0.11), V(0.46, 0.05, 0.03), 0.02), mat(0x59617a, 0.6)));
            }
            h = u(h, (ell(p, V(0.0, 0.0, 0.1), V(0.13, 0.13, 0.05)), mat(0xffcf5a, 0.8)));
            h = u(h, (sphere(p, V(0.0, 0.025, 0.145), 0.035), mat(0x2a1d10, 0.1)));
            u(h, (cap(p, V(0.0, 0.0, 0.145), V(0.0, -0.06, 0.14), 0.018, 0.024), mat(0x2a1d10, 0.1)))
        }));
    }
    v.push(solid("balloon", back, |p| {
        let mut h = (ell(p, V(0.0, 0.08, 0.0), V(0.31, 0.37, 0.31)), mat(0xb44bd8, 0.95).soft(0.5).glow(0.08));
        h = su(h, (cap(p, V(0.0, -0.27, 0.0), V(0.0, -0.33, 0.0), 0.015, 0.05), mat(0x8e33b0, 0.5)), 0.03);
        for i in 0..5 {
            let (a, b) = (i as f32 / 5.0, (i + 1) as f32 / 5.0);
            let pt = |t: f32| V(0.035 * (t * 7.0).sin(), -0.35 - t * 0.18, 0.0);
            h = u(h, (cap(p, pt(a), pt(b), 0.009, 0.009), mat(0xf0f0f0, 0.1)));
        }
        h
    }));
    for (n, hex) in [0xffb03bu32, 0x4fc3f7, 0x81d66b, 0xf06fae].into_iter().enumerate() {
        v.push(solid(&format!("hole{n}"), back, move |p| {
            let r = (p.0 * p.0 + p.1 * p.1).sqrt();
            let mut h = ((p.2 + 0.2).max(r - 0.42).max(-0.26 - p.2), mat(0x0b0d18, 0.0).mix(mat(hex, 0.0), step(0.24, 0.44, r) * 0.5));
            for k in 0..11 {
                let a = k as f32 * TAU / 11.0;
                let c = V(a.cos() * 0.4, a.sin() * 0.4, 0.0);
                let s = 0.095 + 0.02 * ((k * 7) % 3) as f32 / 2.0;
                let m = if k % 2 == 0 { mat(hex, 0.35) } else { mat(0x6a7391, 0.15) };
                h = su(h, (sphere(p, c, s) - (noise(p * 9.0, 0) - 0.5) * 0.02, m), 0.015);
            }
            h
        }));
    }
    v.push(solid("gift", back, |p| {
        let q = p.ry(0.45) - V(0.0, -0.1, 0.0);
        let m = if q.0.abs() < 0.06 || q.2.abs() < 0.06 { mat(0xffd34d, 0.6) } else { mat(0x2f9e6d, 0.3) };
        let mut h = (boxr(q, V(0.0, -0.05, 0.0), V(0.29, 0.24, 0.29), 0.03), m);
        h = u(h, (boxr(q, V(0.0, 0.18, 0.0), V(0.32, 0.055, 0.32), 0.025), m.shade(1.12)));
        for s in [-1.0f32, 1.0] {
            let b = (q - V(0.11 * s, 0.31, 0.0)).rz(-0.5 * s);
            h = u(h, (ring(V(b.0 * 0.75, b.1, b.2 * 0.6), V(0.0, 0.0, 0.0), 0.085, 0.032), mat(0xffd34d, 0.6)));
        }
        u(h, (sphere(q, V(0.0, 0.25, 0.02), 0.05), mat(0xffd34d, 0.6)))
    }));

    for (c, hex) in [(0, 0xffcf3fu32), (1, 0x5fd38a)] {
        for down in [0, 1] {
            v.push(solid(&format!("plate{c}{down}"), None, move |p| {
                let y = if down == 1 { -0.47 } else { -0.4 };
                let h = (boxr(p, V(0.0, -0.49, -0.05), V(0.44, 0.05, 0.25), 0.03), mat(0x59617a, 0.4));
                u(h, (boxr(p, V(0.0, y, -0.05), V(0.33, 0.06, 0.2), 0.04), mat(hex, 0.6).glow(0.3 + 0.4 * down as f32)))
            }));
        }
        for open in [0, 1] {
            v.push(solid(&format!("gate{c}{open}"), None, move |p| {
                let m = mat(hex, 0.7).glow(0.15);
                let mut h: Hit = (9.0, m);
                for s in [-1.0f32, 1.0] {
                    h = u(h, (boxr(p, V(0.0, 0.46 * s, -0.1), V(0.48, 0.05, 0.16), 0.03), mat(0x59617a, 0.4)));
                    for k in 0..4 {
                        let x = -0.33 + 0.22 * k as f32;
                        let end = if open == 1 { 0.36 } else { 0.0 };
                        h = u(h, (cap(p, V(x, 0.45 * s, -0.1), V(x, end * s, -0.1), 0.05, 0.05), m));
                    }
                }
                h
            }));
        }
    }

    for (who, mum) in [("mum", true), ("son", false)] {
        for (pose, tag, n) in [
            (Pose::Idle, "idle", 8),
            (Pose::Walk, "walk", 8),
            (Pose::Climb, "climb", 8),
            (Pose::Push, "push", 4),
            (Pose::Joy, "joy", 4),
            (Pose::Sleep, "sleep", 4),
        ] {
            for f in 0..n {
                let t = f as f32 / n as f32;
                v.push(solid(&format!("{who}_{tag}{f}"), back, move |p| {
                    let h = badger(p, mum, pose, t);
                    (h.0 * 0.85, h.1)
                }));
            }
        }
    }

    // Плоские значки и частицы.
    v.push(flat("puff", |x, y| {
        let r = (x * x + y * y).sqrt() / 0.5;
        let n = fbm(V(x * 6.0 + 5.0, y * 6.0 + 5.0, 1.0), 0);
        over([1.0; 3], step(1.0, 0.25, r + (n - 0.5) * 0.5) * 0.9)
    }));
    v.push(flat("glow", |x, y| {
        let r = ((x * x + y * y).sqrt() / 0.6).min(1.0);
        over([1.0; 3], (1.0 - r).powi(2))
    }));
    v.push(flat("ring", |x, y| {
        let r = (x * x + y * y).sqrt();
        over([1.0; 3], step(0.06, 0.02, (r - 0.42).abs()))
    }));
    v.push(flat("flake", |x, y| {
        let r = (x * x + y * y).sqrt();
        let a = y.atan2(x).rem_euclid(PI / 3.0) - PI / 6.0;
        let (u, w) = (r * a.cos(), (r * a.sin()).abs());
        let arm = w.min(((u - 0.25).abs() - w).abs().max(w - 0.13)).min(((u - 0.38).abs() - w).abs().max(w - 0.08));
        over([1.0; 3], step(0.03, 0.012, arm) * step(0.48, 0.46, r))
    }));
    v.push(flat("bit", |x, y| over([1.0; 3], if x.abs() < 0.3 && y.abs() < 0.45 { 1.0 } else { 0.0 })));
    v.push(flat("dot", |x, y| over([1.0; 3], step(0.46, 0.4, (x * x + y * y).sqrt()))));
    let star2 = |x: f32, y: f32| {
        let a = x.atan2(y).rem_euclid(TAU / 5.0) - PI / 5.0;
        let r = (x * x + y * y).sqrt();
        r * (a.abs() * 1.0).cos() - 0.21 - 0.27 * (a.abs() / (PI / 5.0)).powf(1.3)
    };
    v.push(solid("star", None, move |p| {
        let d = star2(p.0, p.1).max(p.2.abs() - 0.09 + 0.16 * (p.0 * p.0 + p.1 * p.1).sqrt());
        (d * 0.6, mat(0xffc93c, 0.8).glow(0.35))
    }));
    v.push(solid("staroff", None, move |p| {
        let d = star2(p.0, p.1).max(p.2.abs() - 0.09 + 0.16 * (p.0 * p.0 + p.1 * p.1).sqrt());
        (d * 0.6, mat(0x46507a, 0.3))
    }));
    v.push(solid("heart", None, |p| {
        let mut h = (9.0, mat(0xff4d6d, 0.85).soft(0.4).glow(0.15));
        for s in [-1.0f32, 1.0] {
            h.0 = cap(p, V(0.15 * s, 0.12, 0.0), V(0.0, -0.25, 0.0), 0.19, 0.07).min(h.0);
        }
        h
    }));
    v.push(solid("smile", None, |p| {
        let mut h = (ell(p, V(0.0, 0.0, 0.0), V(0.4, 0.4, 0.22)), mat(0xffcf40, 0.6).soft(0.4));
        for s in [-1.0f32, 1.0] {
            h = u(h, (cap(p, V(0.07 * s, 0.07, 0.2), V(0.15 * s, 0.13, 0.19), 0.022, 0.022), mat(0x4a2a10, 0.3)));
            h = u(h, (cap(p, V(0.23 * s, 0.07, 0.17), V(0.15 * s, 0.13, 0.19), 0.022, 0.022), mat(0x4a2a10, 0.3)));
        }
        let mouth = ell(p, V(0.0, -0.08, 0.2), V(0.2, 0.17, 0.05)).max(p.1 + 0.06);
        u(h, (mouth, mat(0x8f2331, 0.2)))
    }));
    v.push(solid("alert", None, |p| {
        let m = mat(0xffffff, 0.4).glow(0.4);
        u((cap(p, V(0.0, 0.33, 0.0), V(0.0, -0.05, 0.0), 0.1, 0.055), m), (sphere(p, V(0.0, -0.31, 0.0), 0.085), m))
    }));
    v.push(solid("snowball", None, |p| {
        (sphere(p, V(0.0, 0.0, 0.0), 0.3) - fbm(p * 7.0, 0) * 0.05, mat(0xeaf3ff, 0.1).soft(1.0))
    }));
    // Белый шар: в игре красится в любой цвет ёлочной игрушки.
    v.push(solid("ball", None, |p| {
        let h = (sphere(p, V(0.0, -0.05, 0.0), 0.36), mat(0xe8e8e8, 1.0).soft(0.4));
        let h = u(h, (boxr(p, V(0.0, 0.33, 0.0), V(0.07, 0.05, 0.07), 0.02), mat(0xd8c070, 0.8)));
        u(h, (ring(p, V(0.0, 0.42, 0.0), 0.05, 0.014), mat(0xd8c070, 0.8)))
    }));
    // Светлая коробка с бантом: подарки под ёлкой красятся в разные цвета.
    v.push(solid("box", back, |p| {
        let q = p.ry(0.45) - V(0.0, -0.1, 0.0);
        let bow = mat(0xffffff, 0.6);
        let m = if q.0.abs() < 0.06 || q.2.abs() < 0.06 { bow } else { mat(0xa8a8a8, 0.3) };
        let mut h = (boxr(q, V(0.0, -0.05, 0.0), V(0.29, 0.24, 0.29), 0.03), m);
        h = u(h, (boxr(q, V(0.0, 0.18, 0.0), V(0.32, 0.055, 0.32), 0.025), m.shade(1.12)));
        for s in [-1.0f32, 1.0] {
            let b = (q - V(0.11 * s, 0.31, 0.0)).rz(-0.5 * s);
            h = u(h, (ring(V(b.0 * 0.75, b.1, b.2 * 0.6), V(0.0, 0.0, 0.0), 0.085, 0.032), bow));
        }
        u(h, (sphere(q, V(0.0, 0.25, 0.02), 0.05), bow))
    }));
    // Тень грунта на задней стенке. Биты: 1 — грунт сверху, 2 — слева, 4 — сверху слева.
    for m in 0..8usize {
        v.push(flat(&format!("shade{m}"), move |x, y| {
            let mut d = 9.0f32;
            for (bit, cx, cy) in [(1, 0.0f32, 1.0f32), (2, -1.0, 0.0), (4, -1.0, 1.0)] {
                if m & bit != 0 {
                    let (dx, dy) = ((x - 0.10 - cx).abs() - 0.5, (y + 0.12 - cy).abs() - 0.5);
                    let out = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
                    d = d.min(out + dx.max(dy).min(0.0));
                }
            }
            over([0.0; 3], 0.5 * step(0.1, -0.08, d))
        }));
    }
    v
}

fn tree(p: V) -> Hit {
    let mut h: Hit = (cap(p, V(0.0, -3.3, 0.0), V(0.0, -2.4, 0.0), 0.34, 0.3) - 0.04 * noise(p * 6.0, 0), mat(0x5a3a26, 0.05));
    for (k, (y0, y1, r)) in [(-2.7f32, -0.7, 2.15f32), (-1.5, 0.6, 1.75), (-0.2, 1.8, 1.3), (1.1, 3.0, 0.85)].into_iter().enumerate() {
        let t = ((p.1 - y0) / (y1 - y0)).clamp(0.0, 1.0);
        let a = p.0.atan2(p.2);
        let twig = (a * (15.0 - 2.0 * k as f32) + p.1 * 2.0).sin();
        let ragged = (0.12 * twig + 0.3 * (fbm(p * 6.0, 0) - 0.5) + 0.06 * (noise(p * 22.0, 0) - 0.5)) * (1.0 - t);
        let rad = (p.0 * p.0 + p.2 * p.2).sqrt();
        let side = rad - r * (1.0 - t).powf(0.85) - ragged;
        let droop = y0 + 0.13 * twig + 0.1 * (noise(p * 9.0, 0) - 0.5) - p.1 + (r - rad).max(0.0) * 0.25;
        let needles = noise(p * 16.0, 0);
        let snow = step(0.52, 0.68, fbm(p * 1.7 + V(k as f32 * 5.0, 0.0, 0.0), 0));
        let m = mat(0x1d5b41, 0.08).mix(mat(0x3f8f5c, 0.1), needles).mix(mat(0xe6effc, 0.1).soft(0.9), snow * 0.9);
        h = u(h, (side.max(droop) * 0.4, m));
    }
    h
}

/// Ночной пейзаж для меню: небо, луна, холмы, лес и нора с тёплыми окнами.
fn menu(x: f32, y: f32) -> [f32; 4] {
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let mut c = mix(rgb(0x3b4f8f), rgb(0x0d1230), step(-0.35, 0.95, y));
    c = mix(c, rgb(0x8a6fb0), step(0.35, -0.3, y) * 0.45);
    let cell = V((x * 26.0).floor(), (y * 26.0).floor(), 0.5);
    let jitter = |k: f32| (noise(V(cell.0 * 5.3 + k, cell.1 * 7.9 - k, 3.5), 0) - 0.5) * 1.5;
    let (sx, sy) = (x * 26.0 - cell.0 - 0.5 - jitter(0.3).clamp(-0.4, 0.4), y * 26.0 - cell.1 - 0.5 - jitter(9.1).clamp(-0.4, 0.4));
    let bright = noise(cell * 3.7 + V(0.5, 0.5, 0.0), 0);
    c = mix(c, [1.0, 0.97, 0.88], step(0.13, 0.02, (sx * sx + sy * sy).sqrt()) * step(0.62, 0.8, bright));
    let md = ((x - 1.22).powi(2) + (y - 0.60).powi(2)).sqrt();
    c = mix(c, rgb(0xfff0cf), 0.4 * (1.0 - md / 0.9).max(0.0).powi(3));
    let craters = fbm(V(x * 14.0 + 40.0, y * 14.0 + 40.0, 0.0), 0);
    c = mix(c, mix(rgb(0xfff3d6), rgb(0xe3cfa8), step(0.45, 0.7, craters)), step(0.135, 0.13, md));
    for (k, (base, amp, freq, col)) in [
        (0.02f32, 0.10f32, 1.3f32, 0x4a5c9au32),
        (-0.16, 0.09, 1.7, 0x6f86c4),
        (-0.40, 0.08, 1.1, 0xa9bfe8),
        (-0.68, 0.07, 0.9, 0xdfeafc),
    ]
    .into_iter()
    .enumerate()
    {
        let s = k as f32 * 7.7;
        let mound = if k == 2 { 0.17 } else { 0.0 };
        let top = |x: f32| base + mound * (-((x - 0.95) / 0.34).powi(2)).exp() + amp * (x * freq * 2.0 + s).sin() + 0.4 * amp * (x * freq * 5.0 + s * 2.0).sin();
        if k < 3 {
            // Ряд ёлок на гребне.
            let step_x = 0.055 + 0.03 * k as f32;
            for off in [-1.0f32, 0.0, 1.0] {
                let i = (x / step_x).floor() + off;
                let r = noise(V(i * 3.3 + s, 1.5, 0.5), 0);
                if r < 0.35 {
                    continue;
                }
                let cx = (i + 0.5 + (r - 0.5) * 0.5) * step_x;
                let hh = (0.08 + 0.09 * r) * (1.0 + 0.55 * k as f32);
                let t = (y - top(cx) + 0.01) / hh;
                if (0.0..1.0).contains(&t) {
                    let wide = hh * 0.33 * (1.0 - t) * (0.72 + 0.28 * (1.0 - (t * 4.0).fract()));
                    if (x - cx).abs() < wide {
                        let snow = step(0.62, 0.9, (t * 4.0).fract());
                        c = mix(mix(rgb(0x22315e), rgb(col), 0.25), rgb(0xcfdcf5), snow * 0.6);
                    }
                }
            }
        }
        let d = top(x) - y;
        if d > 0.0 {
            let grain = fbm(V(x * 9.0 + 30.0, y * 22.0 + 30.0, s), 0);
            c = mix(rgb(col), mix(rgb(col), rgb(0x3a4a86), 0.6), (d * 1.6).min(1.0) * 0.8 + (grain - 0.5) * 0.12);
        }
        if k == 2 {
            // Нора в холме: круглая дверь и два окошка.
            let (hx, hy) = (x - 0.95, y + 0.50);
            let r = (hx * hx + hy * hy).sqrt();
            c = mix(c, rgb(0xffc56b), 0.6 * (1.0 - r / 0.55).max(0.0).powi(2));
            c = mix(c, rgb(0x5b6690), step(0.128, 0.124, r));
            let plank = step(0.4, 0.5, ((hx * 32.0).rem_euclid(1.0) - 0.5).abs());
            c = mix(c, mix(rgb(0xb4703c), rgb(0x7c4826), plank), step(0.104, 0.1, r));
            c = mix(c, rgb(0xffd35c), step(0.011, 0.008, ((hx - 0.065).powi(2) + (hy + 0.01).powi(2)).sqrt()));
            for wx in [-0.24f32, 0.24] {
                let q = ((hx - wx).powi(2) + (hy - 0.02).powi(2)).sqrt();
                c = mix(c, rgb(0x5b6690), step(0.064, 0.06, q));
                let bar = (hx - wx).abs().min((hy - 0.02).abs());
                let glass = mix(rgb(0xffe08a), rgb(0xffb347), step(0.0, 0.05, q));
                c = mix(c, if bar < 0.005 { rgb(0x6b4a30) } else { glass }, step(0.05, 0.047, q));
            }
        }
    }
    [c[0], c[1], c[2], 1.0]
}

/// Задняя стенка норы: тёмная земля с камешками и корешками, стыкуется сама с собой.
fn wall(x: f32, y: f32) -> [f32; 4] {
    let p = V(x + 40.0, y + 40.0, 0.0);
    let b = fbm(V(p.0 * 2.0, p.1 * 2.0, 4.0), 8);
    let fine = noise(V(p.0 * 16.0, p.1 * 16.0, 2.0), 64);
    let peb = noise(V(p.0 * 5.0, p.1 * 5.0, 8.0), 20);
    let light = noise(V(p.0 * 5.0 + 0.12, p.1 * 5.0 - 0.18, 8.0), 20);
    let root = (fbm(V(p.0 * 1.0, p.1 * 2.0, 12.0), 4) - 0.5).abs();
    let mut k = 0.55 + 0.7 * b + 0.12 * (fine - 0.5);
    k += step(0.66, 0.74, peb) * (0.35 + (peb - light) * 2.5);
    k += step(0.02, 0.006, root) * 0.35;
    let c = rgb(0x39405f);
    [c[0] * k, c[1] * k, c[2] * k, 1.0]
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cooplex/assets");
    let list = sprites();
    let rows = list.len().div_ceil(COLS);
    let (w, h) = (COLS * SLOT, rows * SLOT);
    let mut atlas = vec![[0.0f32; 4]; w * h];
    let (sw, sh) = (COLS * SMALL, rows * SMALL);
    let mut small = vec![[0.0f32; 4]; sw * sh];
    let tiles: Vec<Px> = list.par_iter().map(|s| paint(ART, ART, TILE, 3, &s.draw)).collect();
    let mut index = String::new();
    for (i, (s, px)) in list.iter().zip(&tiles).enumerate() {
        let (cx, cy) = (i % COLS, i / COLS);
        index += &format!("{}\n", s.name);
        let pad = (SLOT - ART) / 2;
        for y in 0..ART {
            for x in 0..ART {
                atlas[(cy * SLOT + pad + y) * w + cx * SLOT + pad + x] = px[y * ART + x];
            }
        }
        // Уменьшенная копия для карты: ровно одна клетка поля, без полей.
        let edge = (ART - TILE as usize) / 2;
        let k = TILE as usize / SMALL;
        for y in 0..SMALL {
            for x in 0..SMALL {
                let mut c = [0.0; 4];
                for j in 0..k * k {
                    let q = px[(edge + y * k + j / k) * ART + edge + x * k + j % k];
                    (0..4).for_each(|n| c[n] += q[n] / (k * k) as f32);
                }
                small[(cy * SMALL + y) * sw + cx * SMALL + x] = c;
            }
        }
    }
    save(&dir.join("atlas.png"), w, h, &atlas);
    save(&dir.join("map.png"), sw, sh, &small);
    std::fs::write(dir.join("atlas.txt"), index).unwrap();
    save(&dir.join("tree.png"), 560, 760, &paint(560, 760, 108.0, 2, |x, y| look(&|p| tree(p), x, y, None)));
    save(&dir.join("menu.png"), 1600, 900, &paint(1600, 900, 450.0, 2, menu));
    save(&dir.join("wall.png"), 384, 384, &paint(384, 384, 96.0, 2, wall));
    // Значок программы: мама-барсучиха 256×256 (формат ICO с PNG внутри).
    let icon = dir.join("icon.png");
    let face = |x: f32, y: f32| look(&|p| { let h = badger(p, true, Pose::Joy, 0.0); (h.0 * 0.85, h.1) }, x, y, None);
    save(&icon, 256, 256, &paint(256, 256, 232.0, 3, face));
    let png = std::fs::read(&icon).unwrap();
    let mut ico = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    ico.extend((png.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(png);
    std::fs::write(dir.join("icon.ico"), ico).unwrap();
    std::fs::remove_file(icon).unwrap();
    println!("спрайтов: {}, атлас {w}×{h}", list.len());
}
