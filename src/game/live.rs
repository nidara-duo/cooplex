//! Движок с тиком 30 мс: шаг — 4 тика, толчок и скатывание — 8. Кооперативный режим.
//!
//! Правила и порядок фаз — из `docs/game-mechanics-spec.md`. Всё в целых числах, поэтому две
//! копии игры с одинаковыми нажатиями приходят к одинаковому миру, и по сети хватает нажатий.
//!
//! Второй игрок — гость: он помогает и шалит, но его гибель уровень не портит.

use crate::game::state::{Direction, GameStatus, PortEffect};
use crate::level::{Level, Tile, LEVEL_HEIGHT, LEVEL_WIDTH};

pub const TICK_MS: u32 = 30;
const W: i32 = LEVEL_WIDTH as i32;
const H: i32 = LEVEL_HEIGHT as i32;
/// Через сколько тиков гость возвращается после неудачи.
const REST: u8 = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Motion {
    #[default]
    Idle,
    Move,
    Roll,
    Push,
}

/// Чем занята клетка из-за взрыва.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Boom {
    #[default]
    None,
    Normal,
    /// Из этой клетки родится инфотрон.
    Birth,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub t: Tile,
    /// Предмет действительно лежит здесь. `false` при непустом `t` — клетка ждёт того, кто в неё едет.
    pub body: bool,
    pub reserved: bool,
    lock: bool,
    block: bool,
    cascade: bool,
    pub kinetic: bool,
    moved: bool,
    pub motion: Motion,
    pub dir: Direction,
    pub step: i8,
    pub facing: Direction,
    prev: Direction,
    turn: u8,
    /// Тики горящего фитиля; -1 — не горит.
    pub fuse: i8,
    grace: u8,
    pub boom: Boom,
    chain_normal: bool,
    chain_birth: bool,
    /// Фаза взрыва или бага, тысячные доли кадра.
    pub anim: i32,
    port: Option<PortEffect>,
}

impl Cell {
    fn new(t: Tile) -> Cell {
        Cell {
            t,
            body: !matches!(t, Tile::Empty | Tile::Murphy),
            reserved: false,
            lock: false,
            block: false,
            cascade: false,
            kinetic: false,
            moved: false,
            motion: Motion::Idle,
            dir: Direction::None,
            step: 0,
            facing: Direction::Up,
            prev: Direction::None,
            turn: 0,
            fuse: -1,
            grace: 0,
            boom: Boom::None,
            chain_normal: false,
            chain_birth: false,
            anim: 0,
            port: None,
        }
    }
    fn free(&self) -> bool {
        self.t == Tile::Empty && self.boom == Boom::None
    }
    fn round_and_still(&self) -> bool {
        self.t.is_rounded() && self.body && self.motion == Motion::Idle
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Act {
    #[default]
    Idle,
    Walk,
    Push,
    Port,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Player {
    pub joined: bool,
    pub alive: bool,
    pub x: i32,
    pub y: i32,
    /// Куда идёт (при `step > 0`).
    pub to: (i32, i32),
    pub act: Act,
    pub dir: Direction,
    pub step: u8,
    /// Последняя сторона, в которую смотрел.
    pub look: Direction,
    latch: bool,
    pub idle: u32,
    hold: u8,
    /// Меняется местами с напарником.
    swap: bool,
    back_in: u8,
}

impl Player {
    fn new(at: Option<(usize, usize)>) -> Player {
        let (x, y) = at.map_or((0, 0), |(x, y)| (x as i32, y as i32));
        Player {
            joined: at.is_some(),
            alive: at.is_some(),
            x,
            y,
            to: (x, y),
            act: Act::Idle,
            dir: Direction::None,
            step: 0,
            look: Direction::Right,
            latch: false,
            idle: 0,
            hold: 0,
            swap: false,
            back_in: 0,
        }
    }

    /// Где игрока достанет взрыв. Начатый шаг уже увёл его из старой клетки, поэтому
    /// из-под взрыва можно выскочить; толкающий остаётся на месте, пока не дотолкает.
    fn place(&self) -> (i32, i32) {
        if self.step > 0 && self.act != Act::Push { self.to } else { (self.x, self.y) }
    }
}

/// Нажатия одного игрока за тик.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cmd {
    pub dir: Direction,
    /// Пробел: дотянуться, а без стрелки — заложить красную дискету.
    pub act: bool,
}

impl Default for Cmd {
    fn default() -> Self {
        Cmd { dir: Direction::None, act: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LiveEvent {
    Ate { x: i32, y: i32 },
    Infotron { x: i32, y: i32 },
    RedDisk { x: i32, y: i32 },
    Planted { x: i32, y: i32 },
    Pushed { x: i32, y: i32 },
    Port { x: i32, y: i32, special: bool },
    Fell { x: i32, y: i32 },
    Landed { x: i32, y: i32 },
    Rolled { x: i32, y: i32 },
    OrangeFell { x: i32, y: i32 },
    Terminal { x: i32, y: i32 },
    Blast { x: i32, y: i32, birth: bool },
    Spark { x: i32, y: i32 },
    ExitOpen,
    Joined { x: i32, y: i32 },
    Left { x: i32, y: i32 },
    Poof { x: i32, y: i32 },
    Swapped,
    Died,
    Won,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Live {
    cells: Vec<Cell>,
    pub players: [Player; 2],
    pub gravity: bool,
    pub freeze_zonks: bool,
    pub freeze_enemies: bool,
    pub got: u32,
    pub need: u32,
    pub red_disks: u32,
    pub tick: u32,
    pub status: GameStatus,
    pub events: Vec<LiveEvent>,
}

fn idx(x: i32, y: i32) -> usize {
    (y * W + x) as usize
}
fn inside(x: i32, y: i32) -> bool {
    (0..W).contains(&x) && (0..H).contains(&y)
}
fn delta(d: Direction) -> (i32, i32) {
    let (x, y) = d.delta();
    (x as i32, y as i32)
}

/// Путь скатывания: сначала вбок, потом по дуге вниз (в точках, клетка — 32).
const ROLL: [(i32, i32); 7] = [(8, 0), (12, 0), (20, 4), (24, 8), (28, 12), (32, 20), (32, 24)];

impl Live {
    pub fn new(level: &Level) -> Live {
        let mut cells: Vec<Cell> = level.grid.iter().map(|t| Cell::new(*t)).collect();
        for (i, c) in cells.iter_mut().enumerate() {
            // Лишние стартовые клетки в самодельных уровнях — просто пустота.
            if c.t == Tile::Murphy && level.find_murphy() != Some((i % LEVEL_WIDTH, i / LEVEL_WIDTH)) {
                *c = Cell::new(Tile::Empty);
            }
            if c.t == Tile::Bug {
                let h = (i as u32 + 1 + level.index as u32 * 1440).wrapping_mul(0x9e37_79b1);
                c.anim = ((h >> 8) % 36) as i32 * 1000;
            }
        }
        for sp in level.special_ports.iter().rev() {
            if let Some(c) = cells.get_mut(sp.y * LEVEL_WIDTH + sp.x).filter(|c| c.t.is_special_port()) {
                c.port = Some(PortEffect {
                    gravity: Some(sp.gravity),
                    freeze_zonks: Some(sp.freeze_zonks),
                    freeze_enemies: Some(sp.freeze_enemies),
                });
            }
        }
        Live {
            cells,
            players: [Player::new(level.find_murphy()), Player::new(None)],
            gravity: level.gravity,
            freeze_zonks: level.freeze_zonks,
            freeze_enemies: false,
            got: 0,
            need: level.effective_infotrons_needed() as u32,
            red_disks: 0,
            tick: 0,
            status: GameStatus::Playing,
            events: Vec::new(),
        }
    }

    /// Клетка поля; за краем — стена.
    pub fn at(&self, x: i32, y: i32) -> Cell {
        if inside(x, y) { self.cells[idx(x, y)] } else { Cell::new(Tile::Wall) }
    }
    fn m(&mut self, x: i32, y: i32) -> &mut Cell {
        &mut self.cells[idx(x, y)]
    }
    pub fn exit_open(&self) -> bool {
        self.got >= self.need
    }
    pub fn inside(&self, x: i32, y: i32) -> bool {
        inside(x, y)
    }

    /// Насколько предмет сдвинут от своей клетки, в точках (клетка — 32).
    pub fn offset(c: &Cell) -> (i32, i32) {
        let (dx, dy) = delta(c.dir);
        match c.motion {
            Motion::Idle => (0, 0),
            Motion::Move => (dx * 8 * (c.step as i32 + 1), dy * 8 * (c.step as i32 + 1)),
            Motion::Roll if c.step < 0 => (0, 0),
            Motion::Roll => (dx * ROLL[c.step as usize].0, ROLL[c.step as usize].1),
            Motion::Push => (-dx * 4 * (8 - c.step as i32), -dy * 4 * (8 - c.step as i32)),
        }
    }

    /// Кто стоит в клетке или прямо сейчас в неё шагает.
    fn who(&self, x: i32, y: i32) -> Option<usize> {
        (0..2).find(|i| {
            let p = &self.players[*i];
            p.alive && ((p.x, p.y) == (x, y) || (p.step > 0 && p.act != Act::Push && p.to == (x, y)))
        })
    }
    /// Кого накроет взрыв этой клетки.
    fn caught(&self, x: i32, y: i32) -> Option<usize> {
        (0..2).find(|i| self.players[*i].alive && self.players[*i].place() == (x, y))
    }
    fn standing(&self, x: i32, y: i32) -> Option<usize> {
        (0..2).find(|i| {
            let p = &self.players[*i];
            p.alive && p.step == 0 && (p.x, p.y) == (x, y)
        })
    }

    /// Один тик. `guest = None` — второго игрока нет.
    pub fn step(&mut self, mum: Cmd, guest: Option<Cmd>) {
        self.events.clear();
        if self.status != GameStatus::Playing {
            self.burn();
            return;
        }
        self.tick += 1;
        self.presence(guest.is_some());
        self.burn();
        let cmds = [mum, guest.unwrap_or_default()];
        for p in 0..2 {
            self.plant(p, cmds[p]);
        }
        if self.tick > 2 && self.status == GameStatus::Playing {
            self.world();
        }
        for c in &mut self.cells {
            if c.grace > 0 {
                c.grace -= 1;
                if c.grace == 0 {
                    c.lock = false;
                }
            }
        }
        let mut swapped = false;
        for p in 0..2 {
            if self.status == GameStatus::Playing && self.players[p].alive && !(p == 1 && swapped) {
                swapped = self.player(p, cmds[p]);
            }
        }
    }

    // -------------------------------------------------- взрывы и фитили

    fn burn(&mut self) {
        for y in 0..H {
            for x in 0..W {
                let c = self.at(x, y);
                match c.boom {
                    Boom::None => {}
                    Boom::Normal => {
                        let a = c.anim + 480;
                        self.m(x, y).anim = a;
                        if (4000..5000).contains(&a) {
                            self.chain(x, y);
                        } else if a >= 8000 {
                            *self.m(x, y) = Cell::new(Tile::Empty);
                        }
                    }
                    Boom::Birth => {
                        let a = c.anim + 512;
                        self.m(x, y).anim = a;
                        if a >= 4000 {
                            self.chain(x, y);
                            *self.m(x, y) = Cell::new(Tile::Infotron);
                        }
                    }
                }
                if self.at(x, y).t == Tile::Bug {
                    let a = (c.anim + 384) % 36_000;
                    self.m(x, y).anim = a;
                    if (27_000..=27_500).contains(&a) && self.status == GameStatus::Playing {
                        self.events.push(LiveEvent::Spark { x, y });
                    }
                }
                if c.fuse >= 0 && c.boom == Boom::None && !self.stands_on(x, y) {
                    self.m(x, y).fuse += 1;
                    if c.fuse + 1 > 21 {
                        self.explode(x, y, false);
                    }
                }
            }
        }
    }

    fn stands_on(&self, x: i32, y: i32) -> bool {
        self.players.iter().any(|p| p.alive && (p.x, p.y) == (x, y))
    }

    fn chain(&mut self, x: i32, y: i32) {
        let c = self.at(x, y);
        self.m(x, y).chain_normal = false;
        self.m(x, y).chain_birth = false;
        if c.chain_normal {
            self.explode(x, y, false);
        }
        if c.chain_birth {
            self.explode(x, y, true);
        }
    }

    fn explode(&mut self, x: i32, y: i32, birth: bool) {
        self.events.push(LiveEvent::Blast { x, y, birth });
        for p in &mut self.players {
            p.idle = 0;
        }
        self.blast(x, y, true, birth);
        for (dx, dy) in [(0, -1), (1, -1), (-1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)] {
            self.blast(x + dx, y + dy, false, birth);
        }
        // Классический перенос взрыва через боковой край поля.
        if x == W - 1 {
            for k in 0..3 {
                self.blast(0, y + k, false, birth);
            }
        } else if x == 0 {
            for k in 0..3 {
                self.blast(0, y - 2 + k, false, birth);
            }
        }
    }

    fn blast(&mut self, x: i32, y: i32, center: bool, birth: bool) {
        if !inside(x, y) {
            return;
        }
        let c = self.at(x, y);
        if c.boom == Boom::Birth || (c.boom == Boom::Normal && !birth) {
            return;
        }
        while let Some(p) = self.caught(x, y) {
            if p == 0 { self.kill_mum() } else { self.poof() }
        }
        // Гибель мамы сама взрывает всё вокруг: клетка могла уже загореться.
        let c = self.at(x, y);
        if c.boom == Boom::Birth || (c.boom == Boom::Normal && !birth) || c.t.is_explosion_proof(birth) {
            return;
        }
        if c.reserved && !c.body && c.t != Tile::Empty {
            match self.incoming(x, y) {
                // Камень, который уже скатывается сюда, взрыв не разрывает.
                Some((sx, sy)) if self.at(sx, sy).motion == Motion::Roll => return,
                Some((sx, sy)) => *self.m(sx, sy) = Cell::new(Tile::Empty),
                None => {}
            }
        }
        if c.body && matches!(c.motion, Motion::Move | Motion::Roll) {
            self.release(x, y);
        }
        let edge = !center && !c.reserved;
        let explosive = matches!(c.t, Tile::FloppyOrange | Tile::FloppyYellow | Tile::SnikSnak);
        *self.m(x, y) = Cell {
            boom: if birth { Boom::Birth } else { Boom::Normal },
            anim: 1000,
            chain_normal: edge && !birth && explosive,
            chain_birth: edge && (c.t == Tile::Electron || (birth && explosive)),
            ..Cell::new(Tile::Empty)
        };
    }

    /// Откуда едет предмет, который занял клетку заранее.
    fn incoming(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        [(0, -1), (-1, 0), (1, 0), (0, 1), (-1, -1), (1, -1)].into_iter().map(|(dx, dy)| (x + dx, y + dy)).find(|(sx, sy)| {
            let s = self.at(*sx, *sy);
            s.body && matches!(s.motion, Motion::Move | Motion::Roll) && goal(&s, *sx, *sy) == (x, y)
        })
    }

    /// Предмет исчез на полпути: освобождаем клетки, которые он держал.
    fn release(&mut self, x: i32, y: i32) {
        let c = self.at(x, y);
        let (gx, gy) = goal(&c, x, y);
        if c.motion == Motion::Roll {
            self.free_side(gx, y);
        }
        let g = self.at(gx, gy);
        if g.cascade {
            self.m(gx, gy).cascade = false;
        } else if !g.body && g.reserved && g.boom == Boom::None && inside(gx, gy) {
            *self.m(gx, gy) = Cell::new(Tile::Empty);
        }
    }

    fn free_side(&mut self, x: i32, y: i32) {
        if self.at(x, y).free() {
            self.m(x, y).reserved = false;
        }
    }

    // -------------------------------------------------- гости и неудачи

    fn kill_mum(&mut self) {
        let p = &mut self.players[0];
        if !p.alive {
            return;
        }
        let at = p.place();
        p.alive = false;
        self.status = GameStatus::Dead;
        self.vacate(0);
        self.events.push(LiveEvent::Died);
        self.explode(at.0, at.1, false);
    }

    /// Гость не взрывается: он пропадает и скоро приходит снова.
    fn poof(&mut self) {
        let p = &mut self.players[1];
        if !p.alive {
            return;
        }
        p.alive = false;
        p.back_in = REST;
        let (x, y) = (p.x, p.y);
        self.vacate(1);
        self.events.push(LiveEvent::Poof { x, y });
    }

    /// Убрать пропавшего игрока с поля вместе с его бронью.
    fn vacate(&mut self, p: usize) {
        let pl = self.players[p];
        if pl.swap {
            // Второй участник обмена дойдёт обычным шагом.
            self.players[1 - p].swap = false;
        } else {
            self.leave_cell(pl.x, pl.y);
            if pl.step > 0 {
                let (tx, ty) = pl.to;
                self.m(tx, ty).reserved = false;
                if self.at(tx, ty).t == Tile::Murphy {
                    *self.m(tx, ty) = Cell::new(Tile::Empty);
                }
            }
        }
        let pl = &mut self.players[p];
        (pl.step, pl.act, pl.swap, pl.latch) = (0, Act::Idle, false, false);
    }

    fn leave_cell(&mut self, x: i32, y: i32) {
        let c = self.at(x, y);
        if c.boom == Boom::None && !matches!(c.t, Tile::FloppyRed | Tile::Infotron | Tile::SnikSnak | Tile::Electron) {
            *self.m(x, y) = Cell { grace: c.grace, lock: c.lock, ..Cell::new(Tile::Empty) };
        }
    }

    fn presence(&mut self, want: bool) {
        if !want {
            let g = self.players[1];
            if g.joined {
                if g.alive {
                    self.vacate(1);
                }
                self.players[1] = Player::new(None);
                self.events.push(LiveEvent::Left { x: g.x, y: g.y });
            }
            return;
        }
        self.players[1].joined = true;
        if self.players[1].alive {
            return;
        }
        if self.players[1].back_in > 0 {
            self.players[1].back_in -= 1;
        } else if let Some((x, y)) = self.spot() {
            *self.m(x, y) = Cell::new(Tile::Murphy);
            self.players[1] = Player::new(Some((x as usize, y as usize)));
            self.events.push(LiveEvent::Joined { x, y });
        }
    }

    /// Где появиться гостю: рядом с мамой, на пустом месте, не под камнем и не возле врага.
    fn spot(&self) -> Option<(i32, i32)> {
        let safe = |x: i32, y: i32, t: Tile| {
            let c = self.at(x, y);
            let over = self.at(x, y - 1).t;
            let enemy = (-2..=2).any(|dy| (-2..=2).any(|dx| matches!(self.at(x + dx, y + dy).t, Tile::SnikSnak | Tile::Electron)));
            c.t == t && c.boom == Boom::None && !c.reserved && !enemy
                && !matches!(over, Tile::Zonk | Tile::Infotron | Tile::FloppyOrange)
        };
        let mum = &self.players[0];
        let mut seen = vec![false; self.cells.len()];
        let mut line = std::collections::VecDeque::from([(mum.x, mum.y, 0)]);
        seen[idx(mum.x, mum.y)] = true;
        let mut near = Vec::new();
        while let Some((x, y, d)) = line.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if inside(nx, ny) && !seen[idx(nx, ny)] && matches!(self.at(nx, ny).t, Tile::Empty | Tile::Base) && d < 6 {
                    seen[idx(nx, ny)] = true;
                    near.push((nx, ny));
                    line.push_back((nx, ny, d + 1));
                }
            }
        }
        let any = |t: Tile| near.iter().copied().find(|(x, y)| safe(*x, *y, t));
        any(Tile::Empty).or_else(|| any(Tile::Base)).or_else(|| {
            // Мама замурована: ближайшее свободное место на всём поле.
            let all = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
            all.filter(|(x, y)| safe(*x, *y, Tile::Empty)).min_by_key(|(x, y)| (x - mum.x).abs() + (y - mum.y).abs())
        })
    }

    /// Игроку досталось: маму взрывает, гость просто пропадает.
    fn hurt(&mut self, p: usize) {
        if p == 0 {
            // На полушаге рвёт и там, куда шёл, и там, откуда: взрыв старой клетки сам его уже не достанет.
            let (x, y) = (self.players[0].x, self.players[0].y);
            self.kill_mum();
            self.explode(x, y, false);
        } else {
            self.poof();
        }
    }

    // -------------------------------------------------- камни и враги

    fn world(&mut self) {
        for y in (0..H).rev() {
            for x in 0..W {
                let c = self.at(x, y);
                if !c.body || c.reserved {
                    continue;
                }
                match c.t {
                    _ if c.motion == Motion::Push => {
                        let m = self.m(x, y);
                        m.step += 1;
                        if m.step >= 8 {
                            (m.motion, m.step) = (Motion::Idle, 0);
                        }
                    }
                    Tile::SnikSnak | Tile::Electron if !self.freeze_enemies => self.enemy(x, y),
                    Tile::Zonk | Tile::Infotron | Tile::FloppyOrange => {
                        self.stone(x, y);
                        let c = self.at(x, y);
                        if c.body && c.motion == Motion::Idle {
                            if self.at(x, y + 1).body && y + 1 < H {
                                self.m(x, y).kinetic = false;
                            }
                        } else {
                            self.players.iter_mut().for_each(|p| p.idle = 0);
                        }
                    }
                    _ => {}
                }
                if self.status != GameStatus::Playing {
                    return;
                }
            }
        }
        self.cells.iter_mut().for_each(|c| c.block = false);
    }

    fn begin(&mut self, x: i32, y: i32, motion: Motion, dir: Direction, step: i8) {
        let c = self.m(x, y);
        (c.motion, c.dir, c.step, c.kinetic) = (motion, dir, step, true);
    }

    fn hold(&mut self, x: i32, y: i32, t: Tile) {
        let c = self.m(x, y);
        (c.t, c.body, c.reserved) = (t, false, true);
    }

    fn stone(&mut self, x: i32, y: i32) {
        let c = self.at(x, y);
        match c.motion {
            Motion::Move if c.step < 2 => self.m(x, y).step += 1,
            Motion::Move => self.arrive(x, y, false),
            Motion::Roll if c.moved => self.m(x, y).moved = false,
            Motion::Roll if c.step < 6 => self.m(x, y).step += 1,
            Motion::Roll => self.arrive(x, y, true),
            _ if c.t == Tile::FloppyOrange => self.orange(x, y),
            _ if c.t == Tile::Zonk && self.freeze_zonks => {}
            _ if y + 1 < H => self.loose(x, y),
            _ => {}
        }
    }

    fn orange(&mut self, x: i32, y: i32) {
        let c = self.at(x, y);
        let under = self.at(x, y + 1);
        if c.kinetic && !under.free() && under.boom == Boom::None {
            self.explode(x, y, false);
            if under.t == Tile::Electron {
                self.explode(x, y + 1, true);
            }
        } else if y + 1 < H && !under.reserved && !under.lock {
            if under.free() && under.grace == 0 {
                self.begin(x, y, Motion::Move, Direction::Down, 0);
                self.hold(x, y + 1, Tile::FloppyOrange);
                self.events.push(LiveEvent::OrangeFell { x, y });
            } else if under.grace > 0 {
                self.m(x, y + 1).lock = true;
            }
        }
    }

    /// Камень или инфотрон лежит: не пора ли ему упасть или скатиться?
    fn loose(&mut self, x: i32, y: i32) {
        let c = self.at(x, y);
        let under = self.at(x, y + 1);
        if c.kinetic && under.reserved && !under.body && matches!(under.t, Tile::SnikSnak | Tile::Electron) {
            self.explode(x, y + 1, under.t == Tile::Electron);
            return;
        }
        if under.free() && !under.reserved && !under.block && self.who(x, y + 1).is_none() {
            self.begin(x, y, Motion::Move, Direction::Down, 0);
            self.hold(x, y + 1, c.t);
            return;
        }
        // Нижний уже почти скатился — верхний идёт следом, не дожидаясь.
        if under.body && under.motion == Motion::Roll && under.step == 4 {
            self.begin(x, y, Motion::Move, Direction::Down, 0);
            self.m(x, y + 1).cascade = true;
            return;
        }
        if !under.round_and_still() || under.reserved {
            return;
        }
        for d in [Direction::Left, Direction::Right] {
            if self.stack_can_roll(x, y, d) {
                let tx = x + delta(d).0;
                let top = self.at(x, y - 1).t;
                self.roll(x, y, d, 0);
                self.roll(x, y - 1, d, -1);
                self.hold(tx, y, top);
                // Верхний отстаёт на тик.
                self.m(x, y - 1).moved = true;
                return;
            }
        }
        for d in [Direction::Left, Direction::Right] {
            let tx = x + delta(d).0;
            if self.side_free(tx, y) && self.side_free(tx, y + 1) && !self.at(tx, y).cascade && !self.orange_flies(tx, y + 2) {
                self.roll(x, y, d, 0);
                return;
            }
        }
    }

    fn side_free(&self, x: i32, y: i32) -> bool {
        let c = self.at(x, y);
        c.free() && !c.reserved
    }
    fn orange_flies(&self, x: i32, y: i32) -> bool {
        let c = self.at(x, y);
        c.t == Tile::FloppyOrange && c.kinetic
    }

    fn roll(&mut self, x: i32, y: i32, d: Direction, step: i8) {
        let t = self.at(x, y).t;
        let tx = x + delta(d).0;
        self.begin(x, y, Motion::Roll, d, step);
        self.m(tx, y).reserved = true;
        self.hold(tx, y + 1, t);
        if t == Tile::Infotron {
            self.events.push(LiveEvent::Rolled { x, y });
        }
    }

    /// Два верхних камня столбика съезжают вместе, если с другой стороны их подпирают.
    fn stack_can_roll(&self, x: i32, y: i32, d: Direction) -> bool {
        let top = self.at(x, y - 1);
        let loose = top.body && !top.reserved && top.motion == Motion::Idle
            && (top.t == Tile::Infotron || (top.t == Tile::Zonk && !self.freeze_zonks));
        let dx = delta(d).0;
        let (tx, opp) = (x + dx, x - dx);
        loose
            && y >= 1
            && !self.at(x, y + 2).free()
            && !self.at(tx, y + 2).free()
            && !(self.at(opp, y - 1).free() && self.at(opp, y).free())
            && (-1..=1).all(|k| self.side_free(tx, y + k))
            && !self.orange_flies(tx, y + 2)
            && !self.orange_flies(tx, y + 3)
    }

    /// Предмет доехал до своей клетки.
    fn arrive(&mut self, x: i32, y: i32, rolled: bool) {
        let c = self.at(x, y);
        let (gx, gy) = goal(&c, x, y);
        *self.m(x, y) = Cell { block: true, ..Cell::new(Tile::Empty) };
        if rolled {
            self.free_side(gx, y);
        }
        let g = self.at(gx, gy);
        if g.boom != Boom::None {
            // Клетка успела загореться — предмет сгорает вместе с ней.
            return;
        }
        *self.m(gx, gy) = Cell { kinetic: true, ..Cell::new(c.t) };
        self.landed(gx, gy, c.t, rolled);
    }

    fn landed(&mut self, x: i32, y: i32, t: Tile, rolled: bool) {
        // Зелёная дискета рвётся не сразу, а на следующем тике (см. `orange`): до него её ещё можно столкнуть.
        if t == Tile::FloppyOrange || y + 1 >= H {
            return;
        }
        let under = self.at(x, y + 1);
        let hard = under.t != Tile::Empty && under.boom == Boom::None;
        if t == Tile::Zonk && hard && under.t != Tile::Murphy {
            self.events.push(LiveEvent::Landed { x, y });
        }
        match under.t {
            Tile::FloppyOrange if rolled => self.explode(x, y + 1, false),
            Tile::FloppyOrange => self.m(x, y + 1).fuse = 20,
            Tile::FloppyYellow | Tile::FloppyRed if t == Tile::Infotron => self.m(x, y + 1).fuse = 20,
            Tile::SnikSnak => self.explode(x, y + 1, false),
            Tile::Electron => self.explode(x, y + 1, true),
            Tile::Murphy => match self.standing(x, y + 1) {
                Some(0) => self.kill_mum(),
                Some(_) => self.poof(),
                None => {}
            },
            _ => {}
        }
    }

    fn enemy(&mut self, x: i32, y: i32) {
        let c = self.at(x, y);
        if c.motion == Motion::Move {
            if c.step < 2 {
                self.m(x, y).step += 1;
                return;
            }
            let (gx, gy) = goal(&c, x, y);
            *self.m(x, y) = Cell::new(Tile::Empty);
            if self.at(gx, gy).boom == Boom::None {
                // Клетка выше или правее ещё впереди в этом же обходе: второй раз не ходим.
                let moved = matches!(c.dir, Direction::Up | Direction::Right);
                *self.m(gx, gy) = Cell { facing: c.dir, prev: c.dir, moved, ..Cell::new(c.t) };
            }
            return;
        }
        if c.moved {
            self.m(x, y).moved = false;
            return;
        }
        let open = |d: Direction| {
            let (dx, dy) = delta(d);
            let n = self.at(x + dx, y + dy);
            !n.reserved && !(d == Direction::Up && n.cascade) && (n.free() || self.standing(x + dx, y + dy).is_some())
        };
        let ahead = [c.facing.turn_left(), c.facing].into_iter().find(|d| open(*d));
        let Some(d) = ahead else {
            if let Some(d) = [c.facing.turn_right(), c.facing.opposite()].into_iter().find(|d| open(*d)) {
                self.m(x, y).facing = d;
            }
            return;
        };
        if d != c.prev {
            let turn = match c.turn {
                0 if c.prev != Direction::None && d == c.prev.opposite() => 4,
                0 => 2,
                n => n - 1,
            };
            self.m(x, y).turn = turn;
            if turn > 0 {
                return;
            }
        }
        let (gx, gy) = (x + delta(d).0, y + delta(d).1);
        match self.standing(gx, gy) {
            Some(0) => {
                self.explode(x, y, false);
                self.explode(gx, gy, false);
            }
            Some(_) => self.poof(),
            None => {
                let m = self.m(x, y);
                (m.motion, m.dir, m.step, m.facing, m.turn) = (Motion::Move, d, 0, d, 0);
                self.hold(gx, gy, c.t);
            }
        }
    }

    // -------------------------------------------------- игроки

    fn plant(&mut self, p: usize, cmd: Cmd) {
        let pl = &mut self.players[p];
        let ready = pl.alive && pl.step == 0 && cmd.act && cmd.dir == Direction::None && self.red_disks > 0;
        let (x, y) = (pl.x, pl.y);
        pl.hold = if ready { pl.hold + 1 } else { 0 };
        if pl.hold == 20 {
            pl.hold = 0;
            if self.at(x, y).t != Tile::FloppyRed {
                self.red_disks -= 1;
                *self.m(x, y) = Cell { fuse: 0, ..Cell::new(Tile::FloppyRed) };
                self.events.push(LiveEvent::Planted { x, y });
            }
        }
    }

    fn port_exit(&self, x: i32, y: i32, d: Direction) -> Option<(i32, i32)> {
        let (dx, dy) = delta(d);
        let out = (x + 2 * dx, y + 2 * dy);
        (lets_through(self.at(x + dx, y + dy).t, d) && self.side_free(out.0, out.1)).then_some(out)
    }

    /// Возвращает `true`, если мама поменялась местами с гостем: его ход на этом тике уже сделан.
    fn player(&mut self, p: usize, cmd: Cmd) -> bool {
        if self.players[p].step > 0 {
            self.advance(p);
            return false;
        }
        let pl = self.players[p];
        let (x, y) = (pl.x, pl.y);
        let mut held = false;
        if self.gravity {
            if !self.at(x, y + 1).free() {
                self.players[p].latch = false;
            }
            held = matches!(self.at(x, y - 1).t, Tile::PortUp | Tile::SpPortUp | Tile::PortVertical | Tile::PortCross) && y > 0;
            let (dx, dy) = delta(cmd.dir);
            let grabs = !cmd.act
                && (matches!(self.at(x + dx, y + dy).t, Tile::Base | Tile::Bug | Tile::Exit) || self.port_exit(x, y, cmd.dir).is_some());
            if !held && self.side_free(x, y + 1) && (cmd.dir == Direction::None || (self.players[p].latch && !grabs)) {
                self.players[p].latch = true;
                self.walk(p, Direction::Down, (x, y + 1), Act::Walk);
                self.events.push(LiveEvent::Fell { x, y });
                return false;
            }
        } else {
            self.players[p].latch = false;
        }
        if cmd.dir == Direction::None {
            self.players[p].idle += 1;
            return false;
        }
        self.players[p].idle = 0;
        self.players[p].look = cmd.dir;
        if cmd.act {
            self.snap(p, cmd.dir);
            return false;
        }
        self.go(p, cmd.dir, held)
    }

    fn snap(&mut self, p: usize, d: Direction) {
        let (x, y) = (self.players[p].x + delta(d).0, self.players[p].y + delta(d).1);
        let c = self.at(x, y);
        if c.reserved || c.motion != Motion::Idle {
            return;
        }
        match c.t {
            Tile::Bug if bites(&c) => return self.hurt(p),
            Tile::Base | Tile::Bug => self.events.push(LiveEvent::Ate { x, y }),
            Tile::Infotron => self.collect(x, y),
            Tile::FloppyRed if !self.stands_on(x, y) => {
                self.red_disks += 1;
                self.events.push(LiveEvent::RedDisk { x, y });
            }
            _ => return,
        }
        *self.m(x, y) = Cell::new(Tile::Empty);
    }

    fn collect(&mut self, x: i32, y: i32) {
        let before = self.exit_open();
        self.got += 1;
        self.events.push(LiveEvent::Infotron { x, y });
        if !before && self.exit_open() {
            self.events.push(LiveEvent::ExitOpen);
        }
    }

    fn walk(&mut self, p: usize, d: Direction, to: (i32, i32), act: Act) {
        let pl = &mut self.players[p];
        (pl.act, pl.dir, pl.step, pl.to, pl.idle) = (act, d, 1, to, 0);
        let (x, y) = (pl.x, pl.y);
        self.m(to.0, to.1).reserved = true;
        self.m(x, y).grace = 5;
    }

    fn go(&mut self, p: usize, d: Direction, held: bool) -> bool {
        let (x, y) = (self.players[p].x, self.players[p].y);
        let (dx, dy) = delta(d);
        let (mut tx, mut ty) = (x + dx, y + dy);
        if !inside(tx, ty) {
            // Классический переход через боковой край на соседний ряд.
            (tx, ty) = if tx < 0 && y > 0 { (W - 1, y - 1) } else if tx >= W && y < H - 1 { (0, y + 1) } else { return false };
        }
        if let Some(q) = self.standing(tx, ty) {
            // В узком ходу гость не должен запирать маму: она меняется с ним местами.
            if p == 0 && q == 1 && !self.at(tx, ty).reserved {
                for (i, d, to) in [(0, d, (tx, ty)), (1, d.opposite(), (x, y))] {
                    self.walk(i, d, to, Act::Walk);
                    self.players[i].swap = true;
                }
                self.events.push(LiveEvent::Swapped);
                return true;
            }
            return false;
        }
        let c = self.at(tx, ty);
        if c.reserved || c.motion != Motion::Idle {
            return false;
        }
        match c.boom {
            Boom::Birth => return false,
            Boom::Normal if (500..4500).contains(&c.anim) => {
                self.hurt(p);
                return false;
            }
            Boom::Normal => *self.m(tx, ty) = Cell::new(Tile::Empty),
            Boom::None => {}
        }
        match c.t {
            Tile::Empty | Tile::FloppyRed | Tile::Base | Tile::Bug | Tile::Infotron => {
                if self.gravity && !held && c.t != Tile::Infotron {
                    if self.players[p].latch && matches!(c.t, Tile::Empty | Tile::FloppyRed) && d != Direction::Down {
                        return false;
                    }
                    self.players[p].latch = true;
                }
                if matches!(c.t, Tile::Base | Tile::Bug) {
                    if bites(&c) {
                        self.hurt(p);
                        return false;
                    }
                    self.events.push(LiveEvent::Ate { x: tx, y: ty });
                }
                self.walk(p, d, (tx, ty), Act::Walk);
            }
            Tile::Zonk | Tile::FloppyOrange if dy != 0 => {}
            Tile::Zonk | Tile::FloppyOrange | Tile::FloppyYellow => {
                let (bx, by) = (tx + dx, ty + dy);
                let steady = c.t != Tile::Zonk || self.freeze_zonks || !self.at(tx, ty + 1).free();
                if steady && self.side_free(bx, by) && self.who(bx, by).is_none() {
                    *self.m(bx, by) = Cell { motion: Motion::Push, dir: d, step: 1, fuse: c.fuse, ..Cell::new(c.t) };
                    *self.m(tx, ty) = Cell::new(Tile::Empty);
                    self.walk(p, d, (tx, ty), Act::Push);
                    self.events.push(LiveEvent::Pushed { x: tx, y: ty });
                }
            }
            Tile::Terminal => {
                self.events.push(LiveEvent::Terminal { x: tx, y: ty });
                for i in 0..self.cells.len() as i32 {
                    if self.cells[i as usize].t == Tile::FloppyYellow {
                        self.explode(i % W, i / W, false);
                    }
                }
            }
            // Домой уводит только мама: гость сам уровень не закончит.
            Tile::Exit if p == 0 && self.exit_open() => {
                self.status = GameStatus::Won;
                self.events.push(LiveEvent::Won);
            }
            Tile::SnikSnak => {
                self.hurt(p);
                if p == 0 {
                    self.explode(tx, ty, false);
                }
            }
            Tile::Electron if p == 0 => self.explode(x, y, true),
            Tile::Electron => self.poof(),
            t if lets_through(t, d) => {
                if let Some(out) = self.port_exit(x, y, d) {
                    if let Some(e) = c.port {
                        self.gravity = e.gravity.unwrap_or(self.gravity);
                        self.freeze_zonks = e.freeze_zonks.unwrap_or(self.freeze_zonks);
                        self.freeze_enemies = e.freeze_enemies.unwrap_or(self.freeze_enemies);
                    }
                    self.walk(p, d, out, Act::Port);
                    self.m(out.0, out.1).t = Tile::Murphy;
                    self.events.push(LiveEvent::Port { x: tx, y: ty, special: c.port.is_some() });
                }
            }
            _ => {}
        }
        false
    }

    fn advance(&mut self, p: usize) {
        let pl = self.players[p];
        let (tx, ty) = pl.to;
        let c = self.at(tx, ty);
        if pl.act == Act::Walk && c.t == Tile::Bug && bites(&c) {
            return self.hurt(p);
        }
        if pl.step < if pl.act == Act::Push { 7 } else { 3 } {
            self.players[p].step += 1;
            return;
        }
        let pl = &mut self.players[p];
        let (ox, oy, swap) = (pl.x, pl.y, pl.swap);
        // Камень на лету бьёт того, кто сам под него вошёл; толчок и обмен местами не в счёт.
        let entered = pl.act != Act::Push && !swap;
        (pl.x, pl.y, pl.step, pl.act, pl.swap) = (tx, ty, 0, Act::Idle, false);
        if swap {
            // Клетки остаются занятыми: в покинутую приходит напарник.
            self.m(tx, ty).reserved = false;
        } else {
            self.leave_cell(ox, oy);
            match c.t {
                Tile::Infotron if !c.body => return self.hurt(p),
                Tile::Infotron => self.collect(tx, ty),
                Tile::FloppyRed => {
                    self.red_disks += 1;
                    self.events.push(LiveEvent::RedDisk { x: tx, y: ty });
                }
                _ => {}
            }
            *self.m(tx, ty) = Cell::new(Tile::Murphy);
        }
        let over = self.at(tx, ty - 1);
        let heavy = matches!(over.t, Tile::Zonk | Tile::Infotron) && over.body;
        if entered && heavy && over.kinetic && over.motion == Motion::Idle {
            self.hurt(p);
        }
    }

    // -------------------------------------------------- снимок мира

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(self.cells.len() * 13 + 80);
        for v in [self.got, self.need, self.red_disks, self.tick] {
            o.extend(v.to_le_bytes());
        }
        o.push(bits(&[self.gravity, self.freeze_zonks, self.freeze_enemies]));
        o.push(match self.status { GameStatus::Playing => 0, GameStatus::Won => 1, GameStatus::Dead => 2 });
        for p in &self.players {
            o.push(bits(&[p.joined, p.alive, p.latch, p.swap]));
            o.extend([p.x as u8, p.y as u8, p.to.0 as u8, p.to.1 as u8, p.act as u8, dir_code(p.dir), p.step, dir_code(p.look), p.hold, p.back_in]);
            o.extend(p.idle.to_le_bytes());
        }
        for c in &self.cells {
            o.push(c.t.to_u8());
            o.push(bits(&[c.body, c.reserved, c.lock, c.block, c.cascade, c.kinetic, c.moved]));
            o.push(c.motion as u8 | dir_code(c.dir) << 2 | (c.port.is_some() as u8) << 5);
            o.push(dir_code(c.facing) | dir_code(c.prev) << 3);
            o.extend([c.step as u8, c.turn, c.fuse as u8, c.grace]);
            o.push(c.boom as u8 | bits(&[c.chain_normal, c.chain_birth]) << 2);
            o.extend((c.anim as u16).to_le_bytes());
            let e = c.port.unwrap_or_default();
            o.push(bits(&[e.gravity == Some(true), e.freeze_zonks == Some(true), e.freeze_enemies == Some(true)]));
        }
        o
    }

    pub fn from_bytes(b: &[u8]) -> Option<Live> {
        let mut r = Reader(b);
        let mut head = [0u32; 4];
        for v in &mut head {
            *v = r.u32()?;
        }
        let flags = r.u8()?;
        let status = match r.u8()? { 0 => GameStatus::Playing, 1 => GameStatus::Won, 2 => GameStatus::Dead, _ => return None };
        let mut players = [Player::new(None); 2];
        for p in &mut players {
            let f = r.u8()?;
            (p.joined, p.alive, p.latch, p.swap) = (f & 1 != 0, f & 2 != 0, f & 4 != 0, f & 8 != 0);
            (p.x, p.y) = (r.u8()? as i32, r.u8()? as i32);
            p.to = (r.u8()? as i32, r.u8()? as i32);
            p.act = [Act::Idle, Act::Walk, Act::Push, Act::Port].get(r.u8()? as usize).copied()?;
            p.dir = dir_from(r.u8()?)?;
            p.step = r.u8()?;
            p.look = dir_from(r.u8()?)?;
            (p.hold, p.back_in, p.idle) = (r.u8()?, r.u8()?, r.u32()?);
            if !inside(p.x, p.y) || !inside(p.to.0, p.to.1) || p.step > 7 {
                return None;
            }
        }
        let mut cells = Vec::with_capacity((W * H) as usize);
        for _ in 0..W * H {
            let mut c = Cell::new(Tile::from_u8(r.u8()?));
            let f = r.u8()?;
            (c.body, c.reserved, c.lock, c.block) = (f & 1 != 0, f & 2 != 0, f & 4 != 0, f & 8 != 0);
            (c.cascade, c.kinetic, c.moved) = (f & 16 != 0, f & 32 != 0, f & 64 != 0);
            let m = r.u8()?;
            c.motion = [Motion::Idle, Motion::Move, Motion::Roll, Motion::Push][(m & 3) as usize];
            c.dir = dir_from(m >> 2 & 7)?;
            let d = r.u8()?;
            (c.facing, c.prev) = (dir_from(d & 7)?, dir_from(d >> 3 & 7)?);
            (c.step, c.turn, c.fuse, c.grace) = (r.u8()? as i8, r.u8()?, r.u8()? as i8, r.u8()?);
            let e = r.u8()?;
            c.boom = [Boom::None, Boom::Normal, Boom::Birth].get((e & 3) as usize).copied()?;
            (c.chain_normal, c.chain_birth) = (e & 4 != 0, e & 8 != 0);
            c.anim = u16::from_le_bytes([r.u8()?, r.u8()?]) as i32;
            let e = r.u8()?;
            if m & 32 != 0 {
                c.port = Some(PortEffect { gravity: Some(e & 1 != 0), freeze_zonks: Some(e & 2 != 0), freeze_enemies: Some(e & 4 != 0) });
            }
            if !(-1..=8).contains(&c.step) || (c.motion == Motion::Roll && c.step > 6) {
                return None;
            }
            cells.push(c);
        }
        Some(Live {
            cells,
            players,
            gravity: flags & 1 != 0,
            freeze_zonks: flags & 2 != 0,
            freeze_enemies: flags & 4 != 0,
            got: head[0],
            need: head[1],
            red_disks: head[2],
            tick: head[3],
            status,
            events: Vec::new(),
        })
    }

    pub fn checksum(&self) -> u32 {
        self.to_bytes().iter().fold(0x811c_9dc5, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193))
    }
}

/// Куда приедет движущийся предмет из клетки `(x, y)`.
pub fn goal(c: &Cell, x: i32, y: i32) -> (i32, i32) {
    let (dx, dy) = delta(c.dir);
    if c.motion == Motion::Roll { (x + dx, y + 1) } else { (x + dx, y + dy) }
}

fn bites(c: &Cell) -> bool {
    c.t == Tile::Bug && (27_000..=35_000).contains(&c.anim)
}

fn lets_through(t: Tile, d: Direction) -> bool {
    match t {
        Tile::PortRight | Tile::SpPortRight => d == Direction::Right,
        Tile::PortDown | Tile::SpPortDown => d == Direction::Down,
        Tile::PortLeft | Tile::SpPortLeft => d == Direction::Left,
        Tile::PortUp | Tile::SpPortUp => d == Direction::Up,
        Tile::PortVertical => matches!(d, Direction::Up | Direction::Down),
        Tile::PortHorizontal => matches!(d, Direction::Left | Direction::Right),
        Tile::PortCross => d != Direction::None,
        _ => false,
    }
}

fn bits(v: &[bool]) -> u8 {
    v.iter().enumerate().map(|(i, b)| (*b as u8) << i).sum()
}
fn dir_code(d: Direction) -> u8 {
    match d {
        Direction::None => 0,
        Direction::Up => 1,
        Direction::Down => 2,
        Direction::Left => 3,
        Direction::Right => 4,
    }
}
fn dir_from(v: u8) -> Option<Direction> {
    [Direction::None, Direction::Up, Direction::Down, Direction::Left, Direction::Right].get(v as usize).copied()
}

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let (a, b) = self.0.split_first()?;
        self.0 = b;
        Some(*a)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{LevelPack, LEVEL_BYTE_SIZE};
    use std::path::PathBuf;

    const NO: Cmd = Cmd { dir: Direction::None, act: false };
    fn go(dir: Direction) -> Cmd {
        Cmd { dir, act: false }
    }

    /// Поле из картинки: `#` стена, `O` камень, `*` инфотрон, `.` земля, `@` мама, `E` выход, `S` враг,
    /// `r` красная дискета, `G` зелёная.
    fn field(rows: &[&str]) -> Live {
        let mut rec = [Tile::Wall.to_u8(); LEVEL_BYTE_SIZE];
        rec[1440..].fill(0);
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                rec[y * LEVEL_WIDTH + x] = match ch {
                    ' ' => Tile::Empty,
                    'O' => Tile::Zonk,
                    '*' => Tile::Infotron,
                    '.' => Tile::Base,
                    '@' => Tile::Murphy,
                    'E' => Tile::Exit,
                    'S' => Tile::SnikSnak,
                    'r' => Tile::FloppyRed,
                    'G' => Tile::FloppyOrange,
                    '>' => Tile::PortRight,
                    _ => Tile::Wall,
                }
                .to_u8();
            }
        }
        Live::new(&Level::from_record(1, &rec))
    }

    /// Как поле выглядит, когда всё доехало (предмет в пути считается в старой клетке).
    fn show(w: &Live, x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<String> {
        (y0..=y1)
            .map(|y| {
                (x0..=x1)
                    .map(|x| {
                        let c = w.at(x, y);
                        if c.boom != Boom::None { '%' } else if c.t != Tile::Murphy && !c.body { '_' } else { c.t.ascii_char() }
                    })
                    .collect()
            })
            .collect()
    }

    fn wait(w: &mut Live, n: usize) {
        for _ in 0..n {
            w.step(NO, None);
        }
    }

    /// Все разные расстановки, через которые проходит поле, в покое между движениями.
    fn poses(w: &mut Live, n: usize, area: (i32, i32, i32, i32)) -> Vec<Vec<String>> {
        let mut all = vec![show(w, area.0, area.1, area.2, area.3)];
        for _ in 0..n {
            w.step(NO, None);
            let still = w.cells.iter().all(|c| c.motion == Motion::Idle);
            let now = show(w, area.0, area.1, area.2, area.3);
            if still && all.last() != Some(&now) {
                all.push(now);
            }
        }
        all
    }

    #[test]
    fn three_stones_by_a_wall_fall_as_the_family_remembers() {
        for s in ['O', '*'] {
            let row = |t: &str| t.replace('O', &s.to_string());
            let r: Vec<String> = ["######", "#O   #", "#O   #", "#O   #", "######", "#@####"].iter().map(|t| row(t)).collect();
            let mut w = field(&r.iter().map(|s| s.as_str()).collect::<Vec<_>>());
            let seen = poses(&mut w, 60, (1, 1, 3, 3));
            let want: Vec<Vec<String>> = [["O__", "O__", "O__"], ["___", "_O_", "OO_"], ["___", "___", "OOO"]]
                .iter()
                .map(|p| p.iter().map(|t| row(t)).collect())
                .collect();
            assert_eq!(seen, want);
        }
    }

    #[test]
    fn three_stones_in_the_open_spread_to_both_sides() {
        let mut w = field(&["#######", "#  O  #", "#  O  #", "#  O  #", "#######", "#@#####"]);
        let seen = poses(&mut w, 60, (2, 1, 4, 3));
        assert_eq!(seen[1], ["___", "_O_", "OO_"]);
        assert_eq!(seen.last().unwrap(), &["___", "___", "OOO"]);
    }

    #[test]
    fn a_step_takes_four_ticks_and_a_push_eight() {
        let mut w = field(&["#######", "#@.O  #", "#######"]);
        for _ in 0..3 {
            w.step(go(Direction::Right), None);
            assert_eq!(w.players[0].x, 1);
        }
        w.step(go(Direction::Right), None);
        assert_eq!((w.players[0].x, w.players[0].step), (2, 0));
        for _ in 0..7 {
            w.step(go(Direction::Right), None);
            assert_eq!(w.players[0].x, 2);
        }
        w.step(go(Direction::Right), None);
        assert_eq!(w.players[0].x, 3);
        assert_eq!((w.at(4, 1).t, w.at(4, 1).motion), (Tile::Zonk, Motion::Idle));
    }

    #[test]
    fn a_resting_stone_is_safe_and_a_falling_one_is_not() {
        let mut w = field(&["###", "#O#", "#@#", "###"]);
        wait(&mut w, 50);
        assert_eq!(w.status, GameStatus::Playing);
        let mut w = field(&["###", "#O#", "# #", "#@#", "###"]);
        wait(&mut w, 10);
        assert_eq!(w.status, GameStatus::Dead);
        assert!(w.at(1, 3).boom == Boom::Normal);
    }

    /// Мама идёт по `path` без остановок. Возвращает мир и тик, на котором рвануло.
    fn run(rows: &[&str], path: &[Direction]) -> (Live, Option<u32>) {
        let mut w = field(rows);
        let mut boom = None;
        for d in path {
            for _ in 0..4 {
                w.step(go(*d), None);
                if boom.is_none() && w.events.iter().any(|e| matches!(e, LiveEvent::Blast { .. })) {
                    boom = Some(w.tick);
                }
            }
        }
        (w, boom)
    }

    #[test]
    fn murphy_slips_away_diagonally_from_a_green_disk() {
        use Direction::{Right, Up};
        let (w, boom) = run(&["#####", "#...#", "#.G.#", "#@..#", "#####"], &[Right, Right, Up, Up]);
        // Рвануло, когда последний шаг уже начат: горит покинутая клетка, а мама — в новой.
        assert_eq!(boom, Some(15));
        assert!(w.at(2, 3).boom == Boom::Normal && w.at(3, 2).boom == Boom::Normal);
        assert_eq!((w.status, w.players[0].x, w.players[0].y), (GameStatus::Playing, 3, 1));
        // Кто остался в соседней клетке, того накрывает.
        let mut w = run(&["#####", "#...#", "#.G.#", "#@..#", "#####"], &[Right, Right, Up]).0;
        wait(&mut w, 6);
        assert_eq!(w.status, GameStatus::Dead);
    }

    #[test]
    fn a_green_disk_can_be_pushed_right_after_landing() {
        let rows = ["#####", "#.G.#", "#  @#", "#####"];
        let mut w = field(&rows);
        wait(&mut w, 3);
        assert_eq!(w.at(2, 1).motion, Motion::Move);
        // Стрелка зажата, пока дискета падает: коснулась пола — и тут же поехала.
        for _ in 0..11 {
            w.step(go(Direction::Left), None);
        }
        assert_eq!((w.at(1, 2).t, w.players[0].x), (Tile::FloppyOrange, 2));
        wait(&mut w, 40);
        assert_eq!((w.status, w.at(1, 2).t), (GameStatus::Playing, Tile::FloppyOrange));
        // Никто не толкнул — взрыв через тик после касания.
        let mut w = field(&rows);
        wait(&mut w, 6);
        assert_eq!((w.status, w.at(2, 2).motion), (GameStatus::Playing, Motion::Idle));
        wait(&mut w, 1);
        assert_eq!(w.status, GameStatus::Dead);
    }

    #[test]
    fn murphy_slips_away_diagonally_when_a_stone_hits_an_enemy() {
        use Direction::{Right, Up};
        let (w, boom) = run(&["#####", "#.O.#", "#.@.#", "#. .#", "#.S.#", "#####"], &[Right, Up]);
        assert_eq!(boom, Some(8));
        assert!(w.at(2, 3).boom == Boom::Normal && w.at(3, 2).boom == Boom::Normal);
        assert_eq!((w.status, w.players[0].x, w.players[0].y), (GameStatus::Playing, 3, 1));
    }

    #[test]
    fn stepping_into_a_blast_is_still_deadly() {
        use Direction::Right;
        // Дискета падает рядом, а мама шагает навстречу: взрыв накрывает клетку, в которую она идёт.
        let mut w = field(&["######", "#.G .#", "#.  @#", "#.####", "######"]);
        wait(&mut w, 5);
        for _ in 0..3 {
            w.step(go(Direction::Left), None);
        }
        assert_eq!(w.status, GameStatus::Dead);
        // Искрящий баг ловит на полушаге даже через край поля.
        let mut w = field(&["#####", "#@..#", "#####"]);
        w.step(go(Right), None);
        *w.m(2, 1) = Cell { anim: 28_000, reserved: true, ..Cell::new(Tile::Bug) };
        w.step(go(Right), None);
        assert_eq!(w.status, GameStatus::Dead);
    }

    #[test]
    fn the_exit_opens_only_when_everything_is_collected() {
        let mut w = field(&["######", "#@E* #", "#...##", "######"]);
        w.step(go(Direction::Right), None);
        assert_eq!(w.status, GameStatus::Playing);
        for d in [Direction::Down, Direction::Right, Direction::Right, Direction::Up, Direction::Left] {
            for _ in 0..4 {
                w.step(go(d), None);
            }
        }
        assert_eq!((w.got, w.status), (1, GameStatus::Won));
    }

    #[test]
    fn a_blast_clears_everything_but_walls_in_half_a_second() {
        let mut w = field(&["#####", "#...#", "#.S@#", "#...#", "#####"]);
        w.step(go(Direction::Left), None);
        assert_eq!(w.status, GameStatus::Dead);
        wait(&mut w, 16);
        assert!((1..4).all(|y| (1..4).all(|x| w.at(x, y).free())));
        assert_eq!(w.at(0, 0).t, Tile::Wall);
    }

    #[test]
    fn the_guest_joins_fails_harmlessly_and_comes_back() {
        let mut w = field(&["########", "#@     #", "########", "# S    #", "########"]);
        w.step(NO, Some(NO));
        assert!(w.players[1].alive && w.players[1].y == 1);
        // Гость идёт прямо на врага в соседнем ходу: ставим его туда руками.
        let (gx, gy) = (w.players[1].x, w.players[1].y);
        *w.m(gx, gy) = Cell::new(Tile::Empty);
        (w.players[1].x, w.players[1].y) = (5, 3);
        *w.m(5, 3) = Cell::new(Tile::Murphy);
        let mut poofs = 0;
        for _ in 0..200 {
            w.step(NO, Some(go(Direction::Left)));
            poofs += w.events.iter().filter(|e| matches!(e, LiveEvent::Poof { .. })).count();
            assert_eq!(w.status, GameStatus::Playing);
            assert!(w.cells.iter().all(|c| c.boom == Boom::None));
        }
        assert!(poofs == 1 && w.players[1].alive && w.players[1].y == 1);
        w.step(NO, None);
        assert!(!w.players[1].joined);
        assert_eq!(w.cells.iter().filter(|c| c.t == Tile::Murphy).count(), 1);
    }

    #[test]
    fn mum_swaps_places_with_the_guest_in_a_narrow_tunnel() {
        let mut w = field(&["######", "#@   #", "######"]);
        w.step(NO, Some(NO));
        for _ in 0..4 {
            w.step(go(Direction::Right), Some(NO));
        }
        assert_eq!((w.players[0].x, w.players[1].x), (2, 1));
        for _ in 0..4 {
            w.step(NO, Some(go(Direction::Right)));
        }
        assert_eq!((w.players[0].x, w.players[1].x), (2, 1), "гость маму не сдвигает");
        assert_eq!(w.cells.iter().filter(|c| c.t == Tile::Murphy).count(), 2);
    }

    #[test]
    fn a_planted_disk_waits_for_murphy_to_leave() {
        let mut w = field(&["########", "#@r    #", "########"]);
        for _ in 0..8 {
            w.step(go(Direction::Right), None);
        }
        assert_eq!(w.red_disks, 1);
        for _ in 0..60 {
            w.step(Cmd { dir: Direction::None, act: true }, None);
        }
        assert_eq!((w.red_disks, w.at(3, 1).t, w.at(3, 1).fuse), (0, Tile::FloppyRed, 0));
        for _ in 0..12 {
            w.step(go(Direction::Right), None);
        }
        wait(&mut w, 25);
        assert_eq!(w.status, GameStatus::Playing);
        assert!(w.at(3, 1).free() || w.at(3, 1).boom == Boom::Normal);
    }

    /// Двое тычут куда попало на всех настоящих уровнях: мир не ломается, а копия, которая
    /// получила снимок на полпути, идёт точь-в-точь так же.
    #[test]
    fn two_random_players_on_every_real_level_stay_in_step() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ethalon").join("Levels");
        let Ok(files) = std::fs::read_dir(&dir) else { return };
        let mut levels = 0;
        for f in files.flatten() {
            let Ok(pack) = LevelPack::from_file(f.path()) else { continue };
            for level in pack.levels.iter().filter(|l| l.find_murphy().is_some()) {
                levels += 1;
                let mut r = level.index as u32 * 7919 + 1;
                let mut roll = move || {
                    r ^= r << 13;
                    r ^= r >> 17;
                    r ^= r << 5;
                    r
                };
                let (mut a, mut b) = (NO, NO);
                let mut w = Live::new(level);
                let mut copy = None;
                for t in 0..700u32 {
                    if t % 5 == 0 {
                        a = Cmd { dir: dir_from((roll() % 5) as u8).unwrap(), act: roll() % 6 == 0 };
                        b = Cmd { dir: dir_from((roll() % 5) as u8).unwrap(), act: roll() % 6 == 0 };
                    }
                    let guest = (t > 40 && t % 300 < 280).then_some(b);
                    w.step(a, guest);
                    if t == 350 {
                        copy = Live::from_bytes(&w.to_bytes());
                    } else if let Some(c) = &mut copy {
                        c.step(a, guest);
                    }
                    let alive = w.players.iter().filter(|p| p.alive).count();
                    let marks = w.cells.iter().filter(|c| c.t == Tile::Murphy).count();
                    assert!(marks <= alive * 2, "{} «{}», тик {t}: лишние следы игроков", level.index, level.title);
                    // У каждой ждущей клетки есть тот, кто в неё едет.
                    for y in 0..H {
                        for x in 0..W {
                            let c = w.at(x, y);
                            if !c.body && !matches!(c.t, Tile::Empty | Tile::Murphy) {
                                assert!(w.incoming(x, y).is_some(), "{} «{}», тик {t}: призрак {:?} в {x},{y}", level.index, level.title, c.t);
                            }
                        }
                    }
                }
                let mut c = copy.unwrap();
                c.events = w.events.clone();
                assert!(c == w, "{} «{}»: копия разошлась", level.index, level.title);
            }
        }
        println!("проверено уровней: {levels}");
        assert!(levels > 100);
    }
}
