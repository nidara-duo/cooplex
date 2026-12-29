//! Bevy 2D prototype frontend for WinPlex.
//!
//! Enforces WinPlex's grid-to-world coordinate mapping so `y = 0` is always the top row and
//! `y = LEVEL_HEIGHT - 1` is the bottom row (`+y` gravity in core maps to `-Y` in Bevy world).

use std::env;
use std::fs;
use std::path::Path;

use bevy::prelude::*;
use winplex::game::debug::{level_from_ascii, OutputFormat, TraceSession, ViewWindow};
use winplex::game::{Direction, GameEvent, GameState, GameStatus, InputAction};
use winplex::level::{Level, LevelPack, Tile, LEVEL_HEIGHT, LEVEL_WIDTH};

pub const TILE_SIZE: f32 = 32.0;
const DEFAULT_TICK_SECS: f32 = 0.12;
const MIN_TICK_SECS: f32 = 0.04;
const MAX_TICK_SECS: f32 = 0.35;
const SNAPSHOT_PATH: &str = "winplex_snapshot.txt";

/// Maps `(x, y)` grid indices (`y = 0` top, `y = LEVEL_HEIGHT - 1` bottom) to Bevy 2D world coords.
pub fn grid_to_world(x: usize, y: usize) -> Vec2 {
    let wx = (x as f32 - (LEVEL_WIDTH as f32 - 1.0) * 0.5) * TILE_SIZE;
    let wy = ((LEVEL_HEIGHT as f32 - 1.0) * 0.5 - y as f32) * TILE_SIZE;
    Vec2::new(wx, wy)
}

#[derive(Resource)]
struct PlaySession {
    pack: Vec<Level>,
    current_idx: usize,
    trace: TraceSession,
    last_events: Vec<GameEvent>,
    last_notice: String,
}

impl PlaySession {
    fn switch_level(&mut self, index: usize) {
        let bounded = index.min(self.pack.len().saturating_sub(1));
        self.current_idx = bounded;
        self.trace = TraceSession::new(self.pack[bounded].clone());
        self.last_events.clear();
        self.last_notice = format!("Loaded level {}", bounded + 1);
    }
}

#[derive(Resource)]
struct TickTimer {
    timer: Timer,
    interval_secs: f32,
}

impl TickTimer {
    fn new(interval_secs: f32) -> Self {
        Self {
            timer: Timer::from_seconds(interval_secs, TimerMode::Repeating),
            interval_secs,
        }
    }

    fn adjust(&mut self, delta_secs: f32) {
        let clamped = (self.interval_secs + delta_secs).clamp(MIN_TICK_SECS, MAX_TICK_SECS);
        self.interval_secs = clamped;
        self.timer = Timer::from_seconds(clamped, TimerMode::Repeating);
    }
}

#[derive(Resource, Default)]
struct PendingInput(Option<InputAction>);

#[derive(Resource, Default)]
struct Paused(bool);

#[derive(Component)]
struct GridCell {
    x: usize,
    y: usize,
}

#[derive(Component)]
struct HudText;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let pack_path = args
        .first()
        .map(String::as_str)
        .unwrap_or("ethalon/Levels/levels.dat");
    let level_1based = args
        .get(1)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1);

    let (levels, notice) = load_initial_levels(pack_path);
    let idx = level_1based
        .saturating_sub(1)
        .min(levels.len().saturating_sub(1));
    let trace = TraceSession::new(levels[idx].clone());

    App::new()
        .insert_resource(ClearColor(Color::srgb(0.05, 0.06, 0.08)))
        .insert_resource(PlaySession {
            pack: levels,
            current_idx: idx,
            trace,
            last_events: Vec::new(),
            last_notice: notice,
        })
        .insert_resource(TickTimer::new(DEFAULT_TICK_SECS))
        .insert_resource(PendingInput::default())
        .insert_resource(Paused::default())
        .add_plugins(DefaultPlugins)
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (capture_input, tick_simulation, sync_grid_and_camera).chain(),
        )
        .run();
}

fn load_initial_levels(pack_path: &str) -> (Vec<Level>, String) {
    let path = Path::new(pack_path);
    if path.exists() {
        match LevelPack::from_file(path) {
            Ok(pack) if !pack.levels.is_empty() => {
                let msg = format!("Loaded pack {} ({} levels)", pack_path, pack.levels.len());
                return (pack.levels, msg);
            }
            Ok(_) => {}
            Err(err) => {
                let demo = demo_level();
                return (vec![demo], format!("Fallback demo (pack error: {err})"));
            }
        }
    }
    (
        vec![demo_level()],
        format!("Built-in demo (`{pack_path}` not found)"),
    )
}

fn demo_level() -> Level {
    level_from_ascii(
        "BEVY DEMO",
        "####################\n\
         # @..*O   O   *...E#\n\
         #   +     O        #\n\
         #         +    r   #\n\
         ####################\n",
    )
}

fn setup(
    mut commands: Commands,
    session: Res<PlaySession>,
    mut windows: Query<&mut Window>,
) {
    for mut window in &mut windows {
        window.title = "WinPlex (Bevy 2D)".to_string();
    }

    let state = session.trace.state();
    let cam_pos = state
        .murphy
        .map_or(Vec2::ZERO, |(mx, my)| grid_to_world(mx, my));

    commands.spawn((Camera2d, Transform::from_xyz(cam_pos.x, cam_pos.y, 0.0)));

    for y in 0..LEVEL_HEIGHT {
        for x in 0..LEVEL_WIDTH {
            let (color, size) = cell_visual(state, x, y);
            let pos = grid_to_world(x, y);
            commands.spawn((
                Sprite::from_color(color, size),
                Transform::from_xyz(pos.x, pos.y, 0.0),
                GridCell { x, y },
            ));
        }
    }

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(8.0),
                left: Val::Px(8.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.04, 0.06, 0.78)),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("WinPlex (Bevy 2D)"),
                TextFont {
                    font_size: bevy::text::FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.96, 0.98)),
                HudText,
            ));
        });
}

fn capture_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut tick_timer: ResMut<TickTimer>,
    mut pending: ResMut<PendingInput>,
    mut paused: ResMut<Paused>,
    mut session: ResMut<PlaySession>,
) {
    if keys.just_pressed(KeyCode::KeyR) {
        session.trace.reset();
        pending.0 = None;
        paused.0 = false;
        session.last_events.clear();
        session.last_notice = "Restarted level".to_string();
        return;
    }
    if keys.just_pressed(KeyCode::PageDown) || keys.just_pressed(KeyCode::BracketRight) {
        let next = (session.current_idx + 1) % session.pack.len().max(1);
        pending.0 = None;
        session.switch_level(next);
        return;
    }
    if keys.just_pressed(KeyCode::PageUp) || keys.just_pressed(KeyCode::BracketLeft) {
        let prev = if session.current_idx == 0 {
            session.pack.len().saturating_sub(1)
        } else {
            session.current_idx - 1
        };
        pending.0 = None;
        session.switch_level(prev);
        return;
    }
    if keys.just_pressed(KeyCode::KeyP) {
        paused.0 = !paused.0;
        session.last_notice = if paused.0 {
            "Paused".to_string()
        } else {
            "Resumed".to_string()
        };
        return;
    }
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
        tick_timer.adjust(0.02);
        session.last_notice = format!("Tick interval: {:.0}ms", tick_timer.interval_secs * 1000.0);
    }
    if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
        tick_timer.adjust(-0.02);
        session.last_notice = format!("Tick interval: {:.0}ms", tick_timer.interval_secs * 1000.0);
    }
    if keys.just_pressed(KeyCode::F5) {
        let text = session
            .trace
            .snapshot(ViewWindow::full())
            .format(OutputFormat::Text);
        match fs::write(SNAPSHOT_PATH, text) {
            Ok(()) => session.last_notice = format!("Saved {SNAPSHOT_PATH}"),
            Err(err) => session.last_notice = format!("Snapshot error: {err}"),
        }
        return;
    }

    if let Some(action) = read_just_pressed_action(&keys) {
        pending.0 = Some(action);
    }
}

fn tick_simulation(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    paused: Res<Paused>,
    mut tick_timer: ResMut<TickTimer>,
    mut pending: ResMut<PendingInput>,
    mut session: ResMut<PlaySession>,
) {
    if paused.0 || session.trace.state().status != GameStatus::Playing {
        return;
    }

    tick_timer.timer.tick(time.delta());
    if !tick_timer.timer.just_finished() {
        return;
    }

    let action = pending
        .0
        .take()
        .or_else(|| read_held_action(&keys))
        .unwrap_or(InputAction::Wait);
    let report = session.trace.step_action(action, ViewWindow::full());
    session.last_events = report.events;
}

fn read_just_pressed_action(keys: &ButtonInput<KeyCode>) -> Option<InputAction> {
    if keys.just_pressed(KeyCode::KeyB) {
        return Some(InputAction::DropRedDisk);
    }
    let dir = if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
        Direction::Left
    } else if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
        Direction::Right
    } else if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        Direction::Up
    } else if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        Direction::Down
    } else if keys.just_pressed(KeyCode::Period) {
        return Some(InputAction::Wait);
    } else {
        return None;
    };

    Some(if keys.pressed(KeyCode::Space) {
        InputAction::Snap(dir)
    } else {
        InputAction::Move(dir)
    })
}

fn read_held_action(keys: &ButtonInput<KeyCode>) -> Option<InputAction> {
    let dir = if keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA) {
        Direction::Left
    } else if keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD) {
        Direction::Right
    } else if keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW) {
        Direction::Up
    } else if keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS) {
        Direction::Down
    } else {
        return None;
    };

    Some(if keys.pressed(KeyCode::Space) {
        InputAction::Snap(dir)
    } else {
        InputAction::Move(dir)
    })
}

fn sync_grid_and_camera(
    time: Res<Time>,
    paused: Res<Paused>,
    tick_timer: Res<TickTimer>,
    session: Res<PlaySession>,
    mut cells: Query<(&GridCell, &mut Sprite)>,
    mut cam_q: Query<&mut Transform, With<Camera2d>>,
    mut hud_q: Query<&mut Text, With<HudText>>,
) {
    let state = session.trace.state();
    for (cell, mut sprite) in &mut cells {
        let (color, size) = cell_visual(state, cell.x, cell.y);
        sprite.color = color;
        sprite.custom_size = Some(size);
    }

    if let Some((mx, my)) = state.murphy {
        let target = grid_to_world(mx, my);
        let alpha = (time.delta_secs() * 12.0).min(1.0);
        for mut tf in &mut cam_q {
            tf.translation.x += (target.x - tf.translation.x) * alpha;
            tf.translation.y += (target.y - tf.translation.y) * alpha;
        }
    }

    let status_hint = match state.status {
        GameStatus::Dead => " — DEAD (R to retry)",
        GameStatus::Won => " — WON (PgDn for next)",
        GameStatus::Playing => "",
    };

    for mut text in &mut hud_q {
        text.0 = format!(
            "WinPlex Bevy | Lvl {} '{}' | Tick {} ({:.0}ms{}) | Status {:?}{}\n\
             Infotrons: {} (rem {}) | RedDisks: {} | Flags: grav={} fz={} fe={}\n\
             [Arrows/WASD] Move  [Space+Dir] Snap  [B] Drop  [P] Pause  [-/=] Speed  [R] Reset  [PgUp/PgDn] Level  [F5] Dump\n\
             {} | Events: {}",
            state.level_index,
            state.level_title,
            state.tick,
            tick_timer.interval_secs * 1000.0,
            if paused.0 { " PAUSED" } else { "" },
            state.status,
            status_hint,
            state.infotrons_collected,
            state.infotrons_remaining,
            state.red_disks,
            state.gravity,
            state.freeze_zonks,
            state.freeze_enemies,
            session.last_notice,
            session.last_events.len(),
        );
    }
}

fn cell_visual(state: &GameState, x: usize, y: usize) -> (Color, Vec2) {
    if let Some(exp) = state.explosion(x, y) {
        if exp.is_electron {
            return (Color::srgb(0.45, 0.98, 1.0), Vec2::splat(31.0));
        }
        if exp.is_lethal() {
            return (Color::srgb(1.0, 0.45, 0.08), Vec2::splat(31.0));
        }
        return (Color::srgb(0.55, 0.25, 0.08), Vec2::splat(24.0));
    }

    let tile = state.get(x, y).unwrap_or(Tile::Empty);
    if tile == Tile::SnikSnak {
        if state.freeze_enemies {
            return (Color::srgb(0.55, 0.45, 0.70), Vec2::splat(25.0));
        }
        return (Color::srgb(0.95, 0.35, 0.75), Vec2::splat(26.0));
    }
    if tile == Tile::Electron {
        if state.freeze_enemies {
            return (Color::srgb(0.35, 0.55, 0.65), Vec2::splat(25.0));
        }
        let sz = if state.tick.is_multiple_of(2) {
            28.0
        } else {
            25.0
        };
        return (Color::srgb(0.35, 0.95, 0.70), Vec2::splat(sz));
    }
    if tile == Tile::Bug && state.is_bug_lethal(x, y) {
        return (Color::srgb(1.0, 1.0, 0.30), Vec2::splat(30.0));
    }
    if state.fuse(x, y).is_some() {
        let pulse = state.tick.is_multiple_of(2);
        return if pulse {
            (Color::srgb(1.0, 0.35, 0.25), Vec2::splat(29.0))
        } else {
            (Color::srgb(0.95, 0.85, 0.30), Vec2::splat(24.0))
        };
    }
    tile_visual(tile)
}

fn tile_visual(tile: Tile) -> (Color, Vec2) {
    match tile {
        Tile::Empty => (Color::srgb(0.08, 0.09, 0.12), Vec2::splat(4.0)),
        Tile::Murphy => (Color::srgb(0.95, 0.25, 0.25), Vec2::splat(26.0)),
        Tile::Base => (Color::srgb(0.18, 0.58, 0.26), Vec2::splat(30.0)),
        Tile::Zonk => (Color::srgb(0.55, 0.58, 0.65), Vec2::splat(26.0)),
        Tile::Infotron => (Color::srgb(0.25, 0.85, 0.95), Vec2::splat(26.0)),
        Tile::Wall => (Color::srgb(0.28, 0.30, 0.38), Vec2::splat(30.0)),
        Tile::InvisibleWall => (Color::srgb(0.10, 0.11, 0.14), Vec2::splat(30.0)),
        Tile::Exit => (Color::srgb(0.95, 0.78, 0.18), Vec2::splat(28.0)),
        Tile::RamChip | Tile::RamLeft | Tile::RamRight | Tile::RamTop | Tile::RamBottom => {
            (Color::srgb(0.45, 0.48, 0.58), Vec2::splat(30.0))
        }
        Tile::FloppyOrange => (Color::srgb(0.95, 0.55, 0.15), Vec2::splat(26.0)),
        Tile::FloppyYellow => (Color::srgb(0.95, 0.90, 0.25), Vec2::splat(26.0)),
        Tile::FloppyRed => (Color::srgb(0.88, 0.15, 0.30), Vec2::splat(26.0)),
        Tile::Terminal => (Color::srgb(0.20, 0.80, 0.45), Vec2::splat(28.0)),
        Tile::PortRight
        | Tile::PortDown
        | Tile::PortLeft
        | Tile::PortUp
        | Tile::PortVertical
        | Tile::PortHorizontal
        | Tile::PortCross => (Color::srgb(0.25, 0.45, 0.85), Vec2::splat(28.0)),
        Tile::SpPortRight | Tile::SpPortDown | Tile::SpPortLeft | Tile::SpPortUp => {
            (Color::srgb(0.60, 0.35, 0.90), Vec2::splat(28.0))
        }
        Tile::SnikSnak => (Color::srgb(0.95, 0.35, 0.75), Vec2::splat(26.0)),
        Tile::Electron => (Color::srgb(0.35, 0.95, 0.70), Vec2::splat(26.0)),
        Tile::Bug => (Color::srgb(0.62, 0.56, 0.22), Vec2::splat(26.0)),
        Tile::Hardware1
        | Tile::Hardware2
        | Tile::Hardware3
        | Tile::Hardware4
        | Tile::Hardware5
        | Tile::Hardware6
        | Tile::Hardware7
        | Tile::Hardware8
        | Tile::Hardware9
        | Tile::Hardware10 => (Color::srgb(0.36, 0.36, 0.42), Vec2::splat(30.0)),
        Tile::Unknown(_) => (Color::srgb(0.42, 0.28, 0.48), Vec2::splat(26.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_to_world_maps_top_above_bottom_and_left_to_right() {
        assert!(grid_to_world(0, 0).y > grid_to_world(0, LEVEL_HEIGHT - 1).y);
        assert!(grid_to_world(0, 0).x < grid_to_world(LEVEL_WIDTH - 1, 0).x);
        assert!((grid_to_world(0, 0).y - grid_to_world(0, 1).y - TILE_SIZE).abs() < f32::EPSILON);
    }
}
