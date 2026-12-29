//! Ход игры: управление, тики, отмотка, кооператив.

use crate::audio::{Snd, Sounds};
use crate::campaign;
use crate::classic::{self, LiveGame};
use crate::net::{Msg, Net, NetEvent, Role};
use crate::save::{self, Save};
use crate::ui::{Overlay, Screen, Ui};
use crate::view::Fx;
use bevy::prelude::*;
use cooplex_core::{Dir, Event, Input, Level, Status, World, TICK_HZ};
use std::collections::VecDeque;
use std::sync::{mpsc, Mutex};
use winplex::game::live::Live;
use winplex::game::GameStatus;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LevelId {
    Campaign(usize),
    Daily(u32),
    Custom(usize),
    /// Набор WinPlex и номер уровня в нём.
    Live(usize, usize),
    /// Уровень, который ведёт мамин компьютер.
    Visit,
}

/// Что показывает полоска наверху.
pub struct Score {
    pub got: u32,
    pub need: u32,
    pub open: bool,
    pub crackers: u32,
    pub keys: [u32; 2],
    pub gift: bool,
    /// Время в сороковых долях секунды.
    pub ticks: u32,
}

pub struct Reward {
    pub stars: u8,
    pub ticks: u32,
    pub record: bool,
}

/// Клавиши одного игрока: последняя нажатая стрелка главнее, короткий тычок не теряется.
#[derive(Default)]
pub struct Pad {
    stack: Vec<Dir>,
    latch: Option<(Dir, f32)>,
    reach: bool,
    crack: bool,
    /// Разовые действия (снежок, эмоция) ждут ближайшего тика.
    once: Input,
}

#[derive(Resource)]
pub struct Game {
    pub level: Option<Level>,
    pub world: Option<World>,
    /// Партия в режиме WinPlex; одновременно с `world` не бывает.
    pub live: Option<LiveGame>,
    live_level: Option<winplex::level::Level>,
    /// Файл набора WinPlex: под этим именем хранятся пройденные уровни.
    live_file: String,
    pub id: LevelId,
    pub name: String,
    pub theme: usize,
    pub alpha: f32,
    acc: f32,
    history: VecDeque<(u32, Vec<u8>)>,
    /// Сколько секунд прошло после победы или неудачи.
    pub ended: f32,
    pub paused: bool,
    pub host_paused: bool,
    pub map: bool,
    /// Второй игрок за этой же клавиатурой или с геймпадом.
    pub pair: bool,
    pub lobby: bool,
    pub reward: Option<Reward>,
    pub hint_time: f32,
    /// Метки «смотри сюда»: место, возраст, чья.
    pub pings: Vec<(Vec2, f32, usize)>,
    pub custom: Vec<(String, Result<Level, String>)>,
    pub autoplay: Option<VecDeque<Input>>,
    pads: [Pad; 2],
    queue: VecDeque<(Input, Input, u32)>,
    remote: VecDeque<Input>,
    remote_last: Input,
    daily: Option<Mutex<mpsc::Receiver<Level>>>,
    retry: f32,
    /// Сколько раз гость просил мир заново: миры разошлись. В норме ноль.
    pub resyncs: u32,
}

impl Default for Game {
    fn default() -> Self {
        Game {
            level: None,
            world: None,
            live: None,
            live_level: None,
            live_file: String::new(),
            id: LevelId::Campaign(0),
            name: String::new(),
            theme: 0,
            alpha: 0.0,
            acc: 0.0,
            history: VecDeque::new(),
            ended: 0.0,
            paused: false,
            host_paused: false,
            map: false,
            pair: false,
            lobby: false,
            reward: None,
            hint_time: 0.0,
            pings: Vec::new(),
            custom: Vec::new(),
            autoplay: None,
            pads: Default::default(),
            queue: VecDeque::new(),
            remote: VecDeque::new(),
            remote_last: Input::default(),
            daily: None,
            retry: 0.0,
            resyncs: 0,
        }
    }
}

impl Game {
    pub fn start(&mut self, id: LevelId, level: Level, net: &Net) {
        self.name = match id {
            LevelId::Campaign(n) => format!("{}. {}", n + 1, level.name),
            _ => level.name.clone(),
        };
        self.theme = match id {
            LevelId::Campaign(n) => n / 10,
            LevelId::Daily(d) => d as usize % campaign::CHAPTERS.len(),
            _ => 0,
        };
        self.id = id;
        self.level = Some(level);
        (self.live, self.live_level) = (None, None);
        self.restart(net);
    }

    pub fn start_live(&mut self, file: &str, set: usize, n: usize, level: &winplex::level::Level, net: &Net) {
        self.name = format!("{:03}  {}", n + 1, level.title);
        self.theme = 0;
        self.id = LevelId::Live(set, n);
        self.live_level = Some(level.clone());
        self.live_file = file.to_string();
        (self.world, self.level) = (None, None);
        self.restart(net);
    }

    /// Идёт ли какая-нибудь партия.
    pub fn active(&self) -> bool {
        self.world.is_some() || self.live.is_some()
    }
    /// Чем кончилось: `Some(true)` — победа, `None` — ещё играем.
    pub fn outcome(&self) -> Option<bool> {
        match (&self.live, &self.world) {
            (Some(l), _) => (l.w.status != GameStatus::Playing).then_some(l.w.status == GameStatus::Won),
            (_, Some(w)) => (w.status != Status::Playing).then_some(w.status == Status::Won),
            _ => None,
        }
    }
    pub fn inside(&self, x: i32, y: i32) -> bool {
        match (&self.live, &self.world) {
            (Some(l), _) => l.w.inside(x, y),
            (_, Some(w)) => w.inside(x, y),
            _ => false,
        }
    }
    pub fn score(&self) -> Option<Score> {
        if let Some(l) = &self.live {
            let (w, no) = (&l.w, 0);
            return Some(Score {
                got: w.got, need: w.need, open: w.exit_open(), crackers: w.red_disks, keys: [no; 2], gift: false, ticks: live_time(w.tick),
            });
        }
        self.world.as_ref().map(|w| Score {
            got: w.got as u32, need: w.need as u32, open: w.exit_open, crackers: w.crackers as u32,
            keys: [w.keys[0] as u32, w.keys[1] as u32], gift: w.gift, ticks: w.tick,
        })
    }

    pub fn restart(&mut self, net: &Net) {
        if let Some(level) = &self.live_level {
            self.live = Some(LiveGame::new(Live::new(level)));
        } else if let Some(level) = &self.level {
            self.world = Some(World::new(level));
        } else {
            return;
        }
        self.history.clear();
        self.hint_time = 0.0;
        self.fresh(net);
    }

    /// Общее для нового уровня и отмотки.
    fn fresh(&mut self, net: &Net) {
        self.ended = 0.0;
        self.reward = None;
        self.paused = false;
        self.lobby = false;
        self.acc = 0.0;
        self.send_world(net);
        net.send(&Msg::Pause(false));
    }

    fn send_world(&self, net: &Net) {
        if net.role == Role::Host {
            let name = self.name.clone();
            net.send(&match (&self.live, &self.world) {
                (Some(l), _) => Msg::World { theme: classic::THEME, name, bytes: l.w.to_bytes() },
                (_, Some(w)) => Msg::World { theme: self.theme as u8, name, bytes: w.to_bytes() },
                _ => Msg::Lobby,
            });
        }
    }

    pub fn leave(&mut self, net: &Net) {
        self.world = None;
        self.level = None;
        (self.live, self.live_level) = (None, None);
        self.map = false;
        self.paused = false;
        self.autoplay = None;
        self.queue.clear();
        self.send_world(net);
    }

    pub fn can_rewind(&self) -> bool {
        self.id != LevelId::Visit && !self.history.is_empty() && self.reward.is_none()
    }

    /// Отмотать примерно на три секунды назад.
    pub fn rewind(&mut self, net: &Net) -> bool {
        if !self.can_rewind() {
            return false;
        }
        let now = match (&self.live, &self.world) {
            (Some(l), _) => l.w.tick,
            (_, w) => w.as_ref().map_or(0, |w| w.tick),
        };
        let goal = now.saturating_sub(if self.live.is_some() { 100 } else { 3 * TICK_HZ });
        while self.history.len() > 1 && self.history.back().is_some_and(|h| h.0 > goal) {
            self.history.pop_back();
        }
        let snapshot = self.history.back().map(|h| h.1.as_slice());
        if self.live.is_some() {
            self.live = snapshot.and_then(Live::from_bytes).map(LiveGame::new);
        } else {
            self.world = snapshot.and_then(World::from_bytes);
        }
        self.fresh(net);
        true
    }

    pub fn request_daily(&mut self) {
        let (tx, rx) = mpsc::channel();
        let day = save::today();
        std::thread::spawn(move || {
            let _ = tx.send(cooplex_core::generator::daily(day));
        });
        self.daily = Some(Mutex::new(rx));
    }
    pub fn drawing_daily(&self) -> bool {
        self.daily.is_some()
    }

    pub fn is_guest(&self) -> bool {
        self.id == LevelId::Visit
    }
    /// За кем следит камера на этом компьютере.
    pub fn me(&self) -> usize {
        self.is_guest() as usize
    }

    /// Папка «Уровни» рядом с игрой: любые .txt оттуда становятся уровнями.
    pub fn scan_custom(&mut self) {
        self.custom.clear();
        let mut files: Vec<_> = std::fs::read_dir(custom_dir())
            .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect())
            .unwrap_or_default();
        files.sort();
        for p in files.into_iter().take(40) {
            let file = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let level = std::fs::read_to_string(&p)
                .map_err(|_| "файл не читается: сохраните его в кодировке UTF-8".to_string())
                .and_then(|t| Level::parse(&t));
            self.custom.push((file, level));
        }
    }
}

/// Тики WinPlex (30 мс) → сороковые доли секунды, в которых живёт часы полоски.
pub fn live_time(ticks: u32) -> u32 {
    (ticks as u64 * winplex::game::live::TICK_MS as u64 * TICK_HZ as u64 / 1000) as u32
}

pub fn custom_dir() -> std::path::PathBuf {
    let exe = std::env::current_exe().ok();
    exe.and_then(|p| p.parent().map(|d| d.join("Уровни"))).unwrap_or_else(|| "Уровни".into())
}

// ------------------------------------------------------------- управление

const ARROWS: [(KeyCode, Dir); 4] = [
    (KeyCode::ArrowUp, Dir::Up),
    (KeyCode::ArrowRight, Dir::Right),
    (KeyCode::ArrowDown, Dir::Down),
    (KeyCode::ArrowLeft, Dir::Left),
];
const WASD: [(KeyCode, Dir); 4] = [
    (KeyCode::KeyW, Dir::Up),
    (KeyCode::KeyD, Dir::Right),
    (KeyCode::KeyS, Dir::Down),
    (KeyCode::KeyA, Dir::Left),
];
const PAD: [(GamepadButton, Dir); 4] = [
    (GamepadButton::DPadUp, Dir::Up),
    (GamepadButton::DPadRight, Dir::Right),
    (GamepadButton::DPadDown, Dir::Down),
    (GamepadButton::DPadLeft, Dir::Left),
];
const DIGITS: [KeyCode; 5] =
    [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5];

impl Pad {
    fn hold(&mut self, d: Dir, pressed: bool, just: bool) {
        if just {
            self.stack.retain(|x| *x != d);
            self.stack.push(d);
            self.latch = Some((d, 0.0));
        } else if !pressed {
            self.stack.retain(|x| *x != d);
        }
    }

    fn input(&self) -> Input {
        let d = self.stack.last().copied().or(self.latch.map(|l| l.0));
        let i = Input::dir(d).reach(self.reach).use_cracker(self.crack);
        Input(i.0 | self.once.0)
    }
}

pub fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
    mut game: ResMut<Game>,
    mut ui: ResMut<Ui>,
    mut sounds: ResMut<Sounds>,
    mut stick: Local<Option<Dir>>,
    net: Res<Net>,
) {
    if ui.screen != Screen::Game {
        return;
    }
    let pad_pressed = |b: GamepadButton| gamepads.iter().any(|g| g.just_pressed(b));
    if ui.overlay != Overlay::None {
        game.pads = Default::default();
        return;
    }
    if keys.just_pressed(KeyCode::Tab) || pad_pressed(GamepadButton::Select) {
        game.map = !game.map;
        sounds.play(Snd::Click);
    }
    if keys.any_just_pressed([KeyCode::Escape, KeyCode::KeyP, KeyCode::Pause]) || pad_pressed(GamepadButton::Start) {
        if game.map && keys.just_pressed(KeyCode::Escape) {
            game.map = false;
        } else {
            ui.show(Overlay::Pause);
            // Гость у мамы в гостях: его меню мамину игру не останавливает.
            game.paused = !game.is_guest();
            net.send(&Msg::Pause(game.paused));
        }
        return;
    }
    if keys.just_pressed(KeyCode::Backspace) && game.rewind(&net) {
        sounds.play(Snd::Rewind);
    }
    if keys.just_pressed(KeyCode::KeyR) && !game.is_guest() && !keys.any_pressed([KeyCode::ControlLeft, KeyCode::AltLeft]) {
        game.restart(&net);
        sounds.play(Snd::Click);
    }
    if keys.just_pressed(KeyCode::KeyH) {
        game.hint_time = if game.hint_time < HINT_SECS { HINT_SECS } else { 0.0 };
    }
    if keys.just_pressed(KeyCode::F2) && !game.is_guest() && !net.connected {
        game.pair = !game.pair;
        ui.toast(if game.pair && game.live.is_some() {
            "Второй игрок: W A S D — ходить, левый Shift — вместо пробела, F — снежок"
        } else if game.pair {
            "Второй игрок: W A S D — ходить, левый Shift — дотянуться, E — хлопушка, F — снежок"
        } else {
            "Второй игрок ушёл пить чай"
        });
    }

    let dt = time.delta_secs();
    let pair = game.pair;
    let guest = game.is_guest();
    for pad in &mut game.pads {
        pad.latch = pad.latch.and_then(|(d, t)| (t + dt < if guest { 0.13 } else { 0.25 }).then_some((d, t + dt)));
    }
    for (k, d) in ARROWS {
        game.pads[0].hold(d, keys.pressed(k), keys.just_pressed(k));
    }
    let second = pair as usize;
    for (k, d) in WASD {
        // Без второго игрока WASD — просто ещё одни стрелки для мамы.
        if pair || keys.just_pressed(k) || keys.just_released(k) {
            game.pads[second].hold(d, keys.pressed(k), keys.just_pressed(k));
        }
    }
    // Геймпад — у второго игрока, если он есть, иначе у первого.
    let mut pad_reach = false;
    let mut pad_crack = false;
    for g in &gamepads {
        for (b, d) in PAD {
            if g.just_pressed(b) || g.just_released(b) {
                game.pads[second].hold(d, g.pressed(b), g.just_pressed(b));
            }
        }
        let s = g.left_stick();
        let d = if s.length() < 0.5 {
            None
        } else if s.x.abs() > s.y.abs() {
            Some(if s.x > 0.0 { Dir::Right } else { Dir::Left })
        } else {
            Some(if s.y > 0.0 { Dir::Up } else { Dir::Down })
        };
        if d != *stick {
            if let Some(old) = *stick {
                game.pads[second].hold(old, false, false);
            }
            if let Some(new) = d {
                game.pads[second].hold(new, true, true);
            }
            *stick = d;
        }
        pad_reach |= g.pressed(GamepadButton::South);
        pad_crack |= g.pressed(GamepadButton::East);
        if g.just_pressed(GamepadButton::West) {
            game.pads[second].once = game.pads[second].once.throw(true);
        }
    }
    game.pads[0].reach = keys.any_pressed([KeyCode::Space, KeyCode::ShiftRight]) || (!pair && pad_reach);
    game.pads[0].crack = keys.any_pressed([KeyCode::KeyX, KeyCode::ControlRight]) || (!pair && (pad_crack || keys.pressed(KeyCode::KeyE)));
    game.pads[1].reach = pair && (keys.pressed(KeyCode::ShiftLeft) || pad_reach);
    game.pads[1].crack = pair && (keys.pressed(KeyCode::KeyE) || pad_crack);
    if keys.just_pressed(KeyCode::KeyF) {
        game.pads[second].once = game.pads[second].once.throw(true);
    }
    if keys.just_pressed(KeyCode::Slash) || keys.just_pressed(KeyCode::Numpad0) {
        game.pads[0].once = game.pads[0].once.throw(true);
    }
    for (i, k) in DIGITS.into_iter().enumerate() {
        if keys.just_pressed(k) {
            let who = second;
            game.pads[who].once = Input(game.pads[who].once.0 & !0x700).emote(i as u8 + 1);
        }
    }
}

pub const HINT_SECS: f32 = 14.0;

// ------------------------------------------------------------------- сеть

pub fn network(
    mut net: ResMut<Net>,
    mut game: ResMut<Game>,
    mut ui: ResMut<Ui>,
    mut sounds: ResMut<Sounds>,
    mut save: ResMut<Save>,
    time: Res<Time>,
) {
    for e in net.poll() {
        match e {
            NetEvent::DoorOpen => {
                net.status = "Дверь открыта, ждём гостя".into();
                ui.refresh();
            }
            NetEvent::Connected => {
                net.connected = true;
                sounds.play(Snd::Hello);
                if net.role == Role::Host {
                    net.status = "Гость уже здесь!".into();
                    ui.toast("К тебе пришли в гости!");
                    game.pair = false;
                    game.remote.clear();
                    game.remote_last = Input::default();
                    game.send_world(&net);
                    net.send(&Msg::Pause(game.paused));
                } else {
                    net.status = "Мы в гостях!".into();
                    game.leave(&net);
                    game.id = LevelId::Visit;
                    game.lobby = true;
                    game.host_paused = false;
                    ui.go(Screen::Game);
                    // Код сработал — запомним его, чтобы в следующий раз хватило одной кнопки.
                    save.set_changed();
                }
                ui.refresh();
            }
            NetEvent::Message(m) => match (net.role, m) {
                (Role::Guest, Msg::World { theme: classic::THEME, name, bytes }) => {
                    if let Some(w) = Live::from_bytes(&bytes) {
                        if game.live.is_none() {
                            // Полоске нужны значки этого режима.
                            ui.refresh();
                        }
                        game.live = Some(LiveGame::new(w));
                        (game.world, game.name, game.theme) = (None, name, 0);
                        (game.lobby, game.ended) = (false, 0.0);
                        game.queue.clear();
                    }
                }
                (Role::Guest, Msg::World { theme, name, bytes }) => {
                    if let Some(w) = World::from_bytes(&bytes) {
                        if game.name != name || game.world.is_none() {
                            game.hint_time = HINT_SECS;
                        }
                        if game.live.is_some() {
                            ui.refresh();
                        }
                        game.world = Some(w);
                        game.live = None;
                        game.name = name;
                        game.theme = theme as usize % campaign::CHAPTERS.len();
                        game.lobby = false;
                        game.ended = 0.0;
                        game.queue.clear();
                    }
                }
                (Role::Guest, Msg::Tick { a, b, sum }) => game.queue.push_back((a, b, sum)),
                (Role::Guest, Msg::Lobby) => {
                    (game.world, game.live) = (None, None);
                    game.lobby = true;
                    game.queue.clear();
                }
                (Role::Guest, Msg::Pause(p)) => game.host_paused = p,
                (Role::Host, Msg::Keys(i)) => {
                    game.remote.push_back(i);
                    if game.remote.len() > 5 {
                        game.remote.pop_front();
                    }
                }
                (Role::Host, Msg::Resync) => game.send_world(&net),
                (_, Msg::Ping { x, y }) => {
                    let who = (net.role == Role::Host) as usize;
                    game.pings.push((Vec2::new(x as f32 + 0.5, y as f32 + 0.5), 0.0, who));
                    sounds.play(Snd::Emote);
                }
                _ => {}
            },
            NetEvent::Lost(s) => {
                net.connected = false;
                sounds.play(Snd::Bye);
                ui.toast(&s);
                net.status = s;
                if net.role == Role::Guest {
                    net.role = Role::Off;
                    game.leave(&net);
                    game.id = LevelId::Campaign(0);
                    ui.go(Screen::Coop);
                }
                ui.refresh();
            }
            NetEvent::Failed(s) => {
                net.connected = false;
                net.role = Role::Off;
                net.status = s;
                game.retry = 0.0;
                ui.refresh();
            }
        }
    }
    // Интернет мог пропасть на минутку — дверь откроется сама, маме ничего нажимать не нужно.
    if save.door_open && net.role == Role::Off {
        game.retry += time.delta_secs();
        if game.retry > 45.0 {
            game.retry = 0.0;
            net.host();
        }
    }
}

// ------------------------------------------------------------------- тики

pub fn simulate(
    time: Res<Time>,
    mut game: ResMut<Game>,
    mut ui: ResMut<Ui>,
    mut sounds: ResMut<Sounds>,
    mut fx: ResMut<Fx>,
    mut save: ResMut<Save>,
    net: Res<Net>,
) {
    let ready = game.daily.as_ref().and_then(|d| d.lock().ok().and_then(|r| r.try_recv().ok()));
    if let Some(level) = ready {
        game.daily = None;
        // Пока барсуки копали, могли уже начать другой уровень: не выдёргиваем из него.
        if ui.screen != Screen::Game {
            game.start(LevelId::Daily(save::today()), level, &net);
            ui.go(Screen::Game);
        }
    }
    let dt = time.delta_secs().min(0.1);
    for p in &mut game.pings {
        p.1 += dt;
    }
    game.pings.retain(|p| p.1 < 3.0);
    if ui.screen != Screen::Game || !game.active() {
        // Гость стучит клавишами и в лобби, чтобы мама видела: связь жива.
        return;
    }
    let guest = game.is_guest();
    if (game.paused && !guest) || (guest && game.host_paused) {
        return;
    }
    game.hint_time += dt;
    let speed = if guest { 100 } else { save.speed };
    let hz = if game.live.is_some() { classic::HZ } else { TICK_HZ as f32 };
    let tick = 100.0 / (hz * speed as f32);
    game.acc += dt;
    while game.acc >= tick {
        game.acc -= tick;
        if guest {
            guest_tick(&mut game, &net, save.badger_mode, &mut sounds, &mut fx);
        } else {
            host_tick(&mut game, &net, save.badger_mode, &mut sounds, &mut fx);
        }
    }
    game.alpha = (game.acc / tick).clamp(0.0, 1.0);

    let Some(won) = game.outcome() else { return };
    let before = game.ended;
    game.ended += dt;
    if guest {
        return;
    }
    if won && game.reward.is_none() {
        give_reward(&mut game, &mut save);
    }
    if before < 1.3 && game.ended >= 1.3 {
        ui.show(if won { Overlay::Won } else { Overlay::Lost });
    }
}

fn give_reward(game: &mut Game, save: &mut Save) {
    if let (Some(l), LevelId::Live(_, n)) = (&game.live, game.id) {
        let ticks = l.w.tick;
        let best = save.live.entry(game.live_file.clone()).or_default().entry(n).or_insert(u32::MAX);
        let record = *best != u32::MAX && ticks < *best;
        *best = ticks.min(*best);
        game.reward = Some(Reward { stars: save::DONE, ticks: live_time(ticks), record });
        return;
    }
    let Some(w) = &game.world else { return };
    let mut stars = save::DONE;
    if w.got >= w.total {
        stars |= save::ALL;
    }
    if w.gift || !w.has_gift {
        stars |= save::GIFT;
    }
    let ticks = w.tick;
    let mut record = false;
    match game.id {
        LevelId::Campaign(n) => {
            record = save.best[n] != 0 && ticks < save.best[n];
            if save.best[n] == 0 || record {
                save.best[n] = ticks;
            }
            save.stars[n] |= stars;
        }
        LevelId::Daily(day) if save.daily_day != day => {
            save.daily_day = day;
            save.daily_total += 1;
        }
        _ => {}
    }
    game.reward = Some(Reward { stars, ticks, record });
}

fn host_tick(game: &mut Game, net: &Net, badger: bool, sounds: &mut Sounds, fx: &mut Fx) {
    let mut a = game.pads[0].input();
    if let Some(auto) = &mut game.autoplay {
        a = auto.pop_front().unwrap_or_default();
    }
    let mut b = if net.connected {
        if let Some(i) = game.remote.pop_front() {
            game.remote_last = i;
        } else {
            // Повторяем только направление: разовые действия не должны удвоиться.
            game.remote_last = Input(game.remote_last.0 & 0x1f);
        }
        Input(game.remote_last.0 & 0x79f)
    } else if game.pair {
        game.pads[1].input()
    } else {
        Input::default()
    };
    let want = net.connected || game.pair;
    if let Some(l) = &mut game.live {
        b = b.join(want);
        for (p, pad) in game.pads.iter_mut().enumerate() {
            if !l.busy(p) {
                pad.latch = None;
            }
            pad.once = Input::default();
        }
        l.step(a, b);
        let sum = if l.w.tick % 33 == 0 { l.w.checksum().max(1) } else { 0 };
        net.send(&Msg::Tick { a, b, sum });
        if l.w.status == GameStatus::Playing && l.w.tick % 20 == 1 {
            game.history.push_back((l.w.tick, l.w.to_bytes()));
            if game.history.len() > 600 {
                game.history.pop_front();
            }
        }
        classic::react(l, 0, [a, b], badger, sounds, fx);
        return;
    }
    let Some(w) = &mut game.world else { return };
    b = b.join(want && !w.players[1].joined).leave(!want && w.players[1].joined);

    // Тычок в стрелку считается сыгранным, когда игрок был свободен и увидел его.
    for (p, pad) in game.pads.iter_mut().enumerate() {
        if w.players[p].left <= 1 {
            pad.latch = None;
        }
        pad.once = Input::default();
    }
    w.step([a, b]);
    let sum = if w.tick % TICK_HZ == 0 { w.checksum().max(1) } else { 0 };
    net.send(&Msg::Tick { a, b, sum });
    if w.status == Status::Playing && w.tick % 20 == 1 {
        game.history.push_back((w.tick, w.to_bytes()));
        if game.history.len() > 600 {
            game.history.pop_front();
        }
    }
    react(w, 0, badger, sounds, fx);
}

fn guest_tick(game: &mut Game, net: &Net, badger: bool, sounds: &mut Sounds, fx: &mut Fx) {
    net.send(&Msg::Keys(game.pads[0].input()));
    game.pads[0].once = Input::default();
    // Отстали от хозяина — догоняем чуть быстрее, без рывка.
    let n = match game.queue.len() {
        0 => 0,
        1..=4 => 1,
        5..=12 => 2,
        _ => game.queue.len() - 4,
    };
    for _ in 0..n {
        let Some((a, b, sum)) = game.queue.pop_front() else { return };
        if let Some(l) = &mut game.live {
            l.step(a, b);
            if sum != 0 && sum != l.w.checksum().max(1) {
                game.resyncs += 1;
                net.send(&Msg::Resync);
            }
            classic::react(l, 1, [a, b], badger, sounds, fx);
            continue;
        }
        let Some(w) = &mut game.world else { return };
        w.step([a, b]);
        if sum != 0 && sum != w.checksum().max(1) {
            net.send(&Msg::Resync);
        }
        react(w, 1, badger, sounds, fx);
    }
}

/// Событие мира → звук и искры.
fn react(w: &World, me: usize, badger: bool, sounds: &mut Sounds, fx: &mut Fx) {
    let pl = &w.players[me];
    let ear = Vec2::new(pl.x as f32, pl.y as f32);
    let far = |x: i32, y: i32| {
        let d = (Vec2::new(x as f32, y as f32) - ear).length();
        (1.15 - d / 22.0).clamp(0.12, 1.0)
    };
    let wp = |sounds: &mut Sounds, name: &str, own: Snd, vol: f32, pitch: f32| {
        if badger {
            sounds.play_at(own, vol, pitch);
        } else {
            sounds.named(name, own, vol);
        }
    };
    for e in &w.events {
        fx.event(e, w);
        let wobble = 0.94 + 0.03 * (w.tick % 5) as f32;
        match *e {
            Event::Step { .. } => {
                if badger {
                    sounds.play_at(Snd::Step, 0.35, wobble);
                }
            }
            Event::Dig { x, y } => wp(sounds, "mnamna", Snd::Dig, 0.7 * far(x, y), wobble),
            Event::Mandarin { .. } => {
                let up = w.got as f32 / w.need.max(1) as f32;
                wp(sounds, "brink", Snd::Mandarin, 0.95, 0.9 + 0.25 * up.min(1.0));
            }
            Event::Gift { .. } => wp(sounds, "finish2", Snd::Gift, 0.9, 1.0),
            Event::Key { .. } | Event::Cracker { .. } => wp(sounds, "dik", Snd::Key, 0.9, 1.0),
            Event::Door { .. } => sounds.play(Snd::Door),
            Event::CrackerLit { x, y } => sounds.play_at(Snd::Fuse, far(x, y), 1.0),
            Event::Push { .. } => wp(sounds, "push", Snd::Push, 0.85, wobble),
            Event::Land { x, y } => wp(sounds, "kan", Snd::Land, 0.85 * far(x, y), wobble),
            Event::SoftLand { x, y } => wp(sounds, "fiit", Snd::Soft, 0.65 * far(x, y), wobble),
            Event::Blast { x, y, sweet } => wp(sounds, if sweet { "priz" } else { "explos" }, if sweet { Snd::Sweet } else { Snd::Blast }, far(x, y), 1.0),
            Event::Pop { x, y } => wp(sounds, "bag", Snd::Pop, far(x, y), 1.0),
            Event::HoleIn { .. } => wp(sounds, "truba", Snd::Hole, 0.85, 1.0),
            Event::Plate { down, .. } => sounds.play(if down { Snd::PlateDown } else { Snd::PlateUp }),
            Event::ExitOpen { .. } => sounds.play(Snd::ExitOpen),
            Event::Snowball { hit, .. } => {
                sounds.play(Snd::Throw);
                if hit {
                    sounds.play_at(Snd::Splat, 1.0, 1.0);
                }
            }
            Event::Emote { code, .. } => sounds.play(if code == 5 { Snd::Firework } else { Snd::Emote }),
            Event::Joined { .. } => sounds.play(Snd::Hello),
            Event::Left { .. } => sounds.play(Snd::Bye),
            Event::Poof { .. } => sounds.play(Snd::Splat),
            Event::NeedMore | Event::WaitForMum => sounds.play(Snd::Nope),
            Event::Won => wp(sounds, "finish1", Snd::Win, 1.0, 1.0),
            Event::Lost => wp(sounds, "dead", Snd::Lose, 0.8, 1.0),
        }
    }
}
