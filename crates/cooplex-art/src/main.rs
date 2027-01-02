//! Рисует компактный атлас эффектов и значков интерфейса (`fx.png` + `fx.txt`)
//! и кладёт его в `crates/cooplex/assets/`.
//! Запуск: `cargo run --release -p cooplex-art`.

#[allow(dead_code)]
mod sdf;

use rayon::prelude::*;
use sdf::*;
use std::f32::consts::{PI, TAU};
use std::path::Path;

/// Клетка атласа, рисунок внутри неё и сколько точек приходится на одну клетку поля.
const SLOT: usize = 128;
const ART: usize = 120;
const TILE: f32 = 96.0;
const COLS: usize = 4;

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

fn sprites() -> Vec<Sprite> {
    let mut v: Vec<Sprite> = Vec::new();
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
    v
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cooplex/assets");
    let list = sprites();
    let rows = list.len().div_ceil(COLS);
    let (w, h) = (COLS * SLOT, rows * SLOT);
    let mut atlas = vec![[0.0f32; 4]; w * h];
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
    }
    save(&dir.join("fx.png"), w, h, &atlas);
    std::fs::write(dir.join("fx.txt"), index).unwrap();
    println!("спрайтов FX: {}, атлас {w}×{h}", list.len());
}
