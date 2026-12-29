//! Самопроверка для разработчика: игра сама проходит по экранам и сохраняет снимки.
//!
//! `COOPLEX_DEMO="menu,levels,play:21:8,map:34:12"` — сцены; `COOPLEX_SHOTS` — папка для снимков.
//! `play:N:S` — уровень N, бот играет S секунд. `key:Escape:1` — нажать клавишу и подождать.
//! `host:N:S` и `visit:S` — две копии игры встречаются по коду (файл code.txt в папке снимков хозяина,
//! гостю его передают через `COOPLEX_CODE`). Обычному игроку этот режим не виден.

use crate::campaign;
use crate::classic::Pack;
use crate::game::{Game, LevelId};
use crate::net::Net;
use crate::save::{Save, LEVELS};
use crate::ui::{Overlay, Screen, Ui};
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use cooplex_core::bot::replay_from_text;
use cooplex_core::{Dir, Input};

#[derive(Resource)]
pub struct Demo {
    scenes: Vec<String>,
    dir: String,
    at: usize,
    left: f32,
    started: bool,
    frames: u32,
    spent: f32,
    born: std::time::Instant,
}

pub fn from_env() -> Option<Demo> {
    let scenes = std::env::var("COOPLEX_DEMO").ok()?.split(',').map(str::to_string).collect();
    let dir = std::env::var("COOPLEX_SHOTS").unwrap_or_else(|_| ".".into());
    Some(Demo { scenes, dir, at: 0, left: 1.5, started: false, frames: 0, spent: 0.0, born: std::time::Instant::now() })
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    mut commands: Commands,
    mut demo: ResMut<Demo>,
    mut game: ResMut<Game>,
    mut ui: ResMut<Ui>,
    mut save: ResMut<Save>,
    mut net: ResMut<Net>,
    pack: Res<Pack>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
) {
    keys.release_all();
    demo.left -= time.delta_secs();
    if demo.frames == 0 {
        println!("от запуска до первого кадра: {:.1} с", demo.born.elapsed().as_secs_f32());
    }
    demo.frames += 1;
    demo.spent += time.delta_secs();
    let scene = demo.scenes.get(demo.at).cloned().unwrap_or_default();
    if demo.started && scene.starts_with("roam") {
        // roam:S — бегать как попало, меняя направление каждые 40 кадров.
        let n = demo.frames / 40;
        let all = [KeyCode::ArrowLeft, KeyCode::ArrowDown, KeyCode::ArrowRight, KeyCode::ArrowUp, KeyCode::KeyF, KeyCode::Digit4];
        keys.press(all[(n.wrapping_mul(2_654_435_761) >> 16) as usize % all.len()]);
    }
    if demo.left > 0.0 {
        return;
    }
    let Some(scene) = demo.scenes.get(demo.at).cloned() else {
        println!("кадров в секунду в среднем: {:.0}", demo.frames as f32 / demo.spent);
        exit.write(AppExit::Success);
        return;
    };
    let part: Vec<&str> = scene.split(':').collect();
    let num = |i: usize| part.get(i).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
    if !demo.started {
        demo.started = true;
        demo.left = 1.0;
        match part[0] {
            "menu" => ui.go(Screen::Menu),
            "badger" => {
                save.badger_mode = num(1) != 0;
                ui.go(Screen::Menu);
            }
            // Ёлка, на которой пройдено N уровней.
            "tree" => {
                for n in 0..num(1).min(LEVELS) {
                    save.stars[n] = 7;
                }
                ui.go(Screen::Menu);
            }
            "key" => {
                let all = [
                    ("Escape", KeyCode::Escape), ("Enter", KeyCode::Enter), ("Tab", KeyCode::Tab), ("Back", KeyCode::Backspace),
                    ("R", KeyCode::KeyR), ("F2", KeyCode::F2), ("F", KeyCode::KeyF), ("1", KeyCode::Digit1), ("4", KeyCode::Digit4),
                    ("Up", KeyCode::ArrowUp), ("Down", KeyCode::ArrowDown), ("Left", KeyCode::ArrowLeft), ("Right", KeyCode::ArrowRight),
                ];
                if let Some(k) = all.iter().find(|k| k.0 == part[1]) {
                    keys.press(k.1);
                }
                demo.left = num(2) as f32;
            }
            "visit" => {
                net.join(&std::env::var("COOPLEX_CODE").unwrap_or_default());
                demo.left = num(1) as f32;
            }
            "roam" => demo.left = num(1) as f32,
            "levels" => ui.go(Screen::Levels),
            "sets" => {
                (ui.set, ui.page) = (num(1) - 1, 0);
                ui.go(Screen::Live);
            }
            // live:N:S — уровень WinPlex; ходы из COOPLEX_LIVE (r, l, u, d — шаг, точка — подождать).
            "live" | "livemap" | "livepair" | "livehost" => {
                if part[0] == "livehost" {
                    net.host();
                    let _ = std::fs::write(format!("{}/code.txt", demo.dir), &net.code);
                }
                let n = num(1) - 1;
                if let Some((c, l)) = pack.collections.first().and_then(|c| Some((c, c.levels.get(n)?))) {
                    game.start_live(&c.file, 0, n, l, &net);
                    game.map = part[0] == "livemap";
                    game.pair = part[0] == "livepair";
                    let moves = std::env::var("COOPLEX_LIVE").unwrap_or_default();
                    let auto = moves.chars().flat_map(|c| {
                        let d = match c { 'u' => Some(Dir::Up), 'd' => Some(Dir::Down), 'l' => Some(Dir::Left), 'r' => Some(Dir::Right), _ => None };
                        std::iter::repeat_n(Input::dir(d), 4)
                    });
                    game.autoplay = (!moves.is_empty()).then(|| auto.collect());
                    ui.go(Screen::Game);
                }
                demo.left = num(2) as f32;
            }
            "coop" => ui.go(Screen::Coop),
            "settings" => ui.go(Screen::Settings),
            "help" => ui.go(Screen::Help),
            "letter" => ui.go(Screen::Letter),
            "custom" => {
                game.scan_custom();
                ui.go(Screen::Custom);
            }
            "daily" => {
                game.request_daily();
                demo.left = 12.0;
            }
            _ => {
                if part[0] == "host" {
                    net.host();
                    let _ = std::fs::write(format!("{}/code.txt", demo.dir), &net.code);
                }
                let n = num(1) - 1;
                game.start(LevelId::Campaign(n), campaign::level(n), &net);
                game.map = part[0] == "map";
                game.pair = part[0] == "pair";
                let all = std::env::var("COOPLEX_SOLUTIONS").ok().and_then(|p| std::fs::read_to_string(p).ok());
                // still:N — уровень без бота: дальше управляют сцены key.
                let all = all.filter(|_| part[0] != "still");
                game.autoplay = all.as_deref().and_then(|t| t.lines().nth(n)).and_then(|l| l.split_once(' '))
                    .and_then(|l| replay_from_text(l.1)).map(Into::into);
                ui.go(Screen::Game);
                if part[0] == "pause" {
                    ui.show(Overlay::Pause);
                }
                demo.left = num(2) as f32;
            }
        }
        return;
    }
    let path = format!("{}/{:02}-{}.png", demo.dir, demo.at, scene.replace(':', "-"));
    let w = game.world.as_ref();
    println!(
        "{scene}: экран {:?}/{:?}, тик {}, мандаринов {}, второй игрок {}, связь {} «{}», карта {}, сумма {:x}",
        ui.screen, ui.overlay, w.map_or(0, |w| w.tick), w.map_or(0, |w| w.got), w.is_some_and(|w| w.players[1].joined),
        net.connected, net.status, game.map, w.map_or(0, |w| w.checksum()),
    );
    if let Some(g) = &game.live {
        println!("   WinPlex: тик {}, собрано {} из {}, {:?}, мама {:?}, гость {:?}, сумма {:x}, расхождений {}",
            g.w.tick, g.w.got, g.w.need, g.w.status, (g.w.players[0].x, g.w.players[0].y),
            g.w.players[1].alive.then_some((g.w.players[1].x, g.w.players[1].y)), g.w.checksum(), game.resyncs);
    }
    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    demo.at += 1;
    demo.started = false;
    demo.left = 0.4;
}
