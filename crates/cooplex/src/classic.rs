//! Режим WinPlex: все 22 классических набора уровней (2 442 уровня), 16 оригинальных звуков,
//! MIDI-музыка и HD-спрайты WinPlex 2002 вшиты прямо в игру и работают сразу из коробки.
//! При желании файлы в папке `WinPlex` рядом с exe (например, свои `Wav/*.wav` или `Levels/`)
//! по-прежнему имеют приоритет. При включённой пасхалке «Режим барсука» поле рисуется по-барсучьи.

use crate::art::{pose, Art, WinplexArt};
use crate::audio::{Snd, Sounds};
use crate::game::Game;
use crate::save::Save;
use crate::view::{aim, block, hash, ping_color, plain, spr, Draw, Fx, Tex};
use bevy::prelude::*;
use cooplex_core::{Dir, Input};
use std::path::{Path, PathBuf};
use winplex::game::live::{goal, Act, Boom, Cell, Cmd, Live, LiveEvent, Motion, Player};
use winplex::game::{Direction, GameStatus};
use winplex::level::{Level, LevelPack, Tile, LEVEL_HEIGHT, LEVEL_WIDTH};

/// Тиков в секунду при обычной скорости.
pub const HZ: f32 = 1000.0 / winplex::game::live::TICK_MS as f32;
/// Пометка «это мир WinPlex» вместо номера темы в сетевом снимке.
pub const THEME: u8 = 255;

pub struct Collection {
    pub file: String,
    pub title: String,
    pub levels: Vec<Level>,
}

#[derive(Resource, Default)]
pub struct Pack {
    pub collections: Vec<Collection>,
    pub tunes: Vec<PathBuf>,
}

const EMBEDDED_WAVS: &[(&str, &[u8])] = &[
    ("scenemov", include_bytes!("../assets/winplex/sfx/SceneMov.wav")),
    ("explos", include_bytes!("../assets/winplex/sfx/Explos.wav")),
    ("kan", include_bytes!("../assets/winplex/sfx/kan.wav")),
    ("brink", include_bytes!("../assets/winplex/sfx/brink.wav")),
    ("bag", include_bytes!("../assets/winplex/sfx/bag.wav")),
    ("dik", include_bytes!("../assets/winplex/sfx/dik.wav")),
    ("fiit", include_bytes!("../assets/winplex/sfx/fiit.wav")),
    ("priz", include_bytes!("../assets/winplex/sfx/priz.wav")),
    ("mnamna", include_bytes!("../assets/winplex/sfx/mnamna.wav")),
    ("truba", include_bytes!("../assets/winplex/sfx/truba.wav")),
    ("push", include_bytes!("../assets/winplex/sfx/push.wav")),
    ("aa", include_bytes!("../assets/winplex/sfx/aa.wav")),
    ("green", include_bytes!("../assets/winplex/sfx/green.wav")),
    ("finish1", include_bytes!("../assets/winplex/sfx/finish1.wav")),
    ("finish2", include_bytes!("../assets/winplex/sfx/finish2.wav")),
    ("finish3", include_bytes!("../assets/winplex/sfx/finish3.wav")),
];

const EMBEDDED_LEVELS: &[(&str, &[u8])] = &[
    ("levels.dat", include_bytes!("../assets/winplex/levels/levels.dat")),
    ("levels.d01", include_bytes!("../assets/winplex/levels/levels.d01")),
    ("levels.d02", include_bytes!("../assets/winplex/levels/levels.d02")),
    ("levels.d03", include_bytes!("../assets/winplex/levels/levels.d03")),
    ("levels.d04", include_bytes!("../assets/winplex/levels/levels.d04")),
    ("levels.d05", include_bytes!("../assets/winplex/levels/levels.d05")),
    ("levels.d06", include_bytes!("../assets/winplex/levels/levels.d06")),
    ("levels.d07", include_bytes!("../assets/winplex/levels/levels.d07")),
    ("levels.d08", include_bytes!("../assets/winplex/levels/levels.d08")),
    ("levels.d09", include_bytes!("../assets/winplex/levels/levels.d09")),
    ("levels.d10", include_bytes!("../assets/winplex/levels/levels.d10")),
    ("levels.d11", include_bytes!("../assets/winplex/levels/levels.d11")),
    ("levels.d12", include_bytes!("../assets/winplex/levels/levels.d12")),
    ("levels.d77", include_bytes!("../assets/winplex/levels/levels.d77")),
    ("levels.d78", include_bytes!("../assets/winplex/levels/levels.d78")),
    ("levels.d92", include_bytes!("../assets/winplex/levels/levels.d92")),
    ("levels.d93", include_bytes!("../assets/winplex/levels/levels.d93")),
    ("levels.d94", include_bytes!("../assets/winplex/levels/levels.d94")),
    ("levels.d95", include_bytes!("../assets/winplex/levels/levels.d95")),
    ("levels.d96", include_bytes!("../assets/winplex/levels/levels.d96")),
    ("levels.d97", include_bytes!("../assets/winplex/levels/levels.d97")),
    ("levels.d98", include_bytes!("../assets/winplex/levels/levels.d98")),
];

const EMBEDDED_MIDI: &[(&str, &[u8])] = &[
    ("China.mid", include_bytes!("../assets/winplex/music/China.mid")),
    ("Irish.mid", include_bytes!("../assets/winplex/music/Irish.mid")),
];

pub fn folder() -> PathBuf {
    if let Some(p) = std::env::var_os("COOPLEX_WINPLEX") {
        return p.into();
    }
    let exe = std::env::current_exe().ok();
    exe.and_then(|p| p.parent().map(|d| d.join("WinPlex"))).unwrap_or_else(|| "WinPlex".into())
}

pub fn load(mut commands: Commands, mut audio: ResMut<Assets<AudioSource>>, mut sounds: ResMut<Sounds>) {
    let dir = folder();
    // Сначала загружаем все 16 встроенных звуков WinPlex; свой файл в `WinPlex/Wav/` перекроет его.
    for (name, raw) in EMBEDDED_WAVS {
        let own = find_wav_case_insensitive(&dir.join("Wav"), name);
        let bytes = own.as_deref().and_then(crate::audio::repack).or_else(|| crate::audio::repack(raw));
        if let Some(b) = bytes {
            sounds.named.insert((*name).to_string(), audio.add(AudioSource { bytes: b.into() }));
        }
    }
    // Опциональный пользовательский dead.wav.
    if let Some(dead) = find_wav_case_insensitive(&dir.join("Wav"), "dead").as_deref().and_then(crate::audio::repack) {
        sounds.named.insert("dead".to_string(), audio.add(AudioSource { bytes: dead.into() }));
    }
    commands.insert_resource(Pack { collections: collections(&dir), tunes: tunes(&dir) });
}

fn find_wav_case_insensitive(dir: &Path, stem: &str) -> Option<Vec<u8>> {
    let target = format!("{stem}.wav");
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().eq_ignore_ascii_case(&target) {
            return std::fs::read(e.path()).ok();
        }
    }
    None
}

fn clean_title(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .collect::<String>()
        .trim_matches(['-', ' '])
        .to_string()
}

fn pack_title(file: &str) -> String {
    let tail = file.strip_prefix("levels.").unwrap_or(file);
    match tail.strip_prefix('d').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) => format!("Набор {n:02}"),
        None => "Основной набор".into(),
    }
}

fn collections(dir: &Path) -> Vec<Collection> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("Levels"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort_by_key(|p| (p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("dat")), p.clone()));
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for p in files {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !name.starts_with("levels.") {
            continue;
        }
        if let Ok(mut pack) = LevelPack::from_file(&p) {
            for l in &mut pack.levels {
                l.title = clean_title(&l.title);
            }
            seen.insert(name.clone());
            out.push(Collection { title: pack_title(&name), file: name, levels: pack.levels });
        }
    }
    // Вшитые наборы WinPlex всегда доступны без ручного копирования папок.
    for &(file, bytes) in EMBEDDED_LEVELS {
        if seen.contains(file) {
            continue;
        }
        if let Ok(mut pack) = LevelPack::from_bytes(bytes) {
            for l in &mut pack.levels {
                l.title = clean_title(&l.title);
            }
            out.push(Collection { title: pack_title(file), file: file.to_string(), levels: pack.levels });
        }
    }
    // Основной набор всегда первый, остальные по порядку.
    out.sort_by_key(|c| (c.file != "levels.dat", c.file.clone()));
    out
}

/// Плейлист `WinPlex.m3u` → папка `media` → встроенные `China.mid` и `Irish.mid`.
fn tunes(dir: &Path) -> Vec<PathBuf> {
    if std::env::var_os("COOPLEX_DEMO").is_some() {
        return Vec::new();
    }
    let list = std::fs::read(dir.join("WinPlex.m3u")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut v: Vec<PathBuf> = list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| dir.join(l)).collect();
    if v.is_empty() {
        v = std::fs::read_dir(dir.join("media")).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    }
    v.retain(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mid")));
    if !v.is_empty() {
        return v;
    }
    // Выгружаем встроенные China.mid / Irish.mid во временную папку, чтобы системный MIDI Windows мог их играть.
    let cache = std::env::temp_dir().join("winplex_hd_midi");
    if std::fs::create_dir_all(&cache).is_ok() {
        for &(name, data) in EMBEDDED_MIDI {
            let p = cache.join(name);
            if !p.is_file() {
                let _ = std::fs::write(&p, data);
            }
            if p.is_file() {
                v.push(p);
            }
        }
    }
    v
}

// ----------------------------------------------------------------- партия

/// Идущая партия: мир и то, где всё было тиком раньше, чтобы двигаться плавно.
pub struct LiveGame {
    pub w: Live,
    from: Vec<(i16, i16)>,
    was: [Vec2; 2],
    /// Сколько ещё секунд игрок в снегу.
    pub snowed: [f32; 2],
}

fn cmd(i: Input) -> Cmd {
    let dir = match i.get_dir() {
        None => Direction::None,
        Some(Dir::Up) => Direction::Up,
        Some(Dir::Down) => Direction::Down,
        Some(Dir::Left) => Direction::Left,
        Some(Dir::Right) => Direction::Right,
    };
    Cmd { dir, act: i.0 & 0b1_1000 != 0 }
}
fn joins(i: Input) -> bool {
    i.0 & 1 << 5 != 0
}
fn throws(i: Input) -> bool {
    i.0 & 1 << 7 != 0
}
fn delta(d: Direction) -> Vec2 {
    let (x, y) = d.delta();
    Vec2::new(x as f32, y as f32)
}

/// Место игрока в точках.
fn spot(p: &Player) -> Vec2 {
    let speed = match p.act {
        Act::Idle => 0.0,
        Act::Walk => 8.0,
        Act::Push => 4.0,
        Act::Port => 16.0,
    };
    Vec2::new(p.x as f32, p.y as f32) * 32.0 + delta(p.dir) * speed * p.step as f32
}

/// Где предмет клетки `(x, y)` был тиком раньше, относительно этой клетки.
fn came_from(old: &Live, new: &Live, x: i32, y: i32) -> (i32, i32) {
    let (c, o) = (new.at(x, y), old.at(x, y));
    let leaving = |o: &Cell| (o.motion == Motion::Move && o.step >= 2) || (o.motion == Motion::Roll && o.step >= 6);
    let pushed = c.motion == Motion::Push && c.step == 1;
    if o.body && o.t == c.t && !leaving(&o) && !pushed {
        return Live::offset(&o);
    }
    if pushed {
        let (dx, dy) = c.dir.delta();
        return (-dx as i32 * 32, -dy as i32 * 32);
    }
    for dy in -1..=1 {
        for dx in -1..=1 {
            let s = old.at(x + dx, y + dy);
            if s.body && s.t == c.t && leaving(&s) && goal(&s, x + dx, y + dy) == (x, y) {
                let f = Live::offset(&s);
                return (dx * 32 + f.0, dy * 32 + f.1);
            }
        }
    }
    Live::offset(&c)
}

impl LiveGame {
    pub fn new(w: Live) -> LiveGame {
        let was = [spot(&w.players[0]), spot(&w.players[1])];
        let from = vec![(0, 0); LEVEL_WIDTH * LEVEL_HEIGHT];
        LiveGame { w, from, was, snowed: [0.0; 2] }
    }

    /// Игрок сейчас посреди шага и нажатий не видит.
    pub fn busy(&self, p: usize) -> bool {
        self.w.players[p].step > 0
    }

    pub fn step(&mut self, a: Input, b: Input) {
        let old = self.w.clone();
        self.w.step(cmd(a), joins(b).then(|| cmd(b)));
        for (i, f) in self.from.iter_mut().enumerate() {
            let (x, y) = ((i % LEVEL_WIDTH) as i32, (i / LEVEL_WIDTH) as i32);
            let v = if self.w.at(x, y).body { came_from(&old, &self.w, x, y) } else { (0, 0) };
            *f = (v.0 as i16, v.1 as i16);
        }
        for p in 0..2 {
            self.was[p] = spot(&old.players[p]);
            if !old.players[p].alive || (self.was[p] - spot(&self.w.players[p])).length() > 96.0 {
                self.was[p] = spot(&self.w.players[p]);
            }
            self.snowed[p] = (self.snowed[p] - 1.0 / HZ).max(0.0);
        }
    }

    /// Середина игрока в клетках поля.
    fn body(&self, p: usize, alpha: f32) -> Vec2 {
        self.was[p].lerp(spot(&self.w.players[p]), alpha) / 32.0 + 0.5
    }
}

/// События мира и шалости → звуки и искры. Одинаково у хозяина и у гостя.
pub fn react(g: &mut LiveGame, me: usize, input: [Input; 2], badger: bool, sounds: &mut Sounds, fx: &mut Fx) {
    let c = |x: i32, y: i32| Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
    let ear = c(g.w.players[me].x, g.w.players[me].y);
    let far = |x: i32, y: i32| (1.15 - (c(x, y) - ear).length() / 30.0).clamp(0.2, 1.0);
    let play = |sounds: &mut Sounds, name: &str, own: Snd, vol: f32| {
        if badger {
            sounds.play_at(own, vol, 1.0);
        } else {
            sounds.named(name, own, vol);
        }
    };
    for e in &g.w.events {
        match *e {
            LiveEvent::Ate { x, y } => play(sounds, "mnamna", Snd::Dig, far(x, y)),
            LiveEvent::Infotron { x, y } => play(sounds, "brink", Snd::Mandarin, far(x, y)),
            LiveEvent::RedDisk { x, y } => play(sounds, "dik", Snd::Key, far(x, y)),
            LiveEvent::Planted { x, y } => sounds.play_at(Snd::Fuse, far(x, y), 1.0),
            LiveEvent::Pushed { x, y } => play(sounds, "push", Snd::Push, far(x, y)),
            LiveEvent::Port { x, y, .. } => play(sounds, "truba", Snd::Hole, far(x, y)),
            LiveEvent::Fell { x, y } => play(sounds, "aa", Snd::Soft, far(x, y)),
            LiveEvent::Landed { x, y } => play(sounds, "kan", Snd::Land, far(x, y)),
            LiveEvent::Rolled { x, y } => play(sounds, "fiit", Snd::Soft, far(x, y)),
            LiveEvent::OrangeFell { x, y } => play(sounds, "green", Snd::Throw, far(x, y)),
            LiveEvent::Terminal { .. } => sounds.play(Snd::PlateDown),
            LiveEvent::Spark { x, y } => play(sounds, "bag", Snd::Pop, 0.5 * far(x, y)),
            LiveEvent::Blast { x, y, birth } => {
                fx.shake(0.22 * far(x, y));
                play(sounds, if birth { "priz" } else { "explos" }, if birth { Snd::Sweet } else { Snd::Blast }, far(x, y));
            }
            LiveEvent::ExitOpen => sounds.play(Snd::ExitOpen),
            LiveEvent::Joined { x, y } => {
                fx.puff(c(x, y));
                sounds.play(Snd::Hello);
            }
            LiveEvent::Left { x, y } => {
                fx.puff(c(x, y));
                sounds.play(Snd::Bye);
            }
            LiveEvent::Poof { x, y } => {
                fx.puff(c(x, y));
                sounds.play(Snd::Splat);
            }
            LiveEvent::Swapped => sounds.play_at(Snd::Step, 0.6, 1.2),
            LiveEvent::Died => play(sounds, "dead", Snd::Lose, 0.7),
            LiveEvent::Won => {
                let p = g.w.players[0];
                fx.confetti(c(p.x, p.y));
                play(sounds, "finish1", Snd::Win, 1.0);
            }
        }
    }
    for p in 0..2 {
        if !g.w.players[p].alive {
            continue;
        }
        let pl = g.w.players[p];
        if input[p].get_emote() > 0 {
            fx.emote(c(pl.x, pl.y), input[p].get_emote());
            sounds.play(if input[p].get_emote() == 5 { Snd::Firework } else { Snd::Emote });
        }
        if throws(input[p]) {
            let (dx, dy) = pl.look.delta();
            let (mut x, mut y) = (pl.x, pl.y);
            for _ in 0..12 {
                (x, y) = (x + dx as i32, y + dy as i32);
                if g.w.at(x, y).t != Tile::Empty {
                    break;
                }
            }
            let q = &g.w.players[1 - p];
            let hit = q.alive && (q.x, q.y) == (x, y);
            fx.throw(c(pl.x, pl.y), c(x, y), hit);
            sounds.play(Snd::Throw);
            if hit {
                g.snowed[1 - p] = 2.5;
                sounds.play(Snd::Splat);
            }
        }
    }
}

// ------------------------------------------------------------------- поле

/// Какой кадр HD-атласа WinPlex показывает клетка.
fn look(c: &Cell, t: f32, phase: f32, open: bool) -> (&'static str, usize) {
    let at = |fps: f32| ((t + phase) * fps) as usize;
    match c.t {
        Tile::Zonk if matches!(c.motion, Motion::Roll | Motion::Push) => (if c.dir == Direction::Left { "pom4_l" } else { "pom4_r" }, at(24.0)),
        Tile::Zonk => ("pom4", 0),
        Tile::Base => ("pom5", 0),
        Tile::Infotron => ("pom6", at(10.0)),
        Tile::RamChip => ("pom7", 0),
        Tile::Bug => {
            let f = (c.anim / 1000) as usize;
            if f >= 27 { ("pom8_spark", f - 27) } else { ("pom5", 0) }
        }
        Tile::SnikSnak => ("poma", at(16.0)),
        Tile::RamRight => ("pomb", 0),
        Tile::RamLeft => ("pomc", 0),
        Tile::RamTop => ("pomr", 0),
        Tile::RamBottom => ("poms", 0),
        Tile::FloppyOrange => ("pome", 0),
        Tile::FloppyRed if c.fuse >= 0 => ("pomy_lit", at(12.0)),
        Tile::FloppyRed => ("pomy", 0),
        Tile::FloppyYellow => ("pomz", 0),
        Tile::Electron => ("pomj", at(22.0)),
        Tile::Terminal => ("poml", at(10.0)),
        Tile::Exit => ("pom3", if open { at(12.0) } else { 0 }),
        Tile::PortRight | Tile::SpPortRight => ("pomg", 0),
        Tile::PortDown | Tile::SpPortDown => ("pom_a", 0),
        Tile::PortUp | Tile::SpPortUp => ("pom_b", 0),
        Tile::PortLeft | Tile::SpPortLeft => ("pom_c", 0),
        Tile::PortCross => ("pom_d", 0),
        Tile::PortVertical => ("pomx", 0),
        Tile::PortHorizontal => ("pomu", 0),
        Tile::InvisibleWall => ("pom_r", 0),
        Tile::Hardware2 => ("pomf", 0),
        Tile::Hardware3 => ("pomi", 0),
        Tile::Hardware4 => ("pomm", 0),
        Tile::Hardware5 => ("pomh", 0),
        Tile::Hardware6 => ("pomd", 0),
        Tile::Hardware7 => ("pomq", 0),
        Tile::Hardware8 => ("pomv", 0),
        Tile::Hardware9 => ("pomw", 0),
        Tile::Hardware10 => ("pomp", 0),
        Tile::Hardware1 | Tile::Unknown(_) => ("pomt", 0),
        _ => ("pom1", 0),
    }
}

pub fn wp_draw(wp: &WinplexArt, name: &str, k: usize, pos: Vec2, z: f32, size: f32) -> Option<Draw> {
    let i = wp.frame(name, k)?;
    Some(Draw {
        tex: Tex::Winplex,
        rect: Some(WinplexArt::rect(i)),
        pos,
        z,
        size: Vec2::splat(size + 0.6),
        color: Color::WHITE,
        flip: false,
        rot: 0.0,
    })
}

pub fn wp_draw_clamped(wp: &WinplexArt, name: &str, k: usize, pos: Vec2, z: f32, size: f32) -> Option<Draw> {
    let i = wp.frame_clamped(name, k)?;
    Some(Draw {
        tex: Tex::Winplex,
        rect: Some(WinplexArt::rect(i)),
        pos,
        z,
        size: Vec2::splat(size + 0.6),
        color: Color::WHITE,
        flip: false,
        rot: 0.0,
    })
}

pub fn wp_map_draw(wp: &WinplexArt, name: &str, k: usize, pos: Vec2, z: f32, size: f32) -> Option<Draw> {
    let i = wp.frame(name, k)?;
    Some(Draw {
        tex: Tex::WinplexMap,
        rect: Some(WinplexArt::map_rect(i)),
        pos,
        z,
        size: Vec2::splat(size),
        color: Color::WHITE,
        flip: false,
        rot: 0.0,
    })
}

/// То же поле спрайтами «Норы» — когда включена пасхалка «Режим барсука».
fn homely(out: &mut Vec<Draw>, art: &Art, c: &Cell, open: bool, pos: Vec2, z: f32, px: f32, t: f32, phase: f32) {
    let ids = &art.ids;
    let tinted = |mut d: Draw, r: f32, g: f32, b: f32| {
        d.color = Color::srgb(r, g, b);
        d
    };
    let mut one = |id: usize| out.push(spr(id, pos, z, px));
    match c.t {
        Tile::Zonk => one(ids.rock + if c.motion == Motion::Idle { 0 } else { (t * 20.0) as usize % 12 }),
        Tile::Infotron => one(ids.mandarin),
        Tile::Exit => one(ids.exit + open as usize),
        Tile::SnikSnak => one(ids.thorn + ((t + phase) * 10.0) as usize % 8),
        Tile::Electron => one(ids.spark + ((t + phase) * 10.0) as usize % 8),
        Tile::RamChip | Tile::RamLeft | Tile::RamRight | Tile::RamTop | Tile::RamBottom => one(ids.ice),
        Tile::FloppyRed if c.fuse >= 0 => one(ids.lit + (t * 14.0) as usize % 4),
        Tile::FloppyRed => one(ids.cracker),
        Tile::FloppyOrange => out.push(tinted(spr(ids.present, pos, z, px * 0.9), 1.0, 0.6, 0.2)),
        Tile::FloppyYellow => out.push(tinted(spr(ids.present, pos, z, px * 0.9), 1.0, 0.9, 0.3)),
        Tile::Terminal => out.push(tinted(spr(ids.gift, pos, z, px), 0.7, 0.9, 1.0)),
        Tile::Base | Tile::Bug => {
            out.push(tinted(block(ids.snow + 15, pos, z, px), 0.8, 0.88, 1.0));
            if c.t == Tile::Bug && c.anim >= 25_000 {
                out.push(tinted(spr(ids.star, pos, z + 0.1, px * 0.7), 0.6, 0.9, 1.0));
            }
        }
        Tile::InvisibleWall | Tile::Empty | Tile::Murphy => {}
        t if port_sides(t) != 0 => {
            one(ids.hole);
            for (i, d) in [Vec2::NEG_Y, Vec2::X, Vec2::Y, Vec2::NEG_X].into_iter().enumerate() {
                if port_sides(t) >> i & 1 != 0 {
                    let at = pos + Vec2::new(d.x, -d.y) * px * 0.36;
                    out.push(tinted(spr(ids.star, at, z + 0.1, px * 0.3), 1.0, 0.85, 0.4));
                }
            }
        }
        _ => out.push(block(ids.stone + 15, pos, z, px)),
    }
}

/// Куда выпускает порт: биты «вверх, вправо, вниз, влево».
fn port_sides(t: Tile) -> u8 {
    match t {
        Tile::PortUp | Tile::SpPortUp => 1,
        Tile::PortRight | Tile::SpPortRight => 2,
        Tile::PortDown | Tile::SpPortDown => 4,
        Tile::PortLeft | Tile::SpPortLeft => 8,
        Tile::PortVertical => 5,
        Tile::PortHorizontal => 10,
        Tile::PortCross => 15,
        _ => 0,
    }
}

/// Кадр моргания Колобка в покое: большую часть времени глаза открыты, раз в пару секунд — моргает.
pub fn kolobok_blink(t: f32) -> usize {
    let phase = ((t * 14.0) as usize) % 64;
    match phase {
        52 => 1,
        53 | 54 => 2,
        55 => 3,
        _ => 0,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn field(out: &mut Vec<Draw>, art: &Art, game: &Game, save: &Save, fx: &mut Fx, win: Vec2, t: f32, dt: f32) {
    let Some(g) = &game.live else { return };
    let (w, a, me) = (&g.w, game.alpha, game.me());
    let badger_mode = save.badger_mode;
    let wp = &art.winplex;
    let size = Vec2::new(LEVEL_WIDTH as f32, LEVEL_HEIGHT as f32);
    let focus = g.body(if me == 1 && !w.players[1].alive { 0 } else { me }, a);
    let other = (game.pair && w.players[1].alive).then(|| g.body(1, a));
    let cam = aim(fx, (w.tick, game.name.len()), focus, other, size, save.zoom as f32, win, t, dt);
    let px = fx.px;
    let half = win / px / 2.0;
    let at = |c: Vec2| Vec2::new((c.x - cam.x) * px, (cam.y - c.y) * px);
    let mid = |x: i32, y: i32| Vec2::new(x as f32 + 0.5, y as f32 + 0.5);

    let floor = if badger_mode { Color::srgb(0.09, 0.11, 0.2) } else { Color::BLACK };
    out.push(plain(art, at(size / 2.0), 0.0, size * px, floor));
    let (x0, x1) = (((cam.x - half.x).floor() as i32 - 2).max(0), ((cam.x + half.x).ceil() as i32 + 2).min(size.x as i32));
    let (y0, y1) = (((cam.y - half.y).floor() as i32 - 2).max(0), ((cam.y + half.y).ceil() as i32 + 2).min(size.y as i32));
    for y in y0..y1 {
        for x in x0..x1 {
            let c = w.at(x, y);
            let here = mid(x, y);
            let phase = (hash(x, y) % 100) as f32 * 0.07;
            if c.boom != Boom::None {
                let k = (c.anim as f32 / 1000.0 + a * 0.48) as usize;
                if badger_mode {
                    let q = (c.anim as f32 / 8000.0).clamp(0.0, 1.0);
                    let mut d = spr(art.ids.puff, at(here), 5.0, px * (0.8 + 0.7 * q));
                    d.color = if c.boom == Boom::Birth { Color::srgba(1.0, 0.72, 0.3, 1.0 - q) } else { Color::srgba(1.0, 0.95, 0.85, 1.0 - q) };
                    out.push(d);
                } else {
                    let name = if c.boom == Boom::Birth { "pom6" } else { "explosion" };
                    out.extend(wp_draw(wp, name, k, at(here), 5.0, px));
                }
                continue;
            }
            if !c.body {
                continue;
            }
            let f = g.from[y as usize * LEVEL_WIDTH + x as usize];
            let now = Live::offset(&c);
            let shift = Vec2::new(f.0 as f32, f.1 as f32).lerp(Vec2::new(now.0 as f32, now.1 as f32), a) / 32.0;
            let z = if matches!(c.t, Tile::Zonk | Tile::Infotron | Tile::FloppyOrange | Tile::FloppyYellow | Tile::SnikSnak | Tile::Electron) { 3.0 } else { 2.0 };
            let pos = at(here + shift);
            if badger_mode {
                homely(out, art, &c, w.exit_open(), pos, z, px, t, phase);
            } else {
                let (name, k) = look(&c, t, phase, w.exit_open());
                if let Some(mut d) = wp_draw(wp, name, k, pos, z, px) {
                    if c.fuse >= 0 {
                        d.size *= 1.0 + 0.06 * (t * 24.0).sin();
                    }
                    out.push(d);
                }
            }
        }
    }

    let (tl, br) = (at(Vec2::ZERO), at(size));
    let far = win.x + win.y;
    let frame_col = if badger_mode { Color::srgb(0.045, 0.055, 0.11) } else { Color::srgb(0.025, 0.035, 0.06) };
    for (x0, y0, x1, y1) in [(-far, tl.y, far, far), (-far, -far, far, br.y), (-far, -far, tl.x, far), (br.x, -far, far, far)] {
        if x1 > x0 && y1 > y0 {
            out.push(plain(art, Vec2::new(x0 + x1, y0 + y1) / 2.0, 5.5, Vec2::new(x1 - x0, y1 - y0), frame_col));
        }
    }

    for p in 0..2 {
        let pl = &w.players[p];
        let over = p == 0 && w.status != GameStatus::Playing;
        if !pl.alive && !over {
            continue;
        }
        let pos = at(g.body(p, a));
        if badger_mode {
            badger(out, art, pl, p, w.status, t, pos, px);
        } else {
            kolobok_live(out, wp, pl, p, w.status, game.ended, t, at(mid(pl.x, pl.y)), at(mid(pl.to.0, pl.to.1)), pos, px);
        }
        if g.snowed[p] > 0.0 {
            let mut s = spr(art.ids.puff, pos + Vec2::Y * px * 0.3, 4.2, px * 0.55);
            s.color = Color::srgba(0.93, 0.97, 1.0, g.snowed[p].min(1.0));
            out.push(s);
        }
        if p != me {
            let lim = win / 2.0 - Vec2::new(46.0, 80.0);
            if pos.x.abs() > lim.x + 30.0 || pos.y.abs() > lim.y + 50.0 {
                let e = pos.clamp(-lim, lim);
                let mut r = spr(art.ids.dot, e, 9.0, 62.0);
                r.color = Color::srgba(0.05, 0.08, 0.18, 0.85);
                out.push(r);
                if badger_mode {
                    out.push(spr(if p == 0 { art.ids.mum } else { art.ids.son }, e, 9.1, 48.0));
                } else {
                    out.extend(wp_draw(wp, if p == 0 { "p1_idle" } else { "p2_idle" }, 0, e, 9.1, 44.0));
                }
            }
        }
    }
    if w.status == GameStatus::Playing && w.tick < 100 {
        let q = (t * 1.4).fract();
        let mut r = spr(art.ids.ring, at(g.body(me, a)), 8.0, px * (3.4 - 2.4 * q));
        r.color = ping_color(me).with_alpha(q);
        out.push(r);
    }
    for (p, age, who) in &game.pings {
        for k in 0..2 {
            let q = (age * 1.3 + k as f32 * 0.5).fract();
            let mut r = spr(art.ids.ring, at(*p), 8.0, px * (0.5 + 1.6 * q));
            r.color = ping_color(*who).with_alpha((1.0 - q) * (3.0 - age).min(1.0));
            out.push(r);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn kolobok_live(
    out: &mut Vec<Draw>,
    wp: &WinplexArt,
    p: &Player,
    who: usize,
    status: GameStatus,
    ended: f32,
    t: f32,
    home: Vec2,
    to: Vec2,
    pos: Vec2,
    px: f32,
) {
    let pick = |d: Direction, u: &'static str, r: &'static str, dn: &'static str, l: &'static str| match d {
        Direction::Up => u,
        Direction::Down => dn,
        Direction::Left => l,
        _ => r,
    };
    let (idle, dead, finish, push_l, push_r, sleep) = if who == 0 {
        ("p1_idle", "p1_dead", "p1_finish", "p1_push_l", "p1_push_r", "p1_sleep")
    } else {
        ("p2_idle", "p2_dead", "p2_finish", "p2_push_l", "p2_push_r", "p2_sleep")
    };
    let walk = |d: Direction| {
        if who == 0 {
            pick(d, "p1_walk_u", "p1_walk_r", "p1_walk_d", "p1_walk_l")
        } else {
            pick(d, "p2_walk_u", "p2_walk_r", "p2_walk_d", "p2_walk_l")
        }
    };
    let tin = |d: Direction| {
        if who == 0 {
            pick(d, "p1_tin_u", "p1_tin_r", "p1_tin_d", "p1_tin_l")
        } else {
            pick(d, "p2_tin_u", "p2_tin_r", "p2_tin_d", "p2_tin_l")
        }
    };
    let tout = |d: Direction| {
        if who == 0 {
            pick(d, "p1_tout_u", "p1_tout_r", "p1_tout_d", "p1_tout_l")
        } else {
            pick(d, "p2_tout_u", "p2_tout_r", "p2_tout_d", "p2_tout_l")
        }
    };

    let last = |n: usize| ((ended * HZ * 0.22) as usize).min(n - 1);
    let k = p.step as usize;
    let is_end = who == 0 && status != GameStatus::Playing;
    let (name, k, pos, clamped) = match (is_end, status, p.act) {
        (true, GameStatus::Dead, _) => (dead, last(8), pos, true),
        (true, GameStatus::Won, _) => (finish, last(9), pos, true),
        (_, _, Act::Port) => {
            out.extend(wp_draw(wp, tout(p.dir), k, to, 4.0, px));
            (tin(p.dir), k, home, false)
        }
        (_, _, Act::Push) if p.dir == Direction::Left => (push_l, 0, pos, false),
        (_, _, Act::Push) if p.dir == Direction::Right => (push_r, 0, pos, false),
        (_, _, Act::Walk | Act::Push) => (walk(p.dir), k, pos, false),
        _ if p.idle == 0 => (walk(p.look), 0, pos, false),
        _ if p.idle > 400 => (sleep, ((p.idle - 400) as f32 * 0.08) as usize, pos, true),
        _ => (idle, kolobok_blink(t + who as f32 * 1.7), pos, false),
    };
    let z = if is_end && status == GameStatus::Dead { 5.2 } else { 4.0 + who as f32 * 0.05 };
    let draw = if clamped { wp_draw_clamped(wp, name, k, pos, z, px) } else { wp_draw(wp, name, k, pos, z, px) };
    out.extend(draw);
}

#[allow(clippy::too_many_arguments)]
fn badger(out: &mut Vec<Draw>, art: &Art, p: &Player, who: usize, status: GameStatus, t: f32, pos: Vec2, px: f32) {
    let base = if who == 0 { art.ids.mum } else { art.ids.son };
    let (fast, slow) = ((t * 15.0) as usize, (t * 7.0) as usize);
    let frame = match p.act {
        _ if who == 0 && status == GameStatus::Dead => pose::SLEEP,
        _ if who == 0 && status == GameStatus::Won => pose::JOY + fast % 4,
        Act::Push => pose::PUSH + fast % 4,
        Act::Walk | Act::Port if p.dir == Direction::Up => pose::CLIMB + fast % 8,
        Act::Walk | Act::Port => pose::WALK + fast % 8,
        Act::Idle if p.idle > 700 => pose::SLEEP + (t * 2.5) as usize % 4,
        Act::Idle => pose::IDLE + slow % 8,
    };
    let mut d = spr(base + frame, pos, 4.1, px);
    d.flip = p.look == Direction::Left && (pose::WALK..pose::JOY).contains(&frame);
    out.push(d);
}

// ------------------------------------------------------------------ карта

/// Карта по Tab: игра идёт дальше, а каждый стоит ровно в клетке — той, в которую шагнул.
pub fn overview(out: &mut Vec<Draw>, art: &Art, game: &Game, save: &Save, win: Vec2, t: f32) {
    let Some(g) = &game.live else { return };
    let w = &g.w;
    let badger_mode = save.badger_mode;
    let wp = &art.winplex;
    let size = Vec2::new(LEVEL_WIDTH as f32, LEVEL_HEIGHT as f32);
    let cell = (win.x * 0.96 / size.x).min(win.y * 0.82 / size.y).min(48.0).floor().max(4.0);
    let full = size * cell;
    let shift = Vec2::new(0.0, -win.y * 0.02);
    out.push(plain(art, Vec2::ZERO, 20.0, win, Color::srgba(0.02, 0.03, 0.08, 0.72)));
    let border_col = if badger_mode { Color::srgb(0.85, 0.62, 0.3) } else { Color::srgb(0.28, 0.72, 0.92) };
    out.push(plain(art, shift, 20.1, full + 14.0, border_col));
    out.push(plain(art, shift, 20.2, full + 6.0, Color::BLACK));
    let at = |x: f32, y: f32| shift + Vec2::new((x + 0.5) * cell - full.x / 2.0, full.y / 2.0 - (y + 0.5) * cell);
    for y in 0..LEVEL_HEIGHT as i32 {
        for x in 0..LEVEL_WIDTH as i32 {
            let mut c = w.at(x, y);
            if matches!(c.motion, Motion::Move | Motion::Roll) || matches!(c.t, Tile::Empty | Tile::Murphy) {
                continue;
            }
            if c.t == Tile::Bug {
                c.t = Tile::Base;
            }
            (c.motion, c.fuse) = (Motion::Idle, -1);
            let pos = at(x as f32, y as f32);
            let blink = c.t == Tile::Exit && w.exit_open() && (t * 5.0).sin() > -0.3;
            let px = if blink { cell * 1.5 } else { cell };
            if badger_mode {
                homely(out, art, &c, w.exit_open(), pos, 20.3, px, t, 0.0);
            } else {
                let (name, k) = look(&c, t, 0.0, w.exit_open());
                out.extend(wp_map_draw(wp, name, k, pos, 20.3, px));
            }
        }
    }
    for p in 0..2 {
        let pl = &w.players[p];
        if !pl.alive {
            continue;
        }
        let (x, y) = if pl.step > 0 { pl.to } else { (pl.x, pl.y) };
        let pos = at(x as f32, y as f32);
        let mut r = spr(art.ids.ring, pos, 20.6, cell * (2.0 + 0.4 * (t * 5.0).sin()));
        r.color = ping_color(p);
        out.push(r);
        if badger_mode {
            out.push(spr(if p == 0 { art.ids.mum } else { art.ids.son }, pos, 20.5, cell * 1.3));
        } else {
            out.extend(wp_draw(wp, if p == 0 { "p1_idle" } else { "p2_idle" }, 0, pos, 20.5, cell * 1.35));
        }
    }
    for (p, age, who) in &game.pings {
        let q = (age * 1.3).fract();
        let mut r = spr(art.ids.ring, at(p.x - 0.5, p.y - 0.5), 20.7, cell * (1.0 + 4.0 * q));
        r.color = ping_color(*who).with_alpha(1.0 - q);
        out.push(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Предметы не прыгают: за тик ничто не сдвигается больше чем на 12 точек.
    #[test]
    fn everything_moves_smoothly() {
        let mut rec = [Tile::Wall.to_u8(); winplex::level::LEVEL_BYTE_SIZE];
        rec[1440..].fill(0);
        for y in 1..12 {
            for x in 1..30 {
                rec[y * 60 + x] = [0u8, 0, 2, 1, 0, 4, 0, 1, 2, 0x11, 0][(x * 7 + y * 5) % 11];
            }
        }
        rec[61] = Tile::Murphy.to_u8();
        let mut g = LiveGame::new(Live::new(&Level::from_record(1, &rec)));
        for t in 0..600 {
            let dir = [Dir::Right, Dir::Down, Dir::Left, Dir::Right][t / 9 % 4];
            g.step(Input::dir(Some(dir)), Input::dir(Some(Dir::Down)).join(true));
            for (i, f) in g.from.iter().enumerate() {
                let (x, y) = ((i % 60) as i32, (i / 60) as i32);
                let now = Live::offset(&g.w.at(x, y));
                if g.w.at(x, y).body {
                    let (dx, dy) = (now.0 - f.0 as i32, now.1 - f.1 as i32);
                    assert!(dx.abs() <= 12 && dy.abs() <= 12, "тик {t}: прыжок {dx},{dy} в {x},{y}");
                }
            }
        }
    }

    #[test]
    fn embedded_winplex_collections_load() {
        let c = collections(Path::new("__nonexistent_dir__"));
        assert_eq!(c.len(), 22);
        assert_eq!(c[0].file, "levels.dat");
        assert_eq!(c[0].levels.len(), 111);
    }
}
