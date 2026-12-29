//! Мир игры: сетка, правила одного тика, события.
//!
//! Главная идея устройства: предмет, который начал двигаться, сразу занимает новую клетку, а старая
//! на время движения становится `Leaving` («отсюда только что ушли»). Поэтому никаких «броней» нет,
//! и взрыв посреди движения не может оставить на поле клетку-призрак.
//!
//! Внутри только целые числа: одинаковые входы дают одинаковый мир на любом компьютере.

use crate::level::Level;

/// Тиков в секунду при обычной скорости.
pub const TICK_HZ: u32 = 40;
pub const STEP: u8 = 5;
pub const PUSH: u8 = 8;
const FALL: u8 = 5;
const ROLL: u8 = 6;
const ENEMY: u8 = 9;
const TURN: u8 = 4;
const HOLE: u8 = 18;
const RISE: u8 = 10;
const FUSE: u8 = 64;
pub const BLAST: u8 = 14;
const CHAIN: u8 = 4;
const STUN: u8 = 120;
const RESPAWN: u8 = 80;
const THROW_COOLDOWN: u8 = 16;
const THROW_RANGE: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Dir {
    Up = 0,
    Right = 1,
    Down = 2,
    Left = 3,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];

    pub fn from_u8(v: u8) -> Dir {
        Self::ALL[(v & 3) as usize]
    }
    pub fn delta(self) -> (i32, i32) {
        match self {
            Dir::Up => (0, -1),
            Dir::Right => (1, 0),
            Dir::Down => (0, 1),
            Dir::Left => (-1, 0),
        }
    }
    pub fn cw(self) -> Dir {
        Self::from_u8(self as u8 + 1)
    }
    pub fn ccw(self) -> Dir {
        Self::from_u8(self as u8 + 3)
    }
    pub fn back(self) -> Dir {
        Self::from_u8(self as u8 + 2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Tile {
    Empty = 0,
    /// Рыхлый снег: копается.
    Snow,
    /// Валун: падает, скатывается, толкается вбок.
    Rock,
    /// Мандарин: падает и катится, но никого не ушибает.
    Mandarin,
    /// Мёрзлый камень: вечная стена.
    Stone,
    /// Бревно: стена, которую берёт хлопушка.
    Log,
    /// Лёд: с него всё соскальзывает; хлопушка его ломает.
    Ice,
    Exit,
    /// Колючка: ходит вдоль левой стены. `a` — направление.
    Thorn,
    /// Огонёк: ходит вдоль правой стены, под валуном рассыпается мандаринами.
    Spark,
    /// Хлопушка, которую можно подобрать.
    Cracker,
    /// Подожжённая хлопушка (или цепная реакция). `a` — вид взрыва.
    Lit,
    Key,
    Door,
    /// Воздушный шарик: сам поднимается вверх.
    Balloon,
    /// Лаз: входишь в один, выходишь из парного.
    Hole,
    Gift,
    Player,
    Leaving,
    Blast,
}

impl Tile {
    fn from_u8(v: u8) -> Option<Tile> {
        use Tile::*;
        const T: [Tile; 20] = [
            Empty, Snow, Rock, Mandarin, Stone, Log, Ice, Exit, Thorn, Spark, Cracker, Lit, Key,
            Door, Balloon, Hole, Gift, Player, Leaving, Blast,
        ];
        T.get(v as usize).copied()
    }
    /// То, что подбирают, просто войдя в клетку.
    pub fn is_pickup(self) -> bool {
        matches!(self, Tile::Mandarin | Tile::Cracker | Tile::Key | Tile::Gift)
    }
}

/// Нижний слой клетки: плиты и решётки остаются на месте, что бы по ним ни ходило.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Floor {
    None = 0,
    Plate0,
    Plate1,
    Gate0,
    Gate1,
}

impl Floor {
    fn from_u8(v: u8) -> Floor {
        [Floor::None, Floor::Plate0, Floor::Plate1, Floor::Gate0, Floor::Gate1][(v % 5) as usize]
    }
    pub fn plate(self) -> Option<usize> {
        match self {
            Floor::Plate0 => Some(0),
            Floor::Plate1 => Some(1),
            _ => None,
        }
    }
    pub fn gate(self) -> Option<usize> {
        match self {
            Floor::Gate0 => Some(0),
            Floor::Gate1 => Some(1),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub t: Tile,
    /// Смысл зависит от предмета: цвет, направление, номер лаза, поворот валуна, номер игрока.
    pub a: u8,
    /// Откуда пришли: видимая позиция = клетка − (dx, dy)·left/total.
    pub dx: i8,
    pub dy: i8,
    pub left: u8,
    pub total: u8,
    /// Разогнался в падении.
    pub fall: bool,
    /// Фитиль хлопушки или оглушение врага.
    pub timer: u8,
}

pub const EMPTY: Cell = Cell::new(Tile::Empty, 0);

impl Cell {
    pub const fn new(t: Tile, a: u8) -> Cell {
        Cell { t, a, dx: 0, dy: 0, left: 0, total: 0, fall: false, timer: 0 }
    }
}

/// Нажатия одного игрока за тик, упакованные в два байта (они же ходят по сети).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input(pub u16);

impl Input {
    const REACH: u16 = 1 << 3;
    const USE: u16 = 1 << 4;
    const JOIN: u16 = 1 << 5;
    const LEAVE: u16 = 1 << 6;
    const THROW: u16 = 1 << 7;

    pub fn dir(d: Option<Dir>) -> Input {
        Input(d.map_or(0, |d| d as u16 + 1))
    }
    pub fn with(mut self, bit: u16, on: bool) -> Input {
        if on {
            self.0 |= bit;
        }
        self
    }
    /// Дотянуться: копнуть или взять соседнюю клетку, не сходя с места.
    pub fn reach(self, on: bool) -> Input {
        self.with(Self::REACH, on)
    }
    pub fn use_cracker(self, on: bool) -> Input {
        self.with(Self::USE, on)
    }
    pub fn join(self, on: bool) -> Input {
        self.with(Self::JOIN, on)
    }
    pub fn leave(self, on: bool) -> Input {
        self.with(Self::LEAVE, on)
    }
    pub fn throw(self, on: bool) -> Input {
        self.with(Self::THROW, on)
    }
    /// Эмоция 1..=7, 0 — нет.
    pub fn emote(self, code: u8) -> Input {
        Input(self.0 | ((code as u16 & 7) << 8))
    }
    pub fn get_dir(self) -> Option<Dir> {
        match self.0 & 7 {
            v @ 1..=4 => Some(Dir::from_u8(v as u8 - 1)),
            _ => None,
        }
    }
    fn has(self, bit: u16) -> bool {
        self.0 & bit != 0
    }
    pub fn get_emote(self) -> u8 {
        ((self.0 >> 8) & 7) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Act {
    Idle = 0,
    Walk,
    Push,
    Reach,
    Hole,
    Dead,
    Home,
}

impl Act {
    fn from_u8(v: u8) -> Act {
        [Act::Idle, Act::Walk, Act::Push, Act::Reach, Act::Hole, Act::Dead, Act::Home]
            [(v % 7) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    /// Участвует в игре (второй игрок может приходить и уходить).
    pub joined: bool,
    /// Стоит на поле (не ждёт возвращения).
    pub alive: bool,
    pub x: i32,
    pub y: i32,
    pub face: Dir,
    /// Последний взгляд влево/вправо — чтобы барсук не «перещёлкивался», идя вверх.
    pub mirror: bool,
    pub act: Act,
    pub dx: i8,
    pub dy: i8,
    pub left: u8,
    pub total: u8,
    /// Лаз, в который вошли, и лаз, из которого выходим.
    pub hole_in: (i32, i32),
    pub hole_out: (i32, i32),
    pub respawn: u8,
    pub cooldown: u8,
    /// Осыпан снегом после попадания снежка.
    pub snowed: u8,
    pub idle: u16,
    use_held: bool,
}

impl Player {
    fn away() -> Player {
        Player {
            joined: false,
            alive: false,
            x: 0,
            y: 0,
            face: Dir::Down,
            mirror: false,
            act: Act::Idle,
            dx: 0,
            dy: 0,
            left: 0,
            total: 0,
            hole_in: (0, 0),
            hole_out: (0, 0),
            respawn: 0,
            cooldown: 0,
            snowed: 0,
            idle: 0,
            use_held: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Playing,
    Won,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Step { p: u8 },
    Dig { x: i32, y: i32 },
    Mandarin { p: u8, x: i32, y: i32 },
    Gift { x: i32, y: i32 },
    Key { c: u8, x: i32, y: i32 },
    Door { c: u8, x: i32, y: i32 },
    Cracker { x: i32, y: i32 },
    CrackerLit { x: i32, y: i32 },
    Push { x: i32, y: i32 },
    Land { x: i32, y: i32 },
    SoftLand { x: i32, y: i32 },
    Blast { x: i32, y: i32, sweet: bool },
    Pop { x: i32, y: i32 },
    HoleIn { x: i32, y: i32 },
    Plate { c: u8, down: bool },
    ExitOpen { x: i32, y: i32 },
    Snowball { p: u8, from: (i32, i32), to: (i32, i32), hit: bool },
    Emote { p: u8, code: u8 },
    Joined { p: u8, x: i32, y: i32 },
    Left { p: u8, x: i32, y: i32 },
    Poof { p: u8, x: i32, y: i32 },
    NeedMore,
    WaitForMum,
    Won,
    Lost,
}

#[derive(Clone, Debug)]
pub struct World {
    pub w: i32,
    pub h: i32,
    pub cells: Vec<Cell>,
    pub floor: Vec<Floor>,
    pub players: [Player; 2],
    pub tick: u32,
    pub steps: u32,
    pub need: u16,
    pub got: u16,
    pub total: u16,
    pub gift: bool,
    pub has_gift: bool,
    pub crackers: u16,
    pub keys: [u8; 2],
    pub gates: [bool; 2],
    pub exit_open: bool,
    pub status: Status,
    pub events: Vec<Event>,
}

impl World {
    pub fn new(level: &Level) -> World {
        let mut cells = level.cells.clone();
        let mut mum = Player::away();
        for (i, c) in cells.iter_mut().enumerate() {
            if c.t == Tile::Player {
                mum.x = i as i32 % level.w;
                mum.y = i as i32 / level.w;
                mum.joined = true;
                mum.alive = true;
                c.a = 0;
            }
        }
        let count = |t: Tile| cells.iter().filter(|c| c.t == t).count();
        let total = count(Tile::Mandarin) as u16;
        let has_gift = count(Tile::Gift) > 0;
        World {
            w: level.w,
            h: level.h,
            floor: level.floor.clone(),
            players: [mum, Player::away()],
            tick: 0,
            steps: 0,
            need: level.need,
            got: 0,
            total,
            gift: false,
            has_gift,
            crackers: 0,
            keys: [0; 2],
            gates: [false; 2],
            exit_open: level.need == 0,
            status: Status::Playing,
            events: Vec::new(),
            cells,
        }
    }

    pub fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }
    fn i(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }
    /// За краем поля — вечная стена.
    pub fn at(&self, x: i32, y: i32) -> Cell {
        if self.inside(x, y) {
            self.cells[self.i(x, y)]
        } else {
            Cell::new(Tile::Stone, 0)
        }
    }
    pub fn floor_at(&self, x: i32, y: i32) -> Floor {
        if self.inside(x, y) {
            self.floor[self.i(x, y)]
        } else {
            Floor::None
        }
    }
    fn set(&mut self, x: i32, y: i32, c: Cell) {
        if self.inside(x, y) {
            let i = self.i(x, y);
            self.cells[i] = c;
        }
    }
    /// Пустая клетка, в которую можно двигаться (закрытая решётка — нельзя).
    pub fn free(&self, x: i32, y: i32) -> bool {
        self.at(x, y).t == Tile::Empty
            && self.floor_at(x, y).gate().is_none_or(|c| self.gates[c])
    }
    pub fn coop(&self) -> bool {
        self.players[1].joined
    }

    fn shift(&mut self, x: i32, y: i32, dx: i32, dy: i32, total: u8) {
        let mut c = self.at(x, y);
        c.dx = dx as i8;
        c.dy = dy as i8;
        c.left = total;
        c.total = total;
        if matches!(c.t, Tile::Rock | Tile::Mandarin) {
            c.a = (c.a as i32 + dx * 4).rem_euclid(12) as u8;
        }
        self.set(x + dx, y + dy, c);
        self.set(x, y, Cell { left: total, total, ..Cell::new(Tile::Leaving, 0) });
    }

    pub fn step(&mut self, inputs: [Input; 2]) {
        self.events.clear();
        self.tick += 1;
        self.run_timers();
        if self.status == Status::Playing {
            let first = (self.tick & 1) as usize;
            for p in [first, 1 - first] {
                self.step_player(p, inputs[p]);
            }
        } else {
            for p in &mut self.players {
                p.left = p.left.saturating_sub(1);
            }
        }
        self.step_objects();
        self.step_plates();
    }

    fn run_timers(&mut self) {
        for i in 0..self.cells.len() {
            let c = &mut self.cells[i];
            if c.left > 0 {
                c.left -= 1;
                if c.left == 0 {
                    match c.t {
                        Tile::Leaving => *c = EMPTY,
                        Tile::Blast => {
                            *c = if c.a == 1 { Cell::new(Tile::Mandarin, 0) } else { EMPTY };
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- игроки

    fn step_player(&mut self, p: usize, input: Input) {
        if p == 1 {
            if input.has(Input::LEAVE) && self.players[1].joined {
                let pl = self.players[1];
                if pl.alive {
                    self.clear_player_cell(pl.x, pl.y);
                }
                self.players[1] = Player::away();
                self.events.push(Event::Left { p: 1, x: pl.x, y: pl.y });
                return;
            }
            if input.has(Input::JOIN) && !self.players[1].joined {
                self.players[1].joined = true;
                self.players[1].respawn = 1;
            }
            if self.players[1].joined && !self.players[1].alive {
                self.try_respawn();
                return;
            }
        }
        let pl = &mut self.players[p];
        if !pl.joined || !pl.alive || pl.act == Act::Home {
            return;
        }
        pl.cooldown = pl.cooldown.saturating_sub(1);
        pl.snowed = pl.snowed.saturating_sub(1);
        if input.get_emote() != 0 {
            self.events.push(Event::Emote { p: p as u8, code: input.get_emote() });
        }
        let pl = &mut self.players[p];
        if pl.left > 0 {
            pl.left -= 1;
            if pl.left > 0 {
                return;
            }
        }
        let use_now = input.has(Input::USE);
        let use_pressed = use_now && !pl.use_held;
        pl.use_held = use_now;

        if input.has(Input::THROW) && pl.cooldown == 0 && self.coop() {
            self.throw_snowball(p);
        }
        if use_pressed {
            self.light_cracker(p);
        }
        let pl = &mut self.players[p];
        let Some(d) = input.get_dir() else {
            pl.act = Act::Idle;
            pl.idle = pl.idle.saturating_add(1);
            return;
        };
        pl.idle = 0;
        pl.face = d;
        match d {
            Dir::Left => pl.mirror = true,
            Dir::Right => pl.mirror = false,
            _ => {}
        }
        if input.has(Input::REACH) {
            self.reach(p, d);
        } else {
            self.walk(p, d);
        }
    }

    fn clear_player_cell(&mut self, x: i32, y: i32) {
        if self.at(x, y).t == Tile::Player {
            self.set(x, y, EMPTY);
        }
    }

    /// Второй игрок появляется в ближайшей к маме безопасной клетке.
    fn try_respawn(&mut self) {
        if self.players[1].respawn > 1 {
            self.players[1].respawn -= 1;
            return;
        }
        let (mx, my) = (self.players[0].x, self.players[0].y);
        let mut seen = vec![false; self.cells.len()];
        let mut queue = std::collections::VecDeque::from([(mx, my)]);
        seen[self.i(mx, my)] = true;
        let mut spare = None;
        while let Some((x, y)) = queue.pop_front() {
            for d in Dir::ALL {
                let (dx, dy) = d.delta();
                let (nx, ny) = (x + dx, y + dy);
                if !self.inside(nx, ny) || seen[self.i(nx, ny)] {
                    continue;
                }
                seen[self.i(nx, ny)] = true;
                let empty = self.free(nx, ny) && self.floor_at(nx, ny) == Floor::None;
                let snow = self.at(nx, ny).t == Tile::Snow;
                if !empty && !snow {
                    continue;
                }
                let above = self.at(nx, ny - 1).t;
                if !matches!(above, Tile::Rock | Tile::Mandarin | Tile::Leaving) {
                    if empty {
                        self.place_guest(nx, ny);
                        return;
                    }
                    spare.get_or_insert((nx, ny));
                }
                queue.push_back((nx, ny));
            }
        }
        if let Some((x, y)) = spare {
            self.place_guest(x, y);
        }
    }

    fn place_guest(&mut self, x: i32, y: i32) {
        self.set(x, y, Cell::new(Tile::Player, 1));
        self.players[1] = Player { joined: true, alive: true, x, y, ..Player::away() };
        self.events.push(Event::Joined { p: 1, x, y });
    }

    fn pick_up(&mut self, p: usize, x: i32, y: i32) {
        let c = self.at(x, y);
        match c.t {
            Tile::Snow => self.events.push(Event::Dig { x, y }),
            Tile::Mandarin => {
                self.got += 1;
                self.events.push(Event::Mandarin { p: p as u8, x, y });
                if self.got >= self.need && !self.exit_open {
                    self.exit_open = true;
                    let i = self.cells.iter().position(|c| c.t == Tile::Exit).unwrap_or(0) as i32;
                    self.events.push(Event::ExitOpen { x: i % self.w, y: i / self.w });
                }
            }
            Tile::Gift => {
                self.gift = true;
                self.events.push(Event::Gift { x, y });
            }
            Tile::Key => {
                self.keys[(c.a & 1) as usize] += 1;
                self.events.push(Event::Key { c: c.a, x, y });
            }
            Tile::Cracker => {
                self.crackers += 1;
                self.events.push(Event::Cracker { x, y });
            }
            _ => {}
        }
    }

    fn reach(&mut self, p: usize, d: Dir) {
        let (dx, dy) = d.delta();
        let (x, y) = (self.players[p].x + dx, self.players[p].y + dy);
        let c = self.at(x, y);
        if c.left == 0 && (c.t == Tile::Snow || c.t.is_pickup()) {
            self.pick_up(p, x, y);
            self.set(x, y, EMPTY);
            let pl = &mut self.players[p];
            pl.act = Act::Reach;
            (pl.dx, pl.dy, pl.left, pl.total) = (0, 0, STEP, STEP);
        } else {
            self.players[p].act = Act::Idle;
        }
    }

    fn begin_walk(&mut self, p: usize, dx: i32, dy: i32, total: u8, act: Act) {
        let (x, y) = (self.players[p].x, self.players[p].y);
        self.shift(x, y, dx, dy, total);
        let pl = &mut self.players[p];
        pl.x += dx;
        pl.y += dy;
        (pl.dx, pl.dy, pl.left, pl.total, pl.act) = (dx as i8, dy as i8, total, total, act);
        if p == 0 {
            self.steps += 1;
        }
        self.events.push(Event::Step { p: p as u8 });
    }

    fn walk(&mut self, p: usize, d: Dir) {
        let (dx, dy) = d.delta();
        let (x, y) = (self.players[p].x, self.players[p].y);
        let (nx, ny) = (x + dx, y + dy);
        let c = self.at(nx, ny);
        self.players[p].act = Act::Idle;
        if c.left > 0 && c.t != Tile::Player {
            return;
        }
        match c.t {
            Tile::Empty => {
                if self.free(nx, ny) {
                    self.begin_walk(p, dx, dy, STEP, Act::Walk);
                }
            }
            Tile::Snow | Tile::Mandarin | Tile::Gift | Tile::Key | Tile::Cracker => {
                self.pick_up(p, nx, ny);
                self.begin_walk(p, dx, dy, STEP, Act::Walk);
            }
            Tile::Door => {
                let k = (c.a & 1) as usize;
                if self.keys[k] > 0 {
                    self.keys[k] -= 1;
                    self.events.push(Event::Door { c: c.a, x: nx, y: ny });
                    self.begin_walk(p, dx, dy, STEP, Act::Walk);
                }
            }
            Tile::Exit => {
                if !self.exit_open {
                    if self.players[p].cooldown == 0 {
                        self.players[p].cooldown = 40;
                        self.events.push(Event::NeedMore);
                    }
                } else if p == 0 {
                    self.set(x, y, Cell { left: STEP, total: STEP, ..Cell::new(Tile::Leaving, 0) });
                    let pl = &mut self.players[0];
                    (pl.x, pl.y, pl.act) = (nx, ny, Act::Home);
                    (pl.dx, pl.dy, pl.left, pl.total) = (dx as i8, dy as i8, STEP, STEP);
                    self.status = Status::Won;
                    self.events.push(Event::Won);
                } else if self.players[p].cooldown == 0 {
                    self.players[p].cooldown = 40;
                    self.events.push(Event::WaitForMum);
                }
            }
            Tile::Rock | Tile::Balloon => {
                let supported = c.t == Tile::Balloon || !self.free(nx, ny + 1);
                if dy == 0 && !c.fall && supported && self.free(nx + dx, ny) {
                    self.shift(nx, ny, dx, 0, PUSH);
                    self.begin_walk(p, dx, 0, PUSH, Act::Push);
                    self.events.push(Event::Push { x: nx, y: ny });
                }
            }
            Tile::Hole => self.enter_hole(p, d, (nx, ny), c.a),
            Tile::Thorn | Tile::Spark => {
                if c.timer == 0 {
                    self.kill(p);
                }
            }
            Tile::Player => self.swap(p, d),
            _ => {}
        }
    }

    /// Барсуки не застревают друг об друга в узком ходу: они меняются местами.
    fn swap(&mut self, p: usize, d: Dir) {
        let q = 1 - p;
        let other = self.players[q];
        if !other.alive || other.left > 0 {
            return;
        }
        let (dx, dy) = d.delta();
        let me = self.players[p];
        for (who, x, y, sx, sy) in [(p, other.x, other.y, dx, dy), (q, me.x, me.y, -dx, -dy)] {
            let pl = &mut self.players[who];
            (pl.x, pl.y) = (x, y);
            (pl.dx, pl.dy, pl.left, pl.total) = (sx as i8, sy as i8, STEP, STEP);
            pl.act = Act::Walk;
            let mut c = Cell::new(Tile::Player, who as u8);
            (c.dx, c.dy, c.left, c.total) = (sx as i8, sy as i8, STEP, STEP);
            self.set(x, y, c);
        }
        self.events.push(Event::Step { p: p as u8 });
    }

    /// Куда выйдет игрок, войдя в лаз `from` в направлении `d`.
    pub fn hole_exit(&self, d: Dir, from: (i32, i32), n: u8) -> Option<((i32, i32), Dir)> {
        let i = self.cells.iter().enumerate().position(|(i, c)| {
            c.t == Tile::Hole && c.a == n && i != self.i(from.0, from.1)
        })? as i32;
        let (hx, hy) = (i % self.w, i / self.w);
        [d, d.cw(), d.ccw(), d.back()].into_iter().find_map(|o| {
            let (dx, dy) = o.delta();
            let (x, y) = (hx + dx, hy + dy);
            let c = self.at(x, y);
            let ok = self.free(x, y) || (c.left == 0 && (c.t == Tile::Snow || c.t.is_pickup()));
            ok.then_some(((hx, hy), o))
        })
    }

    fn enter_hole(&mut self, p: usize, d: Dir, hole: (i32, i32), n: u8) {
        let Some((out, o)) = self.hole_exit(d, hole, n) else { return };
        let (dx, dy) = o.delta();
        let (x, y) = (out.0 + dx, out.1 + dy);
        self.pick_up(p, x, y);
        let (px, py) = (self.players[p].x, self.players[p].y);
        self.set(px, py, Cell { left: STEP, total: STEP, ..Cell::new(Tile::Leaving, 0) });
        let mut c = Cell::new(Tile::Player, p as u8);
        (c.left, c.total) = (HOLE, HOLE);
        self.set(x, y, c);
        let pl = &mut self.players[p];
        (pl.x, pl.y, pl.act, pl.face) = (x, y, Act::Hole, o);
        // Пока идём к лазу, рисуем шаг из старой клетки; потом — выход из парного лаза.
        let (ix, iy) = d.delta();
        (pl.dx, pl.dy, pl.left, pl.total) = (ix as i8, iy as i8, HOLE, HOLE);
        (pl.hole_in, pl.hole_out) = (hole, out);
        if p == 0 {
            self.steps += 1;
        }
        self.events.push(Event::HoleIn { x: hole.0, y: hole.1 });
    }

    fn light_cracker(&mut self, p: usize) {
        if self.crackers == 0 {
            return;
        }
        let pl = self.players[p];
        let (dx, dy) = pl.face.delta();
        let (x, y) = (pl.x + dx, pl.y + dy);
        if self.free(x, y) || self.at(x, y).t == Tile::Snow {
            self.crackers -= 1;
            self.set(x, y, Cell { timer: FUSE, ..Cell::new(Tile::Lit, 0) });
            self.events.push(Event::CrackerLit { x, y });
        }
    }

    /// Снежок летит до первого препятствия; врага он на три секунды замораживает.
    fn throw_snowball(&mut self, p: usize) {
        let pl = self.players[p];
        let (dx, dy) = pl.face.delta();
        let from = (pl.x, pl.y);
        let (mut x, mut y) = from;
        let mut hit = false;
        for _ in 0..THROW_RANGE {
            x += dx;
            y += dy;
            let c = self.at(x, y);
            match c.t {
                Tile::Thorn | Tile::Spark => {
                    let i = self.i(x, y);
                    self.cells[i].timer = STUN;
                    hit = true;
                }
                Tile::Player => {
                    self.players[(c.a & 1) as usize].snowed = 100;
                    hit = true;
                }
                Tile::Empty if self.free(x, y) => continue,
                Tile::Leaving => continue,
                _ => {}
            }
            break;
        }
        self.players[p].cooldown = THROW_COOLDOWN;
        self.events.push(Event::Snowball { p: p as u8, from, to: (x, y), hit });
    }

    fn kill(&mut self, p: usize) {
        let pl = self.players[p];
        if !pl.alive || pl.act == Act::Home || self.status == Status::Won {
            return;
        }
        self.players[p].alive = false;
        self.players[p].act = Act::Dead;
        self.clear_player_cell(pl.x, pl.y);
        if p == 0 {
            self.status = Status::Lost;
            self.events.push(Event::Lost);
            self.blast(pl.x, pl.y, 0);
        } else {
            // Гость не портит маме уровень: просто облачко снега и возвращение через две секунды.
            self.players[1].respawn = RESPAWN;
            self.events.push(Event::Poof { p: 1, x: pl.x, y: pl.y });
        }
    }

    // --------------------------------------------------------------- предметы

    fn step_objects(&mut self) {
        for y in (0..self.h).rev() {
            for x in 0..self.w {
                let c = self.cells[self.i(x, y)];
                match c.t {
                    Tile::Rock | Tile::Mandarin if c.left == 0 => self.step_faller(x, y, c),
                    Tile::Thorn | Tile::Spark => self.step_enemy(x, y, c),
                    Tile::Balloon if c.left == 0 => {
                        if self.free(x, y - 1) {
                            self.shift(x, y, 0, -1, RISE);
                        }
                    }
                    Tile::Lit => {
                        let i = self.i(x, y);
                        self.cells[i].timer = c.timer.saturating_sub(1);
                        if c.timer <= 1 {
                            self.blast(x, y, c.a);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn step_faller(&mut self, x: i32, y: i32, c: Cell) {
        let rock = c.t == Tile::Rock;
        if self.free(x, y + 1) {
            let i = self.i(x, y);
            self.cells[i].fall = true;
            self.shift(x, y, 0, 1, FALL);
            return;
        }
        let below = self.at(x, y + 1);
        if c.fall {
            // Клетка снизу вот-вот освободится — летим дальше, не «приземляясь».
            if matches!(below.t, Tile::Leaving | Tile::Blast) {
                return;
            }
            match below.t {
                Tile::Player => {
                    let p = (below.a & 1) as usize;
                    // Кто пробегает под камнем, успевает проскочить.
                    if self.players[p].left > 0 {
                        return;
                    }
                    if rock {
                        let i = self.i(x, y);
                        self.cells[i].fall = false;
                        self.kill(p);
                    } else {
                        // Мандарин на голову — это просто пойманный мандарин.
                        self.pick_up(p, x, y);
                        self.set(x, y, EMPTY);
                    }
                    return;
                }
                Tile::Thorn if rock => return self.blast(x, y + 1, 0),
                Tile::Spark if rock => return self.blast(x, y + 1, 1),
                Tile::Cracker if rock => return self.blast(x, y + 1, 0),
                Tile::Balloon if rock => {
                    self.set(x, y + 1, EMPTY);
                    self.events.push(Event::Pop { x, y: y + 1 });
                    return;
                }
                _ => {}
            }
            let i = self.i(x, y);
            self.cells[i].fall = false;
            self.events.push(if rock { Event::Land { x, y } } else { Event::SoftLand { x, y } });
            return;
        }
        if below.left == 0 && matches!(below.t, Tile::Rock | Tile::Mandarin | Tile::Ice) {
            for dx in [-1, 1] {
                if self.free(x + dx, y) && self.free(x + dx, y + 1) {
                    self.shift(x, y, dx, 0, ROLL);
                    return;
                }
            }
        }
    }

    fn step_enemy(&mut self, x: i32, y: i32, c: Cell) {
        if c.timer > 0 {
            let i = self.i(x, y);
            self.cells[i].timer -= 1;
            return;
        }
        if c.left > 0 {
            return;
        }
        let d = Dir::from_u8(c.a);
        // Колючка держится левой стены, Огонёк — правой.
        let (hug, other) = if c.t == Tile::Thorn { (d.ccw(), d.cw()) } else { (d.cw(), d.ccw()) };
        for o in [hug, d] {
            let (dx, dy) = o.delta();
            let (nx, ny) = (x + dx, y + dy);
            let n = self.at(nx, ny);
            if n.t == Tile::Player {
                self.kill((n.a & 1) as usize);
                return;
            }
            if self.free(nx, ny) {
                let i = self.i(x, y);
                self.cells[i].a = o as u8;
                self.shift(x, y, dx, dy, ENEMY);
                return;
            }
        }
        let i = self.i(x, y);
        let c = &mut self.cells[i];
        c.a = other as u8;
        (c.dx, c.dy, c.left, c.total) = (0, 0, TURN, TURN);
    }

    fn blast(&mut self, cx: i32, cy: i32, kind: u8) {
        self.events.push(Event::Blast { x: cx, y: cy, sweet: kind == 1 });
        let puff = Cell { left: BLAST, total: BLAST, ..Cell::new(Tile::Blast, kind) };
        self.set(cx, cy, puff);
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                if (x, y) == (cx, cy) || !self.inside(x, y) {
                    continue;
                }
                let c = self.at(x, y);
                match c.t {
                    Tile::Player => self.kill((c.a & 1) as usize),
                    Tile::Thorn | Tile::Cracker => {
                        self.set(x, y, Cell { timer: CHAIN, ..Cell::new(Tile::Lit, 0) });
                    }
                    Tile::Spark => {
                        self.set(x, y, Cell { timer: CHAIN, ..Cell::new(Tile::Lit, 1) });
                    }
                    Tile::Lit => {
                        let i = self.i(x, y);
                        self.cells[i].timer = self.cells[i].timer.min(CHAIN);
                    }
                    Tile::Empty | Tile::Leaving => {
                        // Решётку взрывом не заклинит.
                        if self.floor_at(x, y).gate().is_none() {
                            self.set(x, y, puff);
                        }
                    }
                    Tile::Snow | Tile::Rock | Tile::Log | Tile::Ice | Tile::Balloon => {
                        self.set(x, y, puff);
                    }
                    // Камень, выход, двери, лазы и всё, что нужно собрать, переживают любой взрыв:
                    // уровень нельзя испортить так, чтобы не хватило мандаринов.
                    _ => {}
                }
            }
        }
    }

    fn step_plates(&mut self) {
        let mut down = [false; 2];
        for i in 0..self.floor.len() {
            if let Some(c) = self.floor[i].plate() {
                let t = self.cells[i];
                down[c] |= !matches!(t.t, Tile::Empty | Tile::Leaving | Tile::Blast)
                    && t.left * 2 <= t.total;
            }
        }
        for c in 0..2 {
            if down[c] != self.gates[c] {
                self.gates[c] = down[c];
                self.events.push(Event::Plate { c: c as u8, down: down[c] });
            }
        }
    }

    /// На поле ничего не движется и ничего не горит (враги не в счёт).
    pub fn settled(&self) -> bool {
        self.players.iter().all(|p| p.left == 0)
            && self.cells.iter().all(|c| {
                matches!(c.t, Tile::Thorn | Tile::Spark)
                    || (c.left == 0 && !c.fall && c.t != Tile::Lit)
            })
    }

    // ------------------------------------------------------- снимки состояния

    /// Полный снимок мира: для отмотки, сети и контрольной суммы.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(2048);
        o.extend([self.w as u8, self.h as u8]);
        o.extend(self.tick.to_le_bytes());
        o.extend(self.steps.to_le_bytes());
        for v in [self.need, self.got, self.total, self.crackers] {
            o.extend(v.to_le_bytes());
        }
        o.extend([self.gift as u8, self.has_gift as u8, self.keys[0], self.keys[1]]);
        o.extend([self.gates[0] as u8, self.gates[1] as u8, self.exit_open as u8]);
        o.push(self.status as u8);
        for p in &self.players {
            o.extend([p.joined as u8, p.alive as u8, p.x as u8, p.y as u8, p.face as u8]);
            o.extend([p.mirror as u8, p.act as u8, p.dx as u8, p.dy as u8, p.left, p.total]);
            o.extend([p.hole_in.0 as u8, p.hole_in.1 as u8, p.hole_out.0 as u8, p.hole_out.1 as u8]);
            o.extend([p.respawn, p.cooldown, p.snowed, p.use_held as u8]);
            o.extend(p.idle.to_le_bytes());
        }
        // Соседние клетки часто одинаковы: пишем «сколько раз» + клетка.
        let raw = |i: usize| {
            let c = self.cells[i];
            [
                c.t as u8, c.a, c.dx as u8, c.dy as u8, c.left, c.total, c.fall as u8, c.timer,
                self.floor[i] as u8,
            ]
        };
        let mut i = 0;
        while i < self.cells.len() {
            let r = raw(i);
            let mut n = 1;
            while n < 255 && i + n < self.cells.len() && raw(i + n) == r {
                n += 1;
            }
            o.push(n as u8);
            o.extend(r);
            i += n;
        }
        o
    }

    pub fn from_bytes(b: &[u8]) -> Option<World> {
        let mut r = Reader { b, at: 0 };
        let (w, h) = (r.u8()? as i32, r.u8()? as i32);
        let tick = r.u32()?;
        let steps = r.u32()?;
        let (need, got, total, crackers) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?);
        let (gift, has_gift) = (r.u8()? != 0, r.u8()? != 0);
        let keys = [r.u8()?, r.u8()?];
        let gates = [r.u8()? != 0, r.u8()? != 0];
        let exit_open = r.u8()? != 0;
        let status = match r.u8()? {
            0 => Status::Playing,
            1 => Status::Won,
            _ => Status::Lost,
        };
        let mut players = [Player::away(); 2];
        for p in &mut players {
            p.joined = r.u8()? != 0;
            p.alive = r.u8()? != 0;
            (p.x, p.y) = (r.u8()? as i32, r.u8()? as i32);
            if p.x >= w || p.y >= h {
                return None;
            }
            p.face = Dir::from_u8(r.u8()?);
            p.mirror = r.u8()? != 0;
            p.act = Act::from_u8(r.u8()?);
            (p.dx, p.dy, p.left, p.total) = (r.u8()? as i8, r.u8()? as i8, r.u8()?, r.u8()?);
            p.hole_in = (r.u8()? as i32, r.u8()? as i32);
            p.hole_out = (r.u8()? as i32, r.u8()? as i32);
            (p.respawn, p.cooldown, p.snowed) = (r.u8()?, r.u8()?, r.u8()?);
            p.use_held = r.u8()? != 0;
            p.idle = r.u16()?;
        }
        let size = (w * h) as usize;
        let mut cells = Vec::with_capacity(size);
        let mut floor = Vec::with_capacity(size);
        while cells.len() < size {
            let n = r.u8()? as usize;
            let c = Cell {
                t: Tile::from_u8(r.u8()?)?,
                a: r.u8()?,
                dx: r.u8()? as i8,
                dy: r.u8()? as i8,
                left: r.u8()?,
                total: r.u8()?,
                fall: r.u8()? != 0,
                timer: r.u8()?,
            };
            let f = Floor::from_u8(r.u8()?);
            if n == 0 || cells.len() + n > size {
                return None;
            }
            cells.extend(std::iter::repeat_n(c, n));
            floor.extend(std::iter::repeat_n(f, n));
        }
        Some(World {
            w, h, cells, floor, players, tick, steps, need, got, total, gift, has_gift, crackers,
            keys, gates, exit_open, status, events: Vec::new(),
        })
    }

    pub fn checksum(&self) -> u32 {
        fnv(&self.to_bytes()) as u32
    }
}

pub fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.at)?;
        self.at += 1;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
    }
}
