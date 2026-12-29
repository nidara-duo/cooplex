//! Classic Supaplex / WinPlex `.dat` and `.dXX` level pack parser.

use std::error::Error;
use std::fmt;
use std::fs;
use std::path::Path;

/// Number of columns in a Supaplex / WinPlex level grid.
pub const LEVEL_WIDTH: usize = 60;
/// Number of rows in a Supaplex / WinPlex level grid.
pub const LEVEL_HEIGHT: usize = 24;
/// Total number of tile cells per level (`60 * 24 = 1440`).
pub const GRID_SIZE: usize = LEVEL_WIDTH * LEVEL_HEIGHT;
/// Total byte length of one complete level record in `levels.dat` / `levels.dXX`.
pub const LEVEL_BYTE_SIZE: usize = 1536;
/// Maximum number of special port records stored in the 96-byte level footer.
pub const MAX_SPECIAL_PORTS: usize = 10;

/// Errors returned while loading or parsing a level pack.
#[derive(Debug)]
pub enum LevelError {
    /// Underlying filesystem error.
    Io(std::io::Error),
    /// Input buffer is smaller than a single 1,536-byte level record.
    TooShort { actual: usize, minimum: usize },
}

impl fmt::Display for LevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LevelError::Io(err) => write!(f, "I/O error reading level pack: {err}"),
            LevelError::TooShort { actual, minimum } => {
                write!(f, "level pack too short: {actual} bytes (minimum {minimum} bytes)")
            }
        }
    }
}

impl Error for LevelError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            LevelError::Io(err) => Some(err),
            LevelError::TooShort { .. } => None,
        }
    }
}

impl From<std::io::Error> for LevelError {
    fn from(err: std::io::Error) -> Self {
        LevelError::Io(err)
    }
}

/// Playfield cell types used in Supaplex / WinPlex level grids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Empty,
    Zonk,
    Base,
    Murphy,
    Infotron,
    RamChip,
    Wall,
    Exit,
    FloppyOrange,
    PortRight,
    PortDown,
    PortLeft,
    PortUp,
    SpPortRight,
    SpPortDown,
    SpPortLeft,
    SpPortUp,
    SnikSnak,
    FloppyYellow,
    Terminal,
    FloppyRed,
    PortVertical,
    PortHorizontal,
    PortCross,
    Electron,
    Bug,
    RamLeft,
    RamRight,
    Hardware1,
    Hardware2,
    Hardware3,
    Hardware4,
    Hardware5,
    Hardware6,
    Hardware7,
    Hardware8,
    Hardware9,
    Hardware10,
    RamTop,
    RamBottom,
    /// Classic custom-pack extension tile (`0x28`) representing an invisible wall.
    InvisibleWall,
    /// Non-standard or ASCII-art tile byte found in custom level packs.
    Unknown(u8),
}

impl Tile {
    /// Decodes a raw level byte into a [`Tile`].
    pub fn from_u8(byte: u8) -> Self {
        match byte {
            0x00 => Tile::Empty,
            0x01 => Tile::Zonk,
            0x02 => Tile::Base,
            0x03 => Tile::Murphy,
            0x04 => Tile::Infotron,
            0x05 => Tile::RamChip,
            0x06 => Tile::Wall,
            0x07 => Tile::Exit,
            0x08 => Tile::FloppyOrange,
            0x09 => Tile::PortRight,
            0x0A => Tile::PortDown,
            0x0B => Tile::PortLeft,
            0x0C => Tile::PortUp,
            0x0D => Tile::SpPortRight,
            0x0E => Tile::SpPortDown,
            0x0F => Tile::SpPortLeft,
            0x10 => Tile::SpPortUp,
            0x11 => Tile::SnikSnak,
            0x12 => Tile::FloppyYellow,
            0x13 => Tile::Terminal,
            0x14 => Tile::FloppyRed,
            0x15 => Tile::PortVertical,
            0x16 => Tile::PortHorizontal,
            0x17 => Tile::PortCross,
            0x18 => Tile::Electron,
            0x19 => Tile::Bug,
            0x1A => Tile::RamLeft,
            0x1B => Tile::RamRight,
            0x1C => Tile::Hardware1,
            0x1D => Tile::Hardware2,
            0x1E => Tile::Hardware3,
            0x1F => Tile::Hardware4,
            0x20 => Tile::Hardware5,
            0x21 => Tile::Hardware6,
            0x22 => Tile::Hardware7,
            0x23 => Tile::Hardware8,
            0x24 => Tile::Hardware9,
            0x25 => Tile::Hardware10,
            0x26 => Tile::RamTop,
            0x27 => Tile::RamBottom,
            0x28 => Tile::InvisibleWall,
            other => Tile::Unknown(other),
        }
    }

    /// Encodes a [`Tile`] back into its raw byte representation.
    pub fn to_u8(self) -> u8 {
        match self {
            Tile::Empty => 0x00,
            Tile::Zonk => 0x01,
            Tile::Base => 0x02,
            Tile::Murphy => 0x03,
            Tile::Infotron => 0x04,
            Tile::RamChip => 0x05,
            Tile::Wall => 0x06,
            Tile::Exit => 0x07,
            Tile::FloppyOrange => 0x08,
            Tile::PortRight => 0x09,
            Tile::PortDown => 0x0A,
            Tile::PortLeft => 0x0B,
            Tile::PortUp => 0x0C,
            Tile::SpPortRight => 0x0D,
            Tile::SpPortDown => 0x0E,
            Tile::SpPortLeft => 0x0F,
            Tile::SpPortUp => 0x10,
            Tile::SnikSnak => 0x11,
            Tile::FloppyYellow => 0x12,
            Tile::Terminal => 0x13,
            Tile::FloppyRed => 0x14,
            Tile::PortVertical => 0x15,
            Tile::PortHorizontal => 0x16,
            Tile::PortCross => 0x17,
            Tile::Electron => 0x18,
            Tile::Bug => 0x19,
            Tile::RamLeft => 0x1A,
            Tile::RamRight => 0x1B,
            Tile::Hardware1 => 0x1C,
            Tile::Hardware2 => 0x1D,
            Tile::Hardware3 => 0x1E,
            Tile::Hardware4 => 0x1F,
            Tile::Hardware5 => 0x20,
            Tile::Hardware6 => 0x21,
            Tile::Hardware7 => 0x22,
            Tile::Hardware8 => 0x23,
            Tile::Hardware9 => 0x24,
            Tile::Hardware10 => 0x25,
            Tile::RamTop => 0x26,
            Tile::RamBottom => 0x27,
            Tile::InvisibleWall => 0x28,
            Tile::Unknown(other) => other,
        }
    }

    /// Returns `true` if falling objects (zonks/infotrons) can roll off this tile.
    pub fn is_rounded(self) -> bool {
        matches!(
            self,
            Tile::Zonk
                | Tile::Infotron
                | Tile::RamChip
                | Tile::RamLeft
                | Tile::RamRight
                | Tile::RamTop
                | Tile::RamBottom
        )
    }

    /// Returns `true` if this tile is one of the four directional special ports (`0x0D..=0x10`).
    pub fn is_special_port(self) -> bool {
        matches!(
            self,
            Tile::SpPortRight | Tile::SpPortDown | Tile::SpPortLeft | Tile::SpPortUp
        )
    }

    /// Returns `true` if this tile is one of the 10 indestructible hardware blocks (`0x1C..=0x25`).
    pub fn is_hardware(self) -> bool {
        matches!(
            self,
            Tile::Hardware1
                | Tile::Hardware2
                | Tile::Hardware3
                | Tile::Hardware4
                | Tile::Hardware5
                | Tile::Hardware6
                | Tile::Hardware7
                | Tile::Hardware8
                | Tile::Hardware9
                | Tile::Hardware10
        )
    }

    /// Returns `true` if this tile survives a 3x3 explosion.
    ///
    /// Normal explosions preserve `Wall` and `Hardware1..=10`; Electron explosions
    /// additionally preserve `Infotron`. `InvisibleWall`, `Exit`, and `Terminal` are destructible.
    pub fn is_explosion_proof(self, is_electron: bool) -> bool {
        self == Tile::Wall || self.is_hardware() || (is_electron && self == Tile::Infotron)
    }

    /// Returns a compact single-character ASCII symbol for terminal rendering.
    pub fn ascii_char(self) -> char {
        match self {
            Tile::Empty => ' ',
            Tile::Zonk => 'O',
            Tile::Base => '.',
            Tile::Murphy => '@',
            Tile::Infotron => '*',
            Tile::RamChip => '+',
            Tile::Wall => '#',
            Tile::Exit => 'E',
            Tile::FloppyOrange => 'o',
            Tile::PortRight => '>',
            Tile::PortDown => 'v',
            Tile::PortLeft => '<',
            Tile::PortUp => '^',
            Tile::SpPortRight => 'R',
            Tile::SpPortDown => 'D',
            Tile::SpPortLeft => 'L',
            Tile::SpPortUp => 'U',
            Tile::SnikSnak => 'S',
            Tile::FloppyYellow => 'y',
            Tile::Terminal => 'T',
            Tile::FloppyRed => 'r',
            Tile::PortVertical => '|',
            Tile::PortHorizontal => '-',
            Tile::PortCross => 'X',
            Tile::Electron => 'e',
            Tile::Bug => 'B',
            Tile::RamLeft | Tile::RamRight | Tile::RamTop | Tile::RamBottom => '+',
            Tile::Hardware1
            | Tile::Hardware2
            | Tile::Hardware3
            | Tile::Hardware4
            | Tile::Hardware5
            | Tile::Hardware6
            | Tile::Hardware7
            | Tile::Hardware8
            | Tile::Hardware9
            | Tile::Hardware10 => 'H',
            Tile::InvisibleWall => 'I',
            Tile::Unknown(b) => {
                if (0x20..=0x7E).contains(&b) {
                    b as char
                } else {
                    '?'
                }
            }
        }
    }
}

/// Configuration for a special gravity/freeze port inside a level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecialPort {
    pub x: usize,
    pub y: usize,
    pub gravity: bool,
    pub freeze_zonks: bool,
    pub freeze_enemies: bool,
    pub raw_pos: u16,
}

/// A single parsed 1,536-byte Supaplex / WinPlex level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    /// 1-based index of the level inside its pack.
    pub index: usize,
    /// Trimmed ASCII level title from bytes `1446..1469`.
    pub title: String,
    /// 60x24 row-major grid (`y * LEVEL_WIDTH + x`).
    pub grid: Vec<Tile>,
    /// Whether gravity starts enabled (`raw_gravity == 1`).
    pub gravity: bool,
    /// Raw byte at offset `1444`.
    pub raw_gravity: u8,
    /// Whether zonk freezing starts enabled (`raw_freeze_zonks == 2`).
    pub freeze_zonks: bool,
    /// Raw byte at offset `1469`.
    pub raw_freeze_zonks: u8,
    /// Declared infotron requirement (`0` means all infotrons on the map).
    pub infotrons_needed: u8,
    /// Version/speed byte at offset `1445` (classic value is `0x20`).
    pub version: u8,
    /// Special port overrides declared in the level footer.
    pub special_ports: Vec<SpecialPort>,
}

impl Level {
    /// Parses a single 1,536-byte level slice.
    pub fn from_record(index: usize, record: &[u8; LEVEL_BYTE_SIZE]) -> Self {
        let grid = record[..GRID_SIZE]
            .iter()
            .copied()
            .map(Tile::from_u8)
            .collect();

        let raw_gravity = record[1444];
        let version = record[1445];
        let title_bytes = &record[1446..1469];
        let title = String::from_utf8_lossy(title_bytes)
            .trim_end_matches('\0')
            .trim()
            .to_string();

        let raw_freeze_zonks = record[1469];
        let infotrons_needed = record[1470];
        let sp_count = usize::from(record[1471]).min(MAX_SPECIAL_PORTS);

        let mut special_ports = Vec::with_capacity(sp_count);
        for i in 0..sp_count {
            let base = 1472 + i * 6;
            // Classic Supaplex stores a 16-bit big-endian byte offset into a
            // 2-byte-per-cell playfield buffer, so dividing by 2 yields the cell index.
            let raw_pos = u16::from_be_bytes([record[base], record[base + 1]]);
            let cell_idx = usize::from(raw_pos / 2);
            let x = cell_idx % LEVEL_WIDTH;
            let y = cell_idx / LEVEL_WIDTH;
            // Special-port flag bytes use strict equality checks:
            // `+2` gravity == 1, `+3` freeze_zonks == 2, `+4` freeze_enemies == 1.
            special_ports.push(SpecialPort {
                x,
                y,
                gravity: record[base + 2] == 1,
                freeze_zonks: record[base + 3] == 2,
                freeze_enemies: record[base + 4] == 1,
                raw_pos,
            });
        }

        Self {
            index,
            title,
            grid,
            gravity: raw_gravity == 1,
            raw_gravity,
            freeze_zonks: raw_freeze_zonks == 2,
            raw_freeze_zonks,
            infotrons_needed,
            version,
            special_ports,
        }
    }

    /// Returns the tile at `(x, y)` if within bounds.
    pub fn get(&self, x: usize, y: usize) -> Option<Tile> {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            Some(self.grid[y * LEVEL_WIDTH + x])
        } else {
            None
        }
    }

    /// Finds the first `Murphy` tile coordinates `(x, y)` in row-major order.
    pub fn find_murphy(&self) -> Option<(usize, usize)> {
        self.grid
            .iter()
            .position(|&tile| tile == Tile::Murphy)
            .map(|idx| (idx % LEVEL_WIDTH, idx / LEVEL_WIDTH))
    }

    /// Counts occurrences of a given [`Tile`] in the grid.
    pub fn count_tile(&self, target: Tile) -> usize {
        self.grid.iter().filter(|&&tile| tile == target).count()
    }

    /// Returns how many infotrons must be collected to open the exit.
    ///
    /// A stored value of `0` in Supaplex level headers means all infotrons
    /// currently present in the level must be collected.
    pub fn effective_infotrons_needed(&self) -> usize {
        if self.infotrons_needed == 0 {
            self.count_tile(Tile::Infotron)
        } else {
            usize::from(self.infotrons_needed)
        }
    }

    /// Renders the 60x24 grid as a multi-line ASCII string.
    pub fn render_ascii(&self) -> String {
        let mut out = String::with_capacity((LEVEL_WIDTH + 1) * LEVEL_HEIGHT);
        for y in 0..LEVEL_HEIGHT {
            let row_start = y * LEVEL_WIDTH;
            for x in 0..LEVEL_WIDTH {
                out.push(self.grid[row_start + x].ascii_char());
            }
            if y + 1 < LEVEL_HEIGHT {
                out.push('\n');
            }
        }
        out
    }
}

/// Collection of levels parsed from a `levels.dat` / `levels.dXX` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelPack {
    /// Complete 1,536-byte levels decoded in sequence.
    pub levels: Vec<Level>,
    /// Number of trailing bytes left over after the last complete 1,536-byte record
    /// (for example, `levels.d93` contains a 1,440-byte truncated trailing grid).
    pub trailing_bytes: usize,
}

impl LevelPack {
    /// Parses all complete 1,536-byte level records from raw pack bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, LevelError> {
        if bytes.len() < LEVEL_BYTE_SIZE {
            return Err(LevelError::TooShort {
                actual: bytes.len(),
                minimum: LEVEL_BYTE_SIZE,
            });
        }

        let count = bytes.len() / LEVEL_BYTE_SIZE;
        let trailing_bytes = bytes.len() % LEVEL_BYTE_SIZE;
        let mut levels = Vec::with_capacity(count);

        for i in 0..count {
            let start = i * LEVEL_BYTE_SIZE;
            let record: &[u8; LEVEL_BYTE_SIZE] = bytes[start..start + LEVEL_BYTE_SIZE]
                .try_into()
                .expect("slice length matches LEVEL_BYTE_SIZE");
            levels.push(Level::from_record(i + 1, record));
        }

        Ok(Self {
            levels,
            trailing_bytes,
        })
    }

    /// Reads and parses a level pack file from disk.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, LevelError> {
        let bytes = fs::read(path)?;
        Self::from_bytes(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn make_synthetic_record(title: &str, gravity: u8, infotrons_needed: u8) -> [u8; LEVEL_BYTE_SIZE] {
        let mut rec = [Tile::Empty.to_u8(); LEVEL_BYTE_SIZE];
        // Border walls
        for x in 0..LEVEL_WIDTH {
            rec[x] = Tile::Wall.to_u8();
            rec[(LEVEL_HEIGHT - 1) * LEVEL_WIDTH + x] = Tile::Wall.to_u8();
        }
        rec[LEVEL_WIDTH + 1] = Tile::Murphy.to_u8();
        rec[LEVEL_WIDTH + 2] = Tile::Infotron.to_u8();
        rec[LEVEL_WIDTH + 3] = Tile::Infotron.to_u8();
        rec[LEVEL_WIDTH + 4] = Tile::Exit.to_u8();

        rec[1444] = gravity;
        rec[1445] = 0x20;
        let title_bytes = title.as_bytes();
        let copy_len = title_bytes.len().min(23);
        rec[1446..1446 + copy_len].copy_from_slice(&title_bytes[..copy_len]);
        rec[1469] = 2;
        rec[1470] = infotrons_needed;
        rec[1471] = 1;
        // Special port at (12, 22): cell 22 * 60 + 12 = 1332 -> raw_pos = 2664 (0x0A68)
        rec[1472] = 0x0A;
        rec[1473] = 0x68;
        rec[1474] = 1;
        rec[1475] = 2;
        rec[1476] = 1;
        rec
    }

    #[test]
    fn parses_synthetic_level_and_rejects_short_input() {
        let err = LevelPack::from_bytes(&[0u8; 100]).unwrap_err();
        assert!(matches!(err, LevelError::TooShort { actual: 100, minimum: 1536 }));

        let mut buf = make_synthetic_record("TEST LEVEL", 1, 0).to_vec();
        buf.extend_from_slice(&[0x06; 12]);
        let pack = LevelPack::from_bytes(&buf).expect("valid pack with trailing bytes");
        assert_eq!(pack.levels.len(), 1);
        assert_eq!(pack.trailing_bytes, 12);

        let lvl = &pack.levels[0];
        assert_eq!(lvl.index, 1);
        assert_eq!(lvl.title, "TEST LEVEL");
        assert!(lvl.gravity);
        assert!(lvl.freeze_zonks);
        assert_eq!(lvl.find_murphy(), Some((1, 1)));
        assert_eq!(lvl.count_tile(Tile::Infotron), 2);
        assert_eq!(lvl.effective_infotrons_needed(), 2);
        assert_eq!(lvl.special_ports.len(), 1);
        assert_eq!(lvl.special_ports[0].x, 12);
        assert_eq!(lvl.special_ports[0].y, 22);
        assert!(lvl.special_ports[0].gravity);
        assert!(lvl.special_ports[0].freeze_zonks);
        assert!(lvl.special_ports[0].freeze_enemies);
    }

    #[test]
    fn special_port_flags_require_strict_one_and_two() {
        // Footer flag bytes are compared strictly (`== 1` for `gravity`, `== 2` for
        // `freeze_zonks`, `== 1` for `freeze_enemies`), so every non-standard byte
        // must decode as `false`.
        let mut rec = make_synthetic_record("STRICT FLAGS", 1, 0);
        rec[1474] = 2; // gravity: only `1` is true
        rec[1475] = 1; // freeze_zonks: only `2` is true
        rec[1476] = 12; // freeze_enemies: only `1` is true

        let level = Level::from_record(1, &rec);
        let port = &level.special_ports[0];
        assert!(!port.gravity, "gravity byte 2 must be false");
        assert!(!port.freeze_zonks, "freeze_zonks byte 1 must be false");
        assert!(!port.freeze_enemies, "freeze_enemies byte 12 must be false");

        // Non-standard bytes actually present in the shipped packs (headers and ports).
        for (gravity, freeze_zonks, freeze_enemies) in
            [(0u8, 0u8, 0u8), (4, 4, 19), (45, 6, 52), (232, 8, 109), (255, 255, 255)]
        {
            let mut rec = make_synthetic_record("STRICT FLAGS", 1, 0);
            rec[1474] = gravity;
            rec[1475] = freeze_zonks;
            rec[1476] = freeze_enemies;

            let level = Level::from_record(1, &rec);
            let port = &level.special_ports[0];
            assert!(
                !port.gravity && !port.freeze_zonks && !port.freeze_enemies,
                "bytes {gravity}/{freeze_zonks}/{freeze_enemies} must decode as false"
            );
        }
    }

    #[test]
    fn tile_roundtrip_covers_all_bytes() {
        for b in 0u8..=u8::MAX {
            assert_eq!(Tile::from_u8(b).to_u8(), b);
        }
        assert_eq!(Tile::from_u8(0x28), Tile::InvisibleWall);
        assert_eq!(Tile::from_u8(0x41), Tile::Unknown(0x41));
        assert_eq!(Tile::Unknown(0x41).ascii_char(), 'A');
    }

    #[test]
    fn explosion_proof_distinguishes_normal_and_electron_rules() {
        assert!(Tile::Wall.is_explosion_proof(false));
        assert!(Tile::Wall.is_explosion_proof(true));
        for hw in [
            Tile::Hardware1,
            Tile::Hardware2,
            Tile::Hardware3,
            Tile::Hardware4,
            Tile::Hardware5,
            Tile::Hardware6,
            Tile::Hardware7,
            Tile::Hardware8,
            Tile::Hardware9,
            Tile::Hardware10,
        ] {
            assert!(hw.is_hardware());
            assert!(hw.is_explosion_proof(false));
            assert!(hw.is_explosion_proof(true));
        }
        assert!(!Tile::Infotron.is_explosion_proof(false));
        assert!(Tile::Infotron.is_explosion_proof(true));
        assert!(!Tile::InvisibleWall.is_explosion_proof(false));
        assert!(!Tile::Exit.is_explosion_proof(false));
        assert!(!Tile::Terminal.is_explosion_proof(false));
    }

    fn workspace_levels_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("ethalon")
            .join("Levels")
    }

    #[test]
    fn parses_workspace_levels_dat_and_d93() {
        let levels_dir = workspace_levels_dir();
        if !levels_dir.exists() {
            return;
        }

        let dat = LevelPack::from_file(levels_dir.join("levels.dat")).expect("levels.dat");
        assert_eq!(dat.levels.len(), 111);
        assert_eq!(dat.trailing_bytes, 0);
        assert_eq!(dat.levels[0].title, "------- WARM UP -------");
        assert_eq!(dat.levels[0].effective_infotrons_needed(), 19);
        assert!(dat.levels[0].find_murphy().is_some());

        let d93 = LevelPack::from_file(levels_dir.join("levels.d93")).expect("levels.d93");
        assert_eq!(d93.levels.len(), 111);
        assert_eq!(d93.trailing_bytes, 1440);
    }

    #[test]
    fn parses_all_22_level_packs_in_workspace() {
        let levels_dir = workspace_levels_dir();
        if !levels_dir.exists() {
            return;
        }

        let mut count = 0usize;
        for entry in fs::read_dir(&levels_dir).expect("read Levels dir") {
            let path = entry.expect("dir entry").path();
            if path.is_file() {
                let pack = LevelPack::from_file(&path).expect("parse level pack");
                assert_eq!(pack.levels.len(), 111, "unexpected level count in {:?}", path);
                count += 1;
            }
        }
        assert_eq!(count, 22);
    }
}
