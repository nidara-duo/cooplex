//! Картинки и шрифты. Всё вшито в exe: рядом с игрой ничего держать не нужно.
//! По умолчанию используется HD-ремастер WinPlex 2002; при включении пасхалки «Режим барсука»
//! переключается на исходные барсучьи спрайты.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use std::collections::HashMap;

const COLS: usize = 16;
const SLOT: f32 = 128.0;
const SMALL: f32 = 24.0;
/// Рисунок в барсучьем атласе занимает 1.25 клетки поля, а с прозрачными полями — 4/3.
pub const SPRITE_SCALE: f32 = SLOT / 96.0;

/// Геометрия вшитого HD-атласа WinPlex (96×96 + бортик 1px = 98px слот, 20 колонок).
pub const WP_COLS: usize = 20;
const WP_TILE: f32 = 96.0;
const WP_MAP_TILE: f32 = 24.0;

/// Вшитый HD-пак графики WinPlex 2002 Remastered.
pub struct WinplexArt {
    pub atlas: Handle<Image>,
    pub map: Handle<Image>,
    pub menu: Handle<Image>,
    frames: HashMap<String, (usize, usize)>,
}

impl WinplexArt {
    pub fn rect(index: usize) -> Rect {
        let slot = WP_TILE + 2.0;
        let p = Vec2::new((index % WP_COLS) as f32, (index / WP_COLS) as f32) * slot + 1.0;
        Rect::from_corners(p, p + WP_TILE)
    }
    pub fn map_rect(index: usize) -> Rect {
        let slot = WP_MAP_TILE + 2.0;
        let p = Vec2::new((index % WP_COLS) as f32, (index / WP_COLS) as f32) * slot + 1.0;
        Rect::from_corners(p, p + WP_MAP_TILE)
    }
    pub fn frame(&self, name: &str, k: usize) -> Option<usize> {
        self.frames.get(name).map(|(first, n)| first + k % (*n).max(1))
    }
    pub fn frame_clamped(&self, name: &str, k: usize) -> Option<usize> {
        self.frames.get(name).map(|(first, n)| first + k.min(n.saturating_sub(1)))
    }
    pub fn icon(&self, name: &str) -> Option<(Handle<Image>, Rect)> {
        self.frame(name, 0).map(|i| (self.atlas.clone(), WinplexArt::rect(i)))
    }
}

/// Номера спрайтов в барсучьем атласе. Кадры одной анимации идут подряд.
pub struct Ids {
    pub snow: usize,
    pub stone: usize,
    pub rock: usize,
    pub mandarin: usize,
    pub log: usize,
    pub ice: usize,
    pub exit: usize,
    pub thorn: usize,
    pub spark: usize,
    pub cracker: usize,
    pub lit: usize,
    /// key0, door0, key1, door1
    pub key: usize,
    pub balloon: usize,
    pub hole: usize,
    pub gift: usize,
    /// plate00, plate01, gate00, gate01, plate10, …
    pub plate: usize,
    pub mum: usize,
    pub son: usize,
    pub puff: usize,
    pub glow: usize,
    pub ring: usize,
    pub flake: usize,
    pub bit: usize,
    pub dot: usize,
    pub star: usize,
    pub staroff: usize,
    pub heart: usize,
    pub smile: usize,
    pub alert: usize,
    pub snowball: usize,
    pub ball: usize,
    /// Белёсый подарок под ёлку: красится в любой цвет.
    pub present: usize,
    pub shade: usize,
}

/// Смещения кадров барсука от его первого кадра.
pub mod pose {
    pub const IDLE: usize = 0;
    pub const WALK: usize = 8;
    pub const CLIMB: usize = 16;
    pub const PUSH: usize = 24;
    pub const JOY: usize = 28;
    pub const SLEEP: usize = 32;
}

#[derive(Resource)]
pub struct Art {
    pub atlas: Handle<Image>,
    pub map: Handle<Image>,
    pub tree: Handle<Image>,
    pub menu: Handle<Image>,
    pub wall: Handle<Image>,
    pub winplex: WinplexArt,
    pub font: Handle<Font>,
    pub hand: Handle<Font>,
    pub ids: Ids,
}

impl Art {
    pub fn rect(id: usize) -> Rect {
        let p = Vec2::new((id % COLS) as f32, (id / COLS) as f32) * SLOT;
        Rect::from_corners(p, p + SLOT)
    }
    /// Только сама клетка, без полей вокруг: грунт стыкуется встык, с запасом в полточки.
    pub fn cell_rect(id: usize) -> Rect {
        Rect::from_center_size(Art::rect(id).center(), Vec2::splat(97.0))
    }
    pub fn map_rect(id: usize) -> Rect {
        let p = Vec2::new((id % COLS) as f32, (id / COLS) as f32) * SMALL;
        Rect::from_corners(p, p + SMALL)
    }
}

pub fn load(mut images: ResMut<Assets<Image>>, mut fonts: ResMut<Assets<Font>>, mut commands: Commands) {
    let mut png = |bytes: &[u8]| {
        let img = Image::from_buffer(
            bytes,
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::linear(),
            RenderAssetUsages::RENDER_WORLD,
        );
        images.add(img.expect("вшитая картинка читается"))
    };
    let names: HashMap<&str, usize> =
        include_str!("../assets/atlas.txt").lines().enumerate().map(|(i, n)| (n, i)).collect();
    let id = |n: &str| *names.get(n).unwrap_or_else(|| panic!("в атласе нет «{n}»"));
    let ids = Ids {
        snow: id("snow0"),
        stone: id("stone0"),
        rock: id("rock0"),
        mandarin: id("mandarin0"),
        log: id("log"),
        ice: id("ice"),
        exit: id("exit0"),
        thorn: id("thorn0"),
        spark: id("spark0"),
        cracker: id("cracker"),
        lit: id("lit0"),
        key: id("key0"),
        balloon: id("balloon"),
        hole: id("hole0"),
        gift: id("gift"),
        plate: id("plate00"),
        mum: id("mum_idle0"),
        son: id("son_idle0"),
        puff: id("puff"),
        glow: id("glow"),
        ring: id("ring"),
        flake: id("flake"),
        bit: id("bit"),
        dot: id("dot"),
        star: id("star"),
        staroff: id("staroff"),
        heart: id("heart"),
        smile: id("smile"),
        alert: id("alert"),
        snowball: id("snowball"),
        ball: id("ball"),
        present: id("box"),
        shade: id("shade0"),
    };

    let mut wp_frames = HashMap::new();
    let mut cursor = 0usize;
    for line in include_str!("../assets/winplex/atlas.txt").lines() {
        let mut parts = line.split_whitespace();
        let (Some(name), Some(cnt)) = (parts.next(), parts.next()) else { continue };
        let n: usize = cnt.parse().unwrap_or(1);
        wp_frames.insert(name.to_lowercase(), (cursor, n));
        cursor += n;
    }
    let winplex = WinplexArt {
        atlas: png(include_bytes!("../assets/winplex/atlas.png")),
        map: png(include_bytes!("../assets/winplex/map.png")),
        menu: png(include_bytes!("../assets/winplex/menu.png")),
        frames: wp_frames,
    };

    commands.insert_resource(Art {
        atlas: png(include_bytes!("../assets/atlas.png")),
        map: png(include_bytes!("../assets/map.png")),
        tree: png(include_bytes!("../assets/tree.png")),
        menu: png(include_bytes!("../assets/menu.png")),
        wall: png(include_bytes!("../assets/wall.png")),
        winplex,
        font: fonts.add(Font::from_bytes(include_bytes!("../assets/fonts/Nunito.ttf").to_vec())),
        hand: fonts.add(Font::from_bytes(include_bytes!("../assets/fonts/Caveat.ttf").to_vec())),
        ids,
    });
}
