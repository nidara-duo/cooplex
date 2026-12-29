//! Уровни — обычные текстовые файлы, их можно рисовать в Блокноте.
//!
//! ```text
//! имя: Первые мандарины
//! нужно: 3
//! подсказка: Стрелки — ходить и копать
//! ---
//! ##########
//! #@..*..*E#
//! #..o..*..#
//! ##########
//! ```

use crate::world::{Cell, Floor, Tile, EMPTY};

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub name: String,
    pub hint: String,
    pub need: u16,
    pub w: i32,
    pub h: i32,
    pub cells: Vec<Cell>,
    pub floor: Vec<Floor>,
}

pub const MAX_W: usize = 100;
pub const MAX_H: usize = 60;

impl Level {
    pub fn parse(text: &str) -> Result<Level, String> {
        let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (head, map) = text.split_once("\n---\n").ok_or("нет строки --- перед картой")?;
        let mut name = String::from("Без имени");
        let mut hint = String::new();
        let mut need = None;
        for line in head.lines() {
            let Some((k, v)) = line.split_once(':') else { continue };
            let v = v.trim();
            match k.trim() {
                "имя" => name = v.to_string(),
                "подсказка" => hint = v.replace("\\n", "\n"),
                "нужно" => need = Some(v.parse::<u16>().map_err(|_| "«нужно» должно быть числом")?),
                _ => {}
            }
        }
        let rows: Vec<Vec<char>> = map
            .lines()
            .map(|l| l.trim_end().chars().collect::<Vec<_>>())
            .skip_while(|r| r.is_empty())
            .collect();
        let h = rows.iter().rposition(|r| !r.is_empty()).map_or(0, |i| i + 1);
        let w = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        if w < 3 || h < 3 || w > MAX_W || h > MAX_H {
            return Err(format!("размер карты {w}×{h}, а можно от 3×3 до {MAX_W}×{MAX_H}"));
        }
        let mut cells = vec![EMPTY; w * h];
        let mut floor = vec![Floor::None; w * h];
        for y in 0..h {
            for x in 0..w {
                let ch = rows[y].get(x).copied().unwrap_or(' ');
                let (c, f) = decode(ch)
                    .ok_or_else(|| format!("непонятный значок «{ch}»: строка {}, место {}", y + 1, x + 1))?;
                cells[y * w + x] = c;
                floor[y * w + x] = f;
            }
        }
        let count = |t: Tile| cells.iter().filter(|c| c.t == t).count();
        if count(Tile::Player) != 1 {
            return Err("нужен ровно один вход @".into());
        }
        if count(Tile::Exit) != 1 {
            return Err("нужен ровно один выход E".into());
        }
        for n in 0..4 {
            let k = cells.iter().filter(|c| c.t == Tile::Hole && c.a == n).count();
            if k != 0 && k != 2 {
                return Err(format!("лазов «{}» должно быть два, а их {k}", n + 1));
            }
        }
        let total = count(Tile::Mandarin) as u16;
        Ok(Level { name, hint, need: need.unwrap_or(total), w: w as i32, h: h as i32, cells, floor })
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("имя: {}\nнужно: {}\n", self.name, self.need);
        if !self.hint.is_empty() {
            s += &format!("подсказка: {}\n", self.hint.replace('\n', "\\n"));
        }
        s += "---\n";
        for y in 0..self.h {
            let row: String = (0..self.w)
                .map(|x| {
                    let i = (y * self.w + x) as usize;
                    encode(self.cells[i], self.floor[i])
                })
                .collect();
            s += row.trim_end();
            s.push('\n');
        }
        s
    }
}

const SYMBOLS: [(char, Tile, u8); 23] = [
    (' ', Tile::Empty, 0),
    ('.', Tile::Snow, 0),
    ('o', Tile::Rock, 0),
    ('*', Tile::Mandarin, 0),
    ('#', Tile::Stone, 0),
    ('=', Tile::Log, 0),
    ('%', Tile::Ice, 0),
    ('E', Tile::Exit, 0),
    ('x', Tile::Thorn, 0),
    ('+', Tile::Spark, 0),
    ('b', Tile::Cracker, 0),
    ('a', Tile::Key, 0),
    ('c', Tile::Key, 1),
    ('A', Tile::Door, 0),
    ('C', Tile::Door, 1),
    ('O', Tile::Balloon, 0),
    ('1', Tile::Hole, 0),
    ('2', Tile::Hole, 1),
    ('3', Tile::Hole, 2),
    ('4', Tile::Hole, 3),
    ('g', Tile::Gift, 0),
    ('@', Tile::Player, 0),
    // Валун, уже стоящий на жёлтой плите, встречается в головоломках.
    ('0', Tile::Rock, 0),
];

fn decode(ch: char) -> Option<(Cell, Floor)> {
    let f = match ch {
        'p' | '0' => Floor::Plate0,
        'q' => Floor::Plate1,
        'P' => Floor::Gate0,
        'Q' => Floor::Gate1,
        _ => Floor::None,
    };
    if f != Floor::None && ch != '0' {
        return Some((EMPTY, f));
    }
    SYMBOLS.iter().find(|s| s.0 == ch).map(|s| (Cell::new(s.1, s.2), f))
}

pub fn encode(c: Cell, f: Floor) -> char {
    if c.t == Tile::Empty || c.t == Tile::Leaving {
        return match f {
            Floor::None => ' ',
            Floor::Plate0 => 'p',
            Floor::Plate1 => 'q',
            Floor::Gate0 => 'P',
            Floor::Gate1 => 'Q',
        };
    }
    if c.t == Tile::Rock {
        return if f == Floor::Plate0 { '0' } else { 'o' };
    }
    let a = if matches!(c.t, Tile::Key | Tile::Door | Tile::Hole) { c.a } else { 0 };
    SYMBOLS.iter().find(|s| s.1 == c.t && s.2 == a).map_or('?', |s| s.0)
}
