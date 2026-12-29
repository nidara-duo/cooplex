//! Бот-проверяльщик. Его дело — доказать, что уровень проходится одним игроком:
//! он возвращает настоящие нажатия, а тесты потом проигрывают их заново.

use crate::level::Level;
use crate::rng::Rng;
use crate::world::*;
use std::collections::{BinaryHeap, HashSet};

/// Прохождение: нажатие мамы на каждый тик.
pub type Replay = Vec<Input>;

const NO: Input = Input(0);

/// Проигрывает запись. Возвращает итоговый мир.
pub fn play(level: &Level, replay: &[Input]) -> World {
    let mut w = World::new(level);
    for &i in replay {
        w.step([i, NO]);
        if w.status != Status::Playing {
            break;
        }
    }
    w
}

/// Запись в виде строки: «код×повторы» через пробел.
pub fn replay_to_text(r: &[Input]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < r.len() {
        let n = r[i..].iter().take_while(|v| **v == r[i]).count();
        out += &format!("{}x{} ", r[i].0, n);
        i += n;
    }
    out.trim_end().to_string()
}

pub fn replay_from_text(s: &str) -> Option<Replay> {
    let mut out = Vec::new();
    for part in s.split_whitespace() {
        let (v, n) = part.split_once('x')?;
        out.extend(std::iter::repeat_n(Input(v.parse().ok()?), n.parse().ok()?));
    }
    Some(out)
}

// ------------------------------------------------------------ жадный бот

struct Run {
    w: World,
    log: Replay,
    rng: Rng,
    /// Запрещённые на время ходы: (клетка, направление, до какого тика).
    bans: Vec<(i32, i32, Dir, u32)>,
    want_gift: bool,
}

impl Run {
    fn tick(&mut self, i: Input) {
        self.w.step([i, NO]);
        self.log.push(i);
    }

    fn alive(w: &World) -> bool {
        w.status != Status::Lost
    }

    /// Нажать `i`, дождаться конца шага.
    fn advance(w: &mut World, i: Input) -> usize {
        let mut n = 0;
        loop {
            w.step([if n == 0 { i } else { NO }, NO]);
            n += 1;
            if w.players[0].left == 0 || w.status != Status::Playing || n > 40 {
                return n;
            }
        }
    }

    /// Есть ли из этого положения хоть какое-то продолжение, где барсучиха цела.
    fn safe(w: &World) -> bool {
        if w.status == Status::Won {
            return true;
        }
        if !Self::alive(w) {
            return false;
        }
        [None, Some(Dir::Left), Some(Dir::Right), Some(Dir::Up), Some(Dir::Down)].into_iter().any(|d| {
            let mut c = w.clone();
            Self::advance(&mut c, Input::dir(d));
            for _ in 0..14 {
                if !Self::alive(&c) {
                    return false;
                }
                c.step([NO, NO]);
            }
            Self::alive(&c)
        })
    }

    fn try_input(&mut self, i: Input) -> bool {
        let mut c = self.w.clone();
        let before = (c.players[0].x, c.players[0].y, c.got, c.checksum_static(false));
        let n = Self::advance(&mut c, i);
        let after = (c.players[0].x, c.players[0].y, c.got, c.checksum_static(false));
        if (before == after && c.status == Status::Playing) || !Self::safe(&c) {
            return false;
        }
        for k in 0..n {
            self.tick(if k == 0 { i } else { NO });
        }
        true
    }

    fn enemies(&self) -> Vec<(i32, i32)> {
        let w = &self.w;
        (0..w.cells.len() as i32)
            .filter(|i| matches!(w.cells[*i as usize].t, Tile::Thorn | Tile::Spark))
            .map(|i| (i % w.w, i / w.w))
            .collect()
    }

    /// Первый ход к лучшей цели (Дейкстра со случайными поправками к цене).
    fn plan(&mut self, targets: impl Fn(&World, i32, i32) -> bool) -> Option<Dir> {
        let w = &self.w;
        let foes = self.enemies();
        let size = w.cells.len();
        let mut dist = vec![u32::MAX; size];
        let mut first: Vec<Option<Dir>> = vec![None; size];
        let mut heap = BinaryHeap::new();
        let start = (w.players[0].y * w.w + w.players[0].x) as usize;
        dist[start] = 0;
        heap.push((std::cmp::Reverse(0u32), start));
        while let Some((std::cmp::Reverse(d), i)) = heap.pop() {
            if d > dist[i] {
                continue;
            }
            let (x, y) = (i as i32 % w.w, i as i32 / w.w);
            if i != start && targets(w, x, y) {
                return first[i];
            }
            for dir in Dir::ALL {
                let (dx, dy) = dir.delta();
                let (mut nx, mut ny) = (x + dx, y + dy);
                let c = w.at(nx, ny);
                let mut cost = match c.t {
                    Tile::Empty | Tile::Leaving if w.floor_at(nx, ny).gate().is_none_or(|g| w.gates[g]) => 10,
                    Tile::Snow => 11,
                    t if t.is_pickup() => 10,
                    Tile::Door if w.keys[(c.a & 1) as usize] > 0 => 12,
                    Tile::Exit if w.exit_open => 10,
                    Tile::Rock | Tile::Balloon if i == start && dy == 0 && w.free(nx + dx, ny) => 60,
                    Tile::Rock if dy == 0 && w.free(nx + dx, ny) => 90,
                    Tile::Hole => match w.hole_exit(dir, (nx, ny), c.a) {
                        Some((out, o)) => {
                            let (ox, oy) = o.delta();
                            (nx, ny) = (out.0 + ox, out.1 + oy);
                            40
                        }
                        None => continue,
                    },
                    _ => continue,
                };
                if self.bans.iter().any(|b| (b.0, b.1, b.2) == (x, y, dir)) {
                    continue;
                }
                for f in &foes {
                    let r = (f.0 - nx).abs() + (f.1 - ny).abs();
                    if r < 4 {
                        cost += 25 * (4 - r) as u32;
                    }
                }
                cost += self.rng.range(0, 6) as u32;
                let n = (ny * w.w + nx) as usize;
                if d + cost < dist[n] {
                    dist[n] = d + cost;
                    first[n] = first[i].or(Some(dir));
                    heap.push((std::cmp::Reverse(d + cost), n));
                }
            }
        }
        None
    }

    fn run(mut self, max_ticks: usize) -> Option<Replay> {
        let mut last_progress = 0;
        let mut progress = (0, 0u8, false);
        while self.log.len() < max_ticks {
            if self.w.status == Status::Won {
                return Some(self.log);
            }
            if !Self::alive(&self.w) {
                return None;
            }
            let now = (self.w.got, self.w.keys[0] + self.w.keys[1], self.w.gift);
            if now != progress {
                progress = now;
                last_progress = self.log.len();
            }
            if self.log.len() - last_progress > 1800 {
                return None;
            }
            let t = self.w.tick;
            self.bans.retain(|b| b.3 > t);

            let need_gift = self.want_gift && self.w.has_gift && !self.w.gift;
            let done = self.w.exit_open && !need_gift;
            let dir = self.plan(|w, x, y| {
                let t = w.at(x, y).t;
                match t {
                    Tile::Exit => done,
                    Tile::Mandarin => !w.exit_open,
                    Tile::Gift => need_gift,
                    Tile::Key => !done,
                    _ => false,
                }
            });
            // Прямой дороги нет: запастись хлопушками или взорвать бревно.
            let dir = dir.or_else(|| self.plan(|w, x, y| w.at(x, y).t == Tile::Cracker));
            let Some(d) = dir else {
                if self.w.crackers == 0 || !self.blow_log() {
                    self.wander();
                }
                continue;
            };
            if self.try_input(Input::dir(Some(d))) {
                continue;
            }
            // Не вышло шагнуть — может, получится дотянуться и забрать с места.
            let p = self.w.players[0];
            let (dx, dy) = d.delta();
            let near = self.w.at(p.x + dx, p.y + dy).t;
            if (near == Tile::Snow || near.is_pickup()) && self.try_input(Input::dir(Some(d)).reach(true)) {
                continue;
            }
            let until = self.w.tick + self.rng.range(20, 160) as u32;
            self.bans.push((p.x, p.y, d, until));
        }
        None
    }

    /// Куда смотреть, чтобы хлопушка из клетки (x, y) достала до бревна: через одну клетку.
    fn log_side(w: &World, x: i32, y: i32) -> Option<Dir> {
        Dir::ALL.into_iter().find(|d| {
            let (dx, dy) = d.delta();
            let near = w.free(x + dx, y + dy) || w.at(x + dx, y + dy).t == Tile::Snow;
            let (lx, ly) = (x + 2 * dx, y + 2 * dy);
            // Взрывать стоит только то, за чем ещё что-то лежит.
            let prize = || {
                (ly - 2..=ly + 2).any(|b| {
                    (lx - 2..=lx + 2).any(|a| matches!(w.at(a, b).t, Tile::Mandarin | Tile::Gift))
                })
            };
            near && w.at(lx, ly).t == Tile::Log && prize()
        })
    }

    /// Подойти к бревну, поджечь хлопушку, отбежать и дождаться взрыва.
    fn blow_log(&mut self) -> bool {
        for _ in 0..200 {
            let p = self.w.players[0];
            if let Some(d) = Self::log_side(&self.w, p.x, p.y) {
                self.try_input(Input::dir(Some(d)).reach(true));
                while self.w.players[0].left > 0 {
                    self.tick(NO);
                }
                if self.w.players[0].face != d {
                    self.tick(Input::dir(Some(d)).reach(true));
                }
                self.tick(NO.use_cracker(true));
                let (dx, dy) = d.delta();
                let (cx, cy) = (p.x + dx, p.y + dy);
                for _ in 0..100 {
                    let p = self.w.players[0];
                    let far = |x: i32, y: i32| (x - cx).abs() > 2 || (y - cy).abs() > 2;
                    let go = if far(p.x, p.y) { None } else { self.plan(|_, x, y| far(x, y)) };
                    if !go.is_some_and(|d| self.try_input(Input::dir(Some(d)))) {
                        self.tick(NO);
                    }
                    if self.w.status != Status::Playing {
                        break;
                    }
                }
                return true;
            }
            let Some(d) = self.plan(|w, x, y| Self::log_side(w, x, y).is_some()) else { return false };
            if !self.try_input(Input::dir(Some(d))) {
                return false;
            }
        }
        false
    }

    /// Пути нет: подождать, отступить или сделать случайный безопасный шаг.
    fn wander(&mut self) {
        let mut wait = self.w.clone();
        for _ in 0..4 {
            wait.step([NO, NO]);
        }
        if Self::safe(&wait) && !self.rng.chance(25) {
            for _ in 0..4 {
                self.tick(NO);
            }
            return;
        }
        let from = self.rng.range(0, 4) as u8;
        for k in 0..4 {
            if self.try_input(Input::dir(Some(Dir::from_u8(from + k)))) {
                return;
            }
        }
        self.tick(NO);
    }
}

/// Проходит большой уровень. `attempts` попыток с разной случайностью.
/// Вторым числом возвращает, с какой попытки получилось: это и есть мера сложности.
pub fn solve(level: &Level, seed: u64, attempts: u32, max_ticks: usize, want_gift: bool) -> Option<(Replay, u32)> {
    (0..attempts).find_map(|n| {
        let run = Run {
            w: World::new(level),
            log: Vec::new(),
            rng: Rng(seed ^ (n as u64).wrapping_mul(0x9e37_79b9)),
            bans: Vec::new(),
            want_gift,
        };
        run.run(max_ticks).map(|r| (r, n))
    })
}

impl World {
    /// Отпечаток расстановки без времени и мелочей: одинаковые положения дают одинаковое число.
    pub fn checksum_static(&self, loose: bool) -> u64 {
        let mut b = Vec::with_capacity(self.cells.len() + 16);
        for c in &self.cells {
            // Выкопанный снег считаем тем же местом: иначе положений было бы 2^(число снежинок).
            let t = if loose && c.t == Tile::Snow { Tile::Empty } else { c.t };
            b.push(t as u8 | (c.fall as u8) << 6);
            if matches!(c.t, Tile::Thorn | Tile::Spark | Tile::Hole | Tile::Door | Tile::Key) {
                b.extend([c.a, c.left]);
            }
        }
        b.extend([self.crackers as u8, self.keys[0], self.keys[1], self.gift as u8]);
        if self.crackers > 0 {
            b.push(self.players[0].face as u8);
        }
        fnv(&b)
    }
}

// ----------------------------------------------------- точный поиск

/// Решает небольшую головоломку перебором положений (сначала самые многообещающие).
/// `max_states` ограничивает память и время.
pub fn solve_exact(level: &Level, max_states: usize, want_gift: bool) -> Option<Replay> {
    struct Node {
        parent: usize,
        input: Input,
        ticks: u16,
    }
    let mut nodes: Vec<Node> = vec![Node { parent: 0, input: NO, ticks: 0 }];
    let mut seen = HashSet::new();
    let mut heap: BinaryHeap<(i64, std::cmp::Reverse<usize>)> = BinaryHeap::new();
    let mut worlds: Vec<Option<World>> = vec![Some(World::new(level))];
    let has_enemies = level.cells.iter().any(|c| matches!(c.t, Tile::Thorn | Tile::Spark));
    let has_crackers = level.cells.iter().any(|c| c.t == Tile::Cracker);
    heap.push((0, std::cmp::Reverse(0)));

    let mut moves: Vec<Input> = Dir::ALL.iter().map(|d| Input::dir(Some(*d))).collect();
    moves.extend(Dir::ALL.iter().map(|d| Input::dir(Some(*d)).reach(true)));
    moves.push(NO);
    if has_crackers {
        moves.push(NO.use_cracker(true));
    }

    while let Some((_, std::cmp::Reverse(id))) = heap.pop() {
        let Some(w) = worlds[id].take() else { continue };
        for &m in &moves {
            let mut c = w.clone();
            let mut n = 0u16;
            // Шаг, а затем ждём, пока всё уляжется (с врагами — только конец своего шага).
            loop {
                c.step([if n == 0 { m } else { NO }, NO]);
                n += 1;
                let rest = c.players[0].left == 0 && (has_enemies || c.settled());
                if c.status != Status::Playing || n > 200 || (rest && (m != NO || n >= 10)) {
                    break;
                }
            }
            if c.status == Status::Lost {
                continue;
            }
            let won = c.status == Status::Won && (!want_gift || c.gift || !c.has_gift);
            if c.status == Status::Won && !won {
                continue;
            }
            if !won && !seen.insert(c.checksum_static(true)) {
                continue;
            }
            nodes.push(Node { parent: id, input: m, ticks: n });
            let new = nodes.len() - 1;
            if won {
                let mut parts = Vec::new();
                let mut at = new;
                while at != 0 {
                    parts.push((nodes[at].input, nodes[at].ticks));
                    at = nodes[at].parent;
                }
                let mut out = Vec::new();
                for (i, t) in parts.into_iter().rev() {
                    out.push(i);
                    out.extend(std::iter::repeat_n(NO, t as usize - 1));
                }
                return Some(out);
            }
            let score = c.got.min(c.need) as i64 * 400 + c.gift as i64 * 400
                + (c.keys[0] + c.keys[1]) as i64 * 120
                + c.crackers as i64 * 60
                + (c.gates[0] as i64 + c.gates[1] as i64) * 300
                - c.steps as i64 * 6
                - (c.tick / 10) as i64;
            worlds.push(Some(c));
            heap.push((score, std::cmp::Reverse(new)));
            if nodes.len() > max_states {
                return None;
            }
        }
    }
    None
}
