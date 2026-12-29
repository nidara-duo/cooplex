//! Tick-based physics and Murphy interaction skeleton.

use crate::game::state::{
    Direction, ExplosionCell, FuseCell, GameEvent, GameState, GameStatus, InputAction,
};
use crate::level::{Tile, LEVEL_HEIGHT, LEVEL_WIDTH};

/// Advances the game simulation by one logical tick and returns emitted [`GameEvent`]s.
pub fn step(state: &mut GameState, input: InputAction) -> Vec<GameEvent> {
    if state.status != GameStatus::Playing {
        return Vec::new();
    }

    state.tick += 1;
    let mut events = Vec::new();

    step_explosions_fuses_and_bugs(state, &mut events);

    let mut player_cleared_cell = None;
    let prev_murphy = state.murphy;
    if state.status == GameStatus::Playing {
        player_cleared_cell = apply_player_input(state, input, &mut events);
    }
    let murphy_moved = state.murphy != prev_murphy;

    if state.status == GameStatus::Playing {
        step_world_objects(state, player_cleared_cell, murphy_moved, &mut events);
    }

    events

    // TODO: Implement WinPlex sub-tick sprite engine (`4`/`8` ticks per cell).
}

fn step_explosions_fuses_and_bugs(state: &mut GameState, events: &mut Vec<GameEvent>) {
    // 1. Advance active 3x3 explosions top-down.
    let mut chains: Vec<(usize, usize, bool)> = Vec::new();
    for y in 0..LEVEL_HEIGHT {
        for x in 0..LEVEL_WIDTH {
            let idx = y * LEVEL_WIDTH + x;
            let Some(mut exp) = state.explosions[idx] else {
                continue;
            };
            if !exp.is_electron {
                exp.anim_pos += 0.48;
                if exp.anim_pos >= 8.0 {
                    exp.anim_pos -= 8.0;
                }
                if (4.0..5.0).contains(&exp.anim_pos) {
                    if exp.chain_normal {
                        exp.chain_normal = false;
                        chains.push((x, y, false));
                    }
                    if exp.chain_electron {
                        exp.chain_electron = false;
                        chains.push((x, y, true));
                    }
                    state.explosions[idx] = Some(exp);
                } else if (0.0..1.0).contains(&exp.anim_pos) {
                    state.explosions[idx] = None;
                } else {
                    state.explosions[idx] = Some(exp);
                }
            } else {
                exp.anim_pos += 0.512;
                if exp.anim_pos >= 30.0 {
                    exp.anim_pos -= 30.0;
                }
                if (4.0..5.0).contains(&exp.anim_pos) {
                    if exp.chain_normal {
                        chains.push((x, y, false));
                    }
                    if exp.chain_electron {
                        chains.push((x, y, true));
                    }
                    state.explosions[idx] = None;
                    state.grid[idx] = Tile::Infotron;
                    state.falling[idx] = false;
                } else {
                    state.explosions[idx] = Some(exp);
                }
            }
        }
    }

    for (cx, cy, is_electron) in chains {
        explode_3x3(state, cx, cy, is_electron, events);
    }

    // 2. Advance armed diskette fuses.
    let mut detonate: Vec<(usize, usize)> = Vec::new();
    for y in 0..LEVEL_HEIGHT {
        for x in 0..LEVEL_WIDTH {
            let idx = y * LEVEL_WIDTH + x;
            let Some(mut fuse) = state.fuses[idx] else {
                continue;
            };
            if state.murphy == Some((x, y)) {
                // Fuse pauses while Murphy still stands on the planted disk.
                continue;
            }
            if matches!(
                state.grid[idx],
                Tile::FloppyRed | Tile::FloppyOrange | Tile::FloppyYellow
            ) {
                fuse.ticks += 1;
                state.fuses[idx] = Some(fuse);
                if fuse.ticks > 21 {
                    detonate.push((x, y));
                }
            } else {
                state.fuses[idx] = None;
            }
        }
    }

    for (dx, dy) in detonate {
        explode_3x3(state, dx, dy, false, events);
    }

    // 3. Advance Bug discharge animation (`anim_speed = 0.012 * 32 = 0.384` frames/tick).
    for y in 0..LEVEL_HEIGHT {
        for x in 0..LEVEL_WIDTH {
            let idx = y * LEVEL_WIDTH + x;
            if state.grid[idx] == Tile::Bug {
                let mut anim = state.bug_anim[idx] + 0.384;
                if anim >= 36.0 {
                    anim -= 36.0;
                }
                state.bug_anim[idx] = anim;
                if (27.0..=27.5).contains(&anim) {
                    events.push(GameEvent::BugSparked { x, y });
                }
            }
        }
    }
}

/// Triggers a 3x3 blast (normal or electron-to-infotron), including
/// horizontal column wrap-around on `x = 0` and `x = LEVEL_WIDTH - 1`.
fn explode_3x3(
    state: &mut GameState,
    cx: usize,
    cy: usize,
    is_electron: bool,
    events: &mut Vec<GameEvent>,
) {
    events.push(GameEvent::Exploded {
        x: cx,
        y: cy,
        is_electron,
    });

    let mut targets: Vec<(usize, usize, bool)> = Vec::with_capacity(12);
    targets.push((cx, cy, true));

    for dy in -1isize..=1 {
        for dx in -1isize..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            if let Some((nx, ny)) = GameState::offset_coord(cx, cy, dx, dy) {
                targets.push((nx, ny, false));
            }
        }
    }

    if cx == LEVEL_WIDTH - 1 {
        targets.push((0, cy, false));
        if cy + 1 < LEVEL_HEIGHT {
            targets.push((0, cy + 1, false));
        }
        if cy + 2 < LEVEL_HEIGHT {
            targets.push((0, cy + 2, false));
        }
    }

    if cx == 0 {
        if cy >= 2 {
            targets.push((0, cy - 2, false));
        }
        if cy >= 1 {
            targets.push((0, cy - 1, false));
        }
        targets.push((0, cy, false));
    }

    for (x, y, is_center) in targets {
        apply_explosion_cell(state, x, y, is_center, is_electron, events);
    }
}

fn apply_explosion_cell(
    state: &mut GameState,
    x: usize,
    y: usize,
    is_center: bool,
    is_electron: bool,
    events: &mut Vec<GameEvent>,
) {
    let idx = y * LEVEL_WIDTH + x;

    if let Some(existing) = state.explosions[idx] {
        if !is_electron || existing.is_electron {
            return;
        }
    }

    let tile = state.grid[idx];
    if tile.is_explosion_proof(is_electron) {
        return;
    }

    // Peripheral cells queue chain detonations.
    // Note: `FloppyRed` is destroyed without triggering a chain detonation.
    let (chain_normal, chain_electron) = if is_center {
        (false, false)
    } else if !is_electron {
        (
            matches!(tile, Tile::FloppyOrange | Tile::FloppyYellow | Tile::SnikSnak),
            tile == Tile::Electron,
        )
    } else {
        (
            false,
            matches!(
                tile,
                Tile::Electron | Tile::FloppyYellow | Tile::FloppyOrange | Tile::SnikSnak
            ),
        )
    };

    let hit_murphy = state.murphy == Some((x, y));

    state.grid[idx] = Tile::Empty;
    state.enemies[idx] = None;
    state.fuses[idx] = None;
    state.falling[idx] = false;
    state.bug_anim[idx] = 0.0;
    state.port_effects[idx] = None;
    if state.planted_red_disk_under_murphy == Some((x, y)) {
        state.planted_red_disk_under_murphy = None;
    }

    state.explosions[idx] = Some(ExplosionCell {
        anim_pos: 1.0,
        is_electron,
        chain_normal,
        chain_electron,
    });

    if hit_murphy {
        kill_murphy(state, x, y, events);
    }
}

fn kill_murphy(state: &mut GameState, mx: usize, my: usize, events: &mut Vec<GameEvent>) {
    if state.status != GameStatus::Playing {
        return;
    }
    state.status = GameStatus::Dead;
    state.murphy = None;
    state.planted_red_disk_under_murphy = None;
    if state.get(mx, my) == Some(Tile::Murphy) {
        state.set(mx, my, Tile::Empty);
    }
    events.push(GameEvent::MurphyDied);
    explode_3x3(state, mx, my, false, events);
}

fn vacate_murphy_cell(state: &mut GameState, mx: usize, my: usize) {
    if state.planted_red_disk_under_murphy == Some((mx, my)) {
        state.set(mx, my, Tile::FloppyRed);
        state.planted_red_disk_under_murphy = None;
    } else {
        state.set(mx, my, Tile::Empty);
    }
}

fn check_overhead_crush(state: &mut GameState, mx: usize, my: usize, events: &mut Vec<GameEvent>) {
    if my > 0
        && state.is_falling(mx, my - 1)
        && matches!(state.get(mx, my - 1), Some(Tile::Zonk | Tile::Infotron))
    {
        explode_3x3(state, mx, my, false, events);
    }
}

fn port_allows_direction(tile: Tile, dir: Direction) -> bool {
    match tile {
        Tile::PortRight | Tile::SpPortRight => dir == Direction::Right,
        Tile::PortDown | Tile::SpPortDown => dir == Direction::Down,
        Tile::PortLeft | Tile::SpPortLeft => dir == Direction::Left,
        Tile::PortUp | Tile::SpPortUp => dir == Direction::Up,
        Tile::PortVertical => matches!(dir, Direction::Up | Direction::Down),
        Tile::PortHorizontal => matches!(dir, Direction::Left | Direction::Right),
        Tile::PortCross => dir != Direction::None,
        _ => false,
    }
}

fn has_vertical_port_overhead(state: &GameState, mx: usize, my: usize) -> bool {
    my > 0
        && matches!(
            state.get(mx, my - 1),
            Some(Tile::PortUp | Tile::SpPortUp | Tile::PortVertical | Tile::PortCross)
        )
}

fn can_traverse_port(
    state: &GameState,
    mx: usize,
    my: usize,
    dir: Direction,
) -> Option<((usize, usize), (usize, usize))> {
    let (dx, dy) = dir.delta();
    let (px, py) = GameState::offset_coord(mx, my, dx, dy)?;
    let port_tile = state.get(px, py)?;
    if !port_allows_direction(port_tile, dir) {
        return None;
    }
    let (ex, ey) = GameState::offset_coord(px, py, dx, dy)?;
    if state.is_empty_and_clear(ex, ey) {
        Some(((px, py), (ex, ey)))
    } else {
        None
    }
}

fn can_grab_target_in_air(state: &GameState, mx: usize, my: usize, dir: Direction) -> bool {
    let (dx, dy) = dir.delta();
    let Some((tx, ty)) = GameState::offset_coord(mx, my, dx, dy) else {
        return false;
    };
    matches!(
        state.get(tx, ty),
        Some(Tile::Base | Tile::Bug | Tile::Exit)
    ) || can_traverse_port(state, mx, my, dir).is_some()
}

fn apply_player_input(
    state: &mut GameState,
    input: InputAction,
    events: &mut Vec<GameEvent>,
) -> Option<(usize, usize)> {
    let (mx, my) = state.murphy?;

    if !state.gravity {
        state.murphy_falling = false;
    } else {
        let below_empty = GameState::offset_coord(mx, my, 0, 1)
            .is_some_and(|(bx, by)| state.is_empty_and_clear(bx, by));
        if !below_empty {
            state.murphy_falling = false;
        }
        if below_empty && !has_vertical_port_overhead(state, mx, my) {
            let is_idle = matches!(input, InputAction::Wait | InputAction::Move(Direction::None));
            let is_grab_move = matches!(
                input,
                InputAction::Move(dir)
                    if dir != Direction::None && can_grab_target_in_air(state, mx, my, dir)
            );
            if is_idle || (state.murphy_falling && !is_grab_move) {
                state.murphy_falling = true;
                let to = (mx, my + 1);
                vacate_murphy_cell(state, mx, my);
                state.set(to.0, to.1, Tile::Murphy);
                state.murphy = Some(to);
                events.push(GameEvent::MurphyGravityFall { from: (mx, my), to });
                check_overhead_crush(state, to.0, to.1, events);
                return Some((mx, my));
            }
        }
    }

    match input {
        InputAction::Move(dir) if dir != Direction::None => {
            let (dx, dy) = dir.delta();
            let (tx, ty) = GameState::offset_coord(mx, my, dx, dy)?;
            if let Some(exp) = state.explosion(tx, ty) {
                if exp.is_lethal() {
                    explode_3x3(state, mx, my, false, events);
                    return None;
                }
                state.explosions[ty * LEVEL_WIDTH + tx] = None;
            }
            let target_tile = state.get(tx, ty)?;

            match target_tile {
                Tile::Empty | Tile::FloppyRed => {
                    let overhead = has_vertical_port_overhead(state, mx, my);
                    if state.gravity && !overhead && state.murphy_falling && dir != Direction::Down
                    {
                        return None;
                    }
                    if target_tile == Tile::FloppyRed {
                        state.fuses[ty * LEVEL_WIDTH + tx] = None;
                        state.red_disks += 1;
                        events.push(GameEvent::CollectedRedDisk { x: tx, y: ty });
                    }
                    move_murphy(state, mx, my, tx, ty, events);
                    if state.gravity && !overhead {
                        state.murphy_falling = true;
                    }
                    check_overhead_crush(state, tx, ty, events);
                    Some((mx, my))
                }
                Tile::Base => {
                    events.push(GameEvent::AteBase { x: tx, y: ty });
                    move_murphy(state, mx, my, tx, ty, events);
                    state.murphy_falling = false;
                    check_overhead_crush(state, tx, ty, events);
                    Some((mx, my))
                }
                Tile::Bug => {
                    if state.is_bug_lethal(tx, ty) {
                        explode_3x3(state, mx, my, false, events);
                        None
                    } else {
                        state.bug_anim[ty * LEVEL_WIDTH + tx] = 0.0;
                        events.push(GameEvent::AteBase { x: tx, y: ty });
                        move_murphy(state, mx, my, tx, ty, events);
                        state.murphy_falling = false;
                        check_overhead_crush(state, tx, ty, events);
                        Some((mx, my))
                    }
                }
                Tile::Infotron => {
                    state.infotrons_collected += 1;
                    state.infotrons_remaining = state.infotrons_remaining.saturating_sub(1);
                    events.push(GameEvent::CollectedInfotron { x: tx, y: ty });
                    move_murphy(state, mx, my, tx, ty, events);
                    check_overhead_crush(state, tx, ty, events);
                    Some((mx, my))
                }
                Tile::Terminal => {
                    events.push(GameEvent::TerminalActivated { x: tx, y: ty });
                    for y in 0..LEVEL_HEIGHT {
                        for x in 0..LEVEL_WIDTH {
                            if state.get(x, y) == Some(Tile::FloppyYellow) {
                                explode_3x3(state, x, y, false, events);
                            }
                        }
                    }
                    None
                }
                Tile::Exit => {
                    if state.infotrons_remaining == 0 {
                        vacate_murphy_cell(state, mx, my);
                        state.murphy = None;
                        state.status = GameStatus::Won;
                        events.push(GameEvent::LevelWon);
                    }
                    None
                }
                Tile::Zonk if dy == 0 => {
                    let has_floor = state.freeze_zonks
                        || ty + 1 >= LEVEL_HEIGHT
                        || !state.is_empty_and_clear(tx, ty + 1);
                    if has_floor {
                        if let Some((bx, by)) = GameState::offset_coord(tx, ty, dx, 0) {
                            if state.is_empty_and_clear(bx, by) {
                                state.set(bx, by, Tile::Zonk);
                                state.falling[ty * LEVEL_WIDTH + tx] = false;
                                state.falling[by * LEVEL_WIDTH + bx] = false;
                                events.push(GameEvent::PushedObject {
                                    tile: Tile::Zonk,
                                    from: (tx, ty),
                                    to: (bx, by),
                                });
                                move_murphy(state, mx, my, tx, ty, events);
                                check_overhead_crush(state, tx, ty, events);
                                return Some((mx, my));
                            }
                        }
                    }
                    None
                }
                Tile::FloppyOrange if dy == 0 => {
                    if let Some((bx, by)) = GameState::offset_coord(tx, ty, dx, 0) {
                        if state.is_empty_and_clear(bx, by) {
                            let src_idx = ty * LEVEL_WIDTH + tx;
                            let dst_idx = by * LEVEL_WIDTH + bx;
                            state.set(bx, by, Tile::FloppyOrange);
                            state.fuses[dst_idx] = state.fuses[src_idx].take();
                            state.falling[src_idx] = false;
                            state.falling[dst_idx] = false;
                            events.push(GameEvent::PushedObject {
                                tile: Tile::FloppyOrange,
                                from: (tx, ty),
                                to: (bx, by),
                            });
                            move_murphy(state, mx, my, tx, ty, events);
                            check_overhead_crush(state, tx, ty, events);
                            return Some((mx, my));
                        }
                    }
                    None
                }
                Tile::FloppyYellow => {
                    if let Some((bx, by)) = GameState::offset_coord(tx, ty, dx, dy) {
                        if state.is_empty_and_clear(bx, by) {
                            let src_idx = ty * LEVEL_WIDTH + tx;
                            let dst_idx = by * LEVEL_WIDTH + bx;
                            state.set(bx, by, Tile::FloppyYellow);
                            state.fuses[dst_idx] = state.fuses[src_idx].take();
                            state.falling[src_idx] = false;
                            state.falling[dst_idx] = false;
                            events.push(GameEvent::PushedObject {
                                tile: Tile::FloppyYellow,
                                from: (tx, ty),
                                to: (bx, by),
                            });
                            move_murphy(state, mx, my, tx, ty, events);
                            check_overhead_crush(state, tx, ty, events);
                            return Some((mx, my));
                        }
                    }
                    None
                }
                Tile::SnikSnak => {
                    explode_3x3(state, mx, my, false, events);
                    explode_3x3(state, tx, ty, false, events);
                    None
                }
                Tile::Electron => {
                    explode_3x3(state, mx, my, true, events);
                    None
                }
                tile if port_allows_direction(tile, dir) => {
                    if let Some((port_pos, exit_pos)) = can_traverse_port(state, mx, my, dir) {
                        if let Some(eff) = state.port_effect(port_pos.0, port_pos.1) {
                            if let Some(g) = eff.gravity {
                                state.gravity = g;
                            }
                            if let Some(fz) = eff.freeze_zonks {
                                state.freeze_zonks = fz;
                            }
                            if let Some(fe) = eff.freeze_enemies {
                                state.freeze_enemies = fe;
                            }
                        }
                        vacate_murphy_cell(state, mx, my);
                        state.set(exit_pos.0, exit_pos.1, Tile::Murphy);
                        state.murphy = Some(exit_pos);
                        if !state.gravity {
                            state.murphy_falling = false;
                        }
                        events.push(GameEvent::PortPassed {
                            port: port_pos,
                            from: (mx, my),
                            to: exit_pos,
                        });
                        check_overhead_crush(state, exit_pos.0, exit_pos.1, events);
                        Some((mx, my))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        InputAction::Snap(dir) if dir != Direction::None => {
            let (dx, dy) = dir.delta();
            if let Some((tx, ty)) = GameState::offset_coord(mx, my, dx, dy) {
                match state.get(tx, ty) {
                    Some(Tile::Base) => {
                        state.set(tx, ty, Tile::Empty);
                        events.push(GameEvent::AteBase { x: tx, y: ty });
                        Some((tx, ty))
                    }
                    Some(Tile::Bug) => {
                        if state.is_bug_lethal(tx, ty) {
                            explode_3x3(state, mx, my, false, events);
                            None
                        } else {
                            state.set(tx, ty, Tile::Empty);
                            state.bug_anim[ty * LEVEL_WIDTH + tx] = 0.0;
                            events.push(GameEvent::AteBase { x: tx, y: ty });
                            Some((tx, ty))
                        }
                    }
                    Some(Tile::Infotron) => {
                        state.set(tx, ty, Tile::Empty);
                        state.infotrons_collected += 1;
                        state.infotrons_remaining = state.infotrons_remaining.saturating_sub(1);
                        events.push(GameEvent::CollectedInfotron { x: tx, y: ty });
                        Some((tx, ty))
                    }
                    Some(Tile::FloppyRed) => {
                        state.set(tx, ty, Tile::Empty);
                        state.fuses[ty * LEVEL_WIDTH + tx] = None;
                        state.red_disks += 1;
                        events.push(GameEvent::CollectedRedDisk { x: tx, y: ty });
                        Some((tx, ty))
                    }
                    _ => None,
                }
            } else {
                None
            }
        }
        InputAction::DropRedDisk => {
            if state.red_disks > 0 && state.planted_red_disk_under_murphy != Some((mx, my)) {
                state.red_disks -= 1;
                state.planted_red_disk_under_murphy = Some((mx, my));
                state.fuses[my * LEVEL_WIDTH + mx] = Some(FuseCell { ticks: 0 });
                events.push(GameEvent::DroppedRedDisk { x: mx, y: my });
            }
            None
        }
        InputAction::Move(_) | InputAction::Snap(_) | InputAction::Wait => None,
    }
}

fn move_murphy(
    state: &mut GameState,
    from_x: usize,
    from_y: usize,
    to_x: usize,
    to_y: usize,
    events: &mut Vec<GameEvent>,
) {
    vacate_murphy_cell(state, from_x, from_y);
    state.set(to_x, to_y, Tile::Murphy);
    state.murphy = Some((to_x, to_y));
    events.push(GameEvent::MurphyMoved {
        from: (from_x, from_y),
        to: (to_x, to_y),
    });
}

/// Advances enemies (`SnikSnak`/`Electron`) and falling/rolling objects by one tick.
///
/// Coordinate invariant enforced across the simulation:
/// - `x` runs `0..LEVEL_WIDTH` (left to right),
/// - `y` runs `0..LEVEL_HEIGHT` where `y = 0` is the **top** and `y = LEVEL_HEIGHT - 1` is the **bottom**,
/// - gravity pulls strictly downward along **`+y`** (`y -> y + 1`).
///
/// Scan order is bottom-up (`y` decreasing), left-to-right (`x` increasing)
/// with per-tick `moved` and transit `reserved` flags so a vertical column cannot cascade through
/// multiple rows in one tick and two objects cannot enter the same cell simultaneously.
fn step_world_objects(
    state: &mut GameState,
    player_cleared_cell: Option<(usize, usize)>,
    murphy_moved: bool,
    events: &mut Vec<GameEvent>,
) {
    let mut moved = vec![false; LEVEL_WIDTH * LEVEL_HEIGHT];
    let mut reserved = vec![false; LEVEL_WIDTH * LEVEL_HEIGHT];

    // Preserve tick-order safety: a cell just vacated or
    // snapped by Murphy becomes free for falling/rolling objects on the next tick.
    if let Some((rx, ry)) = player_cleared_cell {
        reserved[ry * LEVEL_WIDTH + rx] = true;
    }

    for y in (0..LEVEL_HEIGHT).rev() {
        for x in 0..LEVEL_WIDTH {
            let idx = y * LEVEL_WIDTH + x;
            if moved[idx] {
                continue;
            }
            let tile = state.grid[idx];

            if matches!(tile, Tile::SnikSnak | Tile::Electron) {
                if !state.freeze_enemies {
                    step_enemy(
                        state,
                        x,
                        y,
                        tile,
                        murphy_moved,
                        &mut moved,
                        &mut reserved,
                        events,
                    );
                }
                continue;
            }

            if y + 1 >= LEVEL_HEIGHT {
                if matches!(
                    tile,
                    Tile::Zonk | Tile::Infotron | Tile::FloppyOrange
                ) {
                    state.falling[idx] = false;
                }
                continue;
            }

            if tile == Tile::FloppyOrange {
                let below_idx = (y + 1) * LEVEL_WIDTH + x;
                if cell_is_free_empty(state, &reserved, x, y + 1) {
                    state.grid[idx] = Tile::Empty;
                    state.grid[below_idx] = Tile::FloppyOrange;
                    state.fuses[below_idx] = state.fuses[idx].take();
                    state.falling[idx] = false;
                    state.falling[below_idx] = true;
                    moved[below_idx] = true;
                    reserved[below_idx] = true;
                    events.push(GameEvent::OrangeDiskFell {
                        from: (x, y),
                        to: (x, y + 1),
                    });
                    events.push(GameEvent::ObjectMoved {
                        tile: Tile::FloppyOrange,
                        from: (x, y),
                        to: (x, y + 1),
                        rolled: false,
                    });
                    handle_orange_landing(state, x, y + 1, events);
                } else if state.falling[idx] {
                    handle_orange_landing(state, x, y, events);
                }
                continue;
            }

            if !is_rollable_falling(tile, state.freeze_zonks) {
                continue;
            }

            let below_idx = (y + 1) * LEVEL_WIDTH + x;
            if cell_is_free_empty(state, &reserved, x, y + 1) {
                state.grid[idx] = Tile::Empty;
                state.grid[below_idx] = tile;
                state.falling[idx] = false;
                state.falling[below_idx] = true;
                moved[below_idx] = true;
                reserved[below_idx] = true;
                events.push(GameEvent::ObjectMoved {
                    tile,
                    from: (x, y),
                    to: (x, y + 1),
                    rolled: false,
                });
                handle_stone_landing(state, tile, x, y + 1, false, events);
                continue;
            }

            if state.grid[below_idx].is_rounded() && !moved[below_idx] {
                let rolled =
                    try_double_stack_roll(state, &mut moved, &mut reserved, x, y, tile, -1, events)
                        || try_double_stack_roll(
                            state,
                            &mut moved,
                            &mut reserved,
                            x,
                            y,
                            tile,
                            1,
                            events,
                        )
                        || try_single_roll(state, &mut moved, &mut reserved, x, y, tile, -1, events)
                        || try_single_roll(state, &mut moved, &mut reserved, x, y, tile, 1, events);
                if rolled {
                    continue;
                }
            }

            // A falling stone hits a moving enemy that just stepped underneath.
            if state.falling[idx] && !state.is_exploding(x, y + 1) {
                match state.grid[below_idx] {
                    Tile::SnikSnak => explode_3x3(state, x, y + 1, false, events),
                    Tile::Electron => explode_3x3(state, x, y + 1, true, events),
                    _ => {}
                }
            }

            // Stationary on solid support: clear kinetic flag.
            state.falling[idx] = false;
        }
    }
}

fn can_enemy_enter(
    state: &GameState,
    reserved: &[bool],
    murphy_moved: bool,
    nx: usize,
    ny: usize,
) -> bool {
    let nidx = ny * LEVEL_WIDTH + nx;
    !reserved[nidx]
        && !state.is_exploding(nx, ny)
        && (state.grid[nidx] == Tile::Empty
            || (state.grid[nidx] == Tile::Murphy && !murphy_moved && state.murphy == Some((nx, ny))))
}

fn enemy_turn_steps(prev: Direction, next: Direction) -> u32 {
    match prev {
        Direction::None => 1,
        p if p == next => 0,
        p if p.opposite() == next => 2,
        _ => 1,
    }
}

/// Executes one logical tick of the unified `SnikSnak` / `Electron` left-hand wall-following AI.
#[allow(clippy::too_many_arguments)]
fn step_enemy(
    state: &mut GameState,
    x: usize,
    y: usize,
    tile: Tile,
    murphy_moved: bool,
    moved: &mut [bool],
    reserved: &mut [bool],
    events: &mut Vec<GameEvent>,
) {
    let idx = y * LEVEL_WIDTH + x;
    let mut enemy = state.enemies[idx].unwrap_or_default();

    let passable = |dir: Direction| -> bool {
        let (dx, dy) = dir.delta();
        GameState::offset_coord(x, y, dx, dy)
            .is_some_and(|(nx, ny)| can_enemy_enter(state, reserved, murphy_moved, nx, ny))
    };

    let left_dir = enemy.facing.turn_left();
    let fwd_dir = enemy.facing;
    let right_dir = enemy.facing.turn_right();
    let back_dir = enemy.facing.opposite();

    let chosen_dir = if passable(left_dir) {
        Some(left_dir)
    } else if passable(fwd_dir) {
        Some(fwd_dir)
    } else {
        if passable(right_dir) {
            enemy.facing = right_dir;
        } else if passable(back_dir) {
            enemy.facing = back_dir;
        }
        None
    };

    let Some(move_dir) = chosen_dir else {
        state.enemies[idx] = Some(enemy);
        return;
    };

    if move_dir != enemy.last_move_dir {
        if enemy.turn_delay == 0 {
            enemy.turn_delay = enemy_turn_steps(enemy.last_move_dir, move_dir);
        } else {
            enemy.turn_delay -= 1;
        }
        if enemy.turn_delay > 0 {
            state.enemies[idx] = Some(enemy);
            return;
        }
    }

    let (dx, dy) = move_dir.delta();
    let Some((nx, ny)) = GameState::offset_coord(x, y, dx, dy) else {
        state.enemies[idx] = Some(enemy);
        return;
    };
    let nidx = ny * LEVEL_WIDTH + nx;

    if state.grid[nidx] == Tile::Murphy || state.murphy == Some((nx, ny)) {
        // Both SnikSnak and Electron trigger normal 3x3 explosions when hitting Murphy.
        explode_3x3(state, x, y, false, events);
        explode_3x3(state, nx, ny, false, events);
        return;
    }

    enemy.facing = move_dir;
    enemy.last_move_dir = move_dir;
    enemy.turn_delay = 0;

    state.grid[idx] = Tile::Empty;
    state.enemies[idx] = None;
    state.grid[nidx] = tile;
    state.enemies[nidx] = Some(enemy);
    moved[nidx] = true;
    reserved[nidx] = true;

    events.push(GameEvent::EnemyMoved {
        tile,
        from: (x, y),
        to: (nx, ny),
        facing: move_dir,
    });
}

fn handle_orange_landing(state: &mut GameState, x: usize, y: usize, events: &mut Vec<GameEvent>) {
    if y + 1 >= LEVEL_HEIGHT {
        state.falling[y * LEVEL_WIDTH + x] = false;
        explode_3x3(state, x, y, false, events);
        return;
    }
    if state.is_empty_and_clear(x, y + 1) {
        return;
    }
    if state.is_exploding(x, y + 1) {
        state.falling[y * LEVEL_WIDTH + x] = false;
        return;
    }
    state.falling[y * LEVEL_WIDTH + x] = false;
    if state.get(x, y + 1) == Some(Tile::Electron) {
        explode_3x3(state, x, y, false, events);
        explode_3x3(state, x, y + 1, true, events);
    } else {
        explode_3x3(state, x, y, false, events);
    }
}

fn handle_stone_landing(
    state: &mut GameState,
    tile: Tile,
    x: usize,
    y: usize,
    from_roll: bool,
    events: &mut Vec<GameEvent>,
) {
    if y + 1 >= LEVEL_HEIGHT {
        if tile == Tile::Zonk {
            events.push(GameEvent::StoneLanded { x, y });
        }
        state.falling[y * LEVEL_WIDTH + x] = false;
        return;
    }

    if state.is_empty_and_clear(x, y + 1) {
        // Still suspended in air; remains kinetic (`falling = true`) for the next tick.
        return;
    }

    let below_exploding = state.is_exploding(x, y + 1);
    let below_tile = state.get(x, y + 1);

    if tile == Tile::Zonk && below_tile != Some(Tile::Murphy) && !below_exploding {
        events.push(GameEvent::StoneLanded { x, y });
    }

    if !below_exploding {
        let target_idx = (y + 1) * LEVEL_WIDTH + x;
        match below_tile {
            Some(Tile::FloppyOrange) => {
                if from_roll {
                    explode_3x3(state, x, y + 1, false, events);
                } else {
                    state.fuses[target_idx] = Some(FuseCell { ticks: 20 });
                }
            }
            Some(Tile::FloppyYellow | Tile::FloppyRed) if tile == Tile::Infotron => {
                state.fuses[target_idx] = Some(FuseCell { ticks: 20 });
            }
            Some(Tile::SnikSnak) => {
                explode_3x3(state, x, y + 1, false, events);
            }
            Some(Tile::Electron) => {
                explode_3x3(state, x, y + 1, true, events);
            }
            Some(Tile::Murphy) if state.murphy == Some((x, y + 1)) => {
                kill_murphy(state, x, y + 1, events);
            }
            _ => {}
        }
    }

    state.falling[y * LEVEL_WIDTH + x] = false;
}

fn is_rollable_falling(tile: Tile, freeze_zonks: bool) -> bool {
    match tile {
        Tile::Infotron => true,
        Tile::Zonk => !freeze_zonks,
        _ => false,
    }
}

fn cell_is_free_empty(state: &GameState, reserved: &[bool], x: usize, y: usize) -> bool {
    let idx = y * LEVEL_WIDTH + x;
    state.grid[idx] == Tile::Empty && state.explosions[idx].is_none() && !reserved[idx]
}

fn has_solid_floor_below(state: &GameState, x: usize, y: usize) -> bool {
    if y + 2 >= LEVEL_HEIGHT {
        true
    } else {
        !state.is_empty_and_clear(x, y + 2)
    }
}

/// Attempts a double-stack roll of two vertically stacked falling objects.
///
/// When `(x, y - 1)` and `(x, y)` hold two unfrozen stones atop a stationary rounded support
/// `(x, y + 1)` over a solid floor at `y + 2`, the opposite side is blocked (wall/tile/edge),
/// and the target column `tx = x + dir_x` is completely free across `y - 1..=y + 1`, both stones
/// roll together in one step: `(x, y) -> (tx, y + 1)` and `(x, y - 1) -> (tx, y)`.
#[allow(clippy::too_many_arguments)]
fn try_double_stack_roll(
    state: &mut GameState,
    moved: &mut [bool],
    reserved: &mut [bool],
    x: usize,
    y: usize,
    tile: Tile,
    dir_x: isize,
    events: &mut Vec<GameEvent>,
) -> bool {
    if y < 1 {
        return false;
    }
    let Some(tx) = step_col(x, dir_x) else {
        return false;
    };

    let above_idx = (y - 1) * LEVEL_WIDTH + x;
    if moved[above_idx] {
        return false;
    }
    let top_tile = state.grid[above_idx];
    if !is_rollable_falling(top_tile, state.freeze_zonks) {
        return false;
    }

    if !cell_is_free_empty(state, reserved, tx, y - 1)
        || !cell_is_free_empty(state, reserved, tx, y)
        || !cell_is_free_empty(state, reserved, tx, y + 1)
    {
        return false;
    }

    if !has_solid_floor_below(state, x, y) || !has_solid_floor_below(state, tx, y) {
        return false;
    }

    let opposite_blocked = match step_col(x, -dir_x) {
        None => true,
        Some(ox) => !(state.is_empty_and_clear(ox, y - 1) && state.is_empty_and_clear(ox, y)),
    };
    if !opposite_blocked {
        return false;
    }

    let idx = y * LEVEL_WIDTH + x;
    let side_top_idx = (y - 1) * LEVEL_WIDTH + tx;
    let side_mid_idx = y * LEVEL_WIDTH + tx;
    let dest_bot_idx = (y + 1) * LEVEL_WIDTH + tx;

    state.grid[idx] = Tile::Empty;
    state.grid[above_idx] = Tile::Empty;
    state.grid[dest_bot_idx] = tile;
    state.grid[side_mid_idx] = top_tile;
    state.falling[idx] = false;
    state.falling[above_idx] = false;
    state.falling[dest_bot_idx] = true;
    state.falling[side_mid_idx] = false;

    moved[dest_bot_idx] = true;
    moved[side_mid_idx] = true;
    reserved[dest_bot_idx] = true;
    reserved[side_mid_idx] = true;
    reserved[side_top_idx] = true;

    if tile == Tile::Infotron {
        events.push(GameEvent::InfotronRolled {
            from: (x, y),
            to: (tx, y + 1),
        });
    }
    events.push(GameEvent::ObjectMoved {
        tile,
        from: (x, y),
        to: (tx, y + 1),
        rolled: true,
    });
    if top_tile == Tile::Infotron {
        events.push(GameEvent::InfotronRolled {
            from: (x, y - 1),
            to: (tx, y),
        });
    }
    events.push(GameEvent::ObjectMoved {
        tile: top_tile,
        from: (x, y - 1),
        to: (tx, y),
        rolled: true,
    });

    handle_stone_landing(state, tile, tx, y + 1, true, events);
    true
}

#[allow(clippy::too_many_arguments)]
fn try_single_roll(
    state: &mut GameState,
    moved: &mut [bool],
    reserved: &mut [bool],
    x: usize,
    y: usize,
    tile: Tile,
    dir_x: isize,
    events: &mut Vec<GameEvent>,
) -> bool {
    let Some(tx) = step_col(x, dir_x) else {
        return false;
    };
    if !cell_is_free_empty(state, reserved, tx, y)
        || !cell_is_free_empty(state, reserved, tx, y + 1)
    {
        return false;
    }

    let idx = y * LEVEL_WIDTH + x;
    let side_idx = y * LEVEL_WIDTH + tx;
    let dest_idx = (y + 1) * LEVEL_WIDTH + tx;

    state.grid[idx] = Tile::Empty;
    state.grid[dest_idx] = tile;
    state.falling[idx] = false;
    state.falling[dest_idx] = true;
    moved[dest_idx] = true;
    reserved[side_idx] = true;
    reserved[dest_idx] = true;

    if tile == Tile::Infotron {
        events.push(GameEvent::InfotronRolled {
            from: (x, y),
            to: (tx, y + 1),
        });
    }
    events.push(GameEvent::ObjectMoved {
        tile,
        from: (x, y),
        to: (tx, y + 1),
        rolled: true,
    });

    handle_stone_landing(state, tile, tx, y + 1, true, events);
    true
}

fn step_col(x: usize, dir_x: isize) -> Option<usize> {
    let nx = isize::try_from(x).ok()?.checked_add(dir_x)?;
    if nx >= 0 && (nx as usize) < LEVEL_WIDTH {
        Some(nx as usize)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{Level, GRID_SIZE, LEVEL_BYTE_SIZE};

    fn blank_level() -> Level {
        let mut rec = [Tile::Empty.to_u8(); LEVEL_BYTE_SIZE];
        rec[1446..1450].copy_from_slice(b"TEST");
        Level::from_record(1, &rec)
    }

    #[test]
    fn murphy_moves_eats_infotron_pushes_zonk_and_exits() {
        let mut lvl = blank_level();
        lvl.grid[1 * LEVEL_WIDTH + 1] = Tile::Murphy;
        lvl.grid[1 * LEVEL_WIDTH + 2] = Tile::Base;
        lvl.grid[1 * LEVEL_WIDTH + 3] = Tile::Infotron;
        lvl.grid[1 * LEVEL_WIDTH + 4] = Tile::Zonk;
        lvl.grid[1 * LEVEL_WIDTH + 6] = Tile::Exit;
        // Put floor under Infotron and Zonk so they do not fall away during the test.
        lvl.grid[2 * LEVEL_WIDTH + 3] = Tile::Wall;
        lvl.grid[2 * LEVEL_WIDTH + 4] = Tile::Wall;
        lvl.grid[2 * LEVEL_WIDTH + 5] = Tile::Wall;

        let mut state = GameState::from_level(&lvl);
        assert_eq!(state.infotrons_remaining, 1);

        // Eat Base at (2,1)
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((2, 1)));
        assert_eq!(state.get(2, 1), Some(Tile::Murphy));

        // Eat Infotron at (3,1)
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((3, 1)));
        assert_eq!(state.infotrons_collected, 1);
        assert_eq!(state.infotrons_remaining, 0);

        // Push Zonk from (4,1) to (5,1)
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((4, 1)));
        assert_eq!(state.get(5, 1), Some(Tile::Zonk));

        // Push Zonk from (5,1) to (6,1) fails because Exit blocks it
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((4, 1)));

        // Move around Exit via row 0
        step(&mut state, InputAction::Move(Direction::Up));
        step(&mut state, InputAction::Move(Direction::Right));
        step(&mut state, InputAction::Move(Direction::Right));
        step(&mut state, InputAction::Move(Direction::Down));
        assert_eq!(state.status, GameStatus::Won);
        assert_eq!(state.murphy, None);
    }

    #[test]
    fn zonk_falls_one_cell_per_tick_and_rolls_off_rounded_tile() {
        let mut lvl = blank_level();
        assert_eq!(lvl.grid.len(), GRID_SIZE);
        lvl.grid[0 * LEVEL_WIDTH + 5] = Tile::Zonk;
        lvl.grid[2 * LEVEL_WIDTH + 5] = Tile::RamChip;
        lvl.grid[3 * LEVEL_WIDTH + 4] = Tile::Wall;
        lvl.grid[3 * LEVEL_WIDTH + 5] = Tile::Wall;

        let mut state = GameState::from_level(&lvl);
        step(&mut state, InputAction::Wait);
        // Gravity acts strictly downward along +y (y=0 top -> y=1).
        assert_eq!(state.get(5, 0), Some(Tile::Empty));
        assert_eq!(state.get(5, 1), Some(Tile::Zonk));

        // Next tick rolls diagonally left off RamChip at (5,2) directly to (4,2).
        step(&mut state, InputAction::Wait);
        assert_eq!(state.get(5, 1), Some(Tile::Empty));
        assert_eq!(state.get(4, 1), Some(Tile::Empty));
        assert_eq!(state.get(4, 2), Some(Tile::Zonk));

        // Next tick rests stably on Wall at (4,3).
        step(&mut state, InputAction::Wait);
        assert_eq!(state.get(4, 2), Some(Tile::Zonk));
    }

    #[test]
    fn three_zonks_and_infotrons_collapse_right_in_exact_two_steps() {
        for stone in [Tile::Zonk, Tile::Infotron] {
            for col in [0usize, 1usize] {
                let mut lvl = blank_level();
                if col == 1 {
                    for y in 0..=3 {
                        lvl.grid[y * LEVEL_WIDTH] = Tile::Wall;
                    }
                }
                for y in 0..=2 {
                    lvl.grid[y * LEVEL_WIDTH + col] = stone;
                }
                for fx in col..=(col + 2) {
                    lvl.grid[3 * LEVEL_WIDTH + fx] = Tile::Wall;
                }

                let mut state = GameState::from_level(&lvl);
                // Step 0: vertical stack () / () / ()
                assert_eq!(state.get(col, 0), Some(stone));
                assert_eq!(state.get(col, 1), Some(stone));
                assert_eq!(state.get(col, 2), Some(stone));
                for ry in 0..=2 {
                    assert_eq!(state.get(col + 1, ry), Some(Tile::Empty));
                    assert_eq!(state.get(col + 2, ry), Some(Tile::Empty));
                }

                // Step 1: _ / _() / ()()
                step(&mut state, InputAction::Wait);
                assert_eq!(state.get(col, 0), Some(Tile::Empty));
                assert_eq!(state.get(col + 1, 0), Some(Tile::Empty));
                assert_eq!(state.get(col + 2, 0), Some(Tile::Empty));
                assert_eq!(state.get(col, 1), Some(Tile::Empty));
                assert_eq!(state.get(col + 1, 1), Some(stone));
                assert_eq!(state.get(col + 2, 1), Some(Tile::Empty));
                assert_eq!(state.get(col, 2), Some(stone));
                assert_eq!(state.get(col + 1, 2), Some(stone));
                assert_eq!(state.get(col + 2, 2), Some(Tile::Empty));

                // Step 2: _ / __ / ()()()
                step(&mut state, InputAction::Wait);
                for rx in col..=(col + 2) {
                    assert_eq!(state.get(rx, 0), Some(Tile::Empty));
                    assert_eq!(state.get(rx, 1), Some(Tile::Empty));
                    assert_eq!(state.get(rx, 2), Some(stone));
                }

                // Step 3: stable, unchanged
                let settled = state.grid.clone();
                step(&mut state, InputAction::Wait);
                assert_eq!(state.grid, settled);
            }
        }
    }

    #[test]
    fn three_zonks_collapse_left_against_right_wall_and_in_open_space() {
        // Against a right wall: x=5 blocked at x=6 -> (4,1), (4,2), (5,2) -> (3,2), (4,2), (5,2)
        let mut wall_lvl = blank_level();
        for y in 0..=3 {
            wall_lvl.grid[y * LEVEL_WIDTH + 6] = Tile::Wall;
        }
        for y in 0..=2 {
            wall_lvl.grid[y * LEVEL_WIDTH + 5] = Tile::Zonk;
        }
        for fx in 3..=5 {
            wall_lvl.grid[3 * LEVEL_WIDTH + fx] = Tile::Wall;
        }

        let mut wall_state = GameState::from_level(&wall_lvl);
        step(&mut wall_state, InputAction::Wait);
        assert_eq!(wall_state.get(5, 0), Some(Tile::Empty));
        assert_eq!(wall_state.get(5, 1), Some(Tile::Empty));
        assert_eq!(wall_state.get(4, 1), Some(Tile::Zonk));
        assert_eq!(wall_state.get(4, 2), Some(Tile::Zonk));
        assert_eq!(wall_state.get(5, 2), Some(Tile::Zonk));
        for y in 0..=2 {
            assert_eq!(wall_state.get(3, y), Some(Tile::Empty));
        }

        step(&mut wall_state, InputAction::Wait);
        assert_eq!(wall_state.get(4, 1), Some(Tile::Empty));
        assert_eq!(wall_state.get(3, 2), Some(Tile::Zonk));
        assert_eq!(wall_state.get(4, 2), Some(Tile::Zonk));
        assert_eq!(wall_state.get(5, 2), Some(Tile::Zonk));

        // Open space (x=4 and x=6 both empty): Step 1 -> (4,2), (5,1), (5,2); Step 2 -> (4,2), (5,2), (6,2)
        let mut open_lvl = blank_level();
        for y in 0..=2 {
            open_lvl.grid[y * LEVEL_WIDTH + 5] = Tile::Zonk;
        }
        for fx in 4..=6 {
            open_lvl.grid[3 * LEVEL_WIDTH + fx] = Tile::Wall;
        }

        let mut open_state = GameState::from_level(&open_lvl);
        step(&mut open_state, InputAction::Wait);
        assert_eq!(open_state.get(5, 0), Some(Tile::Empty));
        assert_eq!(open_state.get(4, 1), Some(Tile::Empty));
        assert_eq!(open_state.get(5, 1), Some(Tile::Zonk));
        assert_eq!(open_state.get(4, 2), Some(Tile::Zonk));
        assert_eq!(open_state.get(5, 2), Some(Tile::Zonk));
        assert_eq!(open_state.get(6, 2), Some(Tile::Empty));

        step(&mut open_state, InputAction::Wait);
        assert_eq!(open_state.get(5, 1), Some(Tile::Empty));
        assert_eq!(open_state.get(4, 2), Some(Tile::Zonk));
        assert_eq!(open_state.get(5, 2), Some(Tile::Zonk));
        assert_eq!(open_state.get(6, 2), Some(Tile::Zonk));
    }

    #[test]
    fn all_seven_rounded_ram_and_stone_tiles_trigger_rolling() {
        let rounded = [
            Tile::Zonk,
            Tile::Infotron,
            Tile::RamChip,
            Tile::RamLeft,
            Tile::RamRight,
            Tile::RamTop,
            Tile::RamBottom,
        ];
        for support in rounded {
            let mut lvl = blank_level();
            lvl.freeze_zonks = support == Tile::Zonk;
            // Above support: use Infotron if freeze_zonks is on so only the test stone rolls.
            let falling = if support == Tile::Zonk {
                Tile::Infotron
            } else {
                Tile::Zonk
            };
            lvl.grid[1 * LEVEL_WIDTH + 5] = falling;
            lvl.grid[2 * LEVEL_WIDTH + 5] = support;
            lvl.grid[3 * LEVEL_WIDTH + 4] = Tile::Wall;
            lvl.grid[3 * LEVEL_WIDTH + 5] = Tile::Wall;
            lvl.grid[3 * LEVEL_WIDTH + 6] = Tile::Wall;

            let mut state = GameState::from_level(&lvl);
            step(&mut state, InputAction::Wait);
            assert_eq!(
                state.get(4, 2),
                Some(falling),
                "expected {:?} to roll diagonally left off rounded {:?}",
                falling,
                support
            );
            assert_eq!(state.get(5, 1), Some(Tile::Empty));
        }

        // freeze_zonks blocks a mixed (Zonk over Infotron) double-stack roll while letting the
        // unfrozen Infotron below roll singly.
        let mut mixed_lvl = blank_level();
        mixed_lvl.freeze_zonks = true;
        for y in 0..=3 {
            mixed_lvl.grid[y * LEVEL_WIDTH] = Tile::Wall;
        }
        mixed_lvl.grid[0 * LEVEL_WIDTH + 1] = Tile::Zonk;
        mixed_lvl.grid[1 * LEVEL_WIDTH + 1] = Tile::Infotron;
        mixed_lvl.grid[2 * LEVEL_WIDTH + 1] = Tile::RamChip;
        mixed_lvl.grid[3 * LEVEL_WIDTH + 1] = Tile::Wall;
        mixed_lvl.grid[3 * LEVEL_WIDTH + 2] = Tile::Wall;

        let mut mixed_state = GameState::from_level(&mixed_lvl);
        step(&mut mixed_state, InputAction::Wait);
        assert_eq!(mixed_state.get(1, 0), Some(Tile::Zonk));
        assert_eq!(mixed_state.get(1, 1), Some(Tile::Empty));
        assert_eq!(mixed_state.get(2, 1), Some(Tile::Empty));
        assert_eq!(mixed_state.get(2, 2), Some(Tile::Infotron));
        assert_eq!(mixed_state.get(1, 2), Some(Tile::RamChip));
    }

    #[test]
    fn freeze_zonks_freezes_only_zonks_not_infotrons() {
        let mut lvl = blank_level();
        lvl.freeze_zonks = true;
        lvl.grid[0 * LEVEL_WIDTH + 2] = Tile::Zonk;
        lvl.grid[0 * LEVEL_WIDTH + 4] = Tile::Infotron;

        let mut state = GameState::from_level(&lvl);
        step(&mut state, InputAction::Wait);

        assert_eq!(state.get(2, 0), Some(Tile::Zonk));
        assert_eq!(state.get(2, 1), Some(Tile::Empty));
        assert_eq!(state.get(4, 0), Some(Tile::Empty));
        assert_eq!(state.get(4, 1), Some(Tile::Infotron));
    }

    #[test]
    fn step_emits_game_events_for_player_and_falling_objects() {
        let mut lvl = blank_level();
        // Top-left 3-Zonk stack next to wall at x=0 (falling on Wait / move ticks).
        for y in 0..=3 {
            lvl.grid[y * LEVEL_WIDTH] = Tile::Wall;
        }
        for y in 0..=2 {
            lvl.grid[y * LEVEL_WIDTH + 1] = Tile::Zonk;
        }
        for fx in 1..=3 {
            lvl.grid[3 * LEVEL_WIDTH + fx] = Tile::Wall;
        }
        // Row 5 track for Murphy: @ . * O _ E with floor on row 6.
        lvl.grid[5 * LEVEL_WIDTH + 1] = Tile::Murphy;
        lvl.grid[5 * LEVEL_WIDTH + 2] = Tile::Base;
        lvl.grid[5 * LEVEL_WIDTH + 3] = Tile::Infotron;
        lvl.grid[5 * LEVEL_WIDTH + 4] = Tile::Zonk;
        lvl.grid[5 * LEVEL_WIDTH + 6] = Tile::Exit;
        for fx in 1..=6 {
            lvl.grid[6 * LEVEL_WIDTH + fx] = Tile::Wall;
        }

        let mut state = GameState::from_level(&lvl);

        // Tick 1: Murphy eats Base + double-stack roll moves (1,1)->(2,2) and (1,0)->(2,1).
        let ev1 = step(&mut state, InputAction::Move(Direction::Right));
        assert!(ev1.contains(&GameEvent::AteBase { x: 2, y: 5 }));
        assert!(ev1.contains(&GameEvent::MurphyMoved {
            from: (1, 5),
            to: (2, 5),
        }));
        assert!(ev1.contains(&GameEvent::ObjectMoved {
            tile: Tile::Zonk,
            from: (1, 1),
            to: (2, 2),
            rolled: true,
        }));
        assert!(ev1.contains(&GameEvent::ObjectMoved {
            tile: Tile::Zonk,
            from: (1, 0),
            to: (2, 1),
            rolled: true,
        }));

        // Tick 2: Murphy collects Infotron + last stack stone rolls (2,1)->(3,2).
        let ev2 = step(&mut state, InputAction::Move(Direction::Right));
        assert!(ev2.contains(&GameEvent::CollectedInfotron { x: 3, y: 5 }));
        assert!(ev2.contains(&GameEvent::ObjectMoved {
            tile: Tile::Zonk,
            from: (2, 1),
            to: (3, 2),
            rolled: true,
        }));

        // Tick 3: Murphy pushes Zonk from (4,5) to (5,5).
        let ev3 = step(&mut state, InputAction::Move(Direction::Right));
        assert!(ev3.contains(&GameEvent::PushedObject {
            tile: Tile::Zonk,
            from: (4, 5),
            to: (5, 5),
        }));

        // Navigate over pushed Zonk to Exit at (6,5) and win.
        step(&mut state, InputAction::Move(Direction::Up));
        step(&mut state, InputAction::Move(Direction::Right));
        step(&mut state, InputAction::Move(Direction::Right));
        let ev_win = step(&mut state, InputAction::Move(Direction::Down));
        assert!(ev_win.contains(&GameEvent::LevelWon));
        assert_eq!(state.status, GameStatus::Won);
    }

    #[test]
    fn ports_respect_direction_and_require_empty_exit() {
        let mut lvl = blank_level();
        // Horizontal corridor on row 2: @ >   <   -   X
        lvl.grid[2 * LEVEL_WIDTH + 1] = Tile::Murphy;
        lvl.grid[2 * LEVEL_WIDTH + 2] = Tile::PortRight;
        lvl.grid[2 * LEVEL_WIDTH + 4] = Tile::PortLeft;
        lvl.grid[2 * LEVEL_WIDTH + 6] = Tile::PortHorizontal;
        lvl.grid[2 * LEVEL_WIDTH + 8] = Tile::PortCross;
        // Vertical ports from (9, 2): v at (9, 3), | at (9, 5), ^ at (9, 3) won't allow up so test separately.
        lvl.grid[3 * LEVEL_WIDTH + 9] = Tile::PortDown;
        lvl.grid[5 * LEVEL_WIDTH + 9] = Tile::PortVertical;
        lvl.grid[5 * LEVEL_WIDTH + 10] = Tile::PortUp;
        // Floor under Murphy so gravity=false stays simple.
        let mut state = GameState::from_level(&lvl);

        // Wrong direction into PortLeft at (4, 2) blocked even before crossing, first cross PortRight -> (3, 2).
        let ev_r = step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((3, 2)));
        assert_eq!(state.get(2, 2), Some(Tile::PortRight));
        assert!(ev_r.contains(&GameEvent::PortPassed {
            port: (2, 2),
            from: (1, 2),
            to: (3, 2),
        }));

        // Moving Right into PortLeft at (4, 2) must fail; place PortRight or walk through PortHorizontal test.
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((3, 2)));

        // Blocked exit: place Base at (5, 2) behind PortLeft at (4, 2) -> moving Left from (5,2)? No, move Murphy to (5,2).
        state.set(3, 2, Tile::Empty);
        state.set(5, 2, Tile::Murphy);
        state.murphy = Some((5, 2));
        // Exit (3, 2) is Empty -> PortLeft passes Left to (3, 2).
        step(&mut state, InputAction::Move(Direction::Left));
        assert_eq!(state.murphy, Some((3, 2)));
        // Place Base at (5, 2), move Murphy to (7, 2) to test blocked PortHorizontal -> Left.
        state.set(3, 2, Tile::Empty);
        state.set(5, 2, Tile::Base);
        state.set(7, 2, Tile::Murphy);
        state.murphy = Some((7, 2));
        step(&mut state, InputAction::Move(Direction::Left));
        assert_eq!(state.murphy, Some((7, 2)));

        // Clear (5, 2), pass PortHorizontal Left -> (5, 2) and Right -> (7, 2), then PortCross Right -> (9, 2).
        state.set(5, 2, Tile::Empty);
        step(&mut state, InputAction::Move(Direction::Left));
        assert_eq!(state.murphy, Some((5, 2)));
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((7, 2)));
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((9, 2)));

        // Vertical traversal through PortDown (9, 3) -> (9, 4) -> PortVertical (9, 5) -> (9, 6), and back Up.
        step(&mut state, InputAction::Move(Direction::Down));
        assert_eq!(state.murphy, Some((9, 4)));
        assert_eq!(state.get(9, 3), Some(Tile::PortDown));
        // Trying Up back through PortDown must be blocked.
        step(&mut state, InputAction::Move(Direction::Up));
        assert_eq!(state.murphy, Some((9, 4)));

        step(&mut state, InputAction::Move(Direction::Down));
        assert_eq!(state.murphy, Some((9, 6)));
        assert_eq!(state.get(9, 5), Some(Tile::PortVertical));
        step(&mut state, InputAction::Move(Direction::Up));
        assert_eq!(state.murphy, Some((9, 4)));

        // Test PortUp one-way at (10, 5): put Murphy at (10, 6) and move Up to (10, 4).
        state.set(9, 4, Tile::Empty);
        state.set(10, 6, Tile::Murphy);
        state.murphy = Some((10, 6));
        step(&mut state, InputAction::Move(Direction::Up));
        assert_eq!(state.murphy, Some((10, 4)));
        assert_eq!(state.get(10, 5), Some(Tile::PortUp));
        step(&mut state, InputAction::Move(Direction::Down));
        assert_eq!(state.murphy, Some((10, 4)));

        // Wall at exit blocks PortCross downward.
        state.set(10, 5, Tile::Wall);
        state.set(10, 4, Tile::Empty);
        state.set(8, 1, Tile::Murphy);
        state.set(8, 3, Tile::Wall);
        state.murphy = Some((8, 1));
        step(&mut state, InputAction::Move(Direction::Down));
        assert_eq!(state.murphy, Some((8, 1)));
    }

    #[test]
    fn special_ports_assign_flags_without_xor_and_ignore_non_port_footer_entries() {
        let mut rec = [Tile::Empty.to_u8(); LEVEL_BYTE_SIZE];
        rec[1446..1450].copy_from_slice(b"PORT");
        rec[2 * LEVEL_WIDTH + 1] = Tile::Murphy.to_u8();
        // Two SpPortRight at (2, 2) [enable all] and (4, 2) [disable all], plus Base at (2, 4)
        // referenced by a bogus footer SpecialPort entry that must be ignored.
        rec[2 * LEVEL_WIDTH + 2] = Tile::SpPortRight.to_u8();
        rec[2 * LEVEL_WIDTH + 4] = Tile::SpPortRight.to_u8();
        rec[4 * LEVEL_WIDTH + 2] = Tile::Base.to_u8();

        rec[1471] = 3;
        // Entry 0: bogus Base at (2, 4) -> raw_pos = (4 * 60 + 2) * 2 = 484 (0x01E4)
        rec[1472] = 0x01;
        rec[1473] = 0xE4;
        rec[1474] = 1;
        rec[1475] = 2;
        rec[1476] = 1;
        // Entry 1: (2, 2) -> raw_pos = (2 * 60 + 2) * 2 = 244 (0x00F4), flags all ON (1, 2, 1)
        rec[1478] = 0x00;
        rec[1479] = 0xF4;
        rec[1480] = 1;
        rec[1481] = 2;
        rec[1482] = 1;
        // Entry 2: (4, 2) -> raw_pos = (2 * 60 + 4) * 2 = 248 (0x00F8), flags all OFF (2, 1, 2)
        rec[1484] = 0x00;
        rec[1485] = 0xF8;
        rec[1486] = 2;
        rec[1487] = 1;
        rec[1488] = 2;

        let lvl = Level::from_record(1, &rec);
        let mut state = GameState::from_level(&lvl);
        assert!(state.port_effect(2, 4).is_none());
        assert!(!state.gravity && !state.freeze_zonks && !state.freeze_enemies);

        // Pass (2, 2) -> sets gravity, freeze_zonks, freeze_enemies to true.
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((3, 2)));
        assert!(state.gravity && state.freeze_zonks && state.freeze_enemies);

        // Teleport back to (1, 2) and re-enter (2, 2): direct assignment, NOT XOR, so still true.
        state.set(3, 2, Tile::Empty);
        state.set(1, 2, Tile::Murphy);
        state.murphy = Some((1, 2));
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((3, 2)));
        assert!(state.gravity && state.freeze_zonks && state.freeze_enemies);

        // Pass (4, 2) -> assigns all three back to false.
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((5, 2)));
        assert!(!state.gravity && !state.freeze_zonks && !state.freeze_enemies);
    }

    #[test]
    fn murphy_gravity_falls_grabs_base_and_hangs_under_vertical_port() {
        let mut rec = [Tile::Empty.to_u8(); LEVEL_BYTE_SIZE];
        rec[1446..1450].copy_from_slice(b"GRAV");
        rec[1444] = 1; // gravity = true
        // Murphy at (1, 1) standing on Wall at (1, 2); empty pit below at x=2 (floor at y=4).
        rec[1 * LEVEL_WIDTH + 1] = Tile::Murphy.to_u8();
        rec[2 * LEVEL_WIDTH + 1] = Tile::Wall.to_u8();
        for fx in 0..=8 {
            rec[4 * LEVEL_WIDTH + fx] = Tile::Wall.to_u8();
        }
        // Overhead vertical port at (4, 1) with empty at (4, 2) and (4, 3), Base at (5, 2) to grab.
        rec[1 * LEVEL_WIDTH + 4] = Tile::PortVertical.to_u8();
        rec[2 * LEVEL_WIDTH + 5] = Tile::Base.to_u8();
        // SpPortRight at (6, 3) disabling gravity (2, 0, 0).
        rec[3 * LEVEL_WIDTH + 6] = Tile::SpPortRight.to_u8();
        rec[1471] = 1;
        // (6, 3) -> cell = 3*60 + 6 = 186 -> raw_pos = 372 (0x0174)
        rec[1472] = 0x01;
        rec[1473] = 0x74;
        rec[1474] = 2; // gravity = false

        let lvl = Level::from_record(1, &rec);
        let mut state = GameState::from_level(&lvl);
        assert!(state.gravity);

        // Standing on Wall at (1,2): Wait does NOT fall.
        let ev_idle = step(&mut state, InputAction::Wait);
        assert_eq!(state.murphy, Some((1, 1)));
        assert!(ev_idle.is_empty());

        // Step right onto empty air at (2, 1): succeeds and arms murphy_falling = true.
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((2, 1)));
        assert!(state.murphy_falling);

        // On next tick, attempting horizontal Move(Right) into empty air fails to resist gravity -> falls to (2, 2).
        let ev_fall = step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((2, 2)));
        assert!(ev_fall.contains(&GameEvent::MurphyGravityFall {
            from: (2, 1),
            to: (2, 2),
        }));

        // Idle Wait pulls Murphy onto the floor at (2, 3) above Wall(2, 4).
        step(&mut state, InputAction::Wait);
        assert_eq!(state.murphy, Some((2, 3)));
        step(&mut state, InputAction::Wait);
        assert_eq!(state.murphy, Some((2, 3)));
        assert!(!state.murphy_falling);

        // Place Murphy under PortVertical at (4, 2) over Empty (4, 3): Wait does not fall!
        state.set(2, 3, Tile::Empty);
        state.set(4, 2, Tile::Murphy);
        state.murphy = Some((4, 2));
        state.murphy_falling = false;
        step(&mut state, InputAction::Wait);
        assert_eq!(state.murphy, Some((4, 2)));

        // Grab sideways into Base at (5, 2), which clears murphy_falling.
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((5, 2)));
        assert!(!state.murphy_falling);

        // Fall onto floor at (5, 3), then pass SpPortRight at (6, 3) to turn gravity off and fly Up.
        step(&mut state, InputAction::Wait);
        assert_eq!(state.murphy, Some((5, 3)));
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((7, 3)));
        assert!(!state.gravity);
        step(&mut state, InputAction::Move(Direction::Up));
        assert_eq!(state.murphy, Some((7, 2)));
        step(&mut state, InputAction::Wait);
        assert_eq!(state.murphy, Some((7, 2)));
    }

    #[test]
    fn explosion_destructibility_and_electron_infotron_spawn() {
        // Normal explosion via Terminal + FloppyYellow center at (4, 4).
        let mut lvl = blank_level();
        lvl.grid[4 * LEVEL_WIDTH + 1] = Tile::Murphy;
        lvl.grid[4 * LEVEL_WIDTH + 2] = Tile::Terminal;
        lvl.grid[4 * LEVEL_WIDTH + 4] = Tile::FloppyYellow;
        // Surround (4, 4) with destructible and indestructible tiles.
        lvl.grid[3 * LEVEL_WIDTH + 3] = Tile::Wall;
        lvl.grid[3 * LEVEL_WIDTH + 4] = Tile::Hardware1;
        lvl.grid[3 * LEVEL_WIDTH + 5] = Tile::InvisibleWall;
        lvl.grid[4 * LEVEL_WIDTH + 3] = Tile::Exit;
        lvl.grid[4 * LEVEL_WIDTH + 5] = Tile::Infotron;
        lvl.grid[5 * LEVEL_WIDTH + 3] = Tile::PortRight;
        lvl.grid[5 * LEVEL_WIDTH + 4] = Tile::Base;
        lvl.grid[5 * LEVEL_WIDTH + 5] = Tile::Hardware10;

        let mut state = GameState::from_level(&lvl);
        let ev = step(&mut state, InputAction::Move(Direction::Right));
        assert!(ev.contains(&GameEvent::TerminalActivated { x: 2, y: 4 }));
        assert!(ev.contains(&GameEvent::Exploded {
            x: 4,
            y: 4,
            is_electron: false,
        }));
        assert_eq!(state.get(3, 3), Some(Tile::Wall));
        assert_eq!(state.get(4, 3), Some(Tile::Hardware1));
        assert_eq!(state.get(5, 5), Some(Tile::Hardware10));
        assert!(state.is_exploding(5, 3));
        assert!(state.is_exploding(3, 4));
        assert!(state.is_exploding(5, 4));
        assert!(state.is_exploding(3, 5));
        assert!(state.is_exploding(4, 5));
        assert!(state.explosion(4, 4).is_some_and(|e| e.is_lethal()));

        // Wait 15 ticks so normal explosion wraps past 8.0 and clears to Empty.
        for _ in 0..15 {
            step(&mut state, InputAction::Wait);
        }
        assert!(!state.is_exploding(4, 4));
        assert_eq!(state.get(4, 4), Some(Tile::Empty));
        assert_eq!(state.get(5, 3), Some(Tile::Empty));

        // Electron explosion from falling Zonk onto Electron at (10, 4).
        let mut elvl = blank_level();
        elvl.grid[3 * LEVEL_WIDTH + 10] = Tile::Zonk;
        elvl.grid[5 * LEVEL_WIDTH + 10] = Tile::Electron;
        elvl.grid[4 * LEVEL_WIDTH + 9] = Tile::Wall;
        elvl.grid[4 * LEVEL_WIDTH + 11] = Tile::Hardware2;
        elvl.grid[6 * LEVEL_WIDTH + 9] = Tile::Infotron;
        elvl.grid[6 * LEVEL_WIDTH + 10] = Tile::Wall;
        elvl.grid[6 * LEVEL_WIDTH + 11] = Tile::Base;
        elvl.grid[7 * LEVEL_WIDTH + 9] = Tile::Wall;
        elvl.grid[7 * LEVEL_WIDTH + 11] = Tile::Wall;

        let mut estate = GameState::from_level(&elvl);
        // Tick 1: Zonk falls from (10,3) to (10,4) and triggers Electron blast at (10,5).
        let eev = step(&mut estate, InputAction::Wait);
        assert!(eev.contains(&GameEvent::Exploded {
            x: 10,
            y: 5,
            is_electron: true,
        }));
        assert_eq!(estate.get(9, 4), Some(Tile::Wall));
        assert_eq!(estate.get(11, 4), Some(Tile::Hardware2));
        assert_eq!(estate.get(9, 6), Some(Tile::Infotron));
        assert!(!estate.is_exploding(9, 6));
        assert!(estate.is_exploding(11, 6));

        // Tick 2..7 (+6 ticks -> anim_pos = 4.072 in [4.0, 5.0)): transforms into stationary Infotrons.
        for _ in 0..5 {
            step(&mut estate, InputAction::Wait);
            assert!(estate.is_exploding(11, 6));
        }
        step(&mut estate, InputAction::Wait);
        assert!(!estate.is_exploding(11, 6));
        assert_eq!(estate.get(11, 6), Some(Tile::Infotron));
        assert_eq!(estate.get(10, 5), Some(Tile::Infotron));
    }

    #[test]
    fn explosion_chain_reaction_and_red_disk_no_chain() {
        // Trigger center FloppyOrange at (5, 4) by landing from (5, 3) onto Wall (5, 5).
        let mut lvl = blank_level();
        lvl.grid[3 * LEVEL_WIDTH + 5] = Tile::FloppyOrange;
        lvl.grid[5 * LEVEL_WIDTH + 5] = Tile::Wall;
        // Peripheral FloppyYellow at (6, 4) MUST chain; peripheral FloppyRed at (4, 4) MUST NOT chain.
        lvl.grid[4 * LEVEL_WIDTH + 6] = Tile::FloppyYellow;
        lvl.grid[4 * LEVEL_WIDTH + 4] = Tile::FloppyRed;
        // Peripheral Electron at (6, 5) MUST chain Electron blast.
        lvl.grid[5 * LEVEL_WIDTH + 6] = Tile::Electron;
        // Floor under (4, 4) and (6, 4) not needed, Wall around Murphy-free zone.
        lvl.grid[4 * LEVEL_WIDTH + 3] = Tile::Base; // Only hit if FloppyRed (4,4) wrongly chained!
        lvl.grid[4 * LEVEL_WIDTH + 7] = Tile::Base; // Hit only when FloppyYellow (6,4) chains!

        let mut state = GameState::from_level(&lvl);
        // Prevent Electron from moving before testing: freeze enemies.
        state.freeze_enemies = true;

        step(&mut state, InputAction::Wait);
        assert!(state.is_exploding(5, 4));
        assert!(state.is_exploding(4, 4));
        assert!(state.is_exploding(6, 4));
        assert!(state.is_exploding(6, 5));
        assert_eq!(state.get(3, 4), Some(Tile::Base));
        assert_eq!(state.get(7, 4), Some(Tile::Base));

        // After 6 more ticks (anim_pos = 3.88), chains haven't fired yet.
        for _ in 0..6 {
            step(&mut state, InputAction::Wait);
        }
        assert_eq!(state.get(7, 4), Some(Tile::Base));

        // 7th tick after blast (anim_pos = 4.36 in [4.0, 5.0)): chains fire!
        let ev7 = step(&mut state, InputAction::Wait);
        assert!(ev7.contains(&GameEvent::Exploded {
            x: 6,
            y: 4,
            is_electron: false,
        }));
        assert!(ev7.contains(&GameEvent::Exploded {
            x: 6,
            y: 5,
            is_electron: true,
        }));
        assert!(!ev7.contains(&GameEvent::Exploded {
            x: 4,
            y: 4,
            is_electron: false,
        }));
        assert!(state.is_exploding(7, 4));
        assert_eq!(state.get(3, 4), Some(Tile::Base));
    }

    #[test]
    fn explosion_horizontal_edge_wraparound() {
        let mut lvl = blank_level();
        lvl.grid[5 * LEVEL_WIDTH + 59] = Tile::FloppyOrange;
        lvl.grid[7 * LEVEL_WIDTH + 59] = Tile::Wall;
        // Right edge wrap from (59, 6) hits (0, 6), (0, 7), (0, 8).
        lvl.grid[6 * LEVEL_WIDTH] = Tile::Base;
        lvl.grid[7 * LEVEL_WIDTH] = Tile::Base;
        lvl.grid[8 * LEVEL_WIDTH] = Tile::Base;
        // Also test left edge explosion at (0, 4) hitting (0, 2) (`y - 2`).
        lvl.grid[13 * LEVEL_WIDTH] = Tile::FloppyOrange;
        lvl.grid[15 * LEVEL_WIDTH] = Tile::Wall;
        lvl.grid[12 * LEVEL_WIDTH] = Tile::Base;

        let mut state = GameState::from_level(&lvl);
        step(&mut state, InputAction::Wait);

        assert!(state.is_exploding(59, 6));
        assert!(state.is_exploding(0, 6));
        assert!(state.is_exploding(0, 7));
        assert!(state.is_exploding(0, 8));
        assert!(state.is_exploding(0, 14));
        assert!(state.is_exploding(0, 12));
    }

    #[test]
    fn pushing_rules_zonk_needs_floor_orange_and_yellow_do_not() {
        // Zonk over air cannot be pushed unless freeze_zonks is true; with floor it pushes.
        let mut zlvl = blank_level();
        zlvl.grid[2 * LEVEL_WIDTH + 1] = Tile::Wall;
        zlvl.grid[1 * LEVEL_WIDTH + 1] = Tile::Murphy;
        zlvl.grid[1 * LEVEL_WIDTH + 2] = Tile::Zonk;
        // Keep Zonk suspended in tick 0 by checking with Murphy at (1, 1) while Zonk sits over Empty at (2, 2)?
        // Freeze won't test non-frozen push, so use PortRight / pre-check: wait - Zonk at (2,1) over Empty at (2,2)
        // would fall during Wait, so put Murphy moving immediately while checking push BEFORE step_falling_objects!
        let mut zstate = GameState::from_level(&zlvl);
        let ev = step(&mut zstate, InputAction::Move(Direction::Right));
        assert_eq!(zstate.murphy, Some((1, 1)));
        assert!(!ev.iter().any(|e| matches!(e, GameEvent::PushedObject { .. })));

        // When freeze_zonks is enabled, pushing Zonk over empty air IS allowed.
        let mut fstate = GameState::from_level(&zlvl);
        fstate.freeze_zonks = true;
        step(&mut fstate, InputAction::Move(Direction::Right));
        assert_eq!(fstate.murphy, Some((2, 1)));
        assert_eq!(fstate.get(3, 1), Some(Tile::Zonk));

        // FloppyOrange pushes L/R over air, NOT Up/Down.
        let mut olvl = blank_level();
        olvl.grid[3 * LEVEL_WIDTH + 3] = Tile::Wall;
        olvl.grid[2 * LEVEL_WIDTH + 3] = Tile::Murphy;
        olvl.grid[2 * LEVEL_WIDTH + 4] = Tile::FloppyOrange;
        let mut ostate = GameState::from_level(&olvl);
        step(&mut ostate, InputAction::Move(Direction::Right));
        assert_eq!(ostate.murphy, Some((4, 2)));
        // After Move(Right), FloppyOrange moved to (5,2) and then fell to (5,3) in step_falling_objects!
        assert!(ostate.is_falling(5, 3) || ostate.get(5, 3) == Some(Tile::FloppyOrange));

        // Vertical push on FloppyOrange blocked.
        let mut ovlvl = blank_level();
        ovlvl.grid[3 * LEVEL_WIDTH + 3] = Tile::Murphy;
        ovlvl.grid[2 * LEVEL_WIDTH + 3] = Tile::FloppyOrange;
        let mut ovstate = GameState::from_level(&ovlvl);
        let ev_up = step(&mut ovstate, InputAction::Move(Direction::Up));
        assert!(!ev_up.iter().any(|e| matches!(e, GameEvent::PushedObject { .. })));

        // FloppyYellow pushes in all 4 directions without needing floor.
        let mut ylvl = blank_level();
        ylvl.grid[5 * LEVEL_WIDTH + 5] = Tile::Murphy;
        ylvl.grid[5 * LEVEL_WIDTH + 6] = Tile::FloppyYellow;
        let mut ystate = GameState::from_level(&ylvl);
        step(&mut ystate, InputAction::Move(Direction::Right));
        assert_eq!(ystate.murphy, Some((6, 5)));
        assert_eq!(ystate.get(7, 5), Some(Tile::FloppyYellow));
        step(&mut ystate, InputAction::Move(Direction::Up));
        step(&mut ystate, InputAction::Move(Direction::Right));
        // Now Murphy at (7, 4) above FloppyYellow at (7, 5): push Down!
        step(&mut ystate, InputAction::Move(Direction::Down));
        assert_eq!(ystate.murphy, Some((7, 5)));
        assert_eq!(ystate.get(7, 6), Some(Tile::FloppyYellow));
    }

    #[test]
    fn terminal_detonates_all_yellow_disks_on_move_not_snap() {
        let mut lvl = blank_level();
        lvl.grid[2 * LEVEL_WIDTH + 1] = Tile::Murphy;
        lvl.grid[2 * LEVEL_WIDTH + 2] = Tile::Terminal;
        lvl.grid[5 * LEVEL_WIDTH + 10] = Tile::FloppyYellow;
        lvl.grid[10 * LEVEL_WIDTH + 20] = Tile::FloppyYellow;

        let mut state = GameState::from_level(&lvl);
        // Snap onto Terminal must NOT activate it.
        let ev_snap = step(&mut state, InputAction::Snap(Direction::Right));
        assert!(ev_snap.is_empty());
        assert_eq!(state.get(10, 5), Some(Tile::FloppyYellow));
        assert_eq!(state.get(20, 10), Some(Tile::FloppyYellow));

        // Move into Terminal keeps Terminal and detonates all yellow disks.
        let ev_move = step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.murphy, Some((1, 2)));
        assert_eq!(state.get(2, 2), Some(Tile::Terminal));
        assert!(ev_move.contains(&GameEvent::TerminalActivated { x: 2, y: 2 }));
        assert!(state.is_exploding(10, 5));
        assert!(state.is_exploding(20, 10));
    }

    #[test]
    fn red_disk_plant_waits_while_murphy_stands_then_detonates_in_22_ticks() {
        let mut lvl = blank_level();
        lvl.grid[2 * LEVEL_WIDTH + 1] = Tile::Murphy;
        lvl.grid[2 * LEVEL_WIDTH + 2] = Tile::FloppyRed;
        let mut state = GameState::from_level(&lvl);

        // Snap FloppyRed from (2,2), then plant at (1,2).
        step(&mut state, InputAction::Snap(Direction::Right));
        assert_eq!(state.red_disks, 1);
        let ev_drop = step(&mut state, InputAction::DropRedDisk);
        assert_eq!(state.red_disks, 0);
        assert!(ev_drop.contains(&GameEvent::DroppedRedDisk { x: 1, y: 2 }));
        assert_eq!(state.planted_red_disk_under_murphy, Some((1, 2)));

        // Standing on planted disk for 30 Wait ticks must NOT count down fuse.
        for _ in 0..30 {
            step(&mut state, InputAction::Wait);
            assert!(!state.is_exploding(1, 2));
        }
        assert_eq!(state.fuse(1, 2).map(|f| f.ticks), Some(0));

        // Step off to a safe distance -> leaves FloppyRed at (1,2).
        step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.get(1, 2), Some(Tile::FloppyRed));
        assert_eq!(state.planted_red_disk_under_murphy, None);
        step(&mut state, InputAction::Move(Direction::Right));
        step(&mut state, InputAction::Move(Direction::Right));
        // That took 2 ticks after stepping off (fuse.ticks == 2).
        assert_eq!(state.fuse(1, 2).map(|f| f.ticks), Some(2));

        // Advance through tick 21 after stepping off -> still not exploded.
        for _ in 0..19 {
            step(&mut state, InputAction::Wait);
            assert!(!state.is_exploding(1, 2));
        }
        assert_eq!(state.fuse(1, 2).map(|f| f.ticks), Some(21));

        // 22nd tick after stepping off (`fuse.ticks > 21`) -> detonates!
        let ev_boom = step(&mut state, InputAction::Wait);
        assert!(ev_boom.contains(&GameEvent::Exploded {
            x: 1,
            y: 2,
            is_electron: false,
        }));
        assert!(state.is_exploding(1, 2));
    }

    #[test]
    fn falling_orange_disk_and_stone_impact_matrix() {
        // 1. FloppyOrange falls even when freeze_zonks=true, never rolls on RamChip, explodes on landing.
        let mut olvl = blank_level();
        olvl.freeze_zonks = true;
        olvl.grid[1 * LEVEL_WIDTH + 5] = Tile::FloppyOrange;
        olvl.grid[3 * LEVEL_WIDTH + 5] = Tile::RamChip;
        let mut ostate = GameState::from_level(&olvl);
        let ev1 = step(&mut ostate, InputAction::Wait);
        assert!(ev1.contains(&GameEvent::OrangeDiskFell {
            from: (5, 1),
            to: (5, 2),
        }));
        assert!(ev1.contains(&GameEvent::Exploded {
            x: 5,
            y: 2,
            is_electron: false,
        }));
        assert!(ostate.is_exploding(5, 2));
        assert!(ostate.is_exploding(5, 3));

        // 2. Zonk vs Infotron onto FloppyYellow & FloppyRed (Infotron arms 2-tick fuse, Zonk does not).
        let mut ilvl = blank_level();
        ilvl.grid[1 * LEVEL_WIDTH + 2] = Tile::Zonk;
        ilvl.grid[3 * LEVEL_WIDTH + 2] = Tile::FloppyYellow;
        ilvl.grid[1 * LEVEL_WIDTH + 8] = Tile::Infotron;
        ilvl.grid[3 * LEVEL_WIDTH + 8] = Tile::FloppyYellow;
        ilvl.grid[1 * LEVEL_WIDTH + 14] = Tile::Infotron;
        ilvl.grid[3 * LEVEL_WIDTH + 14] = Tile::FloppyRed;
        let mut istate = GameState::from_level(&ilvl);
        step(&mut istate, InputAction::Wait);
        assert_eq!(istate.fuse(2, 3), None);
        assert_eq!(istate.fuse(8, 3).map(|f| f.ticks), Some(20));
        assert_eq!(istate.fuse(14, 3).map(|f| f.ticks), Some(20));
        // Wait 1 tick (ticks=21, not yet), then tick 2 (ticks=22 -> explodes!).
        step(&mut istate, InputAction::Wait);
        assert!(!istate.is_exploding(8, 3));
        step(&mut istate, InputAction::Wait);
        assert!(istate.is_exploding(8, 3));
        assert!(istate.is_exploding(14, 3));
        assert!(!istate.is_exploding(2, 3));

        // 3. Falling Zonk crushes standing Murphy (`MurphyDied`).
        let mut clvl = blank_level();
        clvl.grid[1 * LEVEL_WIDTH + 4] = Tile::Zonk;
        clvl.grid[3 * LEVEL_WIDTH + 4] = Tile::Murphy;
        let mut cstate = GameState::from_level(&clvl);
        let cev = step(&mut cstate, InputAction::Wait);
        assert_eq!(cstate.status, GameStatus::Dead);
        assert_eq!(cstate.murphy, None);
        assert!(cev.contains(&GameEvent::MurphyDied));
        assert!(cstate.is_exploding(4, 3));

        // 4. Rolling Infotron off RamChip onto FloppyOrange immediately explodes.
        let mut rlvl = blank_level();
        rlvl.grid[1 * LEVEL_WIDTH + 5] = Tile::Infotron;
        rlvl.grid[2 * LEVEL_WIDTH + 5] = Tile::RamChip;
        rlvl.grid[3 * LEVEL_WIDTH + 5] = Tile::Wall;
        rlvl.grid[3 * LEVEL_WIDTH + 4] = Tile::FloppyOrange;
        rlvl.grid[4 * LEVEL_WIDTH + 4] = Tile::Wall;
        let mut rstate = GameState::from_level(&rlvl);
        let rev = step(&mut rstate, InputAction::Wait);
        assert!(rev.contains(&GameEvent::InfotronRolled {
            from: (5, 1),
            to: (4, 2),
        }));
        assert!(rev.contains(&GameEvent::Exploded {
            x: 4,
            y: 3,
            is_electron: false,
        }));
        assert!(rstate.is_exploding(4, 3));

        // 5. Murphy walking underneath an already-falling Zonk gets crushed.
        let mut ulvl = blank_level();
        ulvl.grid[3 * LEVEL_WIDTH + 4] = Tile::Murphy;
        ulvl.grid[1 * LEVEL_WIDTH + 5] = Tile::Zonk;
        ulvl.grid[4 * LEVEL_WIDTH + 4] = Tile::Wall;
        ulvl.grid[4 * LEVEL_WIDTH + 5] = Tile::Wall;
        let mut ustate = GameState::from_level(&ulvl);
        // Tick 1: Murphy waits while Zonk falls from (5,1) -> (5,2) (`falling = true`).
        step(&mut ustate, InputAction::Wait);
        assert!(ustate.is_falling(5, 2));
        // Tick 2: Murphy steps Right under the falling Zonk at (5,3).
        let uev = step(&mut ustate, InputAction::Move(Direction::Right));
        assert_eq!(ustate.status, GameStatus::Dead);
        assert!(uev.contains(&GameEvent::MurphyDied));
    }

    #[test]
    fn bug_cycle_sparks_and_kills_on_move_and_snap_in_lethal_window() {
        let mut lvl = blank_level();
        lvl.grid[2 * LEVEL_WIDTH + 1] = Tile::Murphy;
        lvl.grid[2 * LEVEL_WIDTH + 2] = Tile::Bug;
        lvl.grid[2 * LEVEL_WIDTH + 3] = Tile::Bug;
        let mut state = GameState::from_level(&lvl);

        // Calm Bug at (2,2) eaten cleanly by Snap; calm Bug at (3,2) eaten cleanly by Move.
        let ev_snap = step(&mut state, InputAction::Snap(Direction::Right));
        assert_eq!(state.status, GameStatus::Playing);
        assert!(ev_snap.contains(&GameEvent::AteBase { x: 2, y: 2 }));
        step(&mut state, InputAction::Move(Direction::Right));
        let ev_eat = step(&mut state, InputAction::Move(Direction::Right));
        assert_eq!(state.status, GameStatus::Playing);
        assert_eq!(state.murphy, Some((3, 2)));
        assert!(ev_eat.contains(&GameEvent::AteBase { x: 3, y: 2 }));

        // Sparking Bug emits BugSparked when entering [27.0, 27.5] and kills on Snap and Move.
        let mut slvl = blank_level();
        slvl.grid[2 * LEVEL_WIDTH + 1] = Tile::Murphy;
        slvl.grid[2 * LEVEL_WIDTH + 2] = Tile::Bug;
        let mut sstate = GameState::from_level(&slvl);
        sstate.set_bug_anim(2, 2, 26.8);
        let ev_spark = step(&mut sstate, InputAction::Wait);
        assert!(ev_spark.contains(&GameEvent::BugSparked { x: 2, y: 2 }));
        assert!(sstate.is_bug_lethal(2, 2));
        let ev_snap_die = step(&mut sstate, InputAction::Snap(Direction::Right));
        assert_eq!(sstate.status, GameStatus::Dead);
        assert!(ev_snap_die.contains(&GameEvent::MurphyDied));

        let mut mlvl = blank_level();
        mlvl.grid[2 * LEVEL_WIDTH + 1] = Tile::Murphy;
        mlvl.grid[2 * LEVEL_WIDTH + 2] = Tile::Bug;
        let mut mstate = GameState::from_level(&mlvl);
        mstate.set_bug_anim(2, 2, 30.0);
        let ev_move_die = step(&mut mstate, InputAction::Move(Direction::Right));
        assert_eq!(mstate.status, GameStatus::Dead);
        assert!(ev_move_die.contains(&GameEvent::MurphyDied));
    }

    #[test]
    fn walking_into_active_explosion_kills_on_early_frames_safe_when_dissipating() {
        let mut lvl = blank_level();
        lvl.grid[2 * LEVEL_WIDTH + 1] = Tile::Murphy;
        let mut lethal_state = GameState::from_level(&lvl);
        lethal_state.explosions[2 * LEVEL_WIDTH + 2] = Some(ExplosionCell {
            anim_pos: 2.0,
            is_electron: false,
            chain_normal: false,
            chain_electron: false,
        });
        let ev_die = step(&mut lethal_state, InputAction::Move(Direction::Right));
        assert_eq!(lethal_state.status, GameStatus::Dead);
        assert!(ev_die.contains(&GameEvent::MurphyDied));

        let mut safe_state = GameState::from_level(&lvl);
        safe_state.explosions[2 * LEVEL_WIDTH + 2] = Some(ExplosionCell {
            anim_pos: 6.0,
            is_electron: false,
            chain_normal: false,
            chain_electron: false,
        });
        let ev_ok = step(&mut safe_state, InputAction::Move(Direction::Right));
        assert_eq!(safe_state.status, GameStatus::Playing);
        assert_eq!(safe_state.murphy, Some((2, 2)));
        assert!(!safe_state.is_exploding(2, 2));
        assert!(ev_ok.contains(&GameEvent::MurphyMoved {
            from: (1, 2),
            to: (2, 2),
        }));
    }

    #[test]
    fn murphy_can_walk_under_zonk_or_infotron_and_run_downward_without_instant_death() {
        for stone in [Tile::Zonk, Tile::Infotron] {
            let mut lvl = blank_level();
            lvl.grid[1 * LEVEL_WIDTH + 4] = stone;
            for y in 2..=5 {
                lvl.grid[y * LEVEL_WIDTH + 4] = Tile::Base;
            }
            for fx in 3..=5 {
                lvl.grid[6 * LEVEL_WIDTH + fx] = Tile::Wall;
            }
            lvl.grid[2 * LEVEL_WIDTH + 3] = Tile::Murphy;

            let mut state = GameState::from_level(&lvl);

            // Tick 1: Murphy steps right directly underneath stone at (4, 1).
            step(&mut state, InputAction::Move(Direction::Right));
            assert_eq!(state.status, GameStatus::Playing);
            assert_eq!(state.murphy, Some((4, 2)));
            assert_eq!(state.get(4, 1), Some(stone));

            // Tick 2: Murphy steps down to (4, 3); just-vacated (4, 2) stays reserved this tick.
            step(&mut state, InputAction::Move(Direction::Down));
            assert_eq!(state.status, GameStatus::Playing);
            assert_eq!(state.murphy, Some((4, 3)));
            assert_eq!(state.get(4, 1), Some(stone));

            // Tick 3: Murphy steps down to (4, 4); stone trails 1 tick behind into (4, 2).
            step(&mut state, InputAction::Move(Direction::Down));
            assert_eq!(state.status, GameStatus::Playing);
            assert_eq!(state.murphy, Some((4, 4)));
            assert_eq!(state.get(4, 2), Some(stone));

            // Tick 4: Murphy steps down to (4, 5); stone falls into (4, 3).
            step(&mut state, InputAction::Move(Direction::Down));
            assert_eq!(state.status, GameStatus::Playing);
            assert_eq!(state.murphy, Some((4, 5)));
            assert_eq!(state.get(4, 3), Some(stone));

            // Tick 5: Murphy escapes sideways to (5, 5); stone falls into (4, 4).
            step(&mut state, InputAction::Move(Direction::Right));
            assert_eq!(state.status, GameStatus::Playing);
            assert_eq!(state.murphy, Some((5, 5)));
            assert_eq!(state.get(4, 4), Some(stone));

            // Tick 6: Stone finishes falling onto Wall at (4, 6); Murphy remains alive at (5, 5).
            step(&mut state, InputAction::Wait);
            assert_eq!(state.status, GameStatus::Playing);
            assert_eq!(state.murphy, Some((5, 5)));
            assert_eq!(state.get(4, 5), Some(stone));
        }
    }

    #[test]
    fn murphy_stopping_under_following_stone_gets_crushed_on_next_tick() {
        let mut lvl = blank_level();
        lvl.grid[1 * LEVEL_WIDTH + 4] = Tile::Zonk;
        lvl.grid[2 * LEVEL_WIDTH + 4] = Tile::Murphy;
        lvl.grid[3 * LEVEL_WIDTH + 4] = Tile::Base;
        lvl.grid[4 * LEVEL_WIDTH + 4] = Tile::Wall;

        let mut state = GameState::from_level(&lvl);
        step(&mut state, InputAction::Move(Direction::Down));
        assert_eq!(state.status, GameStatus::Playing);
        assert_eq!(state.murphy, Some((4, 3)));
        assert_eq!(state.get(4, 1), Some(Tile::Zonk));

        let ev = step(&mut state, InputAction::Wait);
        assert_eq!(state.status, GameStatus::Dead);
        assert!(ev.contains(&GameEvent::MurphyDied));
    }

    #[test]
    fn murphy_snapping_up_under_zonk_has_one_tick_to_escape() {
        let mut lvl = blank_level();
        lvl.grid[1 * LEVEL_WIDTH + 4] = Tile::Zonk;
        lvl.grid[2 * LEVEL_WIDTH + 4] = Tile::Base;
        lvl.grid[3 * LEVEL_WIDTH + 4] = Tile::Murphy;
        lvl.grid[4 * LEVEL_WIDTH + 4] = Tile::Wall;
        lvl.grid[4 * LEVEL_WIDTH + 5] = Tile::Wall;

        // Branch A: Snap Up clears (4, 2), then Murphy escapes Right on the next tick.
        let mut esc_state = GameState::from_level(&lvl);
        step(&mut esc_state, InputAction::Snap(Direction::Up));
        assert_eq!(esc_state.status, GameStatus::Playing);
        assert_eq!(esc_state.get(4, 2), Some(Tile::Empty));
        assert_eq!(esc_state.get(4, 1), Some(Tile::Zonk));

        step(&mut esc_state, InputAction::Move(Direction::Right));
        assert_eq!(esc_state.status, GameStatus::Playing);
        assert_eq!(esc_state.murphy, Some((5, 3)));
        assert_eq!(esc_state.get(4, 2), Some(Tile::Zonk));

        // Branch B: Snap Up then Wait lets Zonk drop to (4, 2) and crush standing Murphy.
        let mut die_state = GameState::from_level(&lvl);
        step(&mut die_state, InputAction::Snap(Direction::Up));
        let ev = step(&mut die_state, InputAction::Wait);
        assert_eq!(die_state.status, GameStatus::Dead);
        assert!(ev.contains(&GameEvent::MurphyDied));
    }

    #[test]
    fn murphy_can_step_down_then_back_up_to_catch_stationary_stone() {
        let mut lvl = blank_level();
        lvl.grid[1 * LEVEL_WIDTH + 4] = Tile::Zonk;
        lvl.grid[2 * LEVEL_WIDTH + 4] = Tile::Murphy;
        lvl.grid[3 * LEVEL_WIDTH + 4] = Tile::Base;

        let mut state = GameState::from_level(&lvl);
        step(&mut state, InputAction::Move(Direction::Down));
        assert_eq!(state.status, GameStatus::Playing);
        assert_eq!(state.murphy, Some((4, 3)));
        assert_eq!(state.get(4, 1), Some(Tile::Zonk));

        step(&mut state, InputAction::Move(Direction::Up));
        assert_eq!(state.status, GameStatus::Playing);
        assert_eq!(state.murphy, Some((4, 2)));
        assert_eq!(state.get(4, 1), Some(Tile::Zonk));
        assert!(!state.is_falling(4, 1));
    }

    #[test]
    fn sniksnak_and_electron_follow_left_hand_rule_and_start_facing_up() {
        for enemy_tile in [Tile::SnikSnak, Tile::Electron] {
            let mut lvl = blank_level();
            // Corridor geometry covering startup hesitation, straight walk, outer corner, inner corner, and 180 U-turn:
            // row 1: #######
            // row 2: ##  S##   (enemy starts at (4,2) facing Up)
            // row 3: #  ####   ((2,3) and (1,3) empty)
            // row 4: #######
            for row in 1..=4 {
                for col in 0..=6 {
                    lvl.grid[row * LEVEL_WIDTH + col] = Tile::Wall;
                }
            }
            lvl.grid[2 * LEVEL_WIDTH + 2] = Tile::Empty;
            lvl.grid[2 * LEVEL_WIDTH + 3] = Tile::Empty;
            lvl.grid[2 * LEVEL_WIDTH + 4] = enemy_tile;
            lvl.grid[3 * LEVEL_WIDTH + 1] = Tile::Empty;
            lvl.grid[3 * LEVEL_WIDTH + 2] = Tile::Empty;

            let mut state = GameState::from_level(&lvl);
            assert_eq!(
                state.enemy_state(4, 2),
                Some(crate::game::state::EnemyState {
                    facing: Direction::Up,
                    last_move_dir: Direction::None,
                    turn_delay: 0,
                })
            );

            // Tick 1: startup hesitation (None -> Left sets turn_delay=1), stays at (4, 2).
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(4, 2), Some(enemy_tile));
            assert_eq!(state.enemy_state(4, 2).map(|e| e.turn_delay), Some(1));

            // Tick 2: steps Left to (3, 2).
            let ev2 = step(&mut state, InputAction::Wait);
            assert_eq!(state.get(3, 2), Some(enemy_tile));
            assert!(ev2.contains(&GameEvent::EnemyMoved {
                tile: enemy_tile,
                from: (4, 2),
                to: (3, 2),
                facing: Direction::Left,
            }));

            // Tick 3: straight Left to (2, 2) with zero turn delay.
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(2, 2), Some(enemy_tile));

            // Tick 4..5: outer corner Left->Down pauses 1 tick at (2, 2), then steps Down to (2, 3).
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(2, 2), Some(enemy_tile));
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(2, 3), Some(enemy_tile));

            // Tick 6..8: inner corner at (2, 3) facing Down: turns in place to Left, pauses 1 tick, steps to (1, 3).
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(2, 3), Some(enemy_tile));
            assert_eq!(state.enemy_state(2, 3).map(|e| e.facing), Some(Direction::Left));
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(2, 3), Some(enemy_tile));
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(1, 3), Some(enemy_tile));

            // Tick 9..12: dead end at (1, 3) facing Left: reverses in place to Right, pauses 2 ticks, steps to (2, 3).
            step(&mut state, InputAction::Wait);
            assert_eq!(state.enemy_state(1, 3).map(|e| e.facing), Some(Direction::Right));
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(1, 3), Some(enemy_tile));
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(1, 3), Some(enemy_tile));
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(2, 3), Some(enemy_tile));
        }
    }

    #[test]
    fn freeze_enemies_freezes_sniksnak_and_electron_and_special_port_toggles_it() {
        let mut rec = [Tile::Empty.to_u8(); LEVEL_BYTE_SIZE];
        rec[1446..1450].copy_from_slice(b"FRZE");
        rec[5 * LEVEL_WIDTH + 1] = Tile::Murphy.to_u8();
        rec[5 * LEVEL_WIDTH + 2] = Tile::SpPortRight.to_u8();
        rec[5 * LEVEL_WIDTH + 4] = Tile::SpPortRight.to_u8();
        rec[2 * LEVEL_WIDTH + 10] = Tile::SnikSnak.to_u8();
        rec[2 * LEVEL_WIDTH + 15] = Tile::Electron.to_u8();

        rec[1471] = 2;
        // Entry 0: SpPortRight at (2, 5) -> freeze_enemies = true
        rec[1472] = 0x02;
        rec[1473] = 0x5C; // (5*60+2)*2 = 604 = 0x025C
        rec[1476] = 1;
        // Entry 1: SpPortRight at (4, 5) -> freeze_enemies = false
        rec[1478] = 0x02;
        rec[1479] = 0x60; // (5*60+4)*2 = 608 = 0x0260
        rec[1482] = 2;

        let lvl = Level::from_record(1, &rec);
        let mut state = GameState::from_level(&lvl);

        // Pass SpPortRight at (2, 5) -> freeze_enemies = true on tick 1 before enemies run.
        step(&mut state, InputAction::Move(Direction::Right));
        assert!(state.freeze_enemies);
        for _ in 0..4 {
            step(&mut state, InputAction::Wait);
            assert_eq!(state.get(10, 2), Some(Tile::SnikSnak));
            assert_eq!(state.get(15, 2), Some(Tile::Electron));
        }

        // Pass SpPortRight at (4, 5) -> unfreezes; on the 2nd tick after unfreezing both move Left.
        step(&mut state, InputAction::Move(Direction::Right));
        assert!(!state.freeze_enemies);
        step(&mut state, InputAction::Wait);
        assert_eq!(state.get(9, 2), Some(Tile::SnikSnak));
        assert_eq!(state.get(14, 2), Some(Tile::Electron));
    }

    #[test]
    fn enemy_attacks_stationary_murphy_with_normal_explosion_and_respects_moving_murphy() {
        for enemy_tile in [Tile::SnikSnak, Tile::Electron] {
            let mut lvl = blank_level();
            for row in 1..=3 {
                for col in 2..=5 {
                    lvl.grid[row * LEVEL_WIDTH + col] = Tile::Wall;
                }
            }
            lvl.grid[2 * LEVEL_WIDTH + 3] = Tile::Murphy;
            lvl.grid[2 * LEVEL_WIDTH + 4] = enemy_tile;
            let mut state = GameState::from_level(&lvl);
            state.set_enemy_state(
                4,
                2,
                crate::game::state::EnemyState {
                    facing: Direction::Left,
                    last_move_dir: Direction::Left,
                    turn_delay: 0,
                },
            );

            // Stationary Murphy is attacked by both SnikSnak and Electron via NORMAL 3x3 explosions.
            let ev = step(&mut state, InputAction::Wait);
            assert_eq!(state.status, GameStatus::Dead);
            assert!(ev.contains(&GameEvent::MurphyDied));
            assert!(ev.contains(&GameEvent::Exploded {
                x: 4,
                y: 2,
                is_electron: false,
            }));
            assert!(ev.contains(&GameEvent::Exploded {
                x: 3,
                y: 2,
                is_electron: false,
            }));
            assert!(!ev.iter().any(|e| matches!(
                e,
                GameEvent::Exploded {
                    is_electron: true,
                    ..
                }
            )));
        }

        // Moving Murphy (`murphy_moved == true`) is skipped by enemy attack on that transit tick, then attacked if waiting.
        let mut mlvl = blank_level();
        for row in 1..=3 {
            for col in 1..=5 {
                mlvl.grid[row * LEVEL_WIDTH + col] = Tile::Wall;
            }
        }
        mlvl.grid[2 * LEVEL_WIDTH + 2] = Tile::SnikSnak;
        mlvl.grid[2 * LEVEL_WIDTH + 3] = Tile::Empty;
        mlvl.grid[2 * LEVEL_WIDTH + 4] = Tile::Murphy;
        let mut mstate = GameState::from_level(&mlvl);
        mstate.set_enemy_state(
            2,
            2,
            crate::game::state::EnemyState {
                facing: Direction::Right,
                last_move_dir: Direction::Right,
                turn_delay: 0,
            },
        );

        step(&mut mstate, InputAction::Move(Direction::Left));
        assert_eq!(mstate.status, GameStatus::Playing);
        assert_eq!(mstate.murphy, Some((3, 2)));

        let ev_hit = step(&mut mstate, InputAction::Wait);
        assert_eq!(mstate.status, GameStatus::Dead);
        assert!(ev_hit.contains(&GameEvent::MurphyDied));
    }

    #[test]
    fn enemy_walking_under_falling_stone_triggers_crush_explosion() {
        for (enemy_tile, expect_electron) in [(Tile::SnikSnak, false), (Tile::Electron, true)] {
            let mut lvl = blank_level();
            lvl.grid[0 * LEVEL_WIDTH + 5] = Tile::Zonk;
            // Enemy tunnel along row 2: Wall above (4,1),(6,1) and Wall floor along row 3 so enemy walks (6,2)->(5,2).
            lvl.grid[1 * LEVEL_WIDTH + 6] = Tile::Wall;
            lvl.grid[1 * LEVEL_WIDTH + 7] = Tile::Wall;
            for col in 4..=7 {
                lvl.grid[3 * LEVEL_WIDTH + col] = Tile::Wall;
            }
            lvl.grid[2 * LEVEL_WIDTH + 6] = enemy_tile;

            let mut state = GameState::from_level(&lvl);
            state.set_enemy_state(
                6,
                2,
                crate::game::state::EnemyState {
                    facing: Direction::Left,
                    last_move_dir: Direction::Left,
                    turn_delay: 0,
                },
            );

            // Tick 1: row 2 steps enemy (6,2)->(5,2), then row 0 falls Zonk (5,0)->(5,1) (`falling=true`).
            // Tick 2: row 2 keeps enemy or steps left; wait - to land Zonk directly onto moving enemy at (5,2) on Tick 1,
            // put Zonk at (5, 1) with `falling = true` initially OR delay enemy 1 tick with startup hesitation!
            let _ = state;
            let mut clvl = blank_level();
            clvl.grid[0 * LEVEL_WIDTH + 5] = Tile::Zonk;
            clvl.grid[1 * LEVEL_WIDTH + 6] = Tile::Wall;
            clvl.grid[1 * LEVEL_WIDTH + 7] = Tile::Wall;
            for col in 4..=7 {
                clvl.grid[3 * LEVEL_WIDTH + col] = Tile::Wall;
            }
            clvl.grid[2 * LEVEL_WIDTH + 6] = enemy_tile;
            // Initial EnemyState has facing=Up, last_move_dir=None: Tick 1 startup pause at (6,2) while Zonk falls (5,0)->(5,1)!
            let mut cstate = GameState::from_level(&clvl);
            let ev1 = step(&mut cstate, InputAction::Wait);
            assert_eq!(cstate.get(5, 1), Some(Tile::Zonk));
            assert!(cstate.is_falling(5, 1));
            assert_eq!(cstate.get(6, 2), Some(enemy_tile));
            assert!(!ev1.iter().any(|e| matches!(e, GameEvent::Exploded { .. })));

            // Tick 2: bottom-up scan moves enemy (6,2)->(5,2) first, then falling Zonk at (5,1) collides with (5,2)!
            let ev2 = step(&mut cstate, InputAction::Wait);
            assert!(ev2.contains(&GameEvent::Exploded {
                x: 5,
                y: 2,
                is_electron: expect_electron,
            }));
            assert!(cstate.is_exploding(5, 2));
        }
    }
}
