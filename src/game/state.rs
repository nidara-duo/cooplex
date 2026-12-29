//! Mutable simulation state derived from a parsed [`Level`].

use crate::level::{Level, Tile, LEVEL_HEIGHT, LEVEL_WIDTH};

/// Cardinal movement / snap directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    None,
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// Returns `(dx, dy)` step offset for this direction.
    pub fn delta(self) -> (isize, isize) {
        match self {
            Direction::None => (0, 0),
            Direction::Up => (0, -1),
            Direction::Down => (0, 1),
            Direction::Left => (-1, 0),
            Direction::Right => (1, 0),
        }
    }

    /// Returns the direction 90 degrees counter-clockwise (left of facing).
    pub fn turn_left(self) -> Self {
        match self {
            Direction::Up => Direction::Left,
            Direction::Left => Direction::Down,
            Direction::Down => Direction::Right,
            Direction::Right => Direction::Up,
            Direction::None => Direction::None,
        }
    }

    /// Returns the direction 90 degrees clockwise (right of facing).
    pub fn turn_right(self) -> Self {
        match self {
            Direction::Up => Direction::Right,
            Direction::Right => Direction::Down,
            Direction::Down => Direction::Left,
            Direction::Left => Direction::Up,
            Direction::None => Direction::None,
        }
    }

    /// Returns the 180-degree opposite cardinal direction.
    pub fn opposite(self) -> Self {
        match self {
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
            Direction::Left => Direction::Right,
            Direction::Right => Direction::Left,
            Direction::None => Direction::None,
        }
    }
}

/// High-level player command for a single simulation tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputAction {
    Move(Direction),
    Snap(Direction),
    DropRedDisk,
    Wait,
}

/// Outcome state of the current level run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameStatus {
    Playing,
    Won,
    Dead,
}

/// Logical simulation event emitted during a single tick (`Stage A`, SDD).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameEvent {
    MurphyMoved {
        from: (usize, usize),
        to: (usize, usize),
    },
    AteBase {
        x: usize,
        y: usize,
    },
    CollectedInfotron {
        x: usize,
        y: usize,
    },
    CollectedRedDisk {
        x: usize,
        y: usize,
    },
    PushedObject {
        tile: Tile,
        from: (usize, usize),
        to: (usize, usize),
    },
    DroppedRedDisk {
        x: usize,
        y: usize,
    },
    PortPassed {
        port: (usize, usize),
        from: (usize, usize),
        to: (usize, usize),
    },
    MurphyGravityFall {
        from: (usize, usize),
        to: (usize, usize),
    },
    ObjectMoved {
        tile: Tile,
        from: (usize, usize),
        to: (usize, usize),
        rolled: bool,
    },
    OrangeDiskFell {
        from: (usize, usize),
        to: (usize, usize),
    },
    StoneLanded {
        x: usize,
        y: usize,
    },
    InfotronRolled {
        from: (usize, usize),
        to: (usize, usize),
    },
    TerminalActivated {
        x: usize,
        y: usize,
    },
    Exploded {
        x: usize,
        y: usize,
        is_electron: bool,
    },
    BugSparked {
        x: usize,
        y: usize,
    },
    EnemyMoved {
        tile: Tile,
        from: (usize, usize),
        to: (usize, usize),
        facing: Direction,
    },
    MurphyDied,
    LevelWon,
}

/// Active 3x3 explosion cell overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExplosionCell {
    pub anim_pos: f32,
    pub is_electron: bool,
    pub chain_normal: bool,
    pub chain_electron: bool,
}

impl ExplosionCell {
    /// Lethal window for Murphy stepping into an explosion (`0 < round(anim_pos) < 5`).
    pub fn is_lethal(&self) -> bool {
        let frame = self.anim_pos.round() as i32;
        frame > 0 && frame < 5
    }
}

/// Armed diskette fuse counter (detonates when `ticks > 21`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FuseCell {
    pub ticks: u32,
}

/// Runtime flag overrides stored on a special port cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PortEffect {
    pub gravity: Option<bool>,
    pub freeze_zonks: Option<bool>,
    pub freeze_enemies: Option<bool>,
}

/// Runtime left-hand AI state for `SnikSnak` and `Electron`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnemyState {
    /// Current facing direction (initialized to `Direction::Up`).
    pub facing: Direction,
    /// Direction of last completed step (initialized to `Direction::None`).
    pub last_move_dir: Direction,
    /// Remaining turn pause ticks.
    pub turn_delay: u32,
}

impl Default for EnemyState {
    fn default() -> Self {
        Self {
            facing: Direction::Up,
            last_move_dir: Direction::None,
            turn_delay: 0,
        }
    }
}

/// Runtime playfield state for one active level.
#[derive(Debug, Clone)]
pub struct GameState {
    pub level_index: usize,
    pub level_title: String,
    pub grid: Vec<Tile>,
    pub port_effects: Vec<Option<PortEffect>>,
    pub enemies: Vec<Option<EnemyState>>,
    pub explosions: Vec<Option<ExplosionCell>>,
    pub fuses: Vec<Option<FuseCell>>,
    pub falling: Vec<bool>,
    pub bug_anim: Vec<f32>,
    pub planted_red_disk_under_murphy: Option<(usize, usize)>,
    pub murphy: Option<(usize, usize)>,
    pub murphy_falling: bool,
    pub infotrons_collected: usize,
    pub infotrons_remaining: usize,
    pub red_disks: usize,
    pub gravity: bool,
    pub freeze_zonks: bool,
    pub freeze_enemies: bool,
    pub tick: u64,
    pub status: GameStatus,
}

impl GameState {
    /// Initializes a playable simulation state from a parsed [`Level`].
    pub fn from_level(level: &Level) -> Self {
        let murphy = level.find_murphy();
        let infotrons_remaining = level.effective_infotrons_needed();
        let cell_count = LEVEL_WIDTH * LEVEL_HEIGHT;
        let mut port_effects = vec![None; cell_count];
        for sp in &level.special_ports {
            if sp.x < LEVEL_WIDTH && sp.y < LEVEL_HEIGHT {
                let idx = sp.y * LEVEL_WIDTH + sp.x;
                if level.grid[idx].is_special_port() && port_effects[idx].is_none() {
                    port_effects[idx] = Some(PortEffect {
                        gravity: Some(sp.gravity),
                        freeze_zonks: Some(sp.freeze_zonks),
                        freeze_enemies: Some(sp.freeze_enemies),
                    });
                }
            }
        }
        let enemies = level
            .grid
            .iter()
            .map(|&tile| {
                if matches!(tile, Tile::SnikSnak | Tile::Electron) {
                    Some(EnemyState::default())
                } else {
                    None
                }
            })
            .collect();
        Self {
            level_index: level.index,
            level_title: level.title.clone(),
            grid: level.grid.clone(),
            port_effects,
            enemies,
            explosions: vec![None; cell_count],
            fuses: vec![None; cell_count],
            falling: vec![false; cell_count],
            bug_anim: vec![0.0; cell_count],
            planted_red_disk_under_murphy: None,
            murphy,
            murphy_falling: false,
            infotrons_collected: 0,
            infotrons_remaining,
            red_disks: 0,
            gravity: level.gravity,
            freeze_zonks: level.freeze_zonks,
            freeze_enemies: false,
            tick: 0,
            status: GameStatus::Playing,
        }
    }

    /// Reads the tile at `(x, y)` if inside the 60x24 grid.
    pub fn get(&self, x: usize, y: usize) -> Option<Tile> {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            Some(self.grid[y * LEVEL_WIDTH + x])
        } else {
            None
        }
    }

    /// Writes a tile at `(x, y)` if inside the 60x24 grid.
    pub fn set(&mut self, x: usize, y: usize, tile: Tile) -> bool {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            let idx = y * LEVEL_WIDTH + x;
            self.grid[idx] = tile;
            if matches!(tile, Tile::SnikSnak | Tile::Electron) {
                if self.enemies[idx].is_none() {
                    self.enemies[idx] = Some(EnemyState::default());
                }
            } else {
                self.enemies[idx] = None;
            }
            true
        } else {
            false
        }
    }

    /// Reads the [`EnemyState`] at `(x, y)` if an enemy occupies this cell.
    pub fn enemy_state(&self, x: usize, y: usize) -> Option<EnemyState> {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            self.enemies[y * LEVEL_WIDTH + x]
        } else {
            None
        }
    }

    /// Assigns [`EnemyState`] at `(x, y)` inside the 60x24 grid.
    pub fn set_enemy_state(&mut self, x: usize, y: usize, enemy: EnemyState) -> bool {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            self.enemies[y * LEVEL_WIDTH + x] = Some(enemy);
            true
        } else {
            false
        }
    }

    /// Assigns a [`PortEffect`] at `(x, y)` inside the 60x24 grid.
    pub fn set_port_effect(&mut self, x: usize, y: usize, effect: PortEffect) -> bool {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            self.port_effects[y * LEVEL_WIDTH + x] = Some(effect);
            true
        } else {
            false
        }
    }

    /// Reads the [`PortEffect`] at `(x, y)` if present and inside bounds.
    pub fn port_effect(&self, x: usize, y: usize) -> Option<PortEffect> {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            self.port_effects[y * LEVEL_WIDTH + x]
        } else {
            None
        }
    }

    /// Reads active [`ExplosionCell`] at `(x, y)` if exploding and inside bounds.
    pub fn explosion(&self, x: usize, y: usize) -> Option<ExplosionCell> {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            self.explosions[y * LEVEL_WIDTH + x]
        } else {
            None
        }
    }

    /// Returns `true` if cell `(x, y)` currently holds an active explosion (`'%'`).
    pub fn is_exploding(&self, x: usize, y: usize) -> bool {
        self.explosion(x, y).is_some()
    }

    /// Returns `true` if cell `(x, y)` is `Empty` and has no active explosion overlay.
    pub fn is_empty_and_clear(&self, x: usize, y: usize) -> bool {
        self.get(x, y) == Some(Tile::Empty) && !self.is_exploding(x, y)
    }

    /// Reads active [`FuseCell`] at `(x, y)` if armed and inside bounds.
    pub fn fuse(&self, x: usize, y: usize) -> Option<FuseCell> {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            self.fuses[y * LEVEL_WIDTH + x]
        } else {
            None
        }
    }

    /// Returns `true` if the object at `(x, y)` has kinetic falling momentum (`sprite + 0x78`).
    pub fn is_falling(&self, x: usize, y: usize) -> bool {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            self.falling[y * LEVEL_WIDTH + x]
        } else {
            false
        }
    }

    /// Returns the animation frame (`0.0..36.0`) if `(x, y)` holds a `Tile::Bug`.
    pub fn bug_anim_pos(&self, x: usize, y: usize) -> Option<f32> {
        if self.get(x, y) == Some(Tile::Bug) {
            Some(self.bug_anim[y * LEVEL_WIDTH + x])
        } else {
            None
        }
    }

    /// Sets `bug_anim` frame modulo 36.0 at `(x, y)` for deterministic scenario setup.
    pub fn set_bug_anim(&mut self, x: usize, y: usize, anim_pos: f32) -> bool {
        if x < LEVEL_WIDTH && y < LEVEL_HEIGHT {
            self.bug_anim[y * LEVEL_WIDTH + x] = anim_pos.rem_euclid(36.0);
            true
        } else {
            false
        }
    }

    /// Returns `true` if `(x, y)` is a `Tile::Bug` in its lethal discharge window (`[27.0, 35.0]`).
    pub fn is_bug_lethal(&self, x: usize, y: usize) -> bool {
        self.get(x, y) == Some(Tile::Bug)
            && (27.0..=35.0).contains(&self.bug_anim[y * LEVEL_WIDTH + x])
    }

    /// Returns the rendered ASCII character at `(x, y)` including active `'%'` explosions.
    pub fn display_char(&self, x: usize, y: usize) -> char {
        if self.is_exploding(x, y) {
            '%'
        } else {
            self.get(x, y).map_or(' ', Tile::ascii_char)
        }
    }

    /// Computes a clamped neighbor coordinate from `(x, y)` and `(dx, dy)`.
    pub fn offset_coord(x: usize, y: usize, dx: isize, dy: isize) -> Option<(usize, usize)> {
        let nx = isize::try_from(x).ok()?.checked_add(dx)?;
        let ny = isize::try_from(y).ok()?.checked_add(dy)?;
        if nx >= 0 && ny >= 0 && (nx as usize) < LEVEL_WIDTH && (ny as usize) < LEVEL_HEIGHT {
            Some((nx as usize, ny as usize))
        } else {
            None
        }
    }

    /// Renders the current playfield grid as ASCII lines.
    pub fn render_ascii(&self) -> String {
        let mut out = String::with_capacity((LEVEL_WIDTH + 1) * LEVEL_HEIGHT);
        for y in 0..LEVEL_HEIGHT {
            for x in 0..LEVEL_WIDTH {
                out.push(self.display_char(x, y));
            }
            if y + 1 < LEVEL_HEIGHT {
                out.push('\n');
            }
        }
        out
    }
}
