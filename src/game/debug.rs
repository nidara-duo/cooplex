//! Agent-friendly step-by-step tracing, diffing, and ASCII sandbox utilities.

use std::fmt::Write as _;

use crate::game::physics::step;
use crate::game::state::{Direction, GameEvent, GameState, GameStatus, InputAction};
use crate::level::{Level, Tile, LEVEL_BYTE_SIZE, LEVEL_HEIGHT, LEVEL_WIDTH};

/// Serialization format for [`TickReport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Text,
    Json,
}

impl OutputFormat {
    /// Parses `"text"` or `"json"` (case-insensitive).
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "text" | "txt" => Ok(OutputFormat::Text),
            "json" | "jsonl" | "ndjson" => Ok(OutputFormat::Json),
            other => Err(format!("unsupported format `{other}` (expected `text` or `json`)")),
        }
    }
}

/// Rectangular viewport into the 60x24 grid used when rendering snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewWindow {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl ViewWindow {
    /// Full 60x24 playfield window.
    pub const fn full() -> Self {
        Self {
            x: 0,
            y: 0,
            width: LEVEL_WIDTH,
            height: LEVEL_HEIGHT,
        }
    }

    /// Clamped viewport centered on `(cx, cy)` with Chebyshev radius `radius`.
    pub fn around(cx: usize, cy: usize, radius: usize) -> Self {
        let cx = cx.min(LEVEL_WIDTH - 1);
        let cy = cy.min(LEVEL_HEIGHT - 1);
        let x0 = cx.saturating_sub(radius);
        let x1 = cx.saturating_add(radius).min(LEVEL_WIDTH - 1);
        let y0 = cy.saturating_sub(radius);
        let y1 = cy.saturating_add(radius).min(LEVEL_HEIGHT - 1);
        Self {
            x: x0,
            y: y0,
            width: x1 - x0 + 1,
            height: y1 - y0 + 1,
        }
    }

    /// Parses `"x,y,w,h"` and clamps it inside the 60x24 grid.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let parts: Vec<&str> = raw
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() != 4 {
            return Err(format!(
                "invalid window `{raw}` (expected `x,y,w,h`, e.g. `0,0,20,10`)"
            ));
        }
        let x: usize = parts[0].parse().map_err(|e| format!("bad x: {e}"))?;
        let y: usize = parts[1].parse().map_err(|e| format!("bad y: {e}"))?;
        let width: usize = parts[2].parse().map_err(|e| format!("bad w: {e}"))?;
        let height: usize = parts[3].parse().map_err(|e| format!("bad h: {e}"))?;
        if x >= LEVEL_WIDTH || y >= LEVEL_HEIGHT {
            return Err(format!(
                "window origin ({x},{y}) out of bounds ({}x{})",
                LEVEL_WIDTH, LEVEL_HEIGHT
            ));
        }
        if width == 0 || height == 0 {
            return Err("window width and height must be > 0".into());
        }
        Ok(Self {
            x,
            y,
            width: width.min(LEVEL_WIDTH - x),
            height: height.min(LEVEL_HEIGHT - y),
        })
    }
}

/// Single-cell difference recorded between the previous tick and current tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellChange {
    pub x: usize,
    pub y: usize,
    pub from: Tile,
    pub to: Tile,
}

/// Complete state, event, diff, and windowed view snapshot after one tick (or init).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickReport {
    pub tick: u64,
    pub action: Option<InputAction>,
    pub level_index: usize,
    pub level_title: String,
    pub status: GameStatus,
    pub murphy: Option<(usize, usize)>,
    pub murphy_falling: bool,
    pub infotrons_collected: usize,
    pub infotrons_remaining: usize,
    pub red_disks: usize,
    pub gravity: bool,
    pub freeze_zonks: bool,
    pub freeze_enemies: bool,
    pub events: Vec<GameEvent>,
    pub diff: Vec<CellChange>,
    pub window: ViewWindow,
    pub rows: Vec<String>,
}

impl TickReport {
    /// Formats this report as either human/agent-readable `text` or single-line `json`.
    pub fn format(&self, format: OutputFormat) -> String {
        match format {
            OutputFormat::Text => self.format_text(),
            OutputFormat::Json => self.format_json(),
        }
    }

    fn format_text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "=== TICK {} | action={} | status={:?} | coords=x:0..{}(L->R),y:0(top)..{}(bottom),grav=+y ===",
            self.tick,
            format_action(self.action),
            self.status,
            LEVEL_WIDTH - 1,
            LEVEL_HEIGHT - 1,
        );
        let murphy_str = match self.murphy {
            Some((mx, my)) => format!("({mx},{my})"),
            None => "none".to_string(),
        };
        let _ = writeln!(
            out,
            "level={} \"{}\" | murphy={} | infotrons={}(rem={}) | red_disks={} | flags=grav:{},fz:{},fe:{},falling:{}",
            self.level_index,
            self.level_title,
            murphy_str,
            self.infotrons_collected,
            self.infotrons_remaining,
            self.red_disks,
            self.gravity,
            self.freeze_zonks,
            self.freeze_enemies,
            self.murphy_falling,
        );

        if self.events.is_empty() {
            let _ = writeln!(out, "events: none");
        } else {
            let formatted: Vec<String> = self.events.iter().map(format_event).collect();
            let _ = writeln!(out, "events: {}", formatted.join(", "));
        }

        if self.diff.is_empty() {
            let _ = writeln!(out, "diff: none");
        } else {
            let formatted: Vec<String> = self
                .diff
                .iter()
                .map(|c| {
                    format!(
                        "({},{}) '{}' -> '{}'",
                        c.x,
                        c.y,
                        c.from.ascii_char(),
                        c.to.ascii_char()
                    )
                })
                .collect();
            let _ = writeln!(out, "diff({}): {}", self.diff.len(), formatted.join(", "));
        }

        let x_end = self.window.x + self.window.width - 1;
        let y_end = self.window.y + self.window.height - 1;
        let _ = writeln!(
            out,
            "view(x={}..{},y={}..{}):",
            self.window.x, x_end, self.window.y, y_end
        );

        let mut tens = String::from("     ");
        let mut ones = String::from("     ");
        for gx in self.window.x..=x_end {
            tens.push(char::from_digit((gx / 10) as u32, 10).unwrap_or('?'));
            ones.push(char::from_digit((gx % 10) as u32, 10).unwrap_or('?'));
        }
        let _ = writeln!(out, "{tens}");
        let _ = writeln!(out, "{ones}");
        for (offset, row) in self.rows.iter().enumerate() {
            let _ = writeln!(out, " {:02}: {row}", self.window.y + offset);
        }
        out
    }

    fn format_json(&self) -> String {
        let mut out = String::from("{");
        let _ = write!(
            out,
            "\"tick\":{},\"action\":\"{}\",\"status\":\"{:?}\",\"coords\":{{\"x\":\"0..{}\",\"y\":\"0..{}(top->bottom)\",\"gravity\":\"+y\"}},\"level_index\":{},\"level_title\":\"{}\",",
            self.tick,
            escape_json_str(&format_action(self.action)),
            self.status,
            LEVEL_WIDTH - 1,
            LEVEL_HEIGHT - 1,
            self.level_index,
            escape_json_str(&self.level_title),
        );
        match self.murphy {
            Some((mx, my)) => {
                let _ = write!(out, "\"murphy\":[{mx},{my}],");
            }
            None => out.push_str("\"murphy\":null,"),
        }
        let _ = write!(
            out,
            "\"infotrons_collected\":{},\"infotrons_remaining\":{},\"red_disks\":{},\"gravity\":{},\"freeze_zonks\":{},\"freeze_enemies\":{},\"murphy_falling\":{},",
            self.infotrons_collected,
            self.infotrons_remaining,
            self.red_disks,
            self.gravity,
            self.freeze_zonks,
            self.freeze_enemies,
            self.murphy_falling,
        );

        out.push_str("\"events\":[");
        for (i, ev) in self.events.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format_event_json(ev));
        }
        out.push_str("],\"diff\":[");
        for (i, d) in self.diff.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"x\":{},\"y\":{},\"from\":\"{}\",\"to\":\"{}\"}}",
                d.x,
                d.y,
                escape_json_str(&d.from.ascii_char().to_string()),
                escape_json_str(&d.to.ascii_char().to_string()),
            );
        }
        let _ = write!(
            out,
            "],\"window\":{{\"x\":{},\"y\":{},\"width\":{},\"height\":{}}},\"rows\":[",
            self.window.x, self.window.y, self.window.width, self.window.height
        );
        for (i, row) in self.rows.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "\"{}\"", escape_json_str(row));
        }
        out.push_str("]}");
        out
    }
}

/// Stateful step-by-step trace runner used by CLI debugger (`trace`/`sandbox`/`repl`) and Bevy (`F5`).
#[derive(Debug, Clone)]
pub struct TraceSession {
    initial_level: Level,
    state: GameState,
    prev_grid: Vec<Tile>,
}

impl TraceSession {
    /// Initializes a trace session at tick 0 from a parsed [`Level`].
    pub fn new(level: Level) -> Self {
        let state = GameState::from_level(&level);
        let prev_grid = state.grid.clone();
        Self {
            initial_level: level,
            state,
            prev_grid,
        }
    }

    /// Borrows the underlying live [`GameState`].
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Resets the session back to tick 0 of the initial level.
    pub fn reset(&mut self) {
        self.state = GameState::from_level(&self.initial_level);
        self.prev_grid = self.state.grid.clone();
    }

    /// Captures the current state without advancing the simulation.
    pub fn snapshot(&self, window: ViewWindow) -> TickReport {
        self.build_report(None, Vec::new(), Vec::new(), window)
    }

    /// Advances the simulation by one tick with `action` and returns the diff + events report.
    pub fn step_action(&mut self, action: InputAction, window: ViewWindow) -> TickReport {
        let events = step(&mut self.state, action);
        let mut diff = Vec::new();
        for y in 0..LEVEL_HEIGHT {
            for x in 0..LEVEL_WIDTH {
                let idx = y * LEVEL_WIDTH + x;
                let from = self.prev_grid[idx];
                let to = self.state.grid[idx];
                if from != to {
                    diff.push(CellChange { x, y, from, to });
                }
            }
        }
        self.prev_grid.copy_from_slice(&self.state.grid);
        self.build_report(Some(action), events, diff, window)
    }

    fn build_report(
        &self,
        action: Option<InputAction>,
        events: Vec<GameEvent>,
        diff: Vec<CellChange>,
        window: ViewWindow,
    ) -> TickReport {
        let rows = render_window(&self.state, window);
        TickReport {
            tick: self.state.tick,
            action,
            level_index: self.state.level_index,
            level_title: self.state.level_title.clone(),
            status: self.state.status,
            murphy: self.state.murphy,
            murphy_falling: self.state.murphy_falling,
            infotrons_collected: self.state.infotrons_collected,
            infotrons_remaining: self.state.infotrons_remaining,
            red_disks: self.state.red_disks,
            gravity: self.state.gravity,
            freeze_zonks: self.state.freeze_zonks,
            freeze_enemies: self.state.freeze_enemies,
            events,
            diff,
            window,
            rows,
        }
    }
}

/// Renders rows of `state` cropped to `window`.
pub fn render_window(state: &GameState, window: ViewWindow) -> Vec<String> {
    let mut rows = Vec::with_capacity(window.height);
    let y_end = (window.y + window.height).min(LEVEL_HEIGHT);
    let x_end = (window.x + window.width).min(LEVEL_WIDTH);
    for y in window.y..y_end {
        let mut row = String::with_capacity(x_end.saturating_sub(window.x));
        for x in window.x..x_end {
            row.push(state.display_char(x, y));
        }
        rows.push(row);
    }
    rows
}

/// Parses a move string supporting repeat prefixes (e.g. `"3r"`, `"U2."`, ignoring whitespace).
pub fn parse_move_sequence(moves: &str) -> Result<Vec<InputAction>, String> {
    let mut actions = Vec::new();
    let mut repeat: Option<usize> = None;

    for ch in moves.chars() {
        if ch.is_ascii_whitespace() {
            continue;
        }
        if let Some(digit) = ch.to_digit(10) {
            let next = repeat
                .unwrap_or(0)
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit as usize))
                .ok_or_else(|| "repeat count overflow".to_string())?;
            repeat = Some(next);
            continue;
        }

        let action = match ch {
            'u' | 'w' => InputAction::Move(Direction::Up),
            'd' | 's' => InputAction::Move(Direction::Down),
            'l' | 'a' => InputAction::Move(Direction::Left),
            'r' => InputAction::Move(Direction::Right),
            'U' | 'W' => InputAction::Snap(Direction::Up),
            'D' | 'S' => InputAction::Snap(Direction::Down),
            'L' | 'A' => InputAction::Snap(Direction::Left),
            'R' => InputAction::Snap(Direction::Right),
            'b' => InputAction::DropRedDisk,
            '.' | '_' => InputAction::Wait,
            other => return Err(format!("unsupported move char `{other}`")),
        };

        let count = repeat.take().unwrap_or(1);
        for _ in 0..count {
            actions.push(action);
        }
    }

    if let Some(dangling) = repeat {
        return Err(format!(
            "trailing repeat count `{dangling}` without move character"
        ));
    }

    Ok(actions)
}

/// Builds a playable 60x24 [`Level`] from an ASCII grid for sandboxing and headless debugging.
pub fn level_from_ascii(title: &str, ascii: &str) -> Level {
    let mut rec = [Tile::Empty.to_u8(); LEVEL_BYTE_SIZE];
    rec[1445] = 0x20;
    rec[1470] = 0;

    let title_bytes = title.as_bytes();
    let copy_len = title_bytes.len().min(23);
    rec[1446..1446 + copy_len].copy_from_slice(&title_bytes[..copy_len]);

    for (y, line) in ascii.lines().take(LEVEL_HEIGHT).enumerate() {
        for (x, ch) in line.chars().take(LEVEL_WIDTH).enumerate() {
            rec[y * LEVEL_WIDTH + x] = tile_from_ascii(ch).to_u8();
        }
    }

    Level::from_record(1, &rec)
}

fn tile_from_ascii(ch: char) -> Tile {
    match ch {
        ' ' | '_' => Tile::Empty,
        'O' => Tile::Zonk,
        '.' => Tile::Base,
        '@' => Tile::Murphy,
        '*' => Tile::Infotron,
        '+' => Tile::RamChip,
        '#' => Tile::Wall,
        'E' => Tile::Exit,
        'o' => Tile::FloppyOrange,
        '>' => Tile::PortRight,
        'v' => Tile::PortDown,
        '<' => Tile::PortLeft,
        '^' => Tile::PortUp,
        'R' => Tile::SpPortRight,
        'D' => Tile::SpPortDown,
        'L' => Tile::SpPortLeft,
        'U' => Tile::SpPortUp,
        'S' => Tile::SnikSnak,
        'y' => Tile::FloppyYellow,
        'T' => Tile::Terminal,
        'r' => Tile::FloppyRed,
        '|' => Tile::PortVertical,
        '-' => Tile::PortHorizontal,
        'X' => Tile::PortCross,
        'e' => Tile::Electron,
        'B' => Tile::Bug,
        'H' => Tile::Hardware1,
        'I' => Tile::InvisibleWall,
        other => Tile::Unknown(other as u8),
    }
}

fn format_action(action: Option<InputAction>) -> String {
    match action {
        None => "init".to_string(),
        Some(InputAction::Wait) => "Wait".to_string(),
        Some(InputAction::DropRedDisk) => "DropRedDisk".to_string(),
        Some(InputAction::Move(dir)) => format!("Move({dir:?})"),
        Some(InputAction::Snap(dir)) => format!("Snap({dir:?})"),
    }
}

fn format_event(ev: &GameEvent) -> String {
    match ev {
        GameEvent::MurphyMoved { from, to } => {
            format!("MurphyMoved({},{})->({},{})", from.0, from.1, to.0, to.1)
        }
        GameEvent::AteBase { x, y } => format!("AteBase({x},{y})"),
        GameEvent::CollectedInfotron { x, y } => format!("CollectedInfotron({x},{y})"),
        GameEvent::CollectedRedDisk { x, y } => format!("CollectedRedDisk({x},{y})"),
        GameEvent::PushedObject { tile, from, to } => {
            format!(
                "PushedObject({tile:?},({},{})->({},{}))",
                from.0, from.1, to.0, to.1
            )
        }
        GameEvent::DroppedRedDisk { x, y } => format!("DroppedRedDisk({x},{y})"),
        GameEvent::PortPassed { port, from, to } => format!(
            "PortPassed(({},{})->({},{}) via ({},{}))",
            from.0, from.1, to.0, to.1, port.0, port.1
        ),
        GameEvent::MurphyGravityFall { from, to } => {
            format!("MurphyGravityFall({},{})->({},{})", from.0, from.1, to.0, to.1)
        }
        GameEvent::ObjectMoved {
            tile,
            from,
            to,
            rolled,
        } => {
            format!(
                "ObjectMoved({tile:?},({},{})->({},{}),rolled={rolled})",
                from.0, from.1, to.0, to.1
            )
        }
        GameEvent::OrangeDiskFell { from, to } => {
            format!("OrangeDiskFell({},{})->({},{})", from.0, from.1, to.0, to.1)
        }
        GameEvent::StoneLanded { x, y } => format!("StoneLanded({x},{y})"),
        GameEvent::InfotronRolled { from, to } => {
            format!("InfotronRolled({},{})->({},{})", from.0, from.1, to.0, to.1)
        }
        GameEvent::TerminalActivated { x, y } => format!("TerminalActivated({x},{y})"),
        GameEvent::Exploded { x, y, is_electron } => {
            format!("Exploded({x},{y},electron={is_electron})")
        }
        GameEvent::BugSparked { x, y } => format!("BugSparked({x},{y})"),
        GameEvent::EnemyMoved {
            tile,
            from,
            to,
            facing,
        } => {
            format!(
                "EnemyMoved({tile:?},({},{})->({},{}),facing={facing:?})",
                from.0, from.1, to.0, to.1
            )
        }
        GameEvent::MurphyDied => "MurphyDied".to_string(),
        GameEvent::LevelWon => "LevelWon".to_string(),
    }
}

fn format_event_json(ev: &GameEvent) -> String {
    match ev {
        GameEvent::MurphyMoved { from, to } => format!(
            "{{\"kind\":\"MurphyMoved\",\"from\":[{},{}],\"to\":[{},{}]}}",
            from.0, from.1, to.0, to.1
        ),
        GameEvent::AteBase { x, y } => {
            format!("{{\"kind\":\"AteBase\",\"x\":{x},\"y\":{y}}}")
        }
        GameEvent::CollectedInfotron { x, y } => {
            format!("{{\"kind\":\"CollectedInfotron\",\"x\":{x},\"y\":{y}}}")
        }
        GameEvent::CollectedRedDisk { x, y } => {
            format!("{{\"kind\":\"CollectedRedDisk\",\"x\":{x},\"y\":{y}}}")
        }
        GameEvent::PushedObject { tile, from, to } => format!(
            "{{\"kind\":\"PushedObject\",\"tile\":\"{tile:?}\",\"from\":[{},{}],\"to\":[{},{}]}}",
            from.0, from.1, to.0, to.1
        ),
        GameEvent::DroppedRedDisk { x, y } => {
            format!("{{\"kind\":\"DroppedRedDisk\",\"x\":{x},\"y\":{y}}}")
        }
        GameEvent::PortPassed { port, from, to } => format!(
            "{{\"kind\":\"PortPassed\",\"port\":[{},{}],\"from\":[{},{}],\"to\":[{},{}]}}",
            port.0, port.1, from.0, from.1, to.0, to.1
        ),
        GameEvent::MurphyGravityFall { from, to } => format!(
            "{{\"kind\":\"MurphyGravityFall\",\"from\":[{},{}],\"to\":[{},{}]}}",
            from.0, from.1, to.0, to.1
        ),
        GameEvent::ObjectMoved {
            tile,
            from,
            to,
            rolled,
        } => format!(
            "{{\"kind\":\"ObjectMoved\",\"tile\":\"{tile:?}\",\"from\":[{},{}],\"to\":[{},{}],\"rolled\":{rolled}}}",
            from.0, from.1, to.0, to.1
        ),
        GameEvent::OrangeDiskFell { from, to } => format!(
            "{{\"kind\":\"OrangeDiskFell\",\"from\":[{},{}],\"to\":[{},{}]}}",
            from.0, from.1, to.0, to.1
        ),
        GameEvent::StoneLanded { x, y } => {
            format!("{{\"kind\":\"StoneLanded\",\"x\":{x},\"y\":{y}}}")
        }
        GameEvent::InfotronRolled { from, to } => format!(
            "{{\"kind\":\"InfotronRolled\",\"from\":[{},{}],\"to\":[{},{}]}}",
            from.0, from.1, to.0, to.1
        ),
        GameEvent::TerminalActivated { x, y } => {
            format!("{{\"kind\":\"TerminalActivated\",\"x\":{x},\"y\":{y}}}")
        }
        GameEvent::Exploded { x, y, is_electron } => format!(
            "{{\"kind\":\"Exploded\",\"x\":{x},\"y\":{y},\"is_electron\":{is_electron}}}"
        ),
        GameEvent::BugSparked { x, y } => {
            format!("{{\"kind\":\"BugSparked\",\"x\":{x},\"y\":{y}}}")
        }
        GameEvent::EnemyMoved {
            tile,
            from,
            to,
            facing,
        } => format!(
            "{{\"kind\":\"EnemyMoved\",\"tile\":\"{tile:?}\",\"from\":[{},{}],\"to\":[{},{}],\"facing\":\"{facing:?}\"}}",
            from.0, from.1, to.0, to.1
        ),
        GameEvent::MurphyDied => "{\"kind\":\"MurphyDied\"}".to_string(),
        GameEvent::LevelWon => "{\"kind\":\"LevelWon\"}".to_string(),
    }
}

fn escape_json_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_session_formats_text_and_json_on_three_zonk_stack() {
        let lvl = level_from_ascii(
            "THREE ZONKS",
            "#O___\n\
             #O___\n\
             #O___\n\
             #####\n",
        );
        let win = ViewWindow::parse("0,0,5,4").expect("valid view window");
        let mut session = TraceSession::new(lvl);

        let r0 = session.snapshot(win);
        assert_eq!(r0.rows, vec!["#O   ", "#O   ", "#O   ", "#####"]);

        let r1 = session.step_action(InputAction::Wait, win);
        assert_eq!(r1.rows, vec!["#    ", "# O  ", "#OO  ", "#####"]);
        assert_eq!(r1.diff.len(), 4);
        let text1 = r1.format(OutputFormat::Text);
        assert!(text1.contains("TICK 1"));
        assert!(text1.contains("grav=+y"));
        assert!(text1.contains("ObjectMoved(Zonk,(1,1)->(2,2),rolled=true)"));
        assert!(text1.contains(" 01: # O  "));

        let r2 = session.step_action(InputAction::Wait, win);
        assert_eq!(r2.rows, vec!["#    ", "#    ", "#OOO ", "#####"]);
        let json2 = r2.format(OutputFormat::Json);
        assert!(json2.starts_with('{') && json2.ends_with('}'));
        assert!(json2.contains("\"tick\":2"));
        assert!(json2.contains("\"gravity\":\"+y\""));
        assert!(json2.contains("\"rows\":[\"#    \",\"#    \",\"#OOO \",\"#####\"]"));
    }

    #[test]
    fn parse_move_sequence_supports_repeats_and_whitespace() {
        let seq = parse_move_sequence("2r U 3. b").expect("valid sequence");
        assert_eq!(
            seq,
            vec![
                InputAction::Move(Direction::Right),
                InputAction::Move(Direction::Right),
                InputAction::Snap(Direction::Up),
                InputAction::Wait,
                InputAction::Wait,
                InputAction::Wait,
                InputAction::DropRedDisk,
            ]
        );
        assert!(parse_move_sequence("r3").is_err());
    }

    #[test]
    fn view_window_around_clamps_to_grid_bounds() {
        let top_left = ViewWindow::around(1, 0, 3);
        assert_eq!(
            top_left,
            ViewWindow {
                x: 0,
                y: 0,
                width: 5,
                height: 4,
            }
        );

        let bot_right = ViewWindow::around(59, 23, 2);
        assert_eq!(
            bot_right,
            ViewWindow {
                x: 57,
                y: 21,
                width: 3,
                height: 3,
            }
        );
    }
}
