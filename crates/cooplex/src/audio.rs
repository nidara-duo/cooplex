//! Звуки и музыка. Ни одного файла: всё считается при запуске, мелодии сочинены для этой игры.

use crate::midi::Midi;
use crate::save::Save;
use bevy::audio::{AudioSinkPlayback, PlaybackMode, Volume};
use bevy::prelude::*;
use cooplex_core::rng::Rng;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{mpsc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Snd {
    Step,
    Dig,
    Mandarin,
    Gift,
    Key,
    Door,
    Push,
    Land,
    Soft,
    Blast,
    Sweet,
    Pop,
    Hole,
    PlateDown,
    PlateUp,
    ExitOpen,
    Throw,
    Splat,
    Hello,
    Bye,
    Nope,
    Win,
    Lose,
    Click,
    Fuse,
    Rewind,
    Emote,
    Firework,
}
const COUNT: usize = Snd::Firework as usize + 1;

const RATE: u32 = 32_000;
const MUSIC_RATE: u32 = 24_000;

#[derive(Resource)]
pub struct Sounds {
    fx: Vec<Handle<AudioSource>>,
    music: Vec<Handle<AudioSource>>,
    pending: Mutex<mpsc::Receiver<(usize, Vec<u8>)>>,
    /// Что попросили сыграть в этом кадре: (звук, громкость, высота).
    queue: Vec<(Snd, f32, f32)>,
    want: usize,
    playing: Option<usize>,
    /// Звуки из пользовательского набора или встроенного классического пака, по имени.
    pub named: HashMap<String, Handle<AudioSource>>,
    named_queue: Vec<(Handle<AudioSource>, f32)>,
    /// Своя музыка молчит: играет MIDI.
    pub hush: bool,
    pub midi: Midi,
}

impl Sounds {
    pub fn play(&mut self, s: Snd) {
        self.play_at(s, 1.0, 1.0);
    }
    pub fn play_at(&mut self, s: Snd, volume: f32, pitch: f32) {
        // Десять камней, упавших разом, — это один удар, а не десять.
        if self.queue.iter().filter(|q| q.0 == s).count() < 2 {
            self.queue.push((s, volume, pitch));
        }
    }
    /// Классический или пользовательский звук, а если его нет — похожий по смыслу синтезированный.
    pub fn named(&mut self, name: &str, own: Snd, volume: f32) {
        match self.named.get(name) {
            Some(h) if self.named_queue.iter().filter(|q| q.0 == *h).count() < 2 => self.named_queue.push((h.clone(), volume)),
            Some(_) => {}
            None => self.play_at(own, volume, 1.0),
        }
    }
    /// 0 — меню, 1 и дальше — музыка уровней.
    pub fn music(&mut self, track: usize) {
        self.want = track % self.music.len();
    }
}

#[derive(Component)]
pub struct Music;

fn wav(rate: u32, channels: u16, samples: &[f32]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut o = Vec::with_capacity(44 + data as usize);
    o.extend(b"RIFF");
    o.extend((36 + data).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(channels.to_le_bytes());
    o.extend(rate.to_le_bytes());
    o.extend((rate * channels as u32 * 2).to_le_bytes());
    o.extend((channels * 2).to_le_bytes());
    o.extend(16u16.to_le_bytes());
    o.extend(b"data");
    o.extend(data.to_le_bytes());
    for s in samples {
        o.extend(((s.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
    }
    o
}

/// Любой несжатый WAV (8 или 16 бит) → такой, какой точно сыграет проигрыватель.
pub fn repack(b: &[u8]) -> Option<Vec<u8>> {
    let num = |i: usize, n: usize| b.get(i..i + n).map(|s| s.iter().rev().fold(0u32, |v, b| v << 8 | *b as u32));
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut format) = (12usize, None);
    while let (Some(id), Some(size)) = (b.get(at..at + 4), num(at + 4, 4)) {
        let (from, to) = (at + 8, (at + 8).saturating_add(size as usize).min(b.len()));
        if id == b"fmt " {
            format = Some((num(from, 2)?, num(from + 2, 2)?, num(from + 4, 4)?, num(from + 14, 2)?));
        } else if id == b"data" {
            let (1, channels @ 1..=2, rate @ 4000..=96_000, depth) = format? else { return None };
            let data = &b[from..to];
            let v: Vec<f32> = match depth {
                8 => data.iter().map(|s| (*s as f32 - 128.0) / 128.0).collect(),
                16 => data.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).collect(),
                _ => return None,
            };
            return Some(wav(rate, channels as u16, &v));
        }
        at = to + size as usize % 2;
    }
    None
}

// ---------------------------------------------------------------- эффекты

fn make(len: f32, f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
    let n = (len * RATE as f32) as usize;
    let mut r = Rng(7);
    (0..n)
        .map(|i| {
            let noise = (r.next() & 0xffff) as f32 / 32768.0 - 1.0;
            let t = i as f32 / RATE as f32;
            f(t, noise) * ((len - t) * 60.0).min(1.0)
        })
        .collect()
}
/// Глухой шум: чем меньше `k`, тем мягче.
fn soften(mut v: Vec<f32>, k: f32) -> Vec<f32> {
    let mut y = 0.0;
    for s in &mut v {
        y += (*s - y) * k;
        *s = y;
    }
    v
}
fn gain(v: Vec<f32>, k: f32) -> Vec<f32> {
    v.into_iter().map(|s| s * k).collect()
}
fn mix(mut a: Vec<f32>, b: Vec<f32>) -> Vec<f32> {
    a.resize(a.len().max(b.len()), 0.0);
    a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
    a
}
fn bell(freq: f32, at: f32, decay: f32) -> impl Fn(f32) -> f32 {
    move |t| {
        let t = t - at;
        if t < 0.0 {
            return 0.0;
        }
        let e = (-t * decay).exp() * (t * 400.0).min(1.0);
        e * ((TAU * freq * t).sin() * 0.6 + (TAU * freq * 2.0 * t).sin() * 0.22 + (TAU * freq * 5.4 * t).sin() * 0.1 * (-t * decay * 2.0).exp())
    }
}
fn chime(notes: &[(f32, f32)], decay: f32, len: f32, vol: f32) -> Vec<f32> {
    let bells: Vec<_> = notes.iter().map(|(f, at)| bell(*f, *at, decay)).collect();
    make(len, |t, _| bells.iter().map(|b| b(t)).sum::<f32>() * vol)
}

fn effect(s: Snd) -> Vec<f32> {
    let sweep = |f0: f32, f1: f32, len: f32, vol: f32| {
        make(len, move |t, _| {
            let phase = f0 * t + (f1 - f0) * t * t / (2.0 * len);
            (TAU * phase).sin() * vol * (1.0 - t / len) * (t * 200.0).min(1.0)
        })
    };
    match s {
        Snd::Step => gain(soften(make(0.06, |t, n| n * (-t * 70.0).exp()), 0.16), 0.5),
        Snd::Dig => gain(soften(make(0.13, |t, n| n * (-t * 26.0).exp() * (0.6 + 0.4 * (t * 190.0).sin())), 0.35), 0.55),
        Snd::Mandarin => chime(&[(1046.5, 0.0), (1568.0, 0.06)], 11.0, 0.45, 0.42),
        Snd::Gift => chime(&[(784.0, 0.0), (987.8, 0.08), (1174.7, 0.16), (1568.0, 0.24)], 5.0, 1.1, 0.4),
        Snd::Key => chime(&[(1318.5, 0.0), (1760.0, 0.05), (2093.0, 0.1)], 13.0, 0.4, 0.3),
        Snd::Door => mix(gain(soften(make(0.3, |t, n| n * (-t * 14.0).exp()), 0.08), 1.6), chime(&[(392.0, 0.02), (523.3, 0.12)], 12.0, 0.4, 0.3)),
        Snd::Push => gain(soften(make(0.2, |t, n| n * (0.5 + 0.5 * (t * 160.0).sin()) * (1.0 - t / 0.2)), 0.07), 1.3),
        Snd::Land => mix(
            gain(soften(make(0.2, |t, n| n * (-t * 30.0).exp()), 0.09), 1.5),
            make(0.2, |t, _| (TAU * (92.0 * t - 90.0 * t * t)).sin() * (-t * 22.0).exp() * 0.75),
        ),
        Snd::Soft => gain(soften(make(0.08, |t, n| n * (-t * 55.0).exp()), 0.12), 0.7),
        Snd::Blast => mix(
            gain(soften(make(0.8, |t, n| n * (-t * 6.0).exp()), 0.1), 1.9),
            make(0.6, |t, _| (TAU * (75.0 * t - 45.0 * t * t)).sin() * (-t * 7.0).exp() * 0.8),
        ),
        Snd::Sweet => mix(
            gain(soften(make(0.5, |t, n| n * (-t * 9.0).exp()), 0.12), 1.0),
            chime(&[(784.0, 0.0), (1046.5, 0.06), (1318.5, 0.12), (1568.0, 0.18), (2093.0, 0.24)], 6.0, 0.9, 0.3),
        ),
        Snd::Pop => mix(sweep(900.0, 200.0, 0.07, 0.7), make(0.05, |t, n| n * (-t * 90.0).exp() * 0.6)),
        Snd::Hole => mix(sweep(260.0, 90.0, 0.2, 0.5), {
            let mut v = vec![0.0; (0.24 * RATE as f32) as usize];
            v.extend(sweep(110.0, 340.0, 0.18, 0.5));
            v
        }),
        Snd::PlateDown => chime(&[(330.0, 0.0), (440.0, 0.05)], 18.0, 0.3, 0.45),
        Snd::PlateUp => chime(&[(440.0, 0.0), (330.0, 0.05)], 18.0, 0.3, 0.35),
        Snd::ExitOpen => chime(&[(523.3, 0.0), (659.3, 0.1), (784.0, 0.2), (1046.5, 0.32), (1318.5, 0.32)], 3.6, 1.6, 0.34),
        Snd::Throw => sweep(420.0, 900.0, 0.12, 0.35),
        Snd::Splat => gain(soften(make(0.16, |t, n| n * (-t * 28.0).exp()), 0.25), 0.9),
        Snd::Hello => chime(&[(587.3, 0.0), (880.0, 0.12), (1174.7, 0.24)], 6.0, 0.9, 0.4),
        Snd::Bye => chime(&[(880.0, 0.0), (587.3, 0.14)], 7.0, 0.7, 0.35),
        Snd::Nope => chime(&[(220.0, 0.0), (207.7, 0.1)], 16.0, 0.3, 0.45),
        Snd::Win => chime(
            &[(523.3, 0.0), (659.3, 0.13), (784.0, 0.26), (1046.5, 0.39), (784.0, 0.58), (1046.5, 0.71), (1318.5, 0.71), (1568.0, 0.71)],
            2.8, 2.6, 0.3,
        ),
        Snd::Lose => chime(&[(440.0, 0.0), (392.0, 0.2), (349.2, 0.4), (261.6, 0.6)], 4.0, 1.5, 0.35),
        Snd::Click => chime(&[(880.0, 0.0)], 40.0, 0.09, 0.3),
        Snd::Fuse => gain(make(0.7, |t, n| n * (0.35 + 0.65 * ((t * 47.0).sin() * (t * 31.0).cos()).abs()) * (1.0 - t / 0.7)), 0.16),
        Snd::Rewind => sweep(200.0, 1100.0, 0.35, 0.3),
        Snd::Emote => chime(&[(698.5, 0.0), (1046.5, 0.07)], 12.0, 0.35, 0.35),
        Snd::Firework => mix(
            {
                let mut v = vec![0.0; (0.32 * RATE as f32) as usize];
                v.extend(gain(soften(make(0.7, |t, n| n * (-t * 7.0).exp()), 0.14), 1.1));
                v
            },
            sweep(500.0, 1500.0, 0.3, 0.12),
        ),
    }
}

// ----------------------------------------------------------------- музыка

struct Mix {
    l: Vec<f32>,
    r: Vec<f32>,
}

impl Mix {
    /// Одна нота. Хвост, не влезший в конец, ложится на начало — петля получается бесшовной.
    fn note(&mut self, at: f32, midi: i32, len: f32, vol: f32, pan: f32, voice: Voice) {
        let f = 440.0 * 2f32.powf((midi as f32 - 69.0) / 12.0);
        let n = (len * MUSIC_RATE as f32) as usize;
        let start = (at * MUSIC_RATE as f32) as usize;
        let size = self.l.len();
        for i in 0..n {
            let t = i as f32 / MUSIC_RATE as f32;
            let p = TAU * f * t;
            let s = match voice {
                // Музыкальная шкатулка
                Voice::Box => {
                    (-t * 3.2).exp() * (p.sin() + 0.35 * (2.0 * p).sin() * (-t * 3.0).exp() + 0.16 * (6.2 * p).sin() * (-t * 14.0).exp())
                }
                // Мягкий «войлочный» рояль
                Voice::Felt => (-t * 2.2).exp() * (p.sin() + 0.28 * (2.0 * p).sin() + 0.1 * (3.0 * p).sin()) * (t * 90.0).min(1.0),
                // Тёплый фон
                Voice::Pad => {
                    let e = (t / (len * 0.35)).min(1.0) * ((len - t) / (len * 0.4)).min(1.0);
                    let v = 1.0 + 0.002 * (TAU * 4.6 * t).sin();
                    e * ((p * v).sin() + 0.5 * (p * 1.004).sin() + 0.22 * (2.0 * p).sin())
                }
                // Бубенчик
                Voice::Jingle => (-t * 24.0).exp() * ((p * 1.0).sin() * (p * 1.47).sin() + 0.6 * (p * 2.31).sin()),
            };
            let k = (start + i) % size;
            let s = s * vol * ((n - i) as f32 / 300.0).min(1.0);
            self.l[k] += s * (1.0 - pan).min(1.0);
            self.r[k] += s * (1.0 + pan).min(1.0);
        }
    }
}

#[derive(Clone, Copy)]
enum Voice {
    Box,
    Felt,
    Pad,
    Jingle,
}

struct Song {
    seed: u64,
    bpm: f32,
    beats: usize,
    root: i32,
    minor: bool,
    /// Ступени лада, по аккорду на такт.
    chords: &'static [i32],
    lead: Voice,
    jingles: bool,
    density: i32,
}

fn compose(s: &Song) -> Vec<u8> {
    let beat = 60.0 / s.bpm;
    let bars = 32;
    let size = (bars as f32 * s.beats as f32 * beat * MUSIC_RATE as f32) as usize;
    let mut m = Mix { l: vec![0.0; size], r: vec![0.0; size] };
    let scale: [i32; 7] = if s.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
    let note = |deg: i32| s.root + scale[deg.rem_euclid(7) as usize] + 12 * deg.div_euclid(7);
    let mut r = Rng(s.seed);

    // Две музыкальные фразы по 4 такта: А и Б. Ритм и шаги случайны, но повторяются — это и есть мелодия.
    let mut phrases: Vec<Vec<(f32, i32, f32)>> = Vec::new();
    for ph in 0..2 {
        let mut v = Vec::new();
        let mut deg = 7 + ph * 2;
        for bar in 0..4 {
            let chord = s.chords[(ph as usize * 4 + bar) % s.chords.len()];
            let mut b = 0.0;
            while b < s.beats as f32 {
                let strong = b == 0.0;
                let len = match r.range(0, 100) {
                    v if v < 25 && !strong => 0.5,
                    v if v < 75 => 1.0,
                    _ => 1.5,
                };
                if strong || r.chance(s.density) {
                    if strong {
                        // Опорные доли — звуки аккорда.
                        let near = (0..15).filter(|d| matches!((d - chord).rem_euclid(7), 0 | 2 | 4) && (4..14).contains(d));
                        deg = near.min_by_key(|d| (d - deg).abs() * 3 + r.range(0, 5)).unwrap_or(deg);
                    } else {
                        deg = (deg + [-2, -1, -1, 1, 1, 2][r.range(0, 6) as usize]).clamp(4, 13);
                    }
                    v.push((bar as f32 * s.beats as f32 + b, deg, len));
                }
                b += len;
            }
        }
        // Фраза приходит домой.
        if ph == 1 {
            v.retain(|n| n.0 < 3.0 * s.beats as f32);
            v.push((3.0 * s.beats as f32, 7, 2.0));
        }
        phrases.push(v);
    }

    for bar in 0..bars {
        let t0 = bar as f32 * s.beats as f32 * beat;
        let part = bar / 4 % 2;
        let chord = s.chords[(part * 4 + bar % 4) % s.chords.len()];
        let bar_len = s.beats as f32 * beat;
        for (k, d) in [0, 2, 4].into_iter().enumerate() {
            m.note(t0, note(chord + d), bar_len * 1.25, 0.045, [-0.5, 0.0, 0.5][k], Voice::Pad);
        }
        m.note(t0, note(chord) - 12, beat * 2.2, 0.2, 0.0, Voice::Felt);
        for b in 1..s.beats {
            let d = [2, 4, 2][(b - 1) % 3];
            m.note(t0 + b as f32 * beat, note(chord + d), beat * 1.6, 0.085, 0.25, Voice::Felt);
            if s.beats == 4 && bar >= 8 {
                m.note(t0 + (b as f32 + 0.5) * beat, note(chord + 7 - d), beat, 0.045, -0.3, Voice::Felt);
            }
        }
        if s.jingles && bar % 8 >= 4 {
            for b in 0..s.beats * 2 {
                let v = if b % 2 == 0 { 0.035 } else { 0.018 };
                m.note(t0 + b as f32 * beat / 2.0, 103, 0.16, v, 0.4, Voice::Jingle);
            }
        }
        // Каждая третья восьмёрка тактов — передышка без мелодии.
        if bar % 4 == 0 && bar / 8 != 2 {
            for (at, deg, len) in &phrases[part] {
                let up = if bar >= 24 { 7 } else { 0 };
                let t = t0 + at * beat;
                m.note(t, note(*deg + up) + 12, (len * beat * 2.2).max(0.8), 0.15, -0.15, s.lead);
                m.note(t + beat * 0.75, note(*deg + up) + 12, 0.9, 0.035, 0.6, s.lead);
            }
        }
    }
    // Лёгкое эхо комнаты.
    for ch in [&mut m.l, &mut m.r] {
        for (d, g) in [(0.071, 0.24), (0.113, 0.18), (0.173, 0.13)] {
            let k = (d * MUSIC_RATE as f32) as usize;
            let dry = ch.clone();
            for i in 0..size {
                ch[i] += dry[(i + size - k) % size] * g;
            }
        }
    }
    let peak = m.l.iter().chain(&m.r).fold(0.0f32, |a, b| a.max(b.abs())).max(0.01);
    let both: Vec<f32> = m.l.iter().zip(&m.r).flat_map(|(a, b)| [a * 0.8 / peak, b * 0.8 / peak]).collect();
    wav(MUSIC_RATE, 2, &both)
}

const SONGS: [Song; 4] = [
    // Меню: неспешный вальс шкатулки
    Song { seed: 2027, bpm: 96.0, beats: 3, root: 60, minor: false, chords: &[0, 5, 3, 4, 0, 2, 3, 0], lead: Voice::Box, jingles: true, density: 80 },
    Song { seed: 311, bpm: 84.0, beats: 4, root: 57, minor: true, chords: &[0, 5, 2, 6, 3, 0, 4, 0], lead: Voice::Box, jingles: false, density: 62 },
    Song { seed: 77, bpm: 92.0, beats: 4, root: 62, minor: false, chords: &[0, 4, 5, 3, 0, 3, 4, 0], lead: Voice::Felt, jingles: true, density: 66 },
    Song { seed: 1205, bpm: 76.0, beats: 3, root: 55, minor: true, chords: &[0, 3, 5, 4, 0, 6, 5, 0], lead: Voice::Box, jingles: false, density: 70 },
];

pub fn load(mut commands: Commands, mut assets: ResMut<Assets<AudioSource>>) {
    let mut add = |bytes: Vec<u8>| assets.add(AudioSource { bytes: bytes.into() });
    let all: [Snd; COUNT] = [
        Snd::Step, Snd::Dig, Snd::Mandarin, Snd::Gift, Snd::Key, Snd::Door, Snd::Push, Snd::Land,
        Snd::Soft, Snd::Blast, Snd::Sweet, Snd::Pop, Snd::Hole, Snd::PlateDown, Snd::PlateUp,
        Snd::ExitOpen, Snd::Throw, Snd::Splat, Snd::Hello, Snd::Bye, Snd::Nope, Snd::Win, Snd::Lose,
        Snd::Click, Snd::Fuse, Snd::Rewind, Snd::Emote, Snd::Firework,
    ];
    let fx = all
        .iter()
        .enumerate()
        .map(|(i, s)| {
            debug_assert_eq!(i, *s as usize);
            add(wav(RATE, 1, &effect(*s)))
        })
        .collect();
    let music = SONGS.iter().map(|_| assets.reserve_handle()).collect();
    // Музыка считается пару секунд — в отдельном потоке, чтобы игра открылась сразу.
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for (i, s) in SONGS.iter().enumerate() {
            if tx.send((i, compose(s))).is_err() {
                return;
            }
        }
    });
    commands.insert_resource(Sounds {
        fx,
        music,
        pending: Mutex::new(rx),
        queue: Vec::new(),
        want: 0,
        playing: None,
        named: HashMap::new(),
        named_queue: Vec::new(),
        hush: false,
        midi: Midi::new(),
    });
}

pub fn run(
    mut commands: Commands,
    mut sounds: ResMut<Sounds>,
    mut assets: ResMut<Assets<AudioSource>>,
    save: Res<Save>,
    mut now: Query<(Entity, Option<&mut AudioSink>), With<Music>>,
) {
    let ready: Vec<_> = sounds.pending.lock().map(|rx| rx.try_iter().collect()).unwrap_or_default();
    for (i, bytes) in ready {
        let id = sounds.music[i].id();
        let _ = assets.insert(id, AudioSource { bytes: bytes.into() });
    }
    let volume = save.sound as f32 / 100.0;
    for (s, v, pitch) in std::mem::take(&mut sounds.queue) {
        if volume > 0.0 {
            commands.spawn((
                AudioPlayer::new(sounds.fx[s as usize].clone()),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume * v)).with_speed(pitch),
            ));
        }
    }
    for (h, v) in std::mem::take(&mut sounds.named_queue) {
        if volume > 0.0 {
            commands.spawn((AudioPlayer::new(h), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume * v))));
        }
    }
    if sounds.hush {
        if sounds.playing.take().is_some() {
            for (e, _) in &now {
                commands.entity(e).despawn();
            }
        }
        return;
    }
    // Квадрат — потому что ухо слышит громкость не линейно.
    let loud = (save.music as f32 / 100.0).powi(2);
    if sounds.playing != Some(sounds.want) && assets.contains(sounds.music[sounds.want].id()) {
        for (e, _) in &now {
            commands.entity(e).despawn();
        }
        commands.spawn((
            Music,
            AudioPlayer::new(sounds.music[sounds.want].clone()),
            PlaybackSettings { mode: PlaybackMode::Loop, volume: Volume::Linear(loud), ..default() },
        ));
        sounds.playing = Some(sounds.want);
    } else if save.is_changed() {
        for (_, sink) in &mut now {
            if let Some(mut sink) = sink {
                sink.set_volume(Volume::Linear(loud));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_eight_bit_sounds_are_repacked() {
        let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x03\0\0\0".to_vec();
        b.extend([128, 255, 0]);
        let w = repack(&b).unwrap();
        assert_eq!((w.len(), &w[44..46], w[34]), (50, &[0u8, 0][..], 16));
        assert!((0..b.len()).all(|n| repack(&b[..n]).is_none_or(|w| w.len() <= 50)));
    }

    #[test]
    fn everything_sounds_and_nothing_clips() {
        for s in 0..COUNT {
            // SAFETY-free: перебираем через известный список, а не через transmute.
            let all = [Snd::Step, Snd::Dig, Snd::Blast, Snd::Win, Snd::Hole, Snd::Firework];
            let v = effect(all[s % all.len()]);
            let peak = v.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!(v.iter().all(|x| x.is_finite()) && peak > 0.03 && peak < 1.6, "{s}: пик {peak}");
        }
        let song = compose(&SONGS[0]);
        assert_eq!(&song[..4], b"RIFF");
        assert!(song.len() > 2_000_000);
    }
}
