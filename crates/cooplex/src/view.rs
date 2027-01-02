//! Картинка: поле, игроки, карта по Tab, частицы, фон меню.
//!
//! Каждый кадр собираем список «что нарисовать» и раскладываем его по готовым спрайтам.

use crate::art::{Art, ClassicArt, SPRITE_SCALE};
use crate::classic::{self, classic_draw, classic_draw_clamped, classic_map_draw, kolobok_blink};
use crate::game::Game;
use crate::save::Save;
use crate::ui::{Screen, Ui};
use bevy::prelude::*;
use cooplex_core::rng::Rng;
use cooplex_core::{Act, Cell, Dir, Event, Floor, Player, Status, Tile, World};

#[derive(Clone, Copy)]
pub enum Tex {
    Fx,
    /// Вшитый HD-пак Cooplex (поле, миникарта, фон меню).
    Classic,
    ClassicMap,
    ClassicMenu,
}

pub struct Draw {
    pub tex: Tex,
    pub rect: Option<Rect>,
    pub pos: Vec2,
    pub z: f32,
    pub size: Vec2,
    pub color: Color,
    pub flip: bool,
    pub rot: f32,
}

struct Particle {
    pos: Vec2,
    vel: Vec2,
    /// Ускорение вниз, клеток/с².
    pull: f32,
    age: f32,
    life: f32,
    size: f32,
    grow: f32,
    rot: f32,
    spin: f32,
    id: Id,
    color: LinearRgba,
    /// Поверх всего, в долях высоты окна, а не в клетках поля.
    sky: bool,
}

#[derive(Clone, Copy)]
enum Id {
    Puff,
    Bit,
    Star,
    Heart,
    Smile,
    Alert,
    Ring,
    Dot,
    Snowball,
}

#[derive(Resource)]
pub struct Fx {
    parts: Vec<Particle>,
    rng: Rng,
    shake: f32,
    /// Сколько секунд ещё пускать салют.
    pub fireworks: f32,
    next_rocket: f32,
    cam: Vec2,
    pub px: f32,
    last_key: (u32, usize),
}

impl Default for Fx {
    fn default() -> Self {
        Fx {
            parts: Vec::new(),
            rng: Rng(1),
            shake: 0.0,
            fireworks: 0.0,
            next_rocket: 0.0,
            cam: Vec2::ZERO,
            px: 0.0,
            last_key: (0, 0),
        }
    }
}

const PARTY: [(f32, f32, f32); 6] = [
    (1.0, 0.32, 0.36),
    (1.0, 0.78, 0.25),
    (0.35, 0.85, 0.55),
    (0.35, 0.68, 1.0),
    (0.85, 0.5, 1.0),
    (1.0, 0.6, 0.2),
];

impl Fx {
    pub fn with_fireworks(secs: f32) -> Fx {
        Fx { fireworks: secs, ..default() }
    }

    fn f(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * (self.rng.next() & 0xffff) as f32 / 65535.0
    }

    fn burst(&mut self, at: Vec2, n: usize, id: Id, color: Option<(f32, f32, f32)>, speed: f32, size: f32, life: f32, pull: f32) {
        for _ in 0..n {
            let a = self.f(0.0, std::f32::consts::TAU);
            let v = self.f(0.2, 1.0) * speed;
            let c = color.unwrap_or_else(|| PARTY[self.rng.range(0, 6) as usize]);
            let p = Particle {
                pos: at + Vec2::new(self.f(-0.2, 0.2), self.f(-0.2, 0.2)),
                vel: Vec2::from_angle(a) * v,
                pull,
                age: 0.0,
                life: life * self.f(0.6, 1.1),
                size: size * self.f(0.6, 1.2),
                grow: 0.0,
                rot: self.f(0.0, 6.0),
                spin: self.f(-6.0, 6.0),
                id,
                color: Color::srgb(c.0, c.1, c.2).to_linear(),
                sky: false,
            };
            self.parts.push(p);
        }
    }

    fn badge(&mut self, at: Vec2, id: Id) {
        self.parts.push(Particle {
            pos: at - Vec2::Y * 0.7,
            vel: Vec2::new(0.0, -0.8),
            pull: 0.5,
            age: 0.0,
            life: 1.8,
            size: 0.75,
            grow: 0.0,
            rot: 0.0,
            spin: 0.0,
            id,
            color: LinearRgba::WHITE,
            sky: false,
        });
    }

    /// Одна ракета салюта: разрыв в случайной точке неба.
    fn rocket(&mut self) {
        let at = Vec2::new(self.f(-0.8, 0.8), self.f(-0.42, -0.05));
        let c = PARTY[self.rng.range(0, 6) as usize];
        let from = self.parts.len();
        self.burst(at, 46, Id::Dot, Some(c), 0.42, 0.012, 1.5, 0.22);
        self.burst(at, 10, Id::Star, Some((1.0, 1.0, 0.9)), 0.2, 0.022, 1.1, 0.15);
        for p in &mut self.parts[from..] {
            p.pos = at;
            p.sky = true;
        }
    }

    pub fn shake(&mut self, secs: f32) {
        self.shake = self.shake.max(secs);
    }

    pub fn puff(&mut self, at: Vec2) {
        self.burst(at, 16, Id::Puff, Some((0.86, 0.93, 1.0)), 2.2, 0.5, 0.7, 0.0);
    }

    pub fn confetti(&mut self, at: Vec2) {
        self.burst(at, 70, Id::Bit, None, 7.0, 0.17, 1.9, 6.0);
    }

    pub fn throw(&mut self, a: Vec2, b: Vec2, hit: bool) {
        let life = ((b - a).length() / 16.0).max(0.05);
        self.parts.push(Particle {
            pos: a, vel: (b - a) / life, pull: 0.0, age: 0.0, life, size: 0.5, grow: 0.0, rot: 0.0,
            spin: 9.0, id: Id::Snowball, color: LinearRgba::WHITE, sky: false,
        });
        self.burst(b, if hit { 18 } else { 7 }, Id::Puff, Some((0.86, 0.93, 1.0)), 2.6, 0.3, 0.6, 5.0);
    }

    pub fn emote(&mut self, at: Vec2, code: u8) {
        match code {
            1 => {
                self.badge(at, Id::Heart);
                self.burst(at - Vec2::Y * 0.5, 6, Id::Heart, Some((1.0, 1.0, 1.0)), 1.4, 0.26, 1.0, -1.5);
            }
            2 => self.badge(at, Id::Smile),
            3 => {
                self.badge(at, Id::Alert);
                self.burst(at, 1, Id::Ring, Some((1.0, 0.85, 0.4)), 0.0, 1.6, 0.8, 0.0);
            }
            4 => self.burst(at, 30, Id::Bit, None, 5.5, 0.16, 1.2, 8.0),
            _ => {
                for _ in 0..3 {
                    self.rocket();
                }
            }
        }
    }

    pub fn event(&mut self, e: &Event, w: &World) {
        let c = |x: i32, y: i32| Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
        let snow = Some((0.86, 0.93, 1.0));
        match *e {
            Event::Dig { x, y } => self.burst(c(x, y), 7, Id::Puff, snow, 1.6, 0.3, 0.45, 5.0),
            Event::Mandarin { x, y, .. } => {
                self.burst(c(x, y), 7, Id::Dot, Some((1.0, 0.65, 0.15)), 2.6, 0.13, 0.5, 5.0);
                self.burst(c(x, y), 3, Id::Star, Some((1.0, 0.9, 0.5)), 1.4, 0.3, 0.6, -1.0);
            }
            Event::Gift { x, y } => {
                self.burst(c(x, y), 40, Id::Bit, None, 5.0, 0.16, 1.2, 7.0);
                self.badge(c(x, y), Id::Star);
            }
            Event::Key { x, y, .. } | Event::Cracker { x, y } => {
                self.burst(c(x, y), 5, Id::Star, Some((1.0, 0.95, 0.6)), 1.8, 0.28, 0.6, 0.0);
            }
            Event::Door { x, y, .. } => self.burst(c(x, y), 12, Id::Star, Some((1.0, 0.85, 0.4)), 2.4, 0.26, 0.7, 2.0),
            Event::Land { x, y } => {
                self.burst(c(x, y) + Vec2::Y * 0.4, 5, Id::Puff, Some((0.62, 0.66, 0.78)), 1.3, 0.28, 0.4, 0.0);
            }
            Event::Blast { x, y, sweet } => {
                self.shake = 0.28;
                let col = if sweet { (1.0, 0.7, 0.25) } else { (1.0, 0.93, 0.8) };
                self.burst(c(x, y), 16, Id::Puff, Some(col), 4.0, 0.9, 0.6, 0.0);
                self.burst(c(x, y), 44, Id::Bit, None, 7.5, 0.17, 1.3, 9.0);
            }
            Event::Pop { x, y } => self.burst(c(x, y), 14, Id::Bit, Some((0.75, 0.35, 0.9)), 4.0, 0.14, 0.6, 7.0),
            Event::HoleIn { x, y } => self.burst(c(x, y), 8, Id::Puff, Some((0.6, 0.65, 0.8)), 1.5, 0.3, 0.5, 0.0),
            Event::ExitOpen { x, y } => {
                self.burst(c(x, y), 26, Id::Star, Some((1.0, 0.85, 0.4)), 4.0, 0.34, 1.1, 1.0);
            }
            Event::Snowball { from, to, hit, .. } => {
                self.throw(c(from.0, from.1), c(to.0, to.1), hit);
            }
            Event::Emote { p, code } => {
                let pl = &w.players[p as usize];
                self.emote(c(pl.x, pl.y), code);
            }
            Event::Joined { x, y, .. } | Event::Left { x, y, .. } | Event::Poof { x, y, .. } => {
                self.puff(c(x, y));
            }
            Event::Won => {
                let p = &w.players[0];
                self.confetti(c(p.x, p.y));
            }
            _ => {}
        }
        // Слабому компьютеру сотни лишних конфетти ни к чему.
        let extra = self.parts.len().saturating_sub(700);
        self.parts.drain(..extra);
    }

    pub fn screen_to_cell(&self, cursor: Vec2, win: Vec2) -> Vec2 {
        (cursor - win / 2.0) / self.px.max(1.0) + self.cam
    }
}

pub fn animate(time: Res<Time>, mut fx: ResMut<Fx>) {
    let dt = time.delta_secs().min(0.1);
    fx.shake = (fx.shake - dt).max(0.0);
    for p in &mut fx.parts {
        p.age += dt;
        p.vel.y += p.pull * dt;
        p.vel *= 1.0 - (1.2 * dt).min(0.5) * (p.pull != 0.0) as u8 as f32;
        p.pos += p.vel * dt;
        p.rot += p.spin * dt;
        p.size += p.grow * dt;
    }
    fx.parts.retain(|p| p.age < p.life);
    if fx.fireworks > 0.0 {
        fx.fireworks -= dt;
        fx.next_rocket -= dt;
        if fx.next_rocket <= 0.0 {
            fx.next_rocket = fx.f(0.25, 0.9);
            fx.rocket();
        }
    }
}

// ------------------------------------------------------------------ кадр

#[derive(Default)]
pub struct Pool(Vec<Entity>);

pub fn render(
    mut commands: Commands,
    art: Res<Art>,
    mut game: ResMut<Game>,
    ui: Res<Ui>,
    save: Res<Save>,
    mut fx: ResMut<Fx>,
    time: Res<Time>,
    window: Single<&Window>,
    mut pool: Local<Pool>,
    mut sprites: Query<(&mut Sprite, &mut Transform, &mut Visibility), Without<Camera>>,
) {
    let win = Vec2::new(window.width().max(64.0), window.height().max(64.0));
    let t = time.elapsed_secs();
    let mut out: Vec<Draw> = Vec::with_capacity(1500);
    let playing = ui.screen == Screen::Game && game.active();
    if playing && game.live.is_some() {
        classic::field(&mut out, &art, &game, &save, &mut fx, win, t, time.delta_secs());
        if game.map {
            classic::overview(&mut out, &art, &game, win, t);
        }
    } else if playing {
        field(&mut out, &art, &mut game, &save, &mut fx, win, t, time.delta_secs());
        if game.map {
            overview(&mut out, &art, &game, win, t);
        }
    } else {
        backdrop(&mut out, &art, win, t, ui.screen == Screen::Menu);
    }
    particles(&mut out, &art, &fx, win, playing);

    sync_pool(&mut commands, &out, &mut pool, &mut sprites, |tex| {
        match tex {
            Tex::Classic => &art.classic.atlas,
            Tex::ClassicMap => &art.classic.map,
            Tex::ClassicMenu => &art.classic.menu,
            Tex::Fx => &art.fx,
        }
        .clone()
    });
}

fn draw_to_components(tex: &impl Fn(Tex) -> Handle<Image>, i: usize, d: &Draw) -> (Sprite, Transform) {
    let sprite = Sprite {
        image: tex(d.tex),
        rect: d.rect,
        custom_size: Some(d.size),
        color: d.color,
        flip_x: d.flip,
        ..default()
    };
    // Чуть разные z, чтобы порядок не «мигал» от кадра к кадру.
    let transform = Transform::from_xyz(d.pos.x, d.pos.y, d.z + i as f32 * 1e-5)
        .with_rotation(Quat::from_rotation_z(d.rot));
    (sprite, transform)
}

fn sync_pool(
    commands: &mut Commands,
    out: &[Draw],
    pool: &mut Pool,
    sprites: &mut Query<(&mut Sprite, &mut Transform, &mut Visibility), Without<Camera>>,
    tex: impl Fn(Tex) -> Handle<Image>,
) {
    let existing = pool.0.len();
    for (i, d) in out.iter().enumerate() {
        let (sprite, transform) = draw_to_components(&tex, i, d);
        if let Some(&e) = pool.0.get(i) {
            if let Ok((mut s, mut tr, mut vis)) = sprites.get_mut(e) {
                *s = sprite;
                *tr = transform;
                vis.set_if_neq(Visibility::Inherited);
            } else {
                commands.entity(e).insert((sprite, transform, Visibility::Inherited));
            }
        } else {
            // Спавним сразу с готовыми Sprite/Transform/Visibility, чтобы не терять кадр
            // при росте пула (иначе хвост `out`, включая игрока, пропадал на 1 кадр).
            pool.0.push(commands.spawn((sprite, transform, Visibility::Inherited)).id());
        }
    }
    for &e in pool.0.iter().skip(out.len()).take(existing.saturating_sub(out.len())) {
        if let Ok((_, _, mut vis)) = sprites.get_mut(e) {
            vis.set_if_neq(Visibility::Hidden);
        } else {
            commands.entity(e).insert(Visibility::Hidden);
        }
    }
}

pub fn spr(id: usize, pos: Vec2, z: f32, size: f32) -> Draw {
    Draw {
        tex: Tex::Fx,
        rect: Some(Art::rect(id)),
        pos,
        z,
        size: Vec2::splat(size * SPRITE_SCALE),
        color: Color::WHITE,
        flip: false,
        rot: 0.0,
    }
}

/// Одноцветный прямоугольник: точка из середины спрайта «круг».
pub fn plain(art: &Art, pos: Vec2, z: f32, size: Vec2, color: Color) -> Draw {
    Draw {
        tex: Tex::Fx,
        rect: Some(Rect::from_center_size(Art::rect(art.ids.dot).center(), Vec2::splat(4.0))),
        pos,
        z,
        size,
        color,
        flip: false,
        rot: 0.0,
    }
}

pub fn hash(x: i32, y: i32) -> u32 {
    let h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d) >> 7
}

/// Доля пути, которая ещё осталась предмету до его клетки.
fn rest(left: u8, total: u8, alpha: f32) -> f32 {
    if left == 0 || total == 0 { 0.0 } else { ((left as f32 - alpha) / total as f32).clamp(0.0, 1.0) }
}

/// Где игрок на экране, в клетках, и его размер (в телепорте он сжимается).
fn body(p: &Player, alpha: f32) -> (Vec2, f32) {
    let v = |x: i32, y: i32| Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
    let d = Vec2::new(p.dx as f32, p.dy as f32);
    let k = rest(p.left, p.total, alpha);
    if p.act == Act::Hole && p.left > 0 {
        let (a, b) = (v(p.hole_in.0, p.hole_in.1), v(p.hole_out.0, p.hole_out.1));
        let to = v(p.x, p.y);
        return if k > 0.72 {
            let q = (1.0 - k) / 0.28;
            (a - d * (1.0 - q), 1.0 - 0.75 * q)
        } else if k > 0.28 {
            // Под землёй: камера плавно переезжает к другому телепорту.
            (a.lerp(b, 1.0 - (k - 0.28) / 0.44), 0.0)
        } else {
            let q = 1.0 - k / 0.28;
            (b.lerp(to, q), 0.25 + 0.75 * q)
        };
    }
    (v(p.x, p.y) - d * k, 1.0)
}

/// Камера: за своим игроком; вдвоём за одним компьютером — за серединой, отъезжая, чтобы влезли оба.
/// Возвращает середину экрана в клетках поля, размер клетки остаётся в `fx.px`.
#[allow(clippy::too_many_arguments)]
pub fn aim(fx: &mut Fx, key: (u32, usize), mut focus: Vec2, other: Option<Vec2>, size: Vec2, mut rows: f32, win: Vec2, t: f32, dt: f32) -> Vec2 {
    if let Some(other) = other {
        let gap = (other - focus).abs();
        rows = rows.max(gap.y + 5.0).max((gap.x + 6.0) * win.y / win.x).min(size.y + 2.0);
        focus = (focus + other) / 2.0;
    }
    let want_px = win.y / rows;
    let jump = key.0 + 5 < fx.last_key.0 || key.1 != fx.last_key.1 || fx.px == 0.0;
    fx.last_key = key;
    fx.px = if jump { want_px } else { fx.px + (want_px - fx.px) * (dt * 5.0).min(1.0) };
    let half = win / fx.px / 2.0;
    // Сверху оставляем место под полоску со счётом.
    let bar = 62.0 * win.y / 900.0 / fx.px;
    let clamp = |v: f32, half: f32, size: f32, top: f32| {
        if size + top <= half * 2.0 { (size - top) / 2.0 } else { v.clamp(half - top, size - half) }
    };
    let goal = Vec2::new(clamp(focus.x, half.x, size.x, 0.0), clamp(focus.y, half.y, size.y, bar));
    fx.cam = if jump { goal } else { fx.cam.lerp(goal, (dt * 9.0).min(1.0)) };
    let mut cam = fx.cam;
    if fx.shake > 0.0 {
        cam += Vec2::new((t * 71.0).sin(), (t * 57.0).cos()) * fx.shake * 0.25;
    }
    cam
}

#[allow(clippy::too_many_arguments)]
fn field(out: &mut Vec<Draw>, art: &Art, game: &mut Game, save: &Save, fx: &mut Fx, win: Vec2, t: f32, dt: f32) {
    let me = game.me();
    let a = game.alpha;
    let key = (game.world.as_ref().map_or(0, |w| w.tick), game.name.len() + game.theme * 100);
    let Some(w) = &game.world else { return };
    let ids = &art.ids;

    let mut focus = body(&w.players[me], a).0;
    if !w.players[me].alive && me == 1 {
        focus = body(&w.players[0], a).0;
    }
    let other = (game.pair && w.players[1].alive).then(|| body(&w.players[1], a).0);
    let cam = aim(fx, key, focus, other, Vec2::new(w.w as f32, w.h as f32), save.zoom as f32, win, t, dt);
    let px = fx.px;
    let half = win / px / 2.0;
    let at = |c: Vec2| Vec2::new((c.x - cam.x) * px, (cam.y - c.y) * px);
    let mid = |x: i32, y: i32| Vec2::new(x as f32 + 0.5, y as f32 + 0.5);

    let wp = &art.classic;
    let (x0, x1) = (((cam.x - half.x).floor() as i32 - 1).max(0), ((cam.x + half.x).ceil() as i32 + 1).min(w.w));
    let (y0, y1) = (((cam.y - half.y).floor() as i32 - 1).max(0), ((cam.y + half.y).ceil() as i32 + 1).min(w.h));
    // Чёрный фон коридоров.
    let size = Vec2::new(w.w as f32, w.h as f32);
    out.push(plain(art, at(size / 2.0), 0.0, size * px, Color::BLACK));

    for y in y0..y1 {
        for x in x0..x1 {
            let c = w.at(x, y);
            let here = mid(x, y);
            let f = w.floor_at(x, y);
            if let Some(k) = f.plate() {
                let name = match (k, w.gates[k]) {
                    (0, false) => "plate00",
                    (0, true) => "plate01",
                    (_, false) => "plate10",
                    (_, true) => "plate11",
                };
                out.extend(classic_draw(wp, name, 0, at(here), 1.0, px));
            }
            if let Some(k) = f.gate() {
                let name = match (k, w.gates[k]) {
                    (0, false) => "gate00",
                    (0, true) => "gate01",
                    (_, false) => "gate10",
                    (_, true) => "gate11",
                };
                out.extend(classic_draw(wp, name, 0, at(here), 1.2, px));
            }
            tile(out, art, w, c, (x, y), a, t, px, &at);
        }
    }

    // Рама вокруг поля.
    let (tl, br) = (at(Vec2::ZERO), at(Vec2::new(w.w as f32, w.h as f32)));
    let night = Color::srgb(0.025, 0.035, 0.06);
    let far = win.x + win.y;
    for (x0, y0, x1, y1) in [
        (-far, tl.y, far, far),
        (-far, -far, far, br.y),
        (-far, -far, tl.x, far),
        (br.x, -far, far, far),
    ] {
        if x1 > x0 && y1 > y0 {
            out.push(plain(art, Vec2::new(x0 + x1, y0 + y1) / 2.0, 5.5, Vec2::new(x1 - x0, y1 - y0), night));
        }
    }

    // Игроки и всё, что вокруг них.
    for (i, p) in w.players.iter().enumerate() {
        if !p.joined || (!p.alive && p.act != Act::Home) {
            continue;
        }
        let (c, size) = body(p, a);
        if size <= 0.0 || (p.act == Act::Home && p.left == 0) {
            continue;
        }
        kolobok_cooplex(out, wp, p, i, w.status, game.ended, t, at(c), px * size);
        if p.snowed > 0 {
            let k = p.snowed as f32 / 100.0;
            let mut s = spr(ids.puff, at(c - Vec2::Y * 0.3), 4.2, px * 0.55);
            s.color = Color::srgba(0.93, 0.97, 1.0, k.min(0.5) * 2.0);
            out.push(s);
        }
        if i != me {
            let p2 = at(c);
            let lim = win / 2.0 - Vec2::new(46.0, 80.0);
            if p2.x.abs() > lim.x + 30.0 || p2.y.abs() > lim.y + 50.0 {
                let e = p2.clamp(-lim, lim);
                let mut r = spr(ids.dot, e, 9.0, 62.0);
                r.color = Color::srgba(0.05, 0.08, 0.18, 0.85);
                out.push(r);
                out.extend(classic_draw(wp, if i == 0 { "p1_idle" } else { "p2_idle" }, 0, e, 9.1, 44.0));
            }
        }
    }
    if w.status == Status::Lost {
        let p = &w.players[0];
        let c = mid(p.x, p.y);
        let f = (game.ended * 7.0) as usize;
        out.extend(classic_draw_clamped(wp, "p1_dead", f, at(c), 5.2, px));
    } else if w.status == Status::Won {
        let p = &w.players[0];
        let c = mid(p.x, p.y);
        let f = (game.ended * 8.0) as usize;
        out.extend(classic_draw_clamped(wp, "p1_finish", f, at(c), 5.2, px));
    }
    for (p, age, who) in &game.pings {
        for k in 0..2 {
            let q = (age * 1.3 + k as f32 * 0.5).fract();
            let mut r = spr(ids.ring, at(*p), 8.0, px * (0.5 + 1.6 * q));
            r.color = ping_color(*who).with_alpha((1.0 - q) * (3.0 - age).min(1.0));
            out.push(r);
        }
    }
}

pub fn ping_color(who: usize) -> Color {
    if who == 0 { Color::srgb(1.0, 0.45, 0.4) } else { Color::srgb(0.3, 0.9, 0.85) }
}

/// Отрисовка Колобка (P1 красный / P2 бирюзовый) в кампании.
#[allow(clippy::too_many_arguments)]
fn kolobok_cooplex(
    out: &mut Vec<Draw>,
    wp: &ClassicArt,
    p: &Player,
    who: usize,
    status: Status,
    ended: f32,
    t: f32,
    pos: Vec2,
    px: f32,
) {
    if who == 0 && status != Status::Playing {
        return;
    }
    let pick = |d: Dir, u: &'static str, r: &'static str, dn: &'static str, l: &'static str| match d {
        Dir::Up => u,
        Dir::Down => dn,
        Dir::Left => l,
        Dir::Right => r,
    };
    let walk = |d: Dir| {
        if who == 0 {
            pick(d, "p1_walk_u", "p1_walk_r", "p1_walk_d", "p1_walk_l")
        } else {
            pick(d, "p2_walk_u", "p2_walk_r", "p2_walk_d", "p2_walk_l")
        }
    };
    let (idle, push_l, push_r, sleep) = if who == 0 {
        ("p1_idle", "p1_push_l", "p1_push_r", "p1_sleep")
    } else {
        ("p2_idle", "p2_push_l", "p2_push_r", "p2_sleep")
    };
    let fast = (t * 14.0) as usize;
    let z = 4.0 + who as f32 * 0.05;
    let (name, k, clamped) = if p.act == Act::Push {
        match p.face {
            Dir::Left => (push_l, 0, false),
            Dir::Right => (push_r, 0, false),
            d => (walk(d), fast, false),
        }
    } else if p.left > 0 || matches!(p.act, Act::Walk) {
        (walk(p.face), fast, false)
    } else if p.idle > 600 {
        (sleep, ((p.idle - 600) as f32 * 0.04) as usize, true)
    } else {
        (idle, kolobok_blink(t + who as f32 * 1.7), false)
    };
    let _ = ended;
    let draw = if clamped { classic_draw_clamped(wp, name, k, pos, z, px) } else { classic_draw(wp, name, k, pos, z, px) };
    out.extend(draw);
}

/// Отрисовка клетки кампании в классическом HD-стиле Cooplex.
#[allow(clippy::too_many_arguments)]
fn tile(
    out: &mut Vec<Draw>,
    art: &Art,
    w: &World,
    c: Cell,
    (x, y): (i32, i32),
    a: f32,
    t: f32,
    px: f32,
    at: &impl Fn(Vec2) -> Vec2,
) {
    let wp = &art.classic;
    let ids = &art.ids;
    let here = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
    let k = rest(c.left, c.total, a);
    let moving = here - Vec2::new(c.dx as f32, c.dy as f32) * k;
    let h = hash(x, y);
    let phase = t + (h % 100) as f32 * 0.13;
    let at_fps = |fps: f32| (phase * fps) as usize;
    match c.t {
        Tile::Snow => {
            out.extend(classic_draw(wp, "pom5", 0, at(here), 2.0, px));
        }
        Tile::Stone => {
            out.extend(classic_draw(wp, "pom1", 0, at(here), 2.1, px));
        }
        Tile::Rock => {
            let (name, frame) = if c.left > 0 && c.dx != 0 {
                (if c.dx < 0 { "pom4_l" } else { "pom4_r" }, ((c.a as f32 + k * 4.0) as usize) % 8)
            } else {
                ("pom4", 0)
            };
            out.extend(classic_draw(wp, name, frame, at(moving), 3.0, px));
        }
        Tile::Mandarin => {
            out.extend(classic_draw(wp, "pom6", at_fps(10.0), at(moving), 3.0, px));
        }
        Tile::Log => {
            out.extend(classic_draw(wp, "pomh", 0, at(here), 2.2, px));
        }
        Tile::Ice => {
            out.extend(classic_draw(wp, "pom7", 0, at(here), 2.2, px));
        }
        Tile::Exit => {
            if w.exit_open {
                let mut g = spr(ids.glow, at(here), 2.0, px * (2.6 + 0.25 * (t * 3.0).sin()));
                g.color = Color::srgba(0.25, 0.78, 1.0, 0.45);
                out.push(g);
            }
            let frame = if w.exit_open { (t * 12.0) as usize } else { 0 };
            out.extend(classic_draw(wp, "pom3", frame, at(here), 2.3, px));
        }
        Tile::Thorn => {
            let stun = c.timer > 0;
            let frame = if stun { 0 } else { at_fps(16.0) };
            let shiver = if stun && c.timer < 30 { (t * 60.0).sin() * 0.03 } else { 0.0 };
            if let Some(mut d) = classic_draw(wp, "poma", frame, at(moving + Vec2::X * shiver), 3.2, px) {
                if stun {
                    d.color = Color::srgb(0.6, 0.82, 1.0);
                    out.push(spr(ids.flake, at(moving - Vec2::Y * 0.1), 3.3, px * 0.65));
                }
                out.push(d);
            }
        }
        Tile::Spark => {
            let stun = c.timer > 0;
            let frame = if stun { 0 } else { at_fps(22.0) };
            let shiver = if stun && c.timer < 30 { (t * 60.0).sin() * 0.03 } else { 0.0 };
            if let Some(mut d) = classic_draw(wp, "pomj", frame, at(moving + Vec2::X * shiver), 3.2, px) {
                if stun {
                    d.color = Color::srgb(0.6, 0.82, 1.0);
                    out.push(spr(ids.flake, at(moving - Vec2::Y * 0.1), 3.3, px * 0.65));
                }
                out.push(d);
            }
        }
        Tile::Cracker => {
            out.extend(classic_draw(wp, "pomy", 0, at(here), 3.0, px));
        }
        Tile::Lit => {
            let hurry = 1.0 + 0.07 * (t * (12.0 + (64 - c.timer.min(64)) as f32 * 0.4)).sin();
            out.extend(classic_draw(wp, "pomy_lit", (t * 14.0) as usize, at(here), 3.0, px * hurry));
        }
        Tile::Key => {
            let bob = Vec2::Y * 0.05 * (phase * 2.6).sin();
            let name = if c.a & 1 == 0 { "key0" } else { "key1" };
            out.extend(classic_draw(wp, name, 0, at(here + bob), 3.0, px));
        }
        Tile::Door => {
            let name = if c.a & 1 == 0 { "door0" } else { "door1" };
            out.extend(classic_draw(wp, name, 0, at(here), 2.2, px));
        }
        Tile::Balloon => {
            let bob = Vec2::Y * 0.04 * (phase * 2.4).sin();
            out.extend(classic_draw(wp, "balloon", 0, at(moving + bob), 3.0, px));
        }
        Tile::Hole => {
            let name = ["hole0", "hole1", "hole2", "hole3"][(c.a & 3) as usize];
            out.extend(classic_draw(wp, name, 0, at(here), 2.2, px));
        }
        Tile::Gift => {
            let bob = 1.0 + 0.04 * (phase * 3.0).sin();
            out.extend(classic_draw(wp, "gift", 0, at(here), 3.0, px * bob));
        }
        Tile::Blast => {
            let q = 1.0 - k;
            let f = (q * 7.5) as usize;
            let name = if c.a == 1 { "pom6" } else { "explosion" };
            out.extend(classic_draw_clamped(wp, name, f, at(here), 5.0, px));
        }
        Tile::Empty | Tile::Leaving | Tile::Player => {}
    }
}

// ------------------------------------------------------------------ карта

/// Карта по Tab. Игра под ней продолжается, а все предметы нарисованы ровно в своих клетках.
fn overview(out: &mut Vec<Draw>, art: &Art, game: &Game, win: Vec2, t: f32) {
    let Some(w) = &game.world else { return };
    let wp = &art.classic;
    let ids = &art.ids;
    let cell = (win.x * 0.94 / w.w as f32).min(win.y * 0.82 / w.h as f32).min(48.0).floor().max(4.0);
    let full = Vec2::new(w.w as f32, w.h as f32) * cell;
    let shift = Vec2::new(0.0, -win.y * 0.02);
    let plain = |pos: Vec2, z: f32, size: Vec2, color: Color| plain(art, pos, z, size, color);
    out.push(plain(Vec2::ZERO, 20.0, win, Color::srgba(0.02, 0.03, 0.08, 0.72)));
    out.push(plain(shift, 20.1, full + 14.0, Color::srgb(0.28, 0.72, 0.92)));
    out.push(plain(shift, 20.2, full + 6.0, Color::BLACK));
    let at = |x: f32, y: f32| shift + Vec2::new((x + 0.5) * cell - full.x / 2.0, full.y / 2.0 - (y + 0.5) * cell);
    let blink = (t * 5.0).sin() > -0.3;
    for y in 0..w.h {
        for x in 0..w.w {
            let c = w.at(x, y);
            let f = w.floor_at(x, y);
            let pos = at(x as f32, y as f32);
            if c.t == Tile::Player {
                let mut r = spr(ids.ring, pos, 20.6, cell * (2.0 + 0.4 * (t * 5.0).sin()));
                r.color = ping_color(c.a as usize);
                out.push(r);
                out.extend(classic_draw(wp, if c.a == 0 { "p1_idle" } else { "p2_idle" }, 0, pos, 20.5, cell * 1.45));
                continue;
            }
            let name = match c.t {
                Tile::Snow => Some("pom5"),
                Tile::Stone => Some("pom1"),
                Tile::Rock => Some("pom4"),
                Tile::Mandarin => Some("pom6"),
                Tile::Log => Some("pomh"),
                Tile::Ice => Some("pom7"),
                Tile::Exit => Some("pom3"),
                Tile::Thorn => Some("poma"),
                Tile::Spark => Some("pomj"),
                Tile::Cracker => Some("pomy"),
                Tile::Lit => Some("pomy_lit"),
                Tile::Key => Some(if c.a & 1 == 0 { "key0" } else { "key1" }),
                Tile::Door => Some(if c.a & 1 == 0 { "door0" } else { "door1" }),
                Tile::Balloon => Some("balloon"),
                Tile::Hole => Some(["hole0", "hole1", "hole2", "hole3"][(c.a & 3) as usize]),
                Tile::Gift => Some("gift"),
                Tile::Blast => Some("explosion"),
                Tile::Empty | Tile::Leaving => match f {
                    Floor::None => None,
                    _ => Some(match (f.gate(), f.plate()) {
                        (Some(0), _) => if w.gates[0] { "gate01" } else { "gate00" },
                        (Some(_), _) => if w.gates[1] { "gate11" } else { "gate10" },
                        (_, Some(0)) => if w.gates[0] { "plate01" } else { "plate00" },
                        _ => if w.gates[1] { "plate11" } else { "plate10" },
                    }),
                },
                Tile::Player => None,
            };
            if let Some(name) = name {
                let mut sz = cell;
                if c.t == Tile::Exit && w.exit_open && blink {
                    sz *= 1.5;
                } else if c.t == Tile::Gift {
                    sz *= 1.0 + 0.15 * (t * 4.0).sin();
                }
                let frame = if c.t == Tile::Exit && w.exit_open { (t * 10.0) as usize } else if c.t == Tile::Spark { (t * 18.0) as usize } else { 0 };
                out.extend(classic_map_draw(wp, name, frame, pos, 20.3, sz));
            }
        }
    }
    for (p, age, who) in &game.pings {
        let q = (age * 1.3).fract();
        let mut r = spr(ids.ring, at(p.x - 0.5, p.y - 0.5), 20.7, cell * (1.0 + 4.0 * q));
        r.color = ping_color(*who).with_alpha(1.0 - q);
        out.push(r);
    }
}

// ------------------------------------------------------------------ меню

fn backdrop(out: &mut Vec<Draw>, art: &Art, win: Vec2, t: f32, menu: bool) {
    let ids = &art.ids;
    let k = (win.x / 1600.0).max(win.y / 900.0);
    let dim = if menu { 1.0 } else { 0.45 };
    let flat = |tex: Tex, pos: Vec2, z: f32, size: Vec2| Draw {
        tex, rect: None, pos, z, size, color: Color::srgb(dim, dim, dim), flip: false, rot: 0.0,
    };
    out.push(flat(Tex::ClassicMenu, Vec2::ZERO, 0.0, Vec2::new(1600.0, 900.0) * k));
    // Нежные плавающие световые искорки схемы на фоне.
    for i in 0..28 {
        let f = i as f32;
        let speed = 0.02 + 0.03 * (f * 0.731).fract();
        let y = (f * 0.377 + t * speed).fract();
        let x = (f * 0.618 + 0.015 * (t * 0.5 + f).sin()).fract();
        let pulse = 0.25 + 0.75 * ((t * 1.4 + f * 1.9).sin() * 0.5 + 0.5);
        let size = win.y * (0.008 + 0.012 * (f * 0.517).fract());
        let mut d = spr(ids.dot, Vec2::new((x - 0.5) * win.x, (0.5 - y) * win.y), 1.5, size);
        d.color = if i % 2 == 0 {
            Color::srgba(0.25, 0.95, 0.75, 0.28 * pulse * dim)
        } else {
            Color::srgba(0.35, 0.78, 1.0, 0.28 * pulse * dim)
        };
        out.push(d);
    }
}

fn particles(out: &mut Vec<Draw>, art: &Art, fx: &Fx, win: Vec2, playing: bool) {
    let ids = &art.ids;
    for p in &fx.parts {
        if !p.sky && !playing {
            continue;
        }
        let id = match p.id {
            Id::Puff => ids.puff,
            Id::Bit => ids.bit,
            Id::Star => ids.star,
            Id::Heart => ids.heart,
            Id::Smile => ids.smile,
            Id::Alert => ids.alert,
            Id::Ring => ids.ring,
            Id::Dot => ids.dot,
            Id::Snowball => ids.snowball,
        };
        let q = p.age / p.life;
        let (pos, scale, z) = if p.sky {
            (Vec2::new(p.pos.x, -p.pos.y) * win.y, win.y, 30.0)
        } else {
            // Облачка пыли — позади игроков, чтобы не закрывать их.
            let z = if matches!(p.id, Id::Puff) { 3.6 } else { 6.0 };
            (Vec2::new(p.pos.x - fx.cam.x, fx.cam.y - p.pos.y) * fx.px, fx.px, z)
        };
        let fade = if matches!(p.id, Id::Snowball) { 1.0 } else { ((1.0 - q) * 2.5).min(1.0) };
        let size = if matches!(p.id, Id::Puff | Id::Ring) { p.size * (0.6 + 0.9 * q) } else { p.size };
        let mut d = spr(id, pos, z, size * scale);
        d.rot = p.rot;
        d.color = Color::LinearRgba(p.color).with_alpha(fade);
        out.push(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;
    use bevy::ecs::world::World as EcsWorld;

    fn sample_draw(x: f32, z: f32) -> Draw {
        Draw {
            tex: Tex::Classic,
            rect: None,
            pos: Vec2::new(x, 0.0),
            z,
            size: Vec2::splat(32.0),
            color: Color::WHITE,
            flip: false,
            rot: 0.0,
        }
    }

    #[test]
    fn pool_growth_renders_tail_sprites_on_same_frame() {
        let mut world = EcsWorld::new();
        let mut pool = Pool::default();
        let mut state = SystemState::<(
            Commands,
            Query<(&mut Sprite, &mut Transform, &mut Visibility), Without<Camera>>,
        )>::new(&mut world);

        // 1. Первоначальное заполнение: все 3 спрайта (включая хвост) видны сразу после apply.
        let frame1 = [sample_draw(1.0, 0.0), sample_draw(2.0, 2.0), sample_draw(3.0, 4.0)];
        {
            let (mut commands, mut sprites) = state.get_mut(&mut world).expect("system params");
            sync_pool(&mut commands, &frame1, &mut pool, &mut sprites, |_| Handle::default());
        }
        state.apply(&mut world);
        assert_eq!(pool.0.len(), 3);
        for &e in &pool.0 {
            assert_eq!(world.get::<Visibility>(e), Some(&Visibility::Inherited));
        }
        let tail = world.get::<Transform>(pool.0[2]).expect("tail transform");
        assert_eq!(tail.translation.x, 3.0);
        assert!(tail.translation.z >= 4.0);

        // 2. Рост пула с 3 до 5: новые слоты 3 и 4 сразу получают Transform и Visibility::Inherited.
        let frame2: Vec<Draw> = (10..15).map(|x| sample_draw(x as f32, 1.0)).collect();
        {
            let (mut commands, mut sprites) = state.get_mut(&mut world).expect("system params");
            sync_pool(&mut commands, &frame2, &mut pool, &mut sprites, |_| Handle::default());
        }
        state.apply(&mut world);
        assert_eq!(pool.0.len(), 5);
        for (i, &e) in pool.0.iter().enumerate() {
            assert_eq!(world.get::<Visibility>(e), Some(&Visibility::Inherited));
            let tr = world.get::<Transform>(e).expect("sprite transform");
            assert_eq!(tr.translation.x, (10 + i) as f32);
        }

        // 3. Сокращение до 2: первые 2 остаются видимыми, слоты 2..5 прячутся.
        let frame3 = [sample_draw(20.0, 0.0), sample_draw(21.0, 2.0)];
        {
            let (mut commands, mut sprites) = state.get_mut(&mut world).expect("system params");
            sync_pool(&mut commands, &frame3, &mut pool, &mut sprites, |_| Handle::default());
        }
        state.apply(&mut world);
        assert_eq!(pool.0.len(), 5);
        for &e in &pool.0[..2] {
            assert_eq!(world.get::<Visibility>(e), Some(&Visibility::Inherited));
        }
        for &e in &pool.0[2..] {
            assert_eq!(world.get::<Visibility>(e), Some(&Visibility::Hidden));
        }
    }
}
