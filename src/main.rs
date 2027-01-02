//! Cooplex Classic CLI and agent debugger.

use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process;

use cooplex_classic::assets::GameAssets;
use cooplex_classic::game::debug::{
    level_from_ascii, parse_move_sequence, OutputFormat, TraceSession, ViewWindow,
};
use cooplex_classic::game::{step, GameState, GameStatus, InputAction};
use cooplex_classic::level::{Level, LevelPack, LEVEL_HEIGHT, LEVEL_WIDTH};

#[derive(Debug, Clone, Copy)]
enum ViewMode {
    Fixed(ViewWindow),
    AroundMurphy(usize),
}

impl ViewMode {
    fn resolve(self, state: &GameState) -> ViewWindow {
        match self {
            ViewMode::Fixed(win) => win,
            ViewMode::AroundMurphy(radius) => match state.murphy {
                Some((mx, my)) => ViewWindow::around(mx, my, radius),
                None => ViewWindow::full(),
            },
        }
    }
}

struct TraceOptions {
    format: OutputFormat,
    out_path: Option<PathBuf>,
    view: ViewMode,
}

impl Default for TraceOptions {
    fn default() -> Self {
        Self {
            format: OutputFormat::Text,
            out_path: None,
            view: ViewMode::Fixed(ViewWindow::full()),
        }
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return Ok(());
    }

    match args[0].as_str() {
        "inventory" => {
            let dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("ethalon"));
            cmd_inventory(&dir)
        }
        "levels" => {
            let pack_path = require_arg(&args, 1, "levels <pack_path>")?;
            cmd_levels(&PathBuf::from(pack_path))
        }
        "show" => {
            let pack_path = require_arg(&args, 1, "show <pack_path> <level_1based>")?;
            let lvl_num: usize =
                require_arg(&args, 2, "show <pack_path> <level_1based>")?.parse()?;
            cmd_show(&PathBuf::from(pack_path), lvl_num)
        }
        "sim" => {
            let pack_path = require_arg(&args, 1, "sim <pack_path> <level_1based> [moves]")?;
            let lvl_num: usize =
                require_arg(&args, 2, "sim <pack_path> <level_1based> [moves]")?.parse()?;
            let moves = args.get(3).map(String::as_str).unwrap_or("");
            cmd_sim(&PathBuf::from(pack_path), lvl_num, moves)
        }
        "trace" => {
            let usage = "trace <pack_path> <level_1based> [moves] [--format text|json] [--out <file>] [--window x,y,w,h | --around <radius>]";
            let pack_path = require_arg(&args, 1, usage)?;
            let lvl_num: usize = require_arg(&args, 2, usage)?.parse()?;
            let (moves, opts) = parse_moves_and_options(&args[3..])?;
            let pack = LevelPack::from_file(pack_path)?;
            let lvl = get_level_1based(&pack, lvl_num)?.clone();
            run_trace(lvl, moves, &opts)
        }
        "sandbox" => {
            let usage = "sandbox <ascii_file> [moves] [--format text|json] [--out <file>] [--window x,y,w,h | --around <radius>]";
            let ascii_path = PathBuf::from(require_arg(&args, 1, usage)?);
            let (moves, opts) = parse_moves_and_options(&args[2..])?;
            let raw = fs::read_to_string(&ascii_path)?;
            let title = ascii_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("SANDBOX");
            let lvl = level_from_ascii(title, &raw);
            run_trace(lvl, moves, &opts)
        }
        "repl" => {
            let usage = "repl <pack_path> <level_1based> [--format text|json] [--around <radius>]";
            let pack_path = require_arg(&args, 1, usage)?;
            let lvl_num: usize = require_arg(&args, 2, usage)?.parse()?;
            let opts = parse_trace_options(&args[3..])?;
            let pack = LevelPack::from_file(pack_path)?;
            let lvl = get_level_1based(&pack, lvl_num)?.clone();
            cmd_repl(lvl, opts.format, opts.view)
        }
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => Err(format!("unknown command `{other}` (use --help for usage)").into()),
    }
}

fn require_arg<'a>(args: &'a [String], idx: usize, usage: &str) -> Result<&'a str, String> {
    args.get(idx)
        .map(String::as_str)
        .ok_or_else(|| format!("missing argument; usage: cooplex-classic {usage}"))
}

fn parse_moves_and_options(rest: &[String]) -> Result<(&str, TraceOptions), String> {
    if let Some(first) = rest.first() {
        if !first.starts_with("--") {
            let opts = parse_trace_options(&rest[1..])?;
            return Ok((first.as_str(), opts));
        }
    }
    let opts = parse_trace_options(rest)?;
    Ok(("", opts))
}

fn parse_trace_options(args: &[String]) -> Result<TraceOptions, String> {
    let mut opts = TraceOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "missing value after `--format`".to_string())?;
                opts.format = OutputFormat::parse(val)?;
                i += 2;
            }
            "--out" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "missing path after `--out`".to_string())?;
                opts.out_path = Some(PathBuf::from(val));
                i += 2;
            }
            "--window" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "missing `x,y,w,h` after `--window`".to_string())?;
                opts.view = ViewMode::Fixed(ViewWindow::parse(val)?);
                i += 2;
            }
            "--around" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "missing radius after `--around`".to_string())?;
                let radius: usize = val
                    .parse()
                    .map_err(|e| format!("invalid `--around` radius `{val}`: {e}"))?;
                opts.view = ViewMode::AroundMurphy(radius);
                i += 2;
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    Ok(opts)
}

fn print_usage() {
    println!(
        "Cooplex Classic CLI & Agent Debugger\n\
         Usage:\n  \
           cooplex-classic inventory [game_dir]\n  \
           cooplex-classic levels <pack_path>\n  \
           cooplex-classic show <pack_path> <level_1based>\n  \
           cooplex-classic sim <pack_path> <level_1based> [moves]\n  \
           cooplex-classic trace <pack_path> <level_1based> [moves] [--format text|json] [--out <file>] [--window x,y,w,h | --around <radius>]\n  \
           cooplex-classic sandbox <ascii_file> [moves] [--format text|json] [--out <file>] [--window x,y,w,h | --around <radius>]\n  \
           cooplex-classic repl <pack_path> <level_1based> [--format text|json] [--around <radius>]\n\n\
         Move chars (`sim`, `trace`, `sandbox`, `repl`):\n  \
           u/d/l/r (move), U/D/L/R (snap), b (drop red disk), ./_ (wait); supports repeat prefixes like `3r` or `5.`"
    );
}

fn cmd_inventory(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let assets = GameAssets::discover(dir)?;
    let inv = assets.inventory()?;
    println!("Cooplex data root: {}", inv.root.display());
    println!(
        "  Level packs ({})      : {}",
        inv.level_pack_names.len(),
        inv.level_pack_names.join(", ")
    );
    println!("  cooplex.m3u entries   : {:?}", inv.playlist_entries);
    println!("  media/ files          : {:?}", inv.media_file_names);
    println!("  Wav/ files            : {:?}", inv.wav_file_names);
    println!(
        "  Custom WAV overrides missing ({}): {:?}",
        inv.missing_custom_wavs.len(),
        inv.missing_custom_wavs
    );
    Ok(())
}

fn cmd_levels(pack_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let pack = LevelPack::from_file(pack_path)?;
    println!(
        "Pack: {} ({} levels, {} trailing bytes)",
        pack_path.display(),
        pack.levels.len(),
        pack.trailing_bytes
    );
    for lvl in &pack.levels {
        println!(
            "  {:3}: {:23} | infotrons={:3} | grav={} | freeze={} | sp_ports={}",
            lvl.index,
            lvl.title,
            lvl.effective_infotrons_needed(),
            lvl.gravity,
            lvl.freeze_zonks,
            lvl.special_ports.len()
        );
    }
    Ok(())
}

fn cmd_show(pack_path: &Path, level_num: usize) -> Result<(), Box<dyn std::error::Error>> {
    let pack = LevelPack::from_file(pack_path)?;
    let lvl = get_level_1based(&pack, level_num)?;
    println!(
        "Level {}: {} (gravity={}, freeze_zonks={}, infotrons_needed={}, version=0x{:02X}, special_ports={})",
        lvl.index,
        lvl.title,
        lvl.gravity,
        lvl.freeze_zonks,
        lvl.effective_infotrons_needed(),
        lvl.version,
        lvl.special_ports.len()
    );
    println!("Murphy: {:?}", lvl.find_murphy());
    println!("{}", lvl.render_ascii());
    Ok(())
}

fn cmd_sim(pack_path: &Path, level_num: usize, moves: &str) -> Result<(), Box<dyn std::error::Error>> {
    let pack = LevelPack::from_file(pack_path)?;
    let lvl = get_level_1based(&pack, level_num)?;
    let mut state = GameState::from_level(lvl);
    let actions = parse_move_sequence(moves)?;

    println!(
        "Initial: Level {} '{}' | murphy={:?} | infotrons_rem={}",
        state.level_index, state.level_title, state.murphy, state.infotrons_remaining
    );
    println!("{}", state.render_ascii());

    for action in actions {
        let _ = step(&mut state, action);
        if state.status != GameStatus::Playing {
            break;
        }
    }

    println!(
        "\nAfter '{}' ({} ticks): status={:?} | murphy={:?} | collected={} | remaining={}",
        moves,
        state.tick,
        state.status,
        state.murphy,
        state.infotrons_collected,
        state.infotrons_remaining
    );
    println!("{}", state.render_ascii());
    Ok(())
}

fn run_trace(
    level: Level,
    moves: &str,
    opts: &TraceOptions,
) -> Result<(), Box<dyn std::error::Error>> {
    let actions = parse_move_sequence(moves)?;
    let mut session = TraceSession::new(level);
    let mut out = String::new();

    let win0 = opts.view.resolve(session.state());
    out.push_str(&session.snapshot(win0).format(opts.format));
    if opts.format == OutputFormat::Json {
        out.push('\n');
    }

    for action in actions {
        if session.state().status != GameStatus::Playing {
            break;
        }
        let win = opts.view.resolve(session.state());
        let report = session.step_action(action, win);
        let resolved_win = opts.view.resolve(session.state());
        let report = if resolved_win != win {
            // Re-render window centered on Murphy's updated coordinates while keeping diff & events.
            let mut r = report;
            r.window = resolved_win;
            r.rows = cooplex_classic::game::debug::render_window(session.state(), resolved_win);
            r
        } else {
            report
        };
        out.push_str(&report.format(opts.format));
        if opts.format == OutputFormat::Json {
            out.push('\n');
        } else {
            out.push('\n');
        }
    }

    if let Some(path) = &opts.out_path {
        fs::write(path, out)?;
        println!("Wrote trace to {}", path.display());
    } else {
        print!("{out}");
    }
    Ok(())
}

fn cmd_repl(
    level: Level,
    mut format: OutputFormat,
    mut view: ViewMode,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut session = TraceSession::new(level);
    let mut stdout = io::stdout();

    let init_report = session.snapshot(view.resolve(session.state()));
    writeln!(stdout, "{}", init_report.format(format))?;
    writeln!(stdout, "REPL ready. Type `help` for commands.")?;
    stdout.flush()?;

    let stdin = io::stdin();
    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        match parts[0] {
            "quit" | "exit" | "q" => break,
            "help" | "?" => {
                writeln!(
                    stdout,
                    "Commands: <moves> (e.g. r, 3r, U, .), wait [n], state, view [x y w h | full], \
                     around [r], cell <x> <y>, dump <path> [text|json], format <text|json>, reset, quit"
                )?;
            }
            "state" => {
                let rep = session.snapshot(view.resolve(session.state()));
                write!(stdout, "{}", rep.format(format))?;
            }
            "wait" => {
                let count: usize = parts.get(1).map(|s| s.parse()).transpose()?.unwrap_or(1);
                for _ in 0..count {
                    let rep = session.step_action(InputAction::Wait, view.resolve(session.state()));
                    let rep = recenter_if_needed(&session, view, rep);
                    writeln!(stdout, "{}", rep.format(format))?;
                    if session.state().status != GameStatus::Playing {
                        break;
                    }
                }
            }
            "view" => {
                if parts.len() == 1 || (parts.len() == 2 && parts[1] == "full") {
                    view = ViewMode::Fixed(ViewWindow::full());
                } else if parts.len() == 2 {
                    view = ViewMode::Fixed(ViewWindow::parse(parts[1])?);
                } else if parts.len() == 5 {
                    let joined = parts[1..5].join(",");
                    view = ViewMode::Fixed(ViewWindow::parse(&joined)?);
                } else {
                    writeln!(stdout, "Usage: view [x y w h | x,y,w,h | full]")?;
                    stdout.flush()?;
                    continue;
                }
                let rep = session.snapshot(view.resolve(session.state()));
                write!(stdout, "{}", rep.format(format))?;
            }
            "around" => {
                let radius: usize = parts.get(1).map(|s| s.parse()).transpose()?.unwrap_or(6);
                view = ViewMode::AroundMurphy(radius);
                let rep = session.snapshot(view.resolve(session.state()));
                write!(stdout, "{}", rep.format(format))?;
            }
            "cell" => {
                if parts.len() != 3 {
                    writeln!(stdout, "Usage: cell <x> <y>")?;
                } else {
                    let x: usize = parts[1].parse()?;
                    let y: usize = parts[2].parse()?;
                    if x >= LEVEL_WIDTH || y >= LEVEL_HEIGHT {
                        writeln!(
                            stdout,
                            "Coordinates ({x},{y}) out of range (0..{}, 0..{})",
                            LEVEL_WIDTH - 1,
                            LEVEL_HEIGHT - 1
                        )?;
                    } else if let Some(tile) = session.state().get(x, y) {
                        writeln!(
                            stdout,
                            "cell({x},{y}): {:?} | ascii='{}' | raw=0x{:02X}",
                            tile,
                            tile.ascii_char(),
                            tile.to_u8()
                        )?;
                    }
                }
            }
            "format" => {
                if let Some(raw_fmt) = parts.get(1) {
                    format = OutputFormat::parse(raw_fmt)?;
                    writeln!(stdout, "Format set to {format:?}")?;
                } else {
                    writeln!(stdout, "Usage: format <text|json>")?;
                }
            }
            "dump" => {
                if parts.len() < 2 {
                    writeln!(stdout, "Usage: dump <path> [text|json]")?;
                } else {
                    let out_fmt = parts
                        .get(2)
                        .map(|s| OutputFormat::parse(s))
                        .transpose()?
                        .unwrap_or(format);
                    let rep = session.snapshot(view.resolve(session.state()));
                    fs::write(parts[1], rep.format(out_fmt))?;
                    writeln!(stdout, "Dumped snapshot to {}", parts[1])?;
                }
            }
            "reset" => {
                session.reset();
                let rep = session.snapshot(view.resolve(session.state()));
                write!(stdout, "{}", rep.format(format))?;
            }
            _ => match parse_move_sequence(trimmed) {
                Ok(actions) => {
                    for action in actions {
                        let rep = session.step_action(action, view.resolve(session.state()));
                        let rep = recenter_if_needed(&session, view, rep);
                        writeln!(stdout, "{}", rep.format(format))?;
                        if session.state().status != GameStatus::Playing {
                            break;
                        }
                    }
                }
                Err(err) => writeln!(stdout, "Error: {err} (type `help` for commands)")?,
            },
        }
        stdout.flush()?;
    }
    Ok(())
}

fn recenter_if_needed(
    session: &TraceSession,
    view: ViewMode,
    mut report: cooplex_classic::game::debug::TickReport,
) -> cooplex_classic::game::debug::TickReport {
    let win = view.resolve(session.state());
    if win != report.window {
        report.window = win;
        report.rows = cooplex_classic::game::debug::render_window(session.state(), win);
    }
    report
}

fn get_level_1based(pack: &LevelPack, level_num: usize) -> Result<&Level, String> {
    if level_num == 0 || level_num > pack.levels.len() {
        return Err(format!(
            "level {} out of range (1..={})",
            level_num,
            pack.levels.len()
        ));
    }
    Ok(&pack.levels[level_num - 1])
}
