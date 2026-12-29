//! Музыка в формате MIDI: её играет сам Windows, как и в WinPlex. Другие системы молчат.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

pub struct Midi {
    tx: Sender<Vec<PathBuf>>,
    playing: bool,
}

impl Midi {
    pub fn new() -> Midi {
        let (tx, rx) = channel();
        // Устройство MIDI привязано к потоку, поэтому у музыки поток свой.
        std::thread::spawn(move || play(rx, &AtomicU32::new(0)));
        Midi { tx, playing: false }
    }

    pub fn set(&mut self, on: bool, tunes: &[PathBuf]) {
        let on = on && !tunes.is_empty();
        if on != self.playing {
            self.playing = on;
            let _ = self.tx.send(if on { tunes.to_vec() } else { Vec::new() });
        }
    }
}

/// Играет присланный список по кругу, пока не пришлют другой; `started` считает запуски мелодий.
fn play(rx: Receiver<Vec<PathBuf>>, started: &AtomicU32) {
    let mut list: Vec<PathBuf> = Vec::new();
    let mut n = std::process::id() as usize;
    // Каким словом Windows называет «стоит»: на русской системе оно может быть не английским,
    // поэтому запоминаем ответ сразу после открытия файла, до начала игры.
    let mut idle = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(new) => list = new,
            Err(RecvTimeoutError::Timeout) => {
                let now = mci("status cooplex mode");
                if list.is_empty() || (now.is_some() && now != idle) {
                    continue;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        mci("close cooplex");
        if !list.is_empty() {
            n += 1;
            let file = list[n % list.len()].display();
            mci(&format!("open \"{file}\" type sequencer alias cooplex"));
            idle = mci("status cooplex mode");
            if mci("play cooplex").is_some() {
                started.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    mci("close cooplex");
}

/// Команда проигрывателю Windows; `None`, если она не удалась.
#[cfg(windows)]
fn mci(command: &str) -> Option<String> {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn mciSendStringW(command: *const u16, answer: *mut u16, size: u32, window: isize) -> u32;
    }
    let text: Vec<u16> = command.encode_utf16().chain([0]).collect();
    let mut answer = [0u16; 128];
    // SAFETY: строка завершена нулём, а размер буфера ответа передан верно.
    let code = unsafe { mciSendStringW(text.as_ptr(), answer.as_mut_ptr(), answer.len() as u32, 0) };
    let n = answer.iter().position(|c| *c == 0).unwrap_or(0);
    (code == 0).then(|| String::from_utf16_lossy(&answer[..n]))
}
#[cfg(not(windows))]
fn mci(_command: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Беззвучная мелодия на четыре секунды: доигрывает и сменяется следующей, а не дёргается с начала.
    /// Нужна звуковая карта: `cargo test -p cooplex --release -- --ignored tunes`.
    #[test]
    #[ignore]
    fn tunes_follow_one_another() {
        let dir = std::env::temp_dir().join(format!("cooplex midi {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Длину мелодии задаёт последнее событие, поэтому в конце — ещё одна смена инструмента.
        let mut b = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0b".to_vec();
        b.extend([0, 0xC0, 0, 0x86, 0, 0xC0, 0, 0, 0xFF, 0x2F, 0]);
        let file = dir.join("тишина.mid");
        std::fs::write(&file, b).unwrap();
        let (tx, rx) = channel();
        let started = Arc::new(AtomicU32::new(0));
        let count = started.clone();
        let player = std::thread::spawn(move || play(rx, &count));
        tx.send(vec![file]).unwrap();
        // Когда запустилась мелодия номер `n`, в секундах.
        let begin = std::time::Instant::now();
        let when = |n: u32| {
            while started.load(Ordering::Relaxed) < n && begin.elapsed().as_secs() < 30 {
                std::thread::sleep(Duration::from_millis(20));
            }
            begin.elapsed().as_secs_f32()
        };
        let (first, second, third) = (when(1), when(2), when(3));
        drop(tx);
        player.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        println!("запуски: {first:.1}, {second:.1}, {third:.1} с");
        assert!(first < 8.0, "мелодия не запустилась");
        for gap in [second - first, third - second] {
            assert!((4.0..9.0).contains(&gap), "между мелодиями {gap:.1} с");
        }
    }
}
