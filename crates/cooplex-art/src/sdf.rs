//! Крошечный трассировщик: фигуры задаются функцией расстояния, свет и тени считаются на процессоре.

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug)]
pub struct V(pub f32, pub f32, pub f32);

impl Add for V {
    type Output = V;
    fn add(self, o: V) -> V {
        V(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
}
impl Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V {
        V(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
}
impl Mul<f32> for V {
    type Output = V;
    fn mul(self, k: f32) -> V {
        V(self.0 * k, self.1 * k, self.2 * k)
    }
}
impl Neg for V {
    type Output = V;
    fn neg(self) -> V {
        self * -1.0
    }
}

impl V {
    pub fn dot(self, o: V) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V {
        self * (1.0 / self.len().max(1e-9))
    }
    /// Поворот вокруг оси взгляда (z), вертикали (y) и поперечной оси (x).
    pub fn rz(self, a: f32) -> V {
        let (s, c) = a.sin_cos();
        V(self.0 * c - self.1 * s, self.0 * s + self.1 * c, self.2)
    }
    pub fn ry(self, a: f32) -> V {
        let (s, c) = a.sin_cos();
        V(self.0 * c - self.2 * s, self.1, self.0 * s + self.2 * c)
    }
    pub fn rx(self, a: f32) -> V {
        let (s, c) = a.sin_cos();
        V(self.0, self.1 * c - self.2 * s, self.1 * s + self.2 * c)
    }
}

/// Материал: цвет (линейный), блеск, собственное свечение, мягкость (снег, мех).
#[derive(Clone, Copy, Debug)]
pub struct Mat {
    pub c: [f32; 3],
    pub gloss: f32,
    pub glow: f32,
    pub soft: f32,
}

/// Цвет в привычной записи 0xRRGGBB.
pub fn rgb(hex: u32) -> [f32; 3] {
    let f = |s: u32| (((hex >> s) & 255) as f32 / 255.0).powf(2.2);
    [f(16), f(8), f(0)]
}
pub fn mat(hex: u32, gloss: f32) -> Mat {
    Mat { c: rgb(hex), gloss, glow: 0.0, soft: 0.0 }
}
impl Mat {
    pub fn soft(mut self, v: f32) -> Mat {
        self.soft = v;
        self
    }
    pub fn glow(mut self, v: f32) -> Mat {
        self.glow = v;
        self
    }
    pub fn mix(self, o: Mat, t: f32) -> Mat {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Mat {
            c: [l(self.c[0], o.c[0]), l(self.c[1], o.c[1]), l(self.c[2], o.c[2])],
            gloss: l(self.gloss, o.gloss),
            glow: l(self.glow, o.glow),
            soft: l(self.soft, o.soft),
        }
    }
    pub fn shade(mut self, k: f32) -> Mat {
        for v in &mut self.c {
            *v *= k;
        }
        self
    }
}

pub type Hit = (f32, Mat);

pub fn u(a: Hit, b: Hit) -> Hit {
    if a.0 < b.0 { a } else { b }
}
/// Плавное слияние двух фигур.
pub fn su(a: Hit, b: Hit, k: f32) -> Hit {
    let h = (0.5 + 0.5 * (b.0 - a.0) / k).clamp(0.0, 1.0);
    (b.0 + (a.0 - b.0) * h - k * h * (1.0 - h), b.1.mix(a.1, h))
}

pub fn sphere(p: V, c: V, r: f32) -> f32 {
    (p - c).len() - r
}
pub fn ell(p: V, c: V, r: V) -> f32 {
    let q = p - c;
    let k0 = V(q.0 / r.0, q.1 / r.1, q.2 / r.2).len();
    let k1 = V(q.0 / (r.0 * r.0), q.1 / (r.1 * r.1), q.2 / (r.2 * r.2)).len();
    if k1 < 1e-6 { -r.0.min(r.1).min(r.2) } else { k0 * (k0 - 1.0) / k1 }
}
pub fn cap(p: V, a: V, b: V, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * h).len() - (ra + (rb - ra) * h)
}
pub fn boxr(p: V, c: V, b: V, r: f32) -> f32 {
    let q = p - c;
    let d = V(q.0.abs() - b.0 + r, q.1.abs() - b.1 + r, q.2.abs() - b.2 + r);
    V(d.0.max(0.0), d.1.max(0.0), d.2.max(0.0)).len() + d.0.max(d.1).max(d.2).min(0.0) - r
}
/// Кольцо, лежащее в плоскости экрана (ось z).
pub fn ring(p: V, c: V, r: f32, t: f32) -> f32 {
    let q = p - c;
    let a = (q.0 * q.0 + q.1 * q.1).sqrt() - r;
    (a * a + q.2 * q.2).sqrt() - t
}
/// Кольцо вокруг вертикали (ось y).
pub fn hoop(p: V, c: V, r: f32, t: f32) -> f32 {
    let q = p - c;
    let a = (q.0 * q.0 + q.2 * q.2).sqrt() - r;
    (a * a + q.1 * q.1).sqrt() - t
}

fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.0
}
/// Гладкий шум 0..1. `per` — период по x и y (0 — без повтора).
pub fn noise(p: V, per: i32) -> f32 {
    let f = |v: f32| (v.floor(), v - v.floor());
    let ((ix, fx), (iy, fy), (iz, fz)) = (f(p.0), f(p.1), f(p.2));
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let w = |v: i32| if per > 0 { v.rem_euclid(per) } else { v };
    let g = |dx: i32, dy: i32, dz: i32| hash(w(ix as i32 + dx), w(iy as i32 + dy), iz as i32 + dz);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let (tx, ty, tz) = (s(fx), s(fy), s(fz));
    let plane = |dz: i32| l(l(g(0, 0, dz), g(1, 0, dz), tx), l(g(0, 1, dz), g(1, 1, dz), tx), ty);
    l(plane(0), plane(1), tz)
}
pub fn fbm(p: V, per: i32) -> f32 {
    noise(p, per) * 0.57 + noise(p * 2.0, per * 2) * 0.29 + noise(p * 4.0, per * 4) * 0.14
}

/// Взгляд чуть сверху: видны «крыши» предметов.
const VIEW: V = V(0.0, -0.22, -0.9755);
const SUN: V = V(-0.46, 0.68, 0.571);

/// Что видно в точке (x, y): цвет (линейный, умноженный на прозрачность) и прозрачность.
pub fn look(scene: &impl Fn(V) -> Hit, x: f32, y: f32, shadow_plane: Option<f32>) -> [f32; 4] {
    let start = V(x, y, 0.0) - VIEW * 1.6;
    let mut t = 0.0;
    for _ in 0..90 {
        let p = start + VIEW * t;
        let (d, m) = scene(p);
        if d < 0.0015 {
            let c = shade(scene, p, m);
            return [c[0], c[1], c[2], 1.0];
        }
        t += d * 0.8;
        if t > 3.0 {
            break;
        }
    }
    if let Some(z) = shadow_plane {
        let t = (z - start.2) / VIEW.2;
        let p = start + VIEW * t;
        return [0.0, 0.0, 0.0, (1.0 - sun_shadow(scene, p)) * 0.5];
    }
    [0.0; 4]
}

fn sun_shadow(scene: &impl Fn(V) -> Hit, p: V) -> f32 {
    let (mut t, mut s) = (0.03, 1.0f32);
    for _ in 0..22 {
        let d = scene(p + SUN * t).0;
        s = s.min(7.0 * d / t);
        if s < 0.01 {
            return 0.0;
        }
        t += d.clamp(0.02, 0.14);
        if t > 1.4 {
            break;
        }
    }
    s.clamp(0.0, 1.0)
}

fn shade(scene: &impl Fn(V) -> Hit, p: V, m: Mat) -> [f32; 3] {
    let e = 0.004;
    let g = |v: V| scene(p + v * e).0 - scene(p - v * e).0;
    let n = V(g(V(1., 0., 0.)), g(V(0., 1., 0.)), g(V(0., 0., 1.))).norm();
    let sh = sun_shadow(scene, p + n * 0.01);
    let mut ao = 0.0;
    for i in 1..=4 {
        let h = 0.035 * i as f32;
        ao += (h - scene(p + n * h).0).max(0.0) * 0.6f32.powi(i);
    }
    let ao = (1.0 - ao * 7.0).clamp(0.25, 1.0);
    // Мягкие материалы ловят свет и с теневой стороны.
    let wrap = 0.55 * m.soft;
    let sun = ((n.dot(SUN) + wrap) / (1.0 + wrap)).max(0.0) * (sh + (1.0 - sh) * 0.25 * m.soft);
    let sky = 0.5 + 0.5 * n.1;
    let half = (SUN - VIEW).norm();
    let spec = n.dot(half).max(0.0).powf(12.0 + 90.0 * m.gloss) * m.gloss * (0.3 + 0.7 * sh) * 1.3;
    let rim = (1.0 - n.dot(-VIEW).max(0.0)).powi(3) * (0.16 + 0.35 * m.gloss) * ao;
    let light = [
        1.02 * sun + (0.20 + 0.22 * sky) * ao,
        0.96 * sun + (0.24 + 0.28 * sky) * ao,
        0.84 * sun + (0.32 + 0.38 * sky) * ao,
    ];
    let mut out = [0.0; 3];
    for i in 0..3 {
        out[i] = m.c[i] * (light[i] * (1.0 - m.glow) + m.glow * 1.25)
            + spec
            + rim * [0.75, 0.88, 1.0][i];
    }
    out
}
