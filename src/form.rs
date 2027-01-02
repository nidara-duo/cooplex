//! Картинки и звуки из пользовательских ресурсов.
//!
//! Программа написана на Delphi, и её картинки со звуками лежат внутри exe обычными данными формы
//! (`TPF0`): имя, размер кадра, цвет прозрачности, точки. Здесь читаются только они — код программы
//! не разбирается, а на диск ничего не выгружается.

use std::path::{Path, PathBuf};

/// Лист с кадрами анимации, точки RGBA сверху вниз.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub list: String,
    pub name: String,
    pub w: usize,
    pub h: usize,
    pub frame_w: usize,
    pub frame_h: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub name: String,
    pub wav: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub sheets: Vec<Sheet>,
    pub waves: Vec<Wave>,
}

impl Media {
    pub fn sheet(&self, list: &str, name: &str) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.list == list && s.name.eq_ignore_ascii_case(name))
    }
}

/// Ищет в папке программу, в которой видны картинки (сжатая упаковщиком не подойдёт).
pub fn find(dir: &Path) -> Option<(PathBuf, Media)> {
    let mut exes: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
        .collect();
    exes.sort();
    exes.into_iter().find_map(|p| {
        let bytes = std::fs::read(&p).ok().filter(|b| b.len() < 64 << 20)?;
        read(&bytes).map(|m| (p, m))
    })
}

pub fn read(exe: &[u8]) -> Option<Media> {
    let mark = b"TPF0\x09TMainForm";
    let at = exe.windows(mark.len()).position(|w| w == mark)?;
    let mut r = Reader { b: exe, at: at + 4 };
    let mut out = Media::default();
    r.object(&mut out, 0)?;
    (!out.sheets.is_empty()).then_some(out)
}

enum Value {
    Int(i64),
    Word(String),
    Flag(bool),
    Data(Vec<u8>),
    Items(Vec<Vec<(String, Value)>>),
    Other,
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }
    fn u32(&mut self) -> Option<usize> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }
    fn word(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        self.take(n).map(|b| b.iter().map(|c| *c as char).collect())
    }

    fn props(&mut self) -> Option<Vec<(String, Value)>> {
        let mut v = Vec::new();
        while self.peek()? != 0 {
            let name = self.word()?;
            let value = self.value(0)?;
            v.push((name, value));
        }
        self.at += 1;
        Some(v)
    }

    fn value(&mut self, depth: u8) -> Option<Value> {
        if depth > 20 {
            return None;
        }
        let kind = self.u8()?;
        Some(match kind {
            0 | 13 => Value::Other,
            1 => {
                while self.peek()? != 0 {
                    self.value(depth + 1)?;
                }
                self.at += 1;
                Value::Other
            }
            2 => Value::Int(self.u8()? as i8 as i64),
            3 => Value::Int(self.take(2).map(|b| i16::from_le_bytes([b[0], b[1]]))? as i64),
            4 => Value::Int(self.u32()? as u32 as i32 as i64),
            5 => self.take(10).map(|_| Value::Other)?,
            6 | 7 => Value::Word(self.word()?),
            8 => Value::Flag(false),
            9 => Value::Flag(true),
            10 | 12 | 20 => {
                let n = self.u32()?;
                Value::Data(self.take(n)?.to_vec())
            }
            11 => {
                while !self.word()?.is_empty() {}
                Value::Other
            }
            14 => {
                let mut items = Vec::new();
                while self.peek()? != 0 {
                    if matches!(self.peek()?, 2..=4) {
                        self.value(depth + 1)?;
                    }
                    if self.u8()? != 1 {
                        return None;
                    }
                    items.push(self.props()?);
                }
                self.at += 1;
                Value::Items(items)
            }
            15 => self.take(4).map(|_| Value::Other)?,
            16 | 17 | 19 | 21 => self.take(8).map(|_| Value::Other)?,
            18 => {
                let n = self.u32()?;
                self.take(n.checked_mul(2)?).map(|_| Value::Other)?
            }
            _ => return None,
        })
    }

    fn object(&mut self, out: &mut Media, depth: u8) -> Option<()> {
        if depth > 20 {
            return None;
        }
        // Необязательные флаги перед именем класса.
        if self.peek()? & 0xf0 == 0xf0 {
            let flags = self.u8()?;
            if flags & 2 != 0 {
                self.value(0)?;
            }
        }
        let class = self.word()?;
        let name = self.word()?;
        for (key, value) in self.props()? {
            let (true, Value::Items(items)) = (key == "Items", value) else { continue };
            match class.as_str() {
                "TDXImageList" => out.sheets.extend(items.into_iter().filter_map(|i| sheet(&name, i))),
                "TDXWaveList" => out.waves.extend(items.into_iter().filter_map(wave)),
                _ => {}
            }
        }
        while self.peek()? != 0 {
            self.object(out, depth + 1)?;
        }
        self.at += 1;
        Some(())
    }
}

fn wave(item: Vec<(String, Value)>) -> Option<Wave> {
    let (mut name, mut wav) = (String::new(), Vec::new());
    for (k, v) in item {
        match (k.as_str(), v) {
            ("Name", Value::Word(s)) => name = s,
            ("Wave.WAVE", Value::Data(d)) => wav = d,
            _ => {}
        }
    }
    wav.starts_with(b"RIFF").then_some(Wave { name, wav })
}

fn sheet(list: &str, item: Vec<(String, Value)>) -> Option<Sheet> {
    let (mut name, mut data, mut key, mut clear) = (String::new(), Vec::new(), 0u32, true);
    let (mut fw, mut fh) = (0, 0);
    for (k, v) in item {
        match (k.as_str(), v) {
            ("Name", Value::Word(s)) => name = s,
            ("PatternWidth", Value::Int(n)) => fw = n.max(0) as usize,
            ("PatternHeight", Value::Int(n)) => fh = n.max(0) as usize,
            ("Transparent", Value::Flag(b)) => clear = b,
            ("TransparentColor", Value::Int(n)) => key = n as u32,
            ("TransparentColor", Value::Word(s)) => {
                key = match s.as_str() {
                    "clWhite" => 0xff_ffff,
                    "clRed" => 0x00_00ff,
                    "clLime" => 0x00_ff00,
                    "clBlue" => 0xff_0000,
                    "clAqua" => 0xff_ff00,
                    "clFuchsia" => 0xff_00ff,
                    "clYellow" => 0x00_ffff,
                    _ => 0,
                }
            }
            ("Picture.Data", Value::Data(d)) => data = d,
            _ => {}
        }
    }
    let (w, h, rgba) = bitmap(&data, clear.then_some(key))?;
    let or = |v: usize, all: usize| if v == 0 { all } else { v.min(all) };
    Some(Sheet { list: list.to_string(), name, w, h, frame_w: or(fw, w), frame_h: or(fh, h), rgba })
}

/// Сжатие повторов BMP (RLE8 и RLE4) → обычные строки. Обрыв данных оставляет остаток нулевым.
fn unpack(src: &[u8], w: usize, h: usize, depth: usize, stride: usize) -> Vec<u8> {
    let mut out = vec![0u8; stride * h];
    let (mut x, mut y) = (0usize, 0usize);
    let mut put = |x: &mut usize, y: usize, v: u8| {
        if *x < w && y < h {
            if depth == 8 {
                out[y * stride + *x] = v;
            } else {
                out[y * stride + *x / 2] |= (v & 15) << (4 - *x % 2 * 4);
            }
        }
        *x += 1;
    };
    let nibble = |b: u8, i: usize| if depth == 8 { b } else if i % 2 == 0 { b >> 4 } else { b & 15 };
    let mut s = src.iter().copied();
    while let (Some(n), Some(v)) = (s.next(), s.next()) {
        match (n, v) {
            (0, 0) => (x, y) = (0, y + 1),
            (0, 1) => break,
            (0, 2) => {
                let (Some(dx), Some(dy)) = (s.next(), s.next()) else { break };
                (x, y) = (x + dx as usize, y + dy as usize);
            }
            (0, n) => {
                let n = n as usize;
                let bytes = if depth == 8 { n } else { n.div_ceil(2) };
                let run: Vec<u8> = s.by_ref().take(bytes + bytes % 2).collect();
                for i in 0..n {
                    let Some(b) = run.get(if depth == 8 { i } else { i / 2 }) else { break };
                    put(&mut x, y, nibble(*b, i));
                }
            }
            (n, v) => (0..n as usize).for_each(|i| put(&mut x, y, nibble(v, i))),
        }
        if y >= h {
            break;
        }
    }
    out
}

/// Обычный BMP: у TDIB он идёт без файлового заголовка, у TBitmap — с ним.
fn bitmap(data: &[u8], key: Option<u32>) -> Option<(usize, usize, Vec<u8>)> {
    let skip = 1 + *data.first()? as usize;
    let mut d = data.get(skip..)?;
    if let Some(i) = (0..=4).find(|i| d.get(*i..*i + 2) == Some(b"BM")) {
        d = d.get(i + 14..)?;
    }
    let u16_at = |i: usize| d.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let i32_at = |i: usize| d.get(i..i + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let head = i32_at(0)? as usize;
    let (w, high) = (i32_at(4)?, i32_at(8)?);
    let h = high.unsigned_abs() as usize;
    if head != 40 || !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
        return None;
    }
    let w = w as usize;
    let depth = u16_at(14)?;
    let packed = match (i32_at(16)?, depth) {
        (0, _) => false,
        (1, 8) | (2, 4) => true,
        (3, 16 | 32) => false,
        _ => return None,
    };
    // Где в точке лежат красный, зелёный и синий: по умолчанию 5-5-5, иначе — как записано в файле.
    let named = i32_at(16)? == 3;
    let mut masks = if depth == 16 { [0x7c00u32, 0x03e0, 0x001f] } else { [0xff_0000, 0x00_ff00, 0x00_00ff] };
    if named {
        for (i, m) in masks.iter_mut().enumerate() {
            *m = i32_at(head + i * 4)? as u32;
        }
    }
    let part = |v: u32, m: u32| if m == 0 { 0 } else { ((v & m) >> m.trailing_zeros()) as u64 * 255 / (m >> m.trailing_zeros()) as u64 } as u8;
    let head = head + if named { 12 } else { 0 };
    let colors = match (depth, i32_at(32)? as usize) {
        (1 | 4 | 8, 0) => 1 << depth,
        (1 | 4 | 8, n) => n.min(256),
        _ => 0,
    };
    let palette = d.get(head..head + colors * 4)?;
    let stride = (w * depth + 31) / 32 * 4;
    let mut bits = d.get(head + colors * 4..)?;
    let plain;
    if packed {
        plain = unpack(bits, w, h, depth, stride);
        bits = &plain;
    }
    // Цвет вида 0x01000000 + n — это номер в палитре.
    let key = key.map(|k| match palette.get((k & 0xff) as usize * 4..) {
        Some([b, g, r, ..]) if k >> 24 == 1 => [*r, *g, *b],
        _ => [k as u8, (k >> 8) as u8, (k >> 16) as u8],
    });
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = bits.get(if high > 0 { h - 1 - y } else { y } * stride..)?;
        for x in 0..w {
            let index = |i: usize| palette.get(i * 4..i * 4 + 3).map_or([0; 3], |c| [c[2], c[1], c[0]]);
            let c = match depth {
                8 => index(*row.get(x)? as usize),
                4 => index((*row.get(x / 2)? >> (4 - x % 2 * 4) & 15) as usize),
                1 => index((*row.get(x / 8)? >> (7 - x % 8) & 1) as usize),
                16 | 24 | 32 => {
                    let p = row.get(x * depth / 8..(x + 1) * depth / 8)?;
                    let v = p.iter().rev().fold(0u32, |v, b| v << 8 | *b as u32);
                    masks.map(|m| part(v, m))
                }
                _ => return None,
            };
            out.extend(c);
            out.push(if key == Some(c) { 0 } else { 255 });
        }
    }
    Some((w, h, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(o: &mut Vec<u8>, s: &str) {
        o.push(s.len() as u8);
        o.extend(s.as_bytes());
    }

    /// Крошечная форма с картинкой 2×2 и звуком — без единого чужого файла.
    fn sample() -> Vec<u8> {
        let mut pic = Vec::new();
        word(&mut pic, "TDIB");
        for v in [40u32, 2, 2, 1 | 24 << 16, 0, 16, 0, 0, 0, 0] {
            pic.extend(v.to_le_bytes());
        }
        // Снизу вверх, BGR, строки дополнены до 4 байт.
        pic.extend([0, 0, 0, 255, 0, 0, 0, 0]);
        pic.extend([0, 0, 255, 0, 255, 0, 0, 0]);
        let mut o = b"MZ....TPF0".to_vec();
        word(&mut o, "TMainForm");
        word(&mut o, "MainForm");
        word(&mut o, "Color");
        o.push(7);
        word(&mut o, "clBlack");
        o.push(0);
        for (class, key, data) in [("TDXImageList", "Picture.Data", &pic[..]), ("TDXWaveList", "Wave.WAVE", b"RIFF1234WAVE")] {
            word(&mut o, class);
            word(&mut o, "List");
            word(&mut o, "Items");
            o.extend([14, 1]);
            word(&mut o, "Name");
            o.push(6);
            word(&mut o, "probe");
            word(&mut o, "PatternWidth");
            o.extend([2, 1]);
            word(&mut o, "TransparentColor");
            o.extend([2, 0]);
            word(&mut o, key);
            o.push(10);
            o.extend((data.len() as u32).to_le_bytes());
            o.extend(data);
            o.extend([0, 0, 0, 0]);
        }
        o.extend([0, 0]);
        o
    }

    #[test]
    fn reads_sixteen_bit_colors_with_masks() {
        let mut pic = vec![0u8];
        for v in [40u32, 2, 1, 1 | 16 << 16, 3, 4, 0, 0, 0, 0, 0xf800, 0x07e0, 0x001f] {
            pic.extend(v.to_le_bytes());
        }
        pic.extend([0x00, 0xf8, 0xe0, 0x07]);
        assert_eq!(bitmap(&pic, Some(0x00_00ff)).unwrap().2, [255, 0, 0, 0, 0, 255, 0, 255]);
    }

    #[test]
    fn unpacks_runs_literals_and_jumps() {
        // Повтор 3×7, конец строки, три точки подряд (с выравниванием), конец картинки.
        assert_eq!(unpack(&[3, 7, 0, 0, 0, 3, 1, 2, 3, 0, 0, 1], 3, 2, 8, 4), [7, 7, 7, 0, 1, 2, 3, 0]);
        // Прыжок на точку вправо и строку вверх; у RLE4 две точки в байте.
        assert_eq!(unpack(&[0, 2, 1, 1, 2, 0x5a, 0, 1], 4, 2, 4, 4), [0, 0, 0, 0, 0x05, 0xa0, 0, 0]);
    }

    #[test]
    fn reads_a_form_and_survives_truncation() {
        let b = sample();
        let m = read(&b).expect("форма читается");
        let s = m.sheet("List", "PROBE").unwrap();
        assert_eq!((s.w, s.h, s.frame_w, s.frame_h), (2, 2, 1, 2));
        assert_eq!(s.rgba, [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0, 0, 255, 255]);
        assert_eq!(m.waves[0].name, "probe");
        for n in 0..b.len() {
            let _ = read(&b[..n]);
        }
    }
}
