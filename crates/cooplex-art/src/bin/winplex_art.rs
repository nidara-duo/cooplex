//! Собирает HD-атлас WinPlex 2002 Remastered (`crates/cooplex/assets/winplex/`):
//! - Нарезает и чистит HD-ремастеры из Nano Banana (`nb_png/`): стены, базу, RAM, железо,
//!   зонк (8 кадров), выход `e`↔глобус (10), инфотрон (15), взрыв (8), доп. тайлы кампании, фон меню.
//! - Дорисовывает в 4× суперсэмплированном 3D PBR SDF (в том же глянцевом стиле) колобков P1 (красный)
//!   и P2 (бирюзовый), дискеты, порты, Сник-Снака, а также искры Бага/Электрона и экран Терминала.
//! - Сохраняет `atlas.png`, `atlas.txt`, `map.png`, `menu.png`, `icon.ico` и превью-лист.

#[allow(dead_code)]
#[path = "../sdf.rs"]
mod sdf;

use rayon::prelude::*;
use sdf::*;
use std::f32::consts::{PI, TAU};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

const TILE: usize = 96;
const MAP_TILE: usize = 24;
const COLS: usize = 20;

type Img = (usize, usize, Vec<[f32; 4]>); // premultiplied linear RGBA

fn srgb_to_lin(u: u8) -> f32 {
    (u as f32 / 255.0).powf(2.2)
}
fn lin_to_srgb(v: f32) -> u8 {
    (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8
}

fn load_png(path: &Path) -> Img {
    let f = File::open(path).unwrap_or_else(|e| panic!("не открыть {}: {e}", path.display()));
    let mut dec = png::Decoder::new(std::io::BufReader::new(f));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("png info");
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).expect("png frame");
    let (w, h) = (info.width as usize, info.height as usize);
    let data = &buf[..info.buffer_size()];
    let mut out = Vec::with_capacity(w * h);
    match info.color_type {
        png::ColorType::Rgba => {
            for c in data.chunks_exact(4) {
                let a = c[3] as f32 / 255.0;
                out.push([srgb_to_lin(c[0]) * a, srgb_to_lin(c[1]) * a, srgb_to_lin(c[2]) * a, a]);
            }
        }
        png::ColorType::Rgb => {
            for c in data.chunks_exact(3) {
                out.push([srgb_to_lin(c[0]), srgb_to_lin(c[1]), srgb_to_lin(c[2]), 1.0]);
            }
        }
        t => panic!("неожиданный формат PNG {:?} в {}", t, path.display()),
    }
    (w, h, out)
}

fn encode_rgba(px: &[[f32; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(px.len() * 4);
    for c in px {
        let a = c[3].clamp(0.0, 1.0);
        let k = if a > 1e-5 { 1.0 / a } else { 0.0 };
        out.push(lin_to_srgb(c[0] * k));
        out.push(lin_to_srgb(c[1] * k));
        out.push(lin_to_srgb(c[2] * k));
        out.push((a * 255.0 + 0.5) as u8);
    }
    out
}

fn save_png(path: &Path, w: usize, h: usize, px: &[[f32; 4]]) {
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let file = BufWriter::new(File::create(path).expect("create png"));
    let mut e = png::Encoder::new(file, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::High);
    e.write_header().unwrap().write_image_data(&encode_rgba(px)).unwrap();
}

fn crop(src: &Img, x0: usize, y0: usize, cw: usize, ch: usize) -> Img {
    let mut out = Vec::with_capacity(cw * ch);
    for y in 0..ch {
        let sy = (y0 + y).min(src.1 - 1);
        for x in 0..cw {
            let sx = (x0 + x).min(src.0 - 1);
            out.push(src.2[sy * src.0 + sx]);
        }
    }
    (cw, ch, out)
}

/// Качественное масштабирование с фильтром Митчелла-Нетравали / area-average для уменьшения.
fn resize(src: &Img, dw: usize, dh: usize) -> Img {
    let (sw, sh) = (src.0, src.1);
    let mut out = vec![[0.0f32; 4]; dw * dh];
    let sx = sw as f32 / dw as f32;
    let sy = sh as f32 / dh as f32;
    let rx = sx.max(1.0);
    let ry = sy.max(1.0);
    let lanczos = |t: f32| -> f32 {
        let t = t.abs();
        if t < 1e-5 {
            1.0
        } else if t < 2.0 {
            let p = PI * t;
            (p.sin() / p) * ((p * 0.5).sin() / (p * 0.5))
        } else {
            0.0
        }
    };
    out.par_chunks_mut(dw).enumerate().for_each(|(y, row)| {
        let cy = (y as f32 + 0.5) * sy - 0.5;
        let y0 = (cy - 2.0 * ry).floor().max(0.0) as usize;
        let y1 = (cy + 2.0 * ry).ceil().min(sh as f32 - 1.0) as usize;
        for (x, dst) in row.iter_mut().enumerate() {
            let cx = (x as f32 + 0.5) * sx - 0.5;
            let x0 = (cx - 2.0 * rx).floor().max(0.0) as usize;
            let x1 = (cx + 2.0 * rx).ceil().min(sw as f32 - 1.0) as usize;
            let mut acc = [0.0f32; 4];
            let mut wsum = 0.0f32;
            for iy in y0..=y1 {
                let wy = lanczos((iy as f32 - cy) / ry);
                if wy == 0.0 {
                    continue;
                }
                for ix in x0..=x1 {
                    let wx = lanczos((ix as f32 - cx) / rx);
                    let w = wx * wy;
                    if w == 0.0 {
                        continue;
                    }
                    let c = src.2[iy * sw + ix];
                    for k in 0..4 {
                        acc[k] += c[k] * w;
                    }
                    wsum += w;
                }
            }
            if wsum > 1e-6 {
                let a = (acc[3] / wsum).clamp(0.0, 1.0);
                *dst = [
                    (acc[0] / wsum).clamp(0.0, a),
                    (acc[1] / wsum).clamp(0.0, a),
                    (acc[2] / wsum).clamp(0.0, a),
                    a,
                ];
            }
        }
    });
    (dw, dh, out)
}

/// Мягкая бесшовная стыковка краёв квадратного тайла (для `pom5`).
fn make_seamless(src: &Img, blend: usize) -> Img {
    let (w, h) = (src.0, src.1);
    let mut tmp = src.2.clone();
    // Смещаем на полтайла, сглаживаем центральный шов по X и Y, возвращаем обратно.
    let shift = |a: &[[f32; 4]], dx: usize, dy: usize| -> Vec<[f32; 4]> {
        let mut o = vec![[0.0; 4]; w * h];
        for y in 0..h {
            for x in 0..w {
                o[y * w + x] = a[((y + dy) % h) * w + (x + dx) % w];
            }
        }
        o
    };
    let s = shift(&tmp, w / 2, h / 2);
    let mut mid = s.clone();
    let b = blend as f32;
    for y in 0..h {
        let dy = (y as f32 - h as f32 * 0.5).abs();
        for x in 0..w {
            let dx = (x as f32 - w as f32 * 0.5).abs();
            // Вес замены в узкой полосе шва: берём чистую середину исходника.
            let tx = (1.0 - (dx / b).clamp(0.0, 1.0)).powi(2);
            let ty = (1.0 - (dy / b).clamp(0.0, 1.0)).powi(2);
            let t = (tx + ty - tx * ty).clamp(0.0, 1.0);
            if t > 0.0 {
                let patch = src.2[((y + h / 4) % h) * w + (x + w / 4) % w];
                for k in 0..4 {
                    mid[y * w + x][k] = s[y * w + x][k] * (1.0 - t) + patch[k] * t;
                }
            }
        }
    }
    tmp = shift(&mid, w - w / 2, h - h / 2);
    (w, h, tmp)
}

/// Удаляет фон `#FF00FF` flood-fill от границы клетки + мягкое сглаживание кромки и despill.
fn key_magenta(src: &Img, tight: bool) -> Img {
    let (w, h) = (src.0, src.1);
    let srgb = |c: [f32; 4]| -> (f32, f32, f32) {
        (c[0].clamp(0.0, 1.0).powf(1.0 / 2.2), c[1].clamp(0.0, 1.0).powf(1.0 / 2.2), c[2].clamp(0.0, 1.0).powf(1.0 / 2.2))
    };
    let is_bg = |c: [f32; 4]| -> bool {
        let (r, g, b) = srgb(c);
        if tight {
            // Строгий порог: не трогает фиолетовую сферу, чистит только ядовитую мадженту #FF00FF.
            r > 0.72 && b > 0.72 && g < 0.32 && (r.min(b) - g) > 0.45
        } else {
            r > 0.50 && b > 0.50 && g < 0.42 && (r.min(b) - g) > 0.25
        }
    };
    let mut bg = vec![false; w * h];
    let mut q = std::collections::VecDeque::new();
    for x in 0..w {
        for y in [0, h - 1] {
            if is_bg(src.2[y * w + x]) && !bg[y * w + x] {
                bg[y * w + x] = true;
                q.push_back((x, y));
            }
        }
    }
    for y in 0..h {
        for x in [0, w - 1] {
            if is_bg(src.2[y * w + x]) && !bg[y * w + x] {
                bg[y * w + x] = true;
                q.push_back((x, y));
            }
        }
    }
    // Также запускаем flood-fill от внутренних просветов (например, между лучами решётки),
    // где цвет экстремально близкий к чистому #FF00FF.
    for y in 0..h {
        for x in 0..w {
            let (r, g, b) = srgb(src.2[y * w + x]);
            if r > 0.90 && b > 0.90 && g < 0.14 && !bg[y * w + x] {
                bg[y * w + x] = true;
                q.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = q.pop_front() {
        for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                let idx = ny as usize * w + nx as usize;
                if !bg[idx] && is_bg(src.2[idx]) {
                    bg[idx] = true;
                    q.push_back((nx as usize, ny as usize));
                }
            }
        }
    }
    // Расстояние до фона (0 = фон, 1..3 = кромка, где делаем мягкий despill и антиалиас).
    let mut dist = vec![9u8; w * h];
    for i in 0..w * h {
        if bg[i] {
            dist[i] = 0;
        }
    }
    for pass in 1..=3u8 {
        let prev = dist.clone();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if prev[i] != 9 {
                    continue;
                }
                let mut near = false;
                for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 && prev[ny as usize * w + nx as usize] == pass - 1 {
                        near = true;
                        break;
                    }
                }
                if near {
                    dist[i] = pass;
                }
            }
        }
    }
    let mut out = src.2.clone();
    for i in 0..w * h {
        if dist[i] == 0 {
            out[i] = [0.0; 4];
            continue;
        }
        if dist[i] <= 3 {
            let (mut r, g, mut b) = srgb(src.2[i]);
            let mag = (r.min(b) - g).max(0.0);
            if mag > 0.08 {
                // Чем ближе к мадженте на кромке, тем прозрачнее; остаток мадженты убираем.
                let alpha = if dist[i] == 1 {
                    (1.0 - (mag - 0.06) / (if tight { 0.48 } else { 0.32 })).clamp(0.0, 1.0)
                } else {
                    (1.0 - (mag - 0.25) / 0.55).clamp(0.0, 1.0)
                };
                // Despill: снижаем избыток (r,b) к уровню зелёного/соседей.
                let cap = g + if tight { 0.28 } else { 0.08 };
                if r > cap && b > cap {
                    let excess = r.min(b) - cap;
                    let k = if dist[i] == 1 { 0.88 } else { 0.55 };
                    r = (r - excess * k).max(0.0);
                    b = (b - excess * k).max(0.0);
                }
                let lr = r.powf(2.2);
                let lg = g.powf(2.2);
                let lb = b.powf(2.2);
                out[i] = [lr * alpha, lg * alpha, lb * alpha, alpha];
            }
        }
    }
    (w, h, out)
}

/// Удаляет чисто чёрный фон `#000000` для светящихся объектов (выход, инфотрон, взрыв).
fn key_black(src: &Img, luma_fade: bool) -> Img {
    let (w, h) = (src.0, src.1);
    let mut out = vec![[0.0f32; 4]; w * h];
    if luma_fade {
        // Для взрыва / огня: плавная прозрачность по яркости с сохранением сочности цвета.
        for i in 0..w * h {
            let c = src.2[i];
            let sr = c[0].powf(1.0 / 2.2);
            let sg = c[1].powf(1.0 / 2.2);
            let sb = c[2].powf(1.0 / 2.2);
            let m = sr.max(sg).max(sb);
            let a = ((m - 0.025) / 0.22).clamp(0.0, 1.0);
            let a = a * a * (3.0 - 2.0 * a);
            // Премультиплицированный цвет остаётся ярким, альфа мягко тает в ноль.
            let boost = if a > 0.02 { (a.powf(0.55) / a).min(2.2) } else { 0.0 };
            out[i] = [(c[0] * boost).min(a), (c[1] * boost).min(a), (c[2] * boost).min(a), a];
        }
        return (w, h, out);
    }
    // Для плотных светящихся тел (выход, инфотрон): flood-fill снаружи по тёмным пикселям.
    let srgb_max = |c: [f32; 4]| c[0].max(c[1]).max(c[2]).powf(1.0 / 2.2);
    let mut bg = vec![false; w * h];
    let mut q = std::collections::VecDeque::new();
    for x in 0..w {
        for y in [0, h - 1] {
            if srgb_max(src.2[y * w + x]) < 0.065 && !bg[y * w + x] {
                bg[y * w + x] = true;
                q.push_back((x, y));
            }
        }
    }
    for y in 0..h {
        for x in [0, w - 1] {
            if srgb_max(src.2[y * w + x]) < 0.065 && !bg[y * w + x] {
                bg[y * w + x] = true;
                q.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = q.pop_front() {
        for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                let idx = ny as usize * w + nx as usize;
                if !bg[idx] && srgb_max(src.2[idx]) < 0.065 {
                    bg[idx] = true;
                    q.push_back((nx as usize, ny as usize));
                }
            }
        }
    }
    for i in 0..w * h {
        if bg[i] {
            out[i] = [0.0; 4];
        } else {
            let c = src.2[i];
            let m = srgb_max(c);
            let a = ((m - 0.04) / 0.14).clamp(0.0, 1.0);
            out[i] = [c[0].min(a), c[1].min(a), c[2].min(a), a];
        }
    }
    (w, h, out)
}

/// Находит ограничивающий прямоугольник непрозрачных пикселей.
fn bbox(src: &Img, alpha_thresh: f32) -> Option<(usize, usize, usize, usize)> {
    let (w, h) = (src.0, src.1);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if src.2[y * w + x][3] > alpha_thresh {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0 <= x1 && y0 <= y1).then_some((x0, y0, x1, y1))
}

/// Вписывает вырезанный спрайт по центру в квадрат `size×size`, используя общий `ref_span`
/// (чтобы все кадры анимации имели одинаковый масштаб и не прыгали).
fn fit_centered(src: &Img, ref_span: f32, fill: f32, size: usize) -> Img {
    let Some((x0, y0, x1, y1)) = bbox(src, 0.12) else {
        return (size, size, vec![[0.0; 4]; size * size]);
    };
    let bw = (x1 - x0 + 1) as f32;
    let bh = (y1 - y0 + 1) as f32;
    let cx = (x0 + x1) as f32 * 0.5;
    let cy = (y0 + y1) as f32 * 0.5;
    let span = ref_span.max(bw).max(bh);
    let half = span / fill * 0.5;
    // Вырезаем квадрат [cx - half .. cx + half] с паддингом прозрачностью.
    let side = (half * 2.0).round().max(4.0) as usize;
    let mut sq = vec![[0.0f32; 4]; side * side];
    let ox = (cx - side as f32 * 0.5).round() as i32;
    let oy = (cy - side as f32 * 0.5).round() as i32;
    for y in 0..side {
        let sy = oy + y as i32;
        if sy < 0 || sy >= src.1 as i32 {
            continue;
        }
        for x in 0..side {
            let sx = ox + x as i32;
            if sx < 0 || sx >= src.0 as i32 {
                continue;
            }
            sq[y * side + x] = src.2[sy as usize * src.0 + sx as usize];
        }
    }
    resize(&(side, side, sq), size, size)
}

/// Усредняет/вычисляет общий размах набора кадров для стабильного масштаба анимации.
fn common_span(frames: &[Img]) -> f32 {
    let mut m = 1.0f32;
    for f in frames {
        if let Some((x0, y0, x1, y1)) = bbox(f, 0.15) {
            m = m.max((x1 - x0 + 1) as f32).max((y1 - y0 + 1) as f32);
        }
    }
    m
}

fn flip_h(src: &Img) -> Img {
    let (w, h) = (src.0, src.1);
    let mut out = vec![[0.0; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            out[y * w + (w - 1 - x)] = src.2[y * w + x];
        }
    }
    (w, h, out)
}

fn tint_hue_plate_green(src: &Img) -> Img {
    // Превращает жёлтую кнопку на серой металлической плите в сочную изумрудно-зелёную.
    let mut out = src.2.clone();
    for c in &mut out {
        let a = c[3];
        if a < 1e-4 {
            continue;
        }
        let (r, g, b) = (c[0] / a, c[1] / a, c[2] / a);
        let sat = r.max(g).max(b) - r.min(g).min(b);
        if sat > 0.08 && r > b && g > b {
            // Жёлтый (высокие R, G, низкий B) -> сочный зелёный (низкий R, высокий G, чуть B).
            let nr = (r * 0.18 + b * 0.25).clamp(0.0, 1.0);
            let ng = (g * 0.92 + r * 0.16).clamp(0.0, 1.0);
            let nb = (b * 0.7 + g * 0.14).clamp(0.0, 1.0);
            *c = [nr * a, ng * a, nb * a, a];
        }
    }
    (src.0, src.1, out)
}

fn press_plate(src: &Img) -> Img {
    // Нажатая плита: центральная кнопка чуть темнее и утоплена на 3 пикселя + зелёно-золотой ободок.
    let (w, h) = (src.0, src.1);
    let mut out = src.2.clone();
    let (m0, m1) = (w * 24 / 100, w * 76 / 100);
    for y in m0..m1 {
        for x in m0..m1 {
            let sy = (y as i32 - 2).clamp(m0 as i32, (m1 - 1) as i32) as usize;
            let mut c = src.2[sy * w + x];
            let edge = x - m0 < 3 || m1 - 1 - x < 3 || y - m0 < 3 || m1 - 1 - y < 3;
            let k = if edge { 0.45 } else { 0.72 };
            c[0] *= k;
            c[1] *= k;
            c[2] *= k;
            out[y * w + x] = c;
        }
    }
    (w, h, out)
}

fn open_gate(src: &Img) -> Img {
    // Открытая лазерная решётка: оставляем только верхнюю и нижнюю стальные балки, гасим лучи в центре.
    let (w, h) = (src.0, src.1);
    let mut out = src.2.clone();
    let (y0, y1) = (h * 22 / 100, h * 78 / 100);
    for y in y0..y1 {
        let fade = ((y - y0).min(y1 - 1 - y) as f32 / 5.0).clamp(0.0, 1.0);
        let keep = 1.0 - fade;
        for x in 0..w {
            for k in 0..4 {
                out[y * w + x][k] *= keep;
            }
        }
    }
    (w, h, out)
}

fn alpha_over(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let inv = 1.0 - src[3].clamp(0.0, 1.0);
    [
        src[0] + dst[0] * inv,
        src[1] + dst[1] * inv,
        src[2] + dst[2] * inv,
        (src[3] + dst[3] * inv).clamp(0.0, 1.0),
    ]
}

fn add_glow(dst: [f32; 4], rgb: [f32; 3], intensity: f32) -> [f32; 4] {
    let a = (dst[3] + intensity * 0.75).clamp(0.0, 1.0);
    [
        (dst[0] + rgb[0] * intensity).min(a),
        (dst[1] + rgb[1] * intensity).min(a),
        (dst[2] + rgb[2] * intensity).min(a),
        a,
    ]
}

/// Рисует яркую электрическую молнию поверх картинки (для Бага `pom8` и Электрона `pomj`).
fn draw_bolt(img: &mut Img, pts: &[(f32, f32)], core_w: f32, glow_w: f32, col: [f32; 3]) {
    let (w, h) = (img.0, img.1);
    for y in 0..h {
        let py = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let px = (x as f32 + 0.5) / w as f32;
            let mut d = 9.0f32;
            for seg in pts.windows(2) {
                let (ax, ay) = seg[0];
                let (bx, by) = seg[1];
                let (dx, dy) = (bx - ax, by - ay);
                let l2 = (dx * dx + dy * dy).max(1e-6);
                let t = (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0);
                let dist = ((px - (ax + dx * t)).powi(2) + (py - (ay + dy * t)).powi(2)).sqrt();
                d = d.min(dist);
            }
            if d < glow_w {
                let core = (1.0 - (d / core_w).clamp(0.0, 1.0)).powi(2);
                let halo = (1.0 - (d / glow_w).clamp(0.0, 1.0)).powi(2);
                let c = &mut img.2[y * w + x];
                *c = add_glow(*c, col, halo * 0.95);
                *c = add_glow(*c, [1.0, 1.0, 1.0], core * 1.15);
            }
        }
    }
}

fn bug_spark_frames(base: &Img) -> Vec<Img> {
    let patterns: &[&[(f32, f32)]] = &[
        &[(0.18, 0.85), (0.34, 0.66), (0.48, 0.58), (0.64, 0.36), (0.82, 0.14)],
        &[(0.16, 0.82), (0.38, 0.62), (0.55, 0.44), (0.72, 0.28), (0.86, 0.14)],
        &[(0.16, 0.84), (0.30, 0.54), (0.46, 0.42), (0.66, 0.30), (0.84, 0.16)],
        &[(0.20, 0.84), (0.40, 0.68), (0.52, 0.52), (0.70, 0.34), (0.84, 0.16)],
        &[(0.15, 0.82), (0.35, 0.58), (0.54, 0.46), (0.76, 0.24), (0.88, 0.12)],
        &[(0.18, 0.86), (0.32, 0.52), (0.50, 0.38), (0.68, 0.28), (0.84, 0.14)],
        &[(0.22, 0.84), (0.42, 0.64), (0.58, 0.50), (0.72, 0.32), (0.84, 0.14)],
        &[(0.16, 0.84), (0.36, 0.60), (0.52, 0.46), (0.70, 0.26), (0.86, 0.14)],
        &[(0.18, 0.82), (0.34, 0.56), (0.48, 0.40), (0.68, 0.26), (0.86, 0.14)],
    ];
    let forks: &[Option<&[(f32, f32)]>] = &[
        None,
        None,
        Some(&[(0.46, 0.42), (0.62, 0.64), (0.74, 0.78)]),
        None,
        Some(&[(0.54, 0.46), (0.34, 0.32), (0.22, 0.20)]),
        Some(&[(0.50, 0.38), (0.68, 0.60), (0.80, 0.76)]),
        None,
        Some(&[(0.52, 0.46), (0.70, 0.66)]),
        Some(&[(0.48, 0.40), (0.64, 0.58), (0.78, 0.74)]),
    ];
    (0..9)
        .map(|i| {
            let mut img = base.clone();
            draw_bolt(&mut img, patterns[i], 0.036, 0.105, [0.06, 0.85, 1.0]);
            if let Some(f) = forks[i] {
                draw_bolt(&mut img, f, 0.028, 0.082, [0.06, 0.85, 1.0]);
            }
            img
        })
        .collect()
}

fn electron_frames(infotrons: &[Img]) -> Vec<Img> {
    infotrons
        .iter()
        .enumerate()
        .map(|(i, src)| {
            let mut img = src.clone();
            // Лёгкий электрический контраст и яркие белые/голубые молнии вокруг долей.
            let a0 = i as f32 * 0.83;
            let pt = |ang: f32, r: f32| (0.5 + ang.cos() * r, 0.5 + ang.sin() * r);
            let bolt1 = [pt(a0, 0.40), pt(a0 + 0.55, 0.22), pt(a0 + 1.35, 0.32), pt(a0 + 2.15, 0.38)];
            let bolt2 = [pt(a0 + 2.8, 0.38), pt(a0 + 3.5, 0.16), pt(a0 + 4.3, 0.34), pt(a0 + 5.0, 0.40)];
            draw_bolt(&mut img, &bolt1, 0.022, 0.072, [0.22, 0.88, 1.0]);
            draw_bolt(&mut img, &bolt2, 0.020, 0.065, [0.40, 0.92, 1.0]);
            img
        })
        .collect()
}

fn terminal_frames(chassis: &Img) -> Vec<Img> {
    let (w, h) = (chassis.0, chassis.1);
    let palette: [[f32; 3]; 7] = [
        [0.02, 0.06, 0.04],
        [0.02, 0.09, 0.05],
        [0.04, 0.65, 0.22],
        [0.12, 0.95, 0.36],
        [0.95, 0.88, 0.10],
        [0.95, 0.98, 0.95],
        [0.15, 0.88, 0.95],
    ];
    let (x0, x1) = (w * 19 / 100, w * 66 / 100);
    let (y0, y1) = (h * 18 / 100, h * 67 / 100);
    let cell = ((x1 - x0) / 8).max(3);
    (0..8)
        .map(|f| {
            let mut img = chassis.clone();
            let scan_y = y0 + ((f * (y1 - y0)) / 8);
            for y in y0..y1 {
                for x in x0..x1 {
                    let gx = (x - x0) / cell;
                    let gy = (y - y0) / cell;
                    let mut hsh = ((gx * 37 + gy * 91 + f * 53) as u32).wrapping_mul(0x9e37_79b1);
                    hsh ^= hsh >> 13;
                    let idx = (hsh as usize) % palette.len();
                    let mut col = palette[idx];
                    // Бегущая строка развёртки + лёгкий блик стекла ЭЛТ.
                    let dist_scan = (y as i32 - scan_y as i32).abs();
                    if dist_scan <= 2 {
                        col[0] = (col[0] * 0.4 + 0.05).min(1.0);
                        col[1] = (col[1] * 0.4 + 0.48).min(1.0);
                        col[2] = (col[2] * 0.4 + 0.55).min(1.0);
                    }
                    let u = (x - x0) as f32 / (x1 - x0) as f32;
                    let v = (y - y0) as f32 / (y1 - y0) as f32;
                    let glare = ((1.0 - (u + v) * 0.9).clamp(0.0, 1.0)).powi(3) * 0.22;
                    // Рамка пикселя.
                    let grid = if (x - x0) % cell == 0 || (y - y0) % cell == 0 { 0.82 } else { 1.0 };
                    img.2[y * w + x] = [
                        (col[0] * grid + glare).min(1.0),
                        (col[1] * grid + glare).min(1.0),
                        (col[2] * grid + glare).min(1.0),
                        1.0,
                    ];
                }
            }
            img
        })
        .collect()
}

// ------------------------------------------------ 3D PBR SDF (4× SSAA)

fn paint_sdf(size: usize, ss: usize, f: impl Fn(f32, f32) -> [f32; 4] + Sync) -> Img {
    let mut out = vec![[0.0f32; 4]; size * size];
    let inv = 1.0 / (ss * ss) as f32;
    out.par_chunks_mut(size).enumerate().for_each(|(j, row)| {
        for (i, px) in row.iter_mut().enumerate() {
            for s in 0..ss * ss {
                let sx = (i as f32 + ((s % ss) as f32 + 0.5) / ss as f32) / size as f32 - 0.5;
                let sy = 0.5 - (j as f32 + ((s / ss) as f32 + 0.5) / ss as f32) / size as f32;
                let c = f(sx, sy);
                for k in 0..4 {
                    px[k] += c[k] * inv;
                }
            }
        }
    });
    (size, size, out)
}

fn render_pbr(size: usize, ss: usize, scene: impl Fn(V) -> Hit + Sync) -> Img {
    paint_sdf(size, ss, |x, y| look(&scene, x, y, None))
}

#[derive(Clone, Copy)]
struct KolobokPose {
    blue: bool,
    yaw: f32,
    pitch: f32,
    eye_dx: f32,
    eye_dy: f32,
    blink: f32,    // 0 = открыты, 1 = закрыты
    squint: f32,   // нахмуренные брови при толкании
    mouth: f32,    // 0 = закрытая улыбка, 1 = широкий кусь
    yawn: f32,     // 0..1 круглый зевок
    calm: f32,     // 1 = тихо спит (закрытый рот)
    skull: f32,    // 0..1 превращение в черепок при гибели
    scale: f32,
    roll: f32,
    alpha: f32,
}

impl Default for KolobokPose {
    fn default() -> Self {
        KolobokPose {
            blue: false,
            yaw: 0.0,
            pitch: 0.0,
            eye_dx: 0.0,
            eye_dy: 0.0,
            blink: 0.0,
            squint: 0.0,
            mouth: 0.15,
            yawn: 0.0,
            calm: 0.0,
            skull: 0.0,
            scale: 1.0,
            roll: 0.0,
            alpha: 1.0,
        }
    }
}

fn render_kolobok(size: usize, pose: KolobokPose) -> Img {
    let body_hex = if pose.blue { 0x16a8f0 } else { 0xee1616 };
    let body_dark = if pose.blue { 0x0b5ea0 } else { 0x980808 };
    let iris_hex = if pose.blue { 0x1254d8 } else { 0x2ca2ff };
    let mouth_hex = if pose.blue { 0x246cc0 } else { 0xff8c14 };
    let mouth_deep = if pose.blue { 0x143b78 } else { 0xe05808 };
    let mut img = paint_sdf(size, 4, |x, y| {
        let mut c = look(
            &|p_world| {
                let mut p = p_world * (1.0 / pose.scale.max(0.08));
                if pose.roll != 0.0 {
                    p = p.rz(pose.roll);
                }
                let q = p.ry(pose.yaw).rx(pose.pitch);
                // Основная глянцевая сфера (+ сужение челюсти при skull > 0).
                let r_base = 0.455;
                let skull_narrow = if pose.skull > 0.01 && q.1 < -0.04 {
                    let t = ((-q.1 - 0.04) / 0.35).clamp(0.0, 1.0);
                    0.16 * pose.skull * t * (q.0.abs() - 0.12).max(0.0)
                } else {
                    0.0
                };
                let body_d = sphere(q, V(0.0, 0.0, 0.0), r_base) + skull_narrow;
                let skin = mat(body_hex, 0.90).mix(mat(body_dark, 0.65), pose.skull * 0.45);
                let mut h: Hit = (body_d, skin);

                // Впадина улыбки / рта (вычитается из сферы, внутри — яркий тёпло-оранжевый рот как в WinPlex).
                let smile_curve = 0.088 * (q.0 / 0.30).powi(2) * (1.0 - pose.yawn) * (1.0 - pose.calm);
                let my = -0.140 + smile_curve - 0.02 * pose.yawn;
                let mw = 0.335 * (1.0 - 0.42 * pose.yawn) * (1.0 - 0.25 * pose.skull);
                let mh = (0.058 + 0.095 * pose.mouth + 0.130 * pose.yawn) * (1.0 - 0.72 * pose.calm);
                let mouth_cut = ell(q, V(0.0, my, 0.365), V(mw, mh.max(0.018), 0.155));
                if pose.calm > 0.8 {
                    // Тихая полоска закрытого рта.
                    let line = cap(q, V(-0.14, -0.14, 0.43), V(0.14, -0.14, 0.43), 0.014, 0.014);
                    h = (-line).max(h.0)
                        .pipe_cut(h, line, mat(body_dark, 0.2));
                } else {
                    let deep = ((0.44 - q.2) / 0.16).clamp(0.0, 1.0);
                    let m_mat = mat(mouth_hex, 0.22)
                        .mix(mat(mouth_deep, 0.15), deep * 0.55 + pose.skull * 0.7)
                        .glow(0.32 * (1.0 - pose.skull));
                    // Вырезаем полость рта.
                    let cut = -mouth_cut;
                    if cut > h.0 {
                        h = (cut, m_mat);
                    }
                    // Белые блестящие квадратные зубки как у оригинального Колобка WinPlex!
                    if pose.yawn < 0.75 {
                        let teeth_x: &[f32] = &[-0.188, -0.064, 0.064, 0.188];
                        for (ti, &tx) in teeth_x.iter().enumerate() {
                            if pose.skull > 0.5 && ti == 1 {
                                continue;
                            }
                            let t_curve = 0.088 * (tx / 0.30).powi(2) * (1.0 - pose.yawn);
                            let ty = -0.140 + t_curve + mh * 0.26 - 0.012 * pose.mouth;
                            let tz = (0.442 * 0.442 - tx * tx - ty * ty).max(0.02).sqrt() - 0.020;
                            let tooth = boxr(q, V(tx, ty, tz), V(0.042, 0.036, 0.034), 0.010);
                            let t_mat = mat(0xffffff, 0.85).glow(0.18);
                            h = u(h, (tooth, t_mat));
                        }
                    }
                }

                // Глаза: глубокие глазницы при черепке, иначе крупные глянцевые белые шарики с голубыми зрачками.
                for s in [-1.0f32, 1.0] {
                    let ex = 0.162 * s + pose.eye_dx * 0.042;
                    let ey = 0.138 + pose.eye_dy * 0.045;
                    let ec = V(ex, ey, 0.345);
                    if pose.skull > 0.25 {
                        let sock = ell(q, ec + V(0.0, -0.01, 0.05), V(0.095 * pose.skull + 0.03, 0.102 * pose.skull + 0.03, 0.14));
                        let cut = -sock;
                        if cut > h.0 {
                            let dark = mat(0x161218, 0.1).mix(mat(0x030305, 0.05), pose.skull);
                            h = (cut, dark);
                        }
                        if pose.skull < 0.75 {
                            let ball = sphere(q, ec, 0.088 * (1.0 - pose.skull * 0.5));
                            h = u(h, (ball, mat(0x707480, 0.4)));
                        }
                    } else {
                        let eye_r = 0.108;
                        let socket = sphere(q, ec + V(0.0, 0.0, 0.035), eye_r + 0.016);
                        if -socket > h.0 {
                            h = (-socket, mat(body_dark, 0.4));
                        }
                        let ball = sphere(q, ec, eye_r);
                        let rel = (q - ec).norm();
                        let gaze = V(pose.eye_dx * 0.52, pose.eye_dy * 0.55, 0.86).norm();
                        let d_iris = (rel - gaze).len();
                        let mut emat = mat(0xfcfdff, 0.95).glow(0.10);
                        if d_iris < 0.33 {
                            emat = mat(iris_hex, 0.95).glow(0.12);
                        }
                        if d_iris < 0.14 {
                            emat = mat(0x0a1836, 1.0);
                        }
                        if (rel - (gaze + V(-0.14, 0.18, 0.08)).norm()).len() < 0.11 {
                            emat = mat(0xffffff, 1.0).glow(0.9);
                        }
                        h = u(h, (ball, emat));

                        // Веки (моргание / сон / прищур при толкании).
                        let lid_drop = pose.blink.max(pose.yawn * 0.48).max(pose.squint * 0.36);
                        if lid_drop > 0.02 {
                            let lid_r = eye_r + 0.012;
                            let tilt = pose.squint * 0.35 * s;
                            let cut_y = ey + eye_r * (1.08 - lid_drop * 2.18) + (q.0 - ex) * tilt;
                            let lid = sphere(q, ec, lid_r).max(cut_y - q.1);
                            h = u(h, (lid, skin));
                        }
                    }
                }
                // Носовая впадина черепка.
                if pose.skull > 0.35 {
                    let nose = ell(q, V(0.0, -0.01, 0.43), V(0.042 * pose.skull, 0.056 * pose.skull, 0.09));
                    if -nose > h.0 {
                        h = (-nose, mat(0x050307, 0.05));
                    }
                }
                h
            },
            x,
            y,
            None,
        );
        for v in &mut c {
            *v *= pose.alpha;
        }
        c
    });
    // Чёткая обрезка шума на альфе.
    for p in &mut img.2 {
        if p[3] < 0.002 {
            *p = [0.0; 4];
        }
    }
    img
}

trait PipeCut {
    fn pipe_cut(self, h: Hit, cut_d: f32, m: Mat) -> Hit;
}
impl PipeCut for f32 {
    fn pipe_cut(self, h: Hit, cut_d: f32, m: Mat) -> Hit {
        if -cut_d > h.0 { (-cut_d, m) } else { h }
    }
}

/// Клиппинг Колобка для входа/выхода из порта (4 кадра).
fn port_slice(src: &Img, dir: char, enter: bool, step: usize) -> Img {
    let (w, h) = (src.0, src.1);
    let mut out = vec![[0.0f32; 4]; w * h];
    let frac = if enter { [0.22, 0.46, 0.70, 0.88][step.min(3)] } else { [0.82, 0.58, 0.34, 0.12][step.min(3)] };
    let shift = (frac * w as f32).round() as i32;
    let (dx, dy) = match (dir, enter) {
        ('r', true) => (shift, 0),
        ('r', false) => (-shift, 0),
        ('l', true) => (-shift, 0),
        ('l', false) => (shift, 0),
        ('d', true) => (0, shift),
        ('d', false) => (0, -shift),
        ('u', true) => (0, -shift),
        _ => (0, shift),
    };
    for y in 0..h {
        let sy = y as i32 - dy;
        if sy < 0 || sy >= h as i32 {
            continue;
        }
        for x in 0..w {
            let sx = x as i32 - dx;
            if sx < 0 || sx >= w as i32 {
                continue;
            }
            out[y * w + x] = src.2[sy as usize * w + sx as usize];
        }
    }
    (w, h, out)
}

/// 3D PBR Сник-Снак (золотисто-чёрное шипастое радиоактивное колесо WinPlex, 16 кадров).
fn render_sniksnak(size: usize, frame: usize) -> Img {
    let angle = frame as f32 / 16.0 * TAU;
    render_pbr(size, 4, move |p| {
        let q = p.rz(angle);
        let r = (q.0 * q.0 + q.1 * q.1).sqrt();
        let a = q.1.atan2(q.0);
        // Основной скошенный металлический диск.
        let disc = (r - 0.345).max(q.2.abs() - 0.11);
        let bevel = ((r - 0.315).max(0.0).powi(2) + (q.2.abs() - 0.08).max(0.0).powi(2)).sqrt() - 0.032;
        let body_d = if r > 0.315 && q.2.abs() > 0.08 { bevel } else { disc };

        // Радиоактивный трилистник на передней стороне диска.
        let deg = a.rem_euclid(TAU) * 180.0 / PI;
        let sector = ((deg + 30.0) / 60.0).floor() as i32 % 2 == 0;
        let in_trefoil = r > 0.115 && r < 0.305 && sector;
        let in_hub = r < 0.082;
        let is_rim = r >= 0.305;

        let gold = mat(0xf6be12, 0.72).mix(mat(0xffdf42, 0.85), (0.35 - r).clamp(0.0, 1.0));
        let dark_gold = mat(0xa87606, 0.65);
        let black = mat(0x101318, 0.35);
        let mut m = if is_rim {
            dark_gold.mix(gold, 0.55)
        } else if in_hub || in_trefoil {
            black
        } else {
            gold
        };
        if r < 0.115 && r >= 0.082 {
            m = gold;
        }
        // Чёткое углубление на чёрных секторах для 3D-рельефа.
        let recess = if (in_trefoil || in_hub) && q.2 > 0.05 { 0.012 } else { 0.0 };
        let mut h: Hit = (body_d + recess, m);

        // 8 блестящих конических золотых шипов по периметру!
        let spike_mat = mat(0xe8a60c, 0.85).mix(mat(0xffe060, 0.9), 0.35);
        for k in 0..8 {
            let sa = k as f32 * TAU / 8.0 + PI / 8.0;
            let dir = V(sa.cos(), sa.sin(), 0.0);
            let sp = cap(q, dir * 0.31, dir * 0.475, 0.052, 0.008);
            h = su(h, (sp, spike_mat), 0.015);
        }
        h
    })
}

/// 3D PBR дискета WinPlex с логотипом Windows (зелёная / жёлтая / красная + горящая).
fn render_floppy(size: usize, label_hex: u32, lit_phase: Option<f32>) -> Img {
    let mut img = render_pbr(size, 4, move |p| {
        // Корпус дискеты 3.5" со скошенным правым верхним углом.
        let body = boxr(p, V(0.0, 0.0, 0.0), V(0.455, 0.455, 0.075), 0.028);
        let corner_cut = (p.0 + p.1 - 0.78) * 0.707;
        let body = body.max(corner_cut);
        // Квадратное окошко защиты от записи справа сверху.
        let hole = boxr(p, V(0.365, 0.34, 0.0), V(0.032, 0.032, 0.2), 0.006);
        let body = body.max(-hole);
        let plastic = mat(0xc4ccd6, 0.42).mix(mat(0xdde4ee, 0.48), ((p.1 + 0.5) * 0.7).clamp(0.0, 1.0));
        let mut h: Hit = (body, plastic);

        // Нижняя металлическая шторка (тёмно-стальная, со слотом слева).
        let shut_recess = boxr(p, V(-0.02, -0.32, 0.075), V(0.24, 0.145, 0.024), 0.014);
        if -shut_recess > h.0 {
            h = (-shut_recess, mat(0x2a303c, 0.4));
        }
        let shutter = boxr(p, V(0.03, -0.325, 0.068), V(0.185, 0.132, 0.02), 0.012);
        let slot = boxr(p, V(-0.065, -0.33, 0.075), V(0.042, 0.088, 0.04), 0.006);
        let shut_d = shutter.max(-slot);
        let steel = mat(0x7c8696, 0.78).mix(mat(0xa8b4c4, 0.85), ((p.0 + 0.2) * 1.4).clamp(0.0, 1.0));
        h = u(h, (shut_d, steel));

        // Верхняя яркая наклейка с флагом Windows!
        let lbl = boxr(p, V(-0.02, 0.175, 0.072), V(0.315, 0.235, 0.014), 0.016);
        let mut lmat = mat(label_hex, 0.52);
        if lbl < 0.02 && p.2 > 0.05 {
            // Рисуем чёткий волнистый 4-цветный флаг Windows прямо в координатах наклейки.
            let lx = (p.0 + 0.02) / 0.315; // -1..1
            let ly = (p.1 - 0.175) / 0.235; // -1..1
            let wave = 0.14 * ((lx - 0.2) * 4.5).sin();
            let wy = ly - wave;
            if (-0.20..=0.72).contains(&lx) && (-0.64..=0.68).contains(&wy) {
                let frame = lx < -0.10 || lx > 0.62 || wy < -0.52 || wy > 0.56
                    || (lx > 0.20 && lx < 0.30) || (wy > -0.04 && wy < 0.08);
                if frame {
                    lmat = mat(0x10131a, 0.35);
                } else {
                    let pane = match (lx < 0.25, wy > 0.02) {
                        (true, true) => 0xef261e,   // красный
                        (false, true) => 0x26c836,  // зелёный
                        (true, false) => 0x1e7eff,  // синий
                        (false, false) => 0xffd216, // жёлтый
                    };
                    lmat = mat(pane, 0.65);
                }
            } else if (-0.78..=-0.26).contains(&lx) && (-0.54..=0.58).contains(&wy) {
                // Хвостик из летящих квадратиков слева от флага.
                let gx = ((lx + 0.78) * 7.5) as i32;
                let gy = ((wy + 0.54) * 5.5) as i32;
                if (gx + gy) % 2 == 0 {
                    let c = [0xef261e, 0x26c836, 0x1e7eff, 0xffd216][(gy.unsigned_abs() as usize) % 4];
                    lmat = mat(c, 0.55);
                }
            }
        }
        h = u(h, (lbl, lmat));
        h
    });
    if let Some(phase) = lit_phase {
        // Горящий фитиль в правом верхнем углу + пульсирующий красно-золотой ореол!
        let pulse = 0.55 + 0.45 * (phase * TAU).sin();
        let (w, h) = (img.0, img.1);
        for y in 0..h {
            let py = y as f32 / h as f32;
            for x in 0..w {
                let px = x as f32 / w as f32;
                let d_spark = ((px - 0.80).powi(2) + (py - 0.16).powi(2)).sqrt();
                if d_spark < 0.24 {
                    let g = (1.0 - d_spark / 0.24).powi(2) * (0.9 + 0.5 * pulse);
                    img.2[y * w + x] = add_glow(img.2[y * w + x], [1.0, 0.58, 0.08], g);
                }
                if d_spark < 0.09 {
                    let c = (1.0 - d_spark / 0.09).powi(2) * 1.4;
                    img.2[y * w + x] = add_glow(img.2[y * w + x], [1.0, 0.98, 0.85], c);
                }
            }
        }
    }
    img
}

/// 3D PBR порты WinPlex: стальные фланцы + красно-золотая ребристая труба + синяя стрелка/полоса.
#[derive(Clone, Copy)]
enum PortKind {
    Right,
    Left,
    Up,
    Down,
    Horiz,
    Vert,
    Cross,
    Hole(u32),
}

fn render_port(size: usize, kind: PortKind) -> Img {
    render_pbr(size, 4, move |p| {
        let steel = mat(0x9ca6b4, 0.78).mix(mat(0xd4dce6, 0.86), ((p.1 + 0.5) * 0.6).clamp(0.0, 1.0));
        let red_m = mat(0xd81414, 0.82);
        let gold_m = mat(0xffcb1c, 0.88);
        let blue_m = mat(0x165eff, 0.88).glow(0.18);

        match kind {
            PortKind::Cross | PortKind::Hole(_) => {
                // 4 стальных фланца по краям (как на портах WinPlex) + вогнутая красно-золотая ребристая воронка!
                let fl = boxr(p, V(-0.435, 0.0, 0.02), V(0.055, 0.43, 0.15), 0.02);
                let fr = boxr(p, V(0.435, 0.0, 0.02), V(0.055, 0.43, 0.15), 0.02);
                let ft = boxr(p, V(0.0, 0.435, 0.02), V(0.43, 0.055, 0.15), 0.02);
                let fb = boxr(p, V(0.0, -0.435, 0.02), V(0.43, 0.055, 0.15), 0.02);
                let flanges = fl.min(fr).min(ft).min(fb);
                let mut h: Hit = (flanges, steel);

                // Концентрическая ребристая красно-золотая воронка в центре (на просвет!).
                let m = p.0.abs().max(p.1.abs());
                let rib = (m * 58.0).cos() * 0.5 + 0.5;
                let funnel_z = -0.02 + m * 0.44 + rib * 0.018;
                let funnel = (m - 0.41).max(p.2 - funnel_z).max(-0.22 - p.2);
                let fmat = red_m.mix(gold_m, rib);
                h = u(h, (funnel * 0.85, fmat));

                if let PortKind::Hole(hex) = kind {
                    // Светящееся цветное ядро телепорта для 50 новых уровней!
                    let r = (p.0 * p.0 + p.1 * p.1).sqrt();
                    let orb = sphere(p, V(0.0, 0.0, 0.14), 0.215);
                    let core = mat(hex, 0.92)
                        .glow(0.75)
                        .mix(mat(0xffffff, 1.0).glow(1.0), (1.0 - r / 0.20).clamp(0.0, 1.0).powi(3));
                    h = u(h, (orb, core));
                }
                h
            }
            PortKind::Right | PortKind::Left | PortKind::Horiz | PortKind::Up | PortKind::Down | PortKind::Vert => {
                let vert = matches!(kind, PortKind::Up | PortKind::Down | PortKind::Vert);
                let q = if vert { V(p.1, -p.0, p.2) } else { p };
                // Левый и правый скошенные стальные фланцы.
                let fl = boxr(q, V(-0.425, 0.0, 0.0), V(0.06, 0.44, 0.16), 0.02);
                let fr = boxr(q, V(0.425, 0.0, 0.0), V(0.06, 0.44, 0.16), 0.02);
                let mut h: Hit = (fl.min(fr), steel);
                // Гиперболоидная красно-золотая ребристая труба между фланцами!
                let rad = 0.22 + 0.19 * (q.0 / 0.40).powi(2);
                let rib = (q.0 * 52.0).cos() * 0.5 + 0.5;
                let tube_r = (q.1 * q.1 + q.2 * q.2).sqrt() - (rad + rib * 0.015);
                let tube = tube_r.max(q.0.abs() - 0.41);
                let mut tmat = red_m.mix(gold_m, rib);
                if matches!(kind, PortKind::Horiz | PortKind::Vert) && q.0.abs() < 0.048 {
                    tmat = blue_m;
                }
                h = u(h, (tube * 0.85, tmat));

                // Яркая объёмная синяя стрелка направления для односторонних портов!
                if matches!(kind, PortKind::Right | PortKind::Left | PortKind::Up | PortKind::Down) {
                    let s = match kind {
                        PortKind::Right | PortKind::Up => 1.0f32,
                        _ => -1.0f32,
                    };
                    let aq = V(q.0 * s, q.1, q.2 - 0.27);
                    let shaft = boxr(aq, V(-0.08, 0.0, 0.0), V(0.18, 0.055, 0.045), 0.014);
                    // Наконечник стрелки (треугольная призма).
                    let hx = aq.0 - 0.06;
                    let tip = (hx - 0.21).max(-hx).max(aq.1.abs() - (0.21 - hx) * 0.85).max(aq.2.abs() - 0.045) - 0.01;
                    h = u(h, (shaft.min(tip), blue_m));
                }
                h
            }
        }
    })
}

/// Пишет multi-size Windows `.ico` (PNG внутри ICO — стандарт Windows Vista+).
fn save_ico(path: &Path, hi: &Img) {
    let sizes = [16usize, 32, 48, 64, 128, 256];
    let mut blobs = Vec::new();
    for &s in &sizes {
        let im = resize(hi, s, s);
        let mut buf = Vec::new();
        {
            let mut e = png::Encoder::new(&mut buf, s as u32, s as u32);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.set_compression(png::Compression::High);
            e.write_header().unwrap().write_image_data(&encode_rgba(&im.2)).unwrap();
        }
        blobs.push((s, buf));
    }
    let mut f = BufWriter::new(File::create(path).expect("create ico"));
    // ICONDIR (6 bytes)
    f.write_all(&[0, 0, 1, 0]).unwrap();
    f.write_all(&(blobs.len() as u16).to_le_bytes()).unwrap();
    let mut offset = 6 + blobs.len() * 16;
    for (s, b) in &blobs {
        let dim = if *s >= 256 { 0u8 } else { *s as u8 };
        f.write_all(&[dim, dim, 0, 0]).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&32u16.to_le_bytes()).unwrap();
        f.write_all(&(b.len() as u32).to_le_bytes()).unwrap();
        f.write_all(&(offset as u32).to_le_bytes()).unwrap();
        offset += b.len();
    }
    for (_, b) in &blobs {
        f.write_all(b).unwrap();
    }
}

/// Упаковывает все кадры в атлас с 1-пиксельным бортиком повтора (zero bleed).
fn pack_atlas(frames: &[Img], tile: usize) -> Img {
    let slot = tile + 2;
    let rows = frames.len().div_ceil(COLS);
    let (w, h) = (COLS * slot, rows * slot);
    let mut out = vec![[0.0f32; 4]; w * h];
    for (i, img) in frames.iter().enumerate() {
        let scaled = if img.0 == tile && img.1 == tile { img.clone() } else { resize(img, tile, tile) };
        let (bx, by) = (i % COLS * slot, i / COLS * slot);
        for y in 0..slot {
            let sy = y.clamp(1, tile) - 1;
            for x in 0..slot {
                let sx = x.clamp(1, tile) - 1;
                out[(by + y) * w + (bx + x)] = scaled.2[sy * tile + sx];
            }
        }
    }
    (w, h, out)
}

fn main() {
    let nb_dir = PathBuf::from(
        std::env::args().nth(1).unwrap_or_else(|| {
            r"C:\Users\Utochken\.gemini\antigravity-cli\brain\d366bd3f-e95c-4f4b-80b9-f5d5971fbd1c\scratch\nb_png".into()
        }),
    );
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cooplex/assets/winplex");
    let icon_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cooplex/assets/icon.ico");
    let preview_path = nb_dir.parent().unwrap().join("winplex_hd_preview.png");
    std::fs::create_dir_all(&out_dir).unwrap();

    println!("Загружаем HD-листы Nano Banana из {}...", nb_dir.display());
    let b1 = load_png(&nb_dir.join("blocks1.png"));
    let b2 = load_png(&nb_dir.join("blocks2.png"));
    let zonk_sheet = load_png(&nb_dir.join("zonk.png"));
    let exit_sheet = load_png(&nb_dir.join("exit.png"));
    let info_sheet = load_png(&nb_dir.join("infotron.png"));
    let boom_sheet = load_png(&nb_dir.join("explosion.png"));
    let extras_sheet = load_png(&nb_dir.join("campaign_extras.png"));
    let menu_src = load_png(&nb_dir.join("winplex_menu.png"));

    // Сохраняем фон меню 1600x900
    let menu_hd = resize(&menu_src, 1600, 900);
    save_png(&out_dir.join("menu.png"), menu_hd.0, menu_hd.1, &menu_hd.2);
    println!("Сохранён winplex/menu.png (1600x900)");

    // Точные координаты 3x3 блоков в blocks1.png и blocks2.png (измерены скриптом).
    let b1_cols = [(24, 294), (365, 294), (706, 294)];
    let b1_rows = [(24, 294), (365, 294), (705, 294)];
    let b1_cell = |c: usize, r: usize| resize(&crop(&b1, b1_cols[c].0, b1_rows[r].0, b1_cols[c].1, b1_rows[r].1), TILE, TILE);

    let b2_cols = [(23, 296), (363, 297), (705, 296)];
    let b2_rows = [(24, 294), (363, 297), (706, 296)];
    let b2_cell = |c: usize, r: usize| resize(&crop(&b2, b2_cols[c].0, b2_rows[r].0, b2_cols[c].1, b2_rows[r].1), TILE, TILE);

    // Бесшовная зелёная база pom5 из blocks1(2,2)!
    let pom5_raw = crop(&b1, 708, 707, 290, 290);
    let pom5 = resize(&make_seamless(&pom5_raw, 18), TILE, TILE);
    let pom1 = b1_cell(0, 0);
    let pomf = b1_cell(1, 0);
    let pomi = b1_cell(2, 0);
    let pomm = b1_cell(0, 1);
    let pomh = b1_cell(1, 1);
    let pom7 = b1_cell(2, 1);
    let poml_base = b1_cell(0, 2);
    let pomt = b1_cell(1, 2);

    let pomb = b2_cell(0, 0);
    let pomc = b2_cell(1, 0);
    let pomr = b2_cell(2, 0);
    let poms = b2_cell(0, 1);
    let pomd = b2_cell(1, 1);
    let pomq = b2_cell(2, 1);
    let pomv = b2_cell(0, 2);
    let pomw = b2_cell(1, 2);
    let pomp = b2_cell(2, 2);
    let pom_r = (TILE, TILE, vec![[0.0, 0.0, 0.0, 1.0]; TILE * TILE]);

    // Zonk (4x2, 1408x704 -> exact 352x352 per cell)
    let zonk_raw: Vec<Img> = (0..8)
        .map(|i| key_magenta(&crop(&zonk_sheet, (i % 4) * 352, (i / 4) * 352, 352, 352), false))
        .collect();
    let z_span = common_span(&zonk_raw);
    let pom4_l: Vec<Img> = zonk_raw.iter().map(|im| fit_centered(im, z_span, 0.94, TILE)).collect();
    let mut pom4_r = pom4_l.clone();
    pom4_r.reverse();
    let pom4 = pom4_l[7].clone();

    // Exit (5x2, 1344x756)
    let (ew, eh) = (exit_sheet.0 / 5, exit_sheet.1 / 2);
    let exit_raw: Vec<Img> = (0..10)
        .map(|i| key_black(&crop(&exit_sheet, (i % 5) * ew, (i / 5) * eh, ew, eh), false))
        .collect();
    let e_span = common_span(&exit_raw);
    let pom3: Vec<Img> = exit_raw.iter().map(|im| fit_centered(im, e_span, 0.94, TILE)).collect();

    // Infotron (5x3, 1344x756) -> 15 frames + Electron (15 frames with crackling lightning)
    let (iw, ih) = (info_sheet.0 / 5, info_sheet.1 / 3);
    let info_raw: Vec<Img> = (0..15)
        .map(|i| key_black(&crop(&info_sheet, (i % 5) * iw, (i / 5) * ih, iw, ih), false))
        .collect();
    let i_span = common_span(&info_raw);
    let pom6: Vec<Img> = info_raw.iter().map(|im| fit_centered(im, i_span, 0.90, TILE)).collect();
    let pomj = electron_frames(&pom6);

    // Explosion (4x2, 1344x756)
    let (bw, bh) = (boom_sheet.0 / 4, boom_sheet.1 / 2);
    let boom_raw: Vec<Img> = (0..8)
        .map(|i| key_black(&crop(&boom_sheet, (i % 4) * bw, (i / 4) * bh, bw, bh), true))
        .collect();
    let explosion: Vec<Img> = boom_raw
        .iter()
        .map(|im| {
            // Центрируем квадрат вокруг центра клетки (сохраняя относительный размер искры -> взрыва!).
            let s = im.0.min(im.1);
            let x0 = (im.0 - s) / 2;
            let y0 = (im.1 - s) / 2;
            resize(&crop(im, x0, y0, s, s), TILE, TILE)
        })
        .collect();

    // Bug sparks (9 frames over seamless pom5) & Terminal (8 animated CRT frames)
    let pom8_spark = bug_spark_frames(&pom5);
    let poml = terminal_frames(&poml_base);

    // Campaign extras (3x3, 1024x1024, magenta keyed with tight threshold for violet balloon!)
    let (xw, xh) = (extras_sheet.0 / 3, extras_sheet.1 / 3);
    let ex_cell = |c: usize, r: usize, tight: bool, fill: f32| {
        let raw = key_magenta(&crop(&extras_sheet, c * xw, r * xh, xw, xh), tight);
        let sp = common_span(&[raw.clone()]);
        fit_centered(&raw, sp, fill, TILE)
    };
    let key0 = ex_cell(0, 0, false, 0.88);
    let door0 = ex_cell(1, 0, false, 0.98);
    let key1 = ex_cell(2, 0, false, 0.88);
    let door1 = ex_cell(0, 1, false, 0.98);
    let balloon = ex_cell(1, 1, true, 0.92);
    let gift = ex_cell(2, 1, false, 0.94);
    let plate00 = ex_cell(0, 2, false, 0.92);
    let plate01 = press_plate(&plate00);
    let plate10 = tint_hue_plate_green(&plate00);
    let plate11 = press_plate(&plate10);
    let gate00 = ex_cell(1, 2, false, 0.96);
    let gate01 = open_gate(&gate00);
    let gate10 = ex_cell(2, 2, false, 0.96);
    let gate11 = open_gate(&gate10);

    println!("Рендерим 3D PBR Сник-Снака (16), дискеты, порты и колобков P1/P2...");
    let poma: Vec<Img> = (0..16).map(|f| render_sniksnak(TILE, f)).collect();
    let pome = render_floppy(TILE, 0x16e428, None);
    let pomz = render_floppy(TILE, 0xffe018, None);
    let pomy = render_floppy(TILE, 0xf21820, None);
    let pomy_lit: Vec<Img> = (0..4).map(|f| render_floppy(TILE, 0xf21820, Some(f as f32 / 4.0))).collect();

    let pomg = render_port(TILE, PortKind::Right);
    let pom_c = render_port(TILE, PortKind::Left);
    let pom_b = render_port(TILE, PortKind::Up);
    let pom_a = render_port(TILE, PortKind::Down);
    let pomu = render_port(TILE, PortKind::Horiz);
    let pomx = render_port(TILE, PortKind::Vert);
    let pom_d = render_port(TILE, PortKind::Cross);
    let hole0 = render_port(TILE, PortKind::Hole(0xff9218));
    let hole1 = render_port(TILE, PortKind::Hole(0x20d8ff));
    let hole2 = render_port(TILE, PortKind::Hole(0x28eb55));
    let hole3 = render_port(TILE, PortKind::Hole(0xf048d8));

    // Рендерим большую иконку приложения (256x256 красного Колобка) → icon.ico!
    let icon_hi = render_kolobok(256, KolobokPose::default());
    save_ico(&icon_path, &icon_hi);
    println!("Обновлена иконка {}", icon_path.display());

    // Собираем оба комплекта колобка: P1 (красный) и P2 (бирюзовый).
    let build_kolobok = |blue: bool| -> Vec<(String, Vec<Img>)> {
        let pre = if blue { "p2_" } else { "p1_" };
        let base = KolobokPose { blue, ..Default::default() };
        let idle = vec![
            render_kolobok(TILE, base),
            render_kolobok(TILE, KolobokPose { blink: 0.55, ..base }),
            render_kolobok(TILE, KolobokPose { blink: 1.0, ..base }),
            render_kolobok(TILE, KolobokPose { blink: 0.45, ..base }),
        ];
        let walk_r: Vec<Img> = [0.12, 0.58, 1.0, 0.45]
            .into_iter()
            .map(|m| render_kolobok(TILE, KolobokPose { yaw: 0.24, eye_dx: 0.65, mouth: m, ..base }))
            .collect();
        let walk_l: Vec<Img> = [0.12, 0.58, 1.0, 0.45]
            .into_iter()
            .map(|m| render_kolobok(TILE, KolobokPose { yaw: -0.24, eye_dx: -0.65, mouth: m, ..base }))
            .collect();
        let walk_u: Vec<Img> = [0.12, 0.58, 1.0, 0.45]
            .into_iter()
            .map(|m| render_kolobok(TILE, KolobokPose { pitch: 0.14, eye_dy: 0.72, mouth: m, ..base }))
            .collect();
        let walk_d: Vec<Img> = [0.12, 0.58, 1.0, 0.45]
            .into_iter()
            .map(|m| render_kolobok(TILE, KolobokPose { pitch: -0.14, eye_dy: -0.72, mouth: m, ..base }))
            .collect();
        let push_r = vec![render_kolobok(TILE, KolobokPose { yaw: 0.32, eye_dx: 0.75, squint: 1.0, mouth: 0.32, ..base })];
        let push_l = vec![render_kolobok(TILE, KolobokPose { yaw: -0.32, eye_dx: -0.75, squint: 1.0, mouth: 0.32, ..base })];
        let sleep = vec![
            render_kolobok(TILE, KolobokPose { blink: 0.35, yawn: 0.55, ..base }),
            render_kolobok(TILE, KolobokPose { blink: 0.52, yawn: 1.0, ..base }),
            render_kolobok(TILE, KolobokPose { blink: 0.42, yawn: 0.60, ..base }),
            render_kolobok(TILE, KolobokPose { blink: 0.55, calm: 1.0, ..base }),
            render_kolobok(TILE, KolobokPose { blink: 0.85, calm: 1.0, ..base }),
            render_kolobok(TILE, KolobokPose { blink: 1.0, calm: 1.0, ..base }),
        ];
        let dead: Vec<Img> = (0..8)
            .map(|i| {
                let q = i as f32 / 7.0;
                let skull = (q * 1.45).min(1.0);
                let alpha = if i >= 5 { 1.0 - (i - 4) as f32 * 0.28 } else { 1.0 };
                render_kolobok(TILE, KolobokPose { skull, mouth: 0.22, alpha, ..base })
            })
            .collect();
        let finish: Vec<Img> = (0..9)
            .map(|i| {
                let q = i as f32 / 8.0;
                let scale = if i < 4 { 1.0 } else { (1.0 - (i - 3) as f32 * 0.17).max(0.16) };
                let roll = -q * PI * 1.35;
                render_kolobok(TILE, KolobokPose { scale, roll, mouth: 0.25, ..base })
            })
            .collect();
        let tin_r: Vec<Img> = (0..4).map(|s| port_slice(&walk_r[s], 'r', true, s)).collect();
        let tout_r: Vec<Img> = (0..4).map(|s| port_slice(&walk_r[s], 'r', false, s)).collect();
        let tin_l: Vec<Img> = (0..4).map(|s| port_slice(&walk_l[s], 'l', true, s)).collect();
        let tout_l: Vec<Img> = (0..4).map(|s| port_slice(&walk_l[s], 'l', false, s)).collect();
        let tin_u: Vec<Img> = (0..4).map(|s| port_slice(&walk_u[s], 'u', true, s)).collect();
        let tout_u: Vec<Img> = (0..4).map(|s| port_slice(&walk_u[s], 'u', false, s)).collect();
        let tin_d: Vec<Img> = (0..4).map(|s| port_slice(&walk_d[s], 'd', true, s)).collect();
        let tout_d: Vec<Img> = (0..4).map(|s| port_slice(&walk_d[s], 'd', false, s)).collect();

        vec![
            (format!("{pre}idle"), idle),
            (format!("{pre}walk_r"), walk_r),
            (format!("{pre}walk_l"), walk_l),
            (format!("{pre}walk_u"), walk_u),
            (format!("{pre}walk_d"), walk_d),
            (format!("{pre}push_r"), push_r),
            (format!("{pre}push_l"), push_l),
            (format!("{pre}sleep"), sleep),
            (format!("{pre}dead"), dead),
            (format!("{pre}finish"), finish),
            (format!("{pre}tin_r"), tin_r),
            (format!("{pre}tout_r"), tout_r),
            (format!("{pre}tin_l"), tin_l),
            (format!("{pre}tout_l"), tout_l),
            (format!("{pre}tin_u"), tin_u),
            (format!("{pre}tout_u"), tout_u),
            (format!("{pre}tin_d"), tin_d),
            (format!("{pre}tout_d"), tout_d),
        ]
    };

    let mut entries: Vec<(String, Vec<Img>)> = vec![
        ("pom1".into(), vec![pom1]),
        ("pom5".into(), vec![pom5]),
        ("pomf".into(), vec![pomf]),
        ("pomi".into(), vec![pomi]),
        ("pomm".into(), vec![pomm]),
        ("pomh".into(), vec![pomh]),
        ("pom7".into(), vec![pom7]),
        ("pomb".into(), vec![pomb]),
        ("pomc".into(), vec![pomc]),
        ("pomr".into(), vec![pomr]),
        ("poms".into(), vec![poms]),
        ("pomd".into(), vec![pomd]),
        ("pomq".into(), vec![pomq]),
        ("pomv".into(), vec![pomv]),
        ("pomw".into(), vec![pomw]),
        ("pomp".into(), vec![pomp]),
        ("pomt".into(), vec![pomt]),
        ("pom_r".into(), vec![pom_r]),
        ("pom3".into(), pom3),
        ("pom4".into(), vec![pom4]),
        ("pom4_l".into(), pom4_l),
        ("pom4_r".into(), pom4_r),
        ("pom6".into(), pom6),
        ("pomj".into(), pomj),
        ("pom8_spark".into(), pom8_spark),
        ("poml".into(), poml),
        ("explosion".into(), explosion),
        ("poma".into(), poma),
        ("pome".into(), vec![pome]),
        ("pomz".into(), vec![pomz]),
        ("pomy".into(), vec![pomy]),
        ("pomy_lit".into(), pomy_lit),
        ("pomg".into(), vec![pomg]),
        ("pom_c".into(), vec![pom_c]),
        ("pom_b".into(), vec![pom_b]),
        ("pom_a".into(), vec![pom_a]),
        ("pomu".into(), vec![pomu]),
        ("pomx".into(), vec![pomx]),
        ("pom_d".into(), vec![pom_d]),
        ("key0".into(), vec![key0]),
        ("door0".into(), vec![door0]),
        ("key1".into(), vec![key1]),
        ("door1".into(), vec![door1]),
        ("balloon".into(), vec![balloon]),
        ("gift".into(), vec![gift]),
        ("plate00".into(), vec![plate00]),
        ("plate01".into(), vec![plate01]),
        ("plate10".into(), vec![plate10]),
        ("plate11".into(), vec![plate11]),
        ("gate00".into(), vec![gate00]),
        ("gate01".into(), vec![gate01]),
        ("gate10".into(), vec![gate10]),
        ("gate11".into(), vec![gate11]),
        ("hole0".into(), vec![hole0]),
        ("hole1".into(), vec![hole1]),
        ("hole2".into(), vec![hole2]),
        ("hole3".into(), vec![hole3]),
    ];
    entries.extend(build_kolobok(false));
    entries.extend(build_kolobok(true));

    // Формируем единый массив кадров и текстовый манифест `name count`
    let mut all_frames = Vec::new();
    let mut manifest = String::new();
    let mut first_frames = Vec::new();
    for (name, frames) in &entries {
        manifest.push_str(&format!("{name} {}\n", frames.len()));
        first_frames.push(frames[0].clone());
        all_frames.extend(frames.iter().cloned());
    }
    println!("Всего записей: {}, всего кадров: {}", entries.len(), all_frames.len());

    let atlas = pack_atlas(&all_frames, TILE);
    let map = pack_atlas(&all_frames, MAP_TILE);
    save_png(&out_dir.join("atlas.png"), atlas.0, atlas.1, &atlas.2);
    save_png(&out_dir.join("map.png"), map.0, map.1, &map.2);
    std::fs::write(out_dir.join("atlas.txt"), manifest).unwrap();
    println!("Атлас {}x{}, миникарта {}x{} сохранены в {}", atlas.0, atlas.1, map.0, map.1, out_dir.display());

    // Создаём наглядный превью-лист на тёмном фоне (все уникальные объекты + несколько ключевых анимаций)
    let mut sample: Vec<Img> = first_frames;
    // Добавим также кадры анимации для проверки (взрыв 2..4, баг искра, выход глобус, колобок кусь/черепок/сон)
    for (name, frames) in &entries {
        if matches!(name.as_str(), "pom3" | "pom4_l" | "pom6" | "pomj" | "pom8_spark" | "explosion" | "poma" | "p1_walk_r" | "p1_dead" | "p1_sleep" | "p2_walk_r") {
            if frames.len() > 2 {
                sample.push(frames[frames.len() / 2].clone());
            }
        }
    }
    let pcols = 10usize;
    let prows = sample.len().div_ceil(pcols);
    let cell = TILE + 12;
    let mut prev = vec![[0.015, 0.018, 0.028, 1.0]; pcols * cell * prows * cell];
    for (idx, im) in sample.iter().enumerate() {
        let cx = (idx % pcols) * cell + 6;
        let cy = (idx / pcols) * cell + 6;
        for y in 0..TILE {
            for x in 0..TILE {
                let dst = &mut prev[(cy + y) * (pcols * cell) + (cx + x)];
                *dst = alpha_over(*dst, im.2[y * TILE + x]);
            }
        }
    }
    save_png(&preview_path, pcols * cell, prows * cell, &prev);
    println!("Превью сохранено в {}", preview_path.display());
    let _ = flip_h; // silence unused warning if not needed
}
