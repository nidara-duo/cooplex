//! Генератор уровней: норы, погребки, ледники, загончики с колючками.
//! Каждый уровень перед тем, как попасть к игроку, проходит бот — непроходимых не бывает.

use crate::bot::{solve, Replay};
use crate::level::Level;
use crate::rng::Rng;
use crate::world::{Cell, Floor, Tile, EMPTY};

#[derive(Clone, Copy, Debug)]
pub struct Recipe {
    pub w: i32,
    pub h: i32,
    /// Проценты клеток.
    pub rocks: i32,
    pub mandarins: i32,
    pub hollow: i32,
    pub ice: i32,
    /// Штуки.
    pub walls: i32,
    pub thorns: i32,
    pub sparks: i32,
    pub vaults: i32,
    pub holes: i32,
    pub logs: i32,
}

struct Map {
    w: i32,
    h: i32,
    cells: Vec<Cell>,
    /// Клетки, занятые готовыми комнатами: поверх них ничего не сыплем.
    taken: Vec<bool>,
    rng: Rng,
}

impl Map {
    fn i(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }
    fn put(&mut self, x: i32, y: i32, t: Tile, a: u8) {
        let i = self.i(x, y);
        self.cells[i] = Cell::new(t, a);
    }
    fn get(&self, x: i32, y: i32) -> Tile {
        self.cells[self.i(x, y)].t
    }

    /// Свободный прямоугольник w×h (с полем в одну клетку вокруг).
    fn spot(&mut self, w: i32, h: i32) -> Option<(i32, i32)> {
        for _ in 0..60 {
            let x = self.rng.range(2, self.w - w - 1);
            let y = self.rng.range(2, self.h - h - 1);
            if x < 2 || y < 2 {
                return None;
            }
            let clear = (y - 1..=y + h)
                .flat_map(|b| (x - 1..=x + w).map(move |a| (a, b)))
                .all(|(a, b)| !self.taken[self.i(a, b)]);
            if clear {
                for b in y..y + h {
                    for a in x..x + w {
                        let i = self.i(a, b);
                        self.taken[i] = true;
                    }
                }
                return Some((x, y));
            }
        }
        None
    }

    fn room(&mut self, x: i32, y: i32, w: i32, h: i32, wall: Tile, fill: Tile) {
        for b in y..y + h {
            for a in x..x + w {
                let edge = a == x || b == y || a == x + w - 1 || b == y + h - 1;
                self.put(a, b, if edge { wall } else { fill }, 0);
            }
        }
    }

    /// Случайная снежная клетка вне комнат.
    fn snow_spot(&mut self) -> Option<(i32, i32)> {
        for _ in 0..200 {
            let (x, y) = (self.rng.range(1, self.w - 1), self.rng.range(1, self.h - 1));
            if !self.taken[self.i(x, y)] && self.get(x, y) == Tile::Snow {
                return Some((x, y));
            }
        }
        None
    }

    /// Мандарины на полу комнаты.
    fn treasure(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for b in y..y + h {
            for a in x..x + w {
                if self.rng.chance(60) {
                    self.put(a, b, Tile::Mandarin, 0);
                }
            }
        }
    }
}

pub fn generate(name: &str, seed: u64, r: &Recipe) -> Level {
    let (w, h) = (r.w, r.h);
    let mut m = Map {
        w,
        h,
        cells: vec![Cell::new(Tile::Snow, 0); (w * h) as usize],
        taken: vec![false; (w * h) as usize],
        rng: Rng(seed),
    };
    for x in 0..w {
        for y in 0..h {
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                m.put(x, y, Tile::Stone, 0);
                let i = m.i(x, y);
                m.taken[i] = true;
            }
        }
    }

    // Вход и выход — в разных концах, вокруг немного места.
    let left = m.rng.chance(50);
    let sx = if left { 2 } else { w - 3 };
    let sy = m.rng.range(2, h - 3);
    let ex = if left { w - 3 } else { 2 };
    let ey = m.rng.range(2, h - 3);
    for (cx, cy) in [(sx, sy), (ex, ey)] {
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                let i = m.i(x, y);
                m.taken[i] = true;
            }
        }
    }

    // Загончики с врагами: пустая комната в снегу, по которой они ходят кругами.
    for (count, foe) in [(r.thorns, Tile::Thorn), (r.sparks, Tile::Spark)] {
        for _ in 0..count {
            let (rw, rh) = (m.rng.range(4, 8), m.rng.range(3, 6));
            let Some((x, y)) = m.spot(rw, rh) else { continue };
            for b in y..y + rh {
                for a in x..x + rw {
                    m.put(a, b, Tile::Empty, 0);
                }
            }
            if rw >= 5 && rh >= 4 {
                let core = if m.rng.chance(50) { Tile::Stone } else { Tile::Ice };
                for a in x + 1..x + rw - 1 {
                    m.put(a, y + rh / 2, core, 0);
                }
            }
            m.put(x, y + rh - 1, foe, 0);
            // Валун на крыше: им можно придавить обитателя.
            if y > 1 {
                let a = x + m.rng.range(0, rw);
                m.put(a, y - 1, Tile::Snow, 0);
                if y > 2 && !m.taken[m.i(a, y - 2)] {
                    m.put(a, y - 2, Tile::Rock, 0);
                    let i = m.i(a, y - 2);
                    m.taken[i] = true;
                }
            }
        }
    }

    // Погребки под замком и ключи к ним.
    for k in 0..r.vaults.min(2) {
        let (rw, rh) = (m.rng.range(5, 7), m.rng.range(4, 6));
        let Some((x, y)) = m.spot(rw, rh) else { continue };
        m.room(x, y, rw, rh, Tile::Stone, Tile::Empty);
        m.treasure(x + 1, y + 1, rw - 2, rh - 2);
        let side = if m.rng.chance(50) { x } else { x + rw - 1 };
        m.put(side, y + rh - 2, Tile::Door, k as u8);
        if let Some((a, b)) = m.snow_spot() {
            m.put(a, b, Tile::Key, k as u8);
            let i = m.i(a, b);
            m.taken[i] = true;
        } else {
            m.put(side, y + rh - 2, Tile::Snow, 0);
        }
    }

    // Глухая комната, куда ведёт только лаз.
    for n in 0..r.holes.min(4) {
        let (rw, rh) = (m.rng.range(5, 8), m.rng.range(4, 6));
        let Some((x, y)) = m.spot(rw, rh) else { continue };
        m.room(x, y, rw, rh, Tile::Stone, Tile::Snow);
        m.treasure(x + 2, y + 1, rw - 3, rh - 2);
        m.put(x + 1, y + rh - 2, Tile::Hole, n as u8);
        m.put(x + 2, y + rh - 2, Tile::Empty, 0);
        match m.spot(3, 3) {
            Some((a, b)) => {
                for yy in b..b + 3 {
                    for xx in a..a + 3 {
                        m.put(xx, yy, Tile::Snow, 0);
                    }
                }
                m.put(a + 1, b + 1, Tile::Hole, n as u8);
            }
            None => m.put(x + 1, y + rh - 2, Tile::Snow, 0),
        }
    }

    // Бревенчатые кладовки: внутрь — только с хлопушкой. Это бонус, для победы не нужны.
    for _ in 0..r.logs {
        let Some((x, y)) = m.spot(4, 4) else { continue };
        m.room(x, y, 4, 4, Tile::Log, Tile::Mandarin);
        for _ in 0..2 {
            if let Some((a, b)) = m.snow_spot() {
                m.put(a, b, Tile::Cracker, 0);
                let i = m.i(a, b);
                m.taken[i] = true;
            }
        }
    }

    // Каменные гряды.
    for _ in 0..r.walls {
        let (mut x, mut y) = (m.rng.range(2, w - 2), m.rng.range(2, h - 2));
        let horizontal = m.rng.chance(65);
        for _ in 0..m.rng.range(3, 9) {
            if x < 1 || y < 1 || x >= w - 1 || y >= h - 1 || m.taken[m.i(x, y)] {
                break;
            }
            let t = if m.rng.chance(r.ice * 4) { Tile::Ice } else { Tile::Stone };
            m.put(x, y, t, 0);
            if horizontal { x += 1 } else { y += 1 }
            if m.rng.chance(12) {
                y += 1;
            }
        }
    }

    // Подарок — в самой дальней от входа трети.
    for _ in 0..80 {
        let Some((x, y)) = m.snow_spot() else { break };
        if (x - sx).abs() * 3 > w && (x - ex).abs() + (y - ey).abs() > 5 {
            m.put(x, y, Tile::Gift, 0);
            let i = m.i(x, y);
            m.taken[i] = true;
            break;
        }
    }

    // Россыпь: валуны, мандарины, пустоты, лёд.
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = m.i(x, y);
            if m.taken[i] || m.cells[i].t != Tile::Snow {
                continue;
            }
            let v = m.rng.range(0, 1000);
            let (a, b) = (r.rocks * 10, r.mandarins * 10);
            if v < a {
                m.put(x, y, Tile::Rock, 0);
            } else if v < a + b {
                m.put(x, y, Tile::Mandarin, 0);
            } else if v < a + b + r.hollow * 10 {
                m.put(x, y, Tile::Empty, 0);
            } else if v < a + b + r.hollow * 10 + r.ice * 10 {
                m.put(x, y, Tile::Ice, 0);
            }
        }
    }

    m.put(sx, sy, Tile::Player, 0);
    m.put(ex, ey, Tile::Exit, 0);

    // Сколько собирать: примерно три четверти того, что не спрятано за брёвнами.
    let total = m.cells.iter().filter(|c| c.t == Tile::Mandarin).count() as i32;
    let open = total - r.logs * 4;
    let need = (open * m.rng.range(66, 82) / 100).max(1) as u16;

    let floor = vec![Floor::None; m.cells.len()];
    let mut level = Level { name: name.into(), hint: String::new(), need, w, h, cells: m.cells, floor };
    settle(&mut level);
    level
}

/// Даём незакреплённым камням упасть до начала игры, чтобы старт не был лотереей.
fn settle(level: &mut Level) {
    let mut world = crate::world::World::new(level);
    for c in &mut world.cells {
        if matches!(c.t, Tile::Thorn | Tile::Spark) {
            c.timer = 255;
        }
    }
    for _ in 0..240 {
        world.step([Default::default(); 2]);
    }
    if world.status != crate::world::Status::Playing || world.got > 0 || !world.settled() {
        return;
    }
    for (c, w) in level.cells.iter_mut().zip(&world.cells) {
        *c = if w.t == Tile::Leaving { EMPTY } else { Cell::new(w.t, w.a) };
        if matches!(w.t, Tile::Thorn | Tile::Spark | Tile::Rock | Tile::Mandarin) {
            c.a = 0;
        }
    }
}

/// Рецепт для уровня сложности `d` от 0 до 100.
pub fn recipe(d: i32, rng: &mut Rng) -> Recipe {
    let big = d + rng.range(-15, 16);
    let mut r = Recipe {
        w: (28 + big * 28 / 100).clamp(24, 60),
        h: (16 + big * 8 / 100).clamp(14, 24),
        rocks: rng.range(8, 13) + d / 16,
        mandarins: rng.range(5, 8),
        hollow: rng.range(4, 12),
        ice: 0,
        walls: rng.range(4, 9) + d / 14,
        thorns: 0,
        sparks: 0,
        vaults: 0,
        holes: 0,
        logs: 0,
    };
    // С ростом сложности открываются новые «комнаты»; какие именно — решает случай.
    if d >= 15 {
        r.vaults = rng.range(0, 2) + (d > 55) as i32;
    }
    if d >= 25 {
        r.thorns = rng.range(0, 2) + d / 35;
        r.ice = rng.range(0, 4);
    }
    if d >= 40 {
        r.holes = rng.range(0, 2) + (d > 70) as i32;
        r.logs = rng.range(0, 2);
    }
    if d >= 50 {
        r.sparks = rng.range(0, 2) + (d > 80) as i32;
    }
    r
}

/// Перебирает зёрна, пока бот не пройдёт уровень целиком (вместе с подарком).
pub fn generate_solved(name: &str, seed: u64, recipe_of: impl Fn(&mut Rng) -> Recipe) -> (Level, Replay) {
    let mut n = 0u64;
    loop {
        let s = seed.wrapping_mul(1_000_003).wrapping_add(n);
        let mut rng = Rng(s ^ 0x5eed);
        let r = recipe_of(&mut rng);
        let level = generate(name, s, &r);
        let enough = level.need >= 8 && level.cells.iter().any(|c| c.t == Tile::Gift);
        if enough {
            if let Some((replay, _)) = solve(&level, s, 3, 40 * 60 * 6, true) {
                return (level, replay);
            }
        }
        n += 1;
    }
}

/// «Уровень дня»: у всех, кто играет в этот день, он одинаковый.
/// `day` — номер дня от 1 января 1970 года.
pub fn daily(day: u32) -> Level {
    // Неделя раскачивается от лёгкого понедельника к большому воскресенью (1.01.1970 — четверг).
    let weekday = (day + 3) % 7;
    let d = 25 + weekday as i32 * 10;
    generate_solved("Уровень дня", 0xda11_0000 + day as u64, |rng| recipe(d, rng)).0
}
