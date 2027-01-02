//! Картинки и шрифты. Всё вшито в exe: рядом с игрой ничего держать не нужно.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use std::collections::HashMap;

const COLS: usize = 4;
const SLOT: f32 = 128.0;
/// Рисунок в атласе эффектов занимает 1.25 клетки поля, а с прозрачными полями — 4/3.
pub const SPRITE_SCALE: f32 = SLOT / 96.0;

/// Геометрия вшитого HD-атласа Cooplex (96×96 + бортик 1px = 98px слот, 20 колонок).
pub const CLASSIC_COLS: usize = 20;
const CLASSIC_TILE: f32 = 96.0;
const CLASSIC_MAP_TILE: f32 = 24.0;

/// Вшитый HD-пак графики Cooplex.
pub struct ClassicArt {
    pub atlas: Handle<Image>,
    pub map: Handle<Image>,
    pub menu: Handle<Image>,
    frames: HashMap<String, (usize, usize)>,
}

impl ClassicArt {
    pub fn rect(index: usize) -> Rect {
        let slot = CLASSIC_TILE + 2.0;
        let p = Vec2::new((index % CLASSIC_COLS) as f32, (index / CLASSIC_COLS) as f32) * slot + 1.0;
        Rect::from_corners(p, p + CLASSIC_TILE)
    }
    pub fn map_rect(index: usize) -> Rect {
        let slot = CLASSIC_MAP_TILE + 2.0;
        let p = Vec2::new((index % CLASSIC_COLS) as f32, (index / CLASSIC_COLS) as f32) * slot + 1.0;
        Rect::from_corners(p, p + CLASSIC_MAP_TILE)
    }
    pub fn frame(&self, name: &str, k: usize) -> Option<usize> {
        self.frames.get(name).map(|(first, n)| first + k % (*n).max(1))
    }
    pub fn frame_clamped(&self, name: &str, k: usize) -> Option<usize> {
        self.frames.get(name).map(|(first, n)| first + k.min(n.saturating_sub(1)))
    }
    pub fn icon(&self, name: &str) -> Option<(Handle<Image>, Rect)> {
        self.frame(name, 0).map(|i| (self.atlas.clone(), ClassicArt::rect(i)))
    }
}

/// Номера спрайтов в компактном атласе эффектов и значков интерфейса (`fx.png`).
pub struct Ids {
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
}

#[derive(Resource)]
pub struct Art {
    pub fx: Handle<Image>,
    pub classic: ClassicArt,
    pub font: Handle<Font>,
    pub hand: Handle<Font>,
    pub ids: Ids,
}

impl Art {
    pub fn rect(id: usize) -> Rect {
        let p = Vec2::new((id % COLS) as f32, (id / COLS) as f32) * SLOT;
        Rect::from_corners(p, p + SLOT)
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
        include_str!("../assets/fx.txt").lines().enumerate().map(|(i, n)| (n, i)).collect();
    let id = |n: &str| *names.get(n).unwrap_or_else(|| panic!("в атласе нет «{n}»"));
    let ids = Ids {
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
    };

    let mut classic_frames = HashMap::new();
    let mut cursor = 0usize;
    for line in include_str!("../assets/classic/atlas.txt").lines() {
        let mut parts = line.split_whitespace();
        let (Some(name), Some(cnt)) = (parts.next(), parts.next()) else { continue };
        let n: usize = cnt.parse().unwrap_or(1);
        classic_frames.insert(name.to_lowercase(), (cursor, n));
        cursor += n;
    }
    let classic = ClassicArt {
        atlas: png(include_bytes!("../assets/classic/atlas.png")),
        map: png(include_bytes!("../assets/classic/map.png")),
        menu: png(include_bytes!("../assets/classic/menu.png")),
        frames: classic_frames,
    };

    commands.insert_resource(Art {
        fx: png(include_bytes!("../assets/fx.png")),
        classic,
        font: fonts.add(Font::from_bytes(include_bytes!("../assets/fonts/Nunito.ttf").to_vec())),
        hand: fonts.add(Font::from_bytes(include_bytes!("../assets/fonts/Caveat.ttf").to_vec())),
        ids,
    });
}
