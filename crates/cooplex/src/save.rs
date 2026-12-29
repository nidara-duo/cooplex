//! Сохранение: простой текстовый файл `%APPDATA%\Cooplex на двоих\save.txt`.

use bevy::prelude::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const LEVELS: usize = 50;
/// Биты звёзд уровня: пройден, собраны все мандарины, найден подарок.
pub const DONE: u8 = 1;
pub const ALL: u8 = 2;
pub const GIFT: u8 = 4;

#[derive(Resource, Clone, PartialEq)]
pub struct Save {
    pub stars: [u8; LEVELS],
    /// Лучшее время уровня в тиках (0 — ещё не пройден).
    pub best: [u32; LEVELS],
    pub speed: u32,
    pub zoom: u32,
    pub music: u32,
    pub sound: u32,
    pub fullscreen: bool,
    /// День, когда последний раз пройден «Уровень дня», и сколько их пройдено всего.
    pub daily_day: u32,
    pub daily_total: u32,
    pub letter_seen: bool,
    /// Дверь для гостя открывается сама при запуске.
    pub door_open: bool,
    /// Код, по которому ходим в гости.
    pub friend: String,
    /// Пройденные уровни WinPlex: набор → номер уровня → лучшее время в тиках.
    pub live: BTreeMap<String, BTreeMap<usize, u32>>,
    /// Где остановились: набор и номер уровня.
    pub live_at: Option<(String, usize)>,
    /// Пасхалка «Режим барсука»: возвращает новогодний барсучий стиль вместо классического WinPlex HD.
    pub badger_mode: bool,
    /// Личный ключ этого компьютера: из него получается постоянный код для гостя.
    pub key: [u8; 32],
}

impl Default for Save {
    fn default() -> Self {
        Save {
            stars: [0; LEVELS],
            best: [0; LEVELS],
            speed: 100,
            zoom: 11,
            music: 60,
            sound: 80,
            fullscreen: true,
            daily_day: 0,
            daily_total: 0,
            letter_seen: false,
            door_open: false,
            friend: String::new(),
            live: BTreeMap::new(),
            live_at: None,
            badger_mode: false,
            key: [0; 32],
        }
    }
}

fn path() -> PathBuf {
    let base = std::env::var_os("COOPLEX_SAVE_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Cooplex на двоих")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("save.txt")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x}")).collect()
}

impl Save {
    pub fn load() -> Save {
        let text = std::fs::read_to_string(path()).unwrap_or_default();
        Save::parse(&text)
    }

    fn parse(text: &str) -> Save {
        let mut s = Save::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let num = || v.parse::<u32>().unwrap_or(0);
            match k {
                "stars" => {
                    for (a, c) in s.stars.iter_mut().zip(v.bytes()) {
                        *a = c.wrapping_sub(b'0') & 7;
                    }
                }
                "best" => {
                    for (a, n) in s.best.iter_mut().zip(v.split(',')) {
                        *a = n.parse().unwrap_or(0);
                    }
                }
                "speed" => s.speed = num().clamp(60, 140),
                "zoom" => s.zoom = num().clamp(7, 20),
                "music" => s.music = num().min(100),
                "sound" => s.sound = num().min(100),
                "fullscreen" => s.fullscreen = v == "1",
                "daily_day" => s.daily_day = num(),
                "daily_total" => s.daily_total = num(),
                "letter_seen" => s.letter_seen = v == "1",
                "door_open" => s.door_open = v == "1",
                "badger_mode" => s.badger_mode = v == "1",
                "friend" => s.friend = v.to_string(),
                "live_at" => s.live_at = v.rsplit_once(':').and_then(|(f, n)| Some((f.to_string(), n.parse().ok()?))),
                _ if k.starts_with("live:") => {
                    let one = |p: &str| p.split_once(':').and_then(|(n, t)| Some((n.parse().ok()?, t.parse().ok()?)));
                    s.live.insert(k[5..].to_string(), v.split(',').filter_map(one).collect());
                }
                "key" if v.len() == 64 && v.is_ascii() => {
                    for i in 0..32 {
                        s.key[i] = u8::from_str_radix(&v[i * 2..i * 2 + 2], 16).unwrap_or(0);
                    }
                }
                _ => {}
            }
        }
        s
    }

    fn to_text(&self) -> String {
        let stars: String = self.stars.iter().map(|v| (b'0' + v) as char).collect();
        let best: Vec<String> = self.best.iter().map(|v| v.to_string()).collect();
        let b = |v: bool| v as u8;
        let mut live: String = self.live_at.iter().map(|(f, n)| format!("live_at={f}:{n}\n")).collect();
        for (f, done) in &self.live {
            let done: Vec<String> = done.iter().map(|(n, t)| format!("{n}:{t}")).collect();
            live += &format!("live:{f}={}\n", done.join(","));
        }
        live + &format!(
            "stars={stars}\nbest={}\nspeed={}\nzoom={}\nmusic={}\nsound={}\nfullscreen={}\ndaily_day={}\ndaily_total={}\nletter_seen={}\ndoor_open={}\nbadger_mode={}\nfriend={}\nkey={}\n",
            best.join(","), self.speed, self.zoom, self.music, self.sound, b(self.fullscreen),
            self.daily_day, self.daily_total, b(self.letter_seen), b(self.door_open), b(self.badger_mode), self.friend,
            hex(&self.key),
        )
    }

    pub fn store(&self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Сначала во временный файл: выключенный свет не должен стереть мамин прогресс.
        let tmp = p.with_extension("tmp");
        let ok = std::fs::write(&tmp, self.to_text()).and_then(|_| std::fs::rename(&tmp, &p));
        if let Err(e) = ok {
            warn!("не удалось сохранить прогресс: {e}");
        }
    }

    pub fn done(&self) -> usize {
        self.stars.iter().filter(|s| *s & DONE != 0).count()
    }
    /// Трудный уровень можно пропустить: открыты все пройденные и ещё четыре вперёд.
    pub fn unlocked(&self, n: usize) -> bool {
        n < self.done() + 4 || self.stars[n] & DONE != 0
    }
}

/// Сохраняет при каждом изменении.
pub fn autosave(save: Res<Save>, mut last: Local<Option<Save>>) {
    if last.is_none() {
        *last = Some(save.clone());
    } else if save.is_changed() && last.as_ref() != Some(&*save) {
        save.store();
        *last = Some(save.clone());
    }
}

/// Местное время: (год, месяц, день, час, минута, секунда).
pub fn local_time() -> (i32, u32, u32, u32, u32, u32) {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime {
            year: u16, month: u16, weekday: u16, day: u16, hour: u16, minute: u16, second: u16, ms: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(t: *mut SystemTime);
        }
        let mut t = SystemTime::default();
        // SAFETY: функция только заполняет переданную структуру, её раскладка совпадает с SYSTEMTIME.
        unsafe { GetLocalTime(&mut t) };
        (t.year as i32, t.month as u32, t.day as u32, t.hour as u32, t.minute as u32, t.second as u32)
    }
    #[cfg(not(windows))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let z = (s / 86400) as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + (m <= 2) as i64;
        let t = (s % 86400) as u32;
        (y as i32, m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32, t / 3600, t / 60 % 60, t % 60)
    }
}

/// Номер дня от 1 января 1970 года по местному календарю.
pub fn today() -> u32 {
    let (y, m, d, ..) = local_time();
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_survives_a_round_trip_and_garbage() {
        let mut s = Save::default();
        s.stars[3] = 7;
        s.best[3] = 1234;
        s.friend = "abc".into();
        s.key = [0xab; 32];
        s.fullscreen = false;
        s.badger_mode = true;
        s.live.entry("levels.d01".into()).or_default().insert(4, 900);
        s.live.entry("levels.d01".into()).or_default().insert(110, 55);
        s.live_at = Some(("levels.d01".into(), 5));
        assert!(Save::parse(&s.to_text()) == s);
        assert!(Save::parse("stars=\nkey=zz\n===\nspeed=9999") .speed == 140);
    }

    #[test]
    fn locked_levels_open_as_you_go() {
        let mut s = Save::default();
        assert!(s.unlocked(3) && !s.unlocked(4));
        s.stars[0] = DONE;
        assert!(s.unlocked(4) && !s.unlocked(5));
    }
}
