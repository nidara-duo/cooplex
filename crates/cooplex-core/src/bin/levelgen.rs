//! Собирает кампанию: дорисовывает недостающие уровни `levels/NN.txt`
//! и записывает прохождение каждого в `levels/solutions.txt`.
//!
//! Существующие файлы не трогает: чтобы пересоздать уровень, удалите его и запустите снова.

use cooplex_core::bot::{replay_to_text, solve, solve_exact, Replay};
use cooplex_core::generator::{generate_solved, recipe};
use cooplex_core::level::Level;
use cooplex_core::rng::Rng;
use cooplex_core::world::{Cell, Floor, Status, Tile};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const COUNT: usize = 50;

const NAMES: [&str; 50] = [
    "", "", "", "", "Снежные ходы", "Заячья тропка", "Утренний иней", "Каменный дождик",
    "Дорога к пруду", "Сердечко", "", "", "Полки с вареньем", "Старая кладовая", "Банки и склянки",
    "Два замка", "Тёплый угол", "Связка ключей", "Глубокий погреб", "Звёздочка", "", "", "",
    "Хрустальный зал", "Колючая компания", "Сосульки", "Голубой тоннель", "Эхо", "Ледяной лабиринт",
    "Подарок с бантом", "", "", "", "Корни старого дуба", "Филин не спит", "Светлячки",
    "Перекрёсток", "Тропа барсуков", "Дальняя нора", "Снеговик", "Гирлянды", "Огни в окнах",
    "Большая уборка", "За ёлкой", "Шумный праздник", "Последние мандарины", "Без пяти двенадцать",
    "Бой курантов", "Снегопад", "Ёлка для мамы",
];

/// Уровни-картинки: фигура из льда и брёвен, внутри — мандарины.
fn picture(name: &str, seed: u64, w: i32, h: i32, wall: Tile, inside: impl Fn(f32, f32) -> bool) -> Level {
    let mut rng = Rng(seed);
    let at = |x: i32, y: i32| {
        inside(
            (x as f32 + 0.5) / w as f32 * 2.0 - 1.0,
            (y as f32 + 0.5) / h as f32 * 2.0 - 1.0,
        )
    };
    let mut cells = vec![Cell::new(Tile::Snow, 0); (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            let edge = at(x, y) && [(0, 1), (1, 0), (0, -1), (-1, 0)].iter().any(|d| !at(x + d.0, y + d.1));
            let v = rng.range(0, 100);
            let t = if border {
                Tile::Stone
            } else if edge {
                if v < 12 { Tile::Snow } else { wall }
            } else if at(x, y) {
                match v {
                    0..=21 => Tile::Mandarin,
                    22..=33 => Tile::Rock,
                    34..=40 => Tile::Empty,
                    _ => Tile::Snow,
                }
            } else {
                match v {
                    0..=2 => Tile::Mandarin,
                    3..=11 => Tile::Rock,
                    12..=15 => Tile::Empty,
                    _ => Tile::Snow,
                }
            };
            cells[(y * w + x) as usize] = Cell::new(t, 0);
        }
    }
    let mut put = |x: i32, y: i32, t: Tile| cells[(y * w + x) as usize] = Cell::new(t, 0);
    put(1, h - 2, Tile::Player);
    put(1, h - 3, Tile::Snow);
    put(2, h - 2, Tile::Snow);
    put(w - 2, h - 2, Tile::Exit);
    put(w - 3, h - 2, Tile::Snow);
    let mut gift = (w / 2, h / 2);
    for _ in 0..200 {
        let p = (rng.range(2, w - 2), rng.range(2, h - 2));
        if at(p.0, p.1) && at(p.0 + 1, p.1) && at(p.0 - 1, p.1) && at(p.0, p.1 + 1) && at(p.0, p.1 - 1) {
            gift = p;
            break;
        }
    }
    put(gift.0, gift.1, Tile::Gift);
    let total = cells.iter().filter(|c| c.t == Tile::Mandarin).count();
    let floor = vec![Floor::None; cells.len()];
    Level { name: name.into(), hint: String::new(), need: (total * 3 / 4) as u16, w, h, cells, floor }
}

fn picture_solved(n: usize) -> Option<(Level, Replay)> {
    let make = |seed: u64| -> Option<Level> {
        let name = NAMES[n - 1];
        Some(match n {
            // Сердечко
            10 => picture(name, seed, 30, 20, Tile::Ice, |x, y| {
                let (x, y) = (x * 1.25, -y * 1.2 + 0.15);
                let a = x * x + y * y - 0.72;
                a * a * a - x * x * y * y * y < 0.0
            }),
            // Звёздочка
            20 => picture(name, seed, 36, 22, Tile::Log, |x, y| {
                let (x, y) = (x * 1.45, y + 0.02);
                let a = x.atan2(-y).rem_euclid(std::f32::consts::TAU / 5.0) - std::f32::consts::PI / 5.0;
                let r = (x * x + y * y).sqrt();
                r < 0.44 + 0.5 * (a.abs() / (std::f32::consts::PI / 5.0)).powf(1.4)
            }),
            // Подарок с бантом
            30 => picture(name, seed, 40, 22, Tile::Log, |x, y| {
                let bx = (x.abs() < 0.62 && y > -0.35 && y < 0.8) && !(x.abs() < 0.06 && y < 0.7);
                let bow = ((x.abs() - 0.22) / 0.2).powi(2) + ((y + 0.58) / 0.22).powi(2) < 1.0;
                bx || bow
            }),
            // Снеговик
            40 => picture(name, seed, 40, 24, Tile::Ice, |x, y| {
                let c = |cy: f32, r: f32| (x * 1.66).powi(2) + (y - cy).powi(2) < r * r;
                c(0.48, 0.45) || c(-0.18, 0.33) || c(-0.66, 0.25)
            }),
            // Ёлка для мамы
            50 => picture(name, seed, 48, 24, Tile::Log, |x, y| {
                let tier = |top: f32, bottom: f32, wide: f32| {
                    y > top && y < bottom && x.abs() < wide * (y - top) / (bottom - top)
                };
                tier(-0.95, -0.35, 0.32) || tier(-0.6, 0.15, 0.52) || tier(-0.15, 0.72, 0.74)
                    || (x.abs() < 0.09 && y >= 0.7 && y < 0.92)
            }),
            _ => return None,
        })
    };
    for k in 0..4000u64 {
        let level = make(n as u64 * 7919 + k)?;
        if let Some((r, _)) = solve(&level, k, 3, 40 * 60 * 8, true) {
            return Some((level, r));
        }
    }
    None
}

fn build(n: usize, dir: &Path) -> Result<(String, String), String> {
    let path = dir.join(format!("{n:02}.txt"));
    if path.exists() {
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let level = Level::parse(&text).map_err(|e| format!("{n:02}: {e}"))?;
        let small = level.w * level.h <= 400;
        // На ручных уровнях сначала пробуем бота (быстро), потом перебор, потом то же без подарка.
        for gift in [true, false] {
            let found = solve(&level, n as u64, 60, 40 * 60 * 8, gift).map(|r| r.0).or_else(|| {
                small.then(|| solve_exact(&level, 400_000, gift)).flatten()
            });
            if let Some(r) = found {
                let note = if gift { "" } else { "  (подарок бот не достал!)" };
                return Ok((format!("{n:02} {} — есть{note}", level.name), replay_to_text(&r)));
            }
        }
        return Err(format!("{n:02} «{}»: бот не нашёл прохождения", level.name));
    }
    let (level, replay) = match picture_solved(n) {
        Some(v) => v,
        None => generate_solved(NAMES[n - 1], 2027 * n as u64, |rng| recipe(n as i32 * 2, rng)),
    };
    // Проверяем именно то, что окажется в файле, а не то, что было в памяти.
    let text = level.to_text();
    let again = Level::parse(&text)?;
    let end = cooplex_core::bot::play(&again, &replay);
    if end.status != Status::Won {
        return Err(format!("{n:02}: после записи в файл прохождение не совпало"));
    }
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    let line = format!("{n:02} {} — создан: {}×{}, нужно {}, {} с", again.name, again.w, again.h, again.need, end.tick / 40);
    Ok((line, replay_to_text(&replay)))
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("levels");
    let next = AtomicUsize::new(1);
    let results = Mutex::new(vec![None; COUNT]);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(4).max(1));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                if n > COUNT {
                    break;
                }
                let r = build(n, &dir);
                results.lock().unwrap()[n - 1] = Some(r);
            });
        }
    });
    let mut out = String::new();
    let mut bad = 0;
    for (i, r) in results.into_inner().unwrap().into_iter().enumerate() {
        match r {
            Some(Ok((line, replay))) => {
                println!("{line}");
                out += &format!("{:02} {replay}\n", i + 1);
            }
            Some(Err(e)) => {
                bad += 1;
                println!("ОШИБКА {e}");
            }
            None => {}
        }
    }
    std::fs::write(dir.join("solutions.txt"), out).expect("не записать solutions.txt");
    println!("готово, проблемных уровней: {bad}");
}
