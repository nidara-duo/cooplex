//! Экраны: меню, уровни, гости, настройки, письмо, полоска со счётом, итоги.

use crate::art::Art;
use crate::audio::{Snd, Sounds};
use crate::campaign::{self, CHAPTERS};
use crate::classic::{self, Pack};
use crate::game::{custom_dir, Game, LevelId, HINT_SECS};
use crate::net::{clean_code, Msg, Net, Role};
use crate::save::{self, Save, ALL, DONE, GIFT, LEVELS};
use crate::view::Fx;
use bevy::clipboard::Clipboard;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{FontSize, FontWeight};
use bevy::ui::UiGlobalTransform;
use bevy::window::{CursorOptions, MonitorSelection, WindowMode};
use cooplex_core::{Status, TICK_HZ};
use std::cell::RefCell;
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Menu,
    Levels,
    /// Наборы и уровни из своей копии WinPlex.
    Live,
    Coop,
    Custom,
    Settings,
    Help,
    Letter,
    Game,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Pause,
    Won,
    Lost,
}

/// Всё, что можно нажать.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Go {
    To(Screen),
    Continue,
    Chapter(usize),
    Play(usize),
    LiveContinue,
    LiveSet(i32),
    LivePage(i32),
    LivePlay(usize),
    LiveFolder,
    Custom(usize),
    Daily,
    Quit,
    Resume,
    Restart,
    Rewind,
    Next,
    Leave,
    Speed(i32),
    Zoom(i32),
    Music(i32),
    Sound(i32),
    Fullscreen,
    BadgerMode,
    Door,
    CopyCode,
    PasteCode,
    Visit,
    Folder,
    Locked,
}

#[derive(Resource)]
pub struct Ui {
    pub screen: Screen,
    pub overlay: Overlay,
    dirty: bool,
    focus: usize,
    pub chapter: usize,
    /// Открытый набор WinPlex и страница его уровней.
    pub set: usize,
    pub page: usize,
    toast: Option<(String, f32)>,
    clicks: Vec<Go>,
    letter: String,
    greeted: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            screen: Screen::Menu,
            overlay: Overlay::None,
            dirty: true,
            focus: 0,
            chapter: 0,
            set: 0,
            page: 0,
            toast: None,
            clicks: Vec::new(),
            letter: load_letter(),
            greeted: false,
        }
    }
}

impl Ui {
    pub fn go(&mut self, s: Screen) {
        self.screen = s;
        self.overlay = Overlay::None;
        self.focus = 0;
        self.dirty = true;
    }
    pub fn show(&mut self, o: Overlay) {
        self.overlay = o;
        self.focus = 0;
        self.dirty = true;
    }
    pub fn refresh(&mut self) {
        self.dirty = true;
    }
    pub fn toast(&mut self, s: &str) {
        self.toast = Some((s.to_string(), 5.0));
    }
}

/// Уровней WinPlex на одной странице.
const PAGE: usize = 24;

/// С какого уровня WinPlex продолжить: где остановились, а если он уже пройден — следующий непройденный.
fn live_next(pack: &Pack, save: &Save) -> Option<(usize, usize)> {
    let (set, n) = match &save.live_at {
        Some((f, n)) => (pack.collections.iter().position(|c| c.file == *f).unwrap_or(0), *n),
        None => (0, 0),
    };
    let c = pack.collections.get(set)?;
    let done = save.live.get(&c.file);
    let fresh = |n: &usize| done.is_none_or(|d| !d.contains_key(n));
    let last = c.levels.len().checked_sub(1)?;
    Some((set, (n..=last).find(fresh).or_else(|| (0..=last).find(fresh)).unwrap_or(n.min(last))))
}

fn live_start(game: &mut Game, ui: &mut Ui, save: &mut Save, net: &Net, pack: &Pack, set: usize, n: usize) {
    let Some((c, level)) = pack.collections.get(set).and_then(|c| Some((c, c.levels.get(n)?))) else { return };
    if level.find_murphy().is_none() {
        ui.toast("В этом уровне нет стартовой клетки — он испорчен в самом наборе");
        return;
    }
    save.live_at = Some((c.file.clone(), n));
    game.start_live(&c.file, set, n, level, net);
    ui.go(Screen::Game);
}

const LETTER: &str = include_str!("../assets/письмо.txt");

/// Письмо можно переписать: положите рядом с игрой файл «письмо.txt».
fn load_letter() -> String {
    let near = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("письмо.txt")));
    let own = near.and_then(|p| std::fs::read_to_string(p).ok());
    let text = own.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| LETTER.to_string());
    text.trim_start_matches('\u{feff}').replace("\r\n", "\n").trim().to_string()
}

// ------------------------------------------------------------- кирпичики

const PANEL: Color = Color::srgba(0.055, 0.075, 0.16, 0.9);
const CREAM: Color = Color::srgb(1.0, 0.96, 0.88);
const MUTED: Color = Color::srgb(0.68, 0.74, 0.88);
const ORANGE: Color = Color::srgb(1.0, 0.64, 0.2);

#[derive(Component)]
pub struct Root;
#[derive(Component)]
pub struct Order(usize);
/// Обычный цвет кнопки: к нему она возвращается, когда с неё уходит мышь.
#[derive(Component)]
pub struct Skin(Color);

type Kids<'a> = ChildSpawnerCommands<'a>;

struct Kit<'a> {
    art: &'a Art,
    n: Cell<usize>,
}

impl Kit<'_> {
    fn font(&self, size: f32, weight: u16) -> TextFont {
        TextFont {
            font: self.art.font.clone().into(),
            font_size: FontSize::Px(size),
            weight: FontWeight(weight),
            ..default()
        }
    }
    fn text(&self, p: &mut Kids, s: impl Into<String>, size: f32, color: Color) {
        p.spawn((Text::new(s), self.font(size, 700), TextColor(color)));
    }
    fn title(&self, p: &mut Kids, s: &str) {
        p.spawn((
            Text::new(s),
            self.font(46.0, 900),
            TextColor(CREAM),
            TextShadow { offset: Vec2::splat(3.0), color: Color::srgba(0.0, 0.0, 0.1, 0.6) },
            Node { margin: UiRect::bottom(px(10)), ..default() },
        ));
    }
    fn icon(&self, p: &mut Kids, id: usize, size: f32) {
        p.spawn((
            ImageNode::new(self.art.atlas.clone()).with_rect(Art::rect(id)),
            Node { width: px(size), height: px(size), flex_shrink: 0.0, ..default() },
        ));
    }
    fn wp_icon(&self, p: &mut Kids, name: &str, size: f32) {
        if let Some((image, rect)) = self.art.winplex.icon(name) {
            p.spawn((
                ImageNode::new(image).with_rect(rect),
                Node { width: px(size), height: px(size), flex_shrink: 0.0, ..default() },
                Pickable::IGNORE,
            ));
        }
    }
    fn button(&self, p: &mut Kids, label: &str, go: Go, width: f32) {
        self.fancy(p, label, go, width, Color::srgba(0.15, 0.2, 0.38, 0.94));
    }
    fn fancy(&self, p: &mut Kids, label: &str, go: Go, width: f32, color: Color) {
        let n = self.n.get();
        self.n.set(n + 1);
        p.spawn((
            Node {
                width: px(width),
                height: px(52),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(3)),
                border_radius: BorderRadius::all(px(18)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(color),
            BorderColor::all(Color::NONE),
            Skin(color),
            Order(n),
            Hovered::default(),
            go,
        ))
        .with_children(|p| {
            // Длинная надпись чуть уменьшается, но не переносится.
            let size = ((width - 24.0) / (label.chars().count() as f32 * 0.6)).min(23.0);
            p.spawn((Text::new(label), self.font(size, 800), TextColor(CREAM), TextLayout::no_wrap(), Pickable::IGNORE));
        });
    }
    fn row(&self, p: &mut Kids, gap: f32, f: impl FnOnce(&mut Kids)) {
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(gap), ..default() }).with_children(f);
    }
}

fn panel(width: f32) -> impl Bundle {
    (
        Node {
            width: px(width),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(12),
            padding: UiRect::all(px(30)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(28)),
            ..default()
        },
        BackgroundColor(PANEL),
        BorderColor::all(Color::srgba(1.0, 0.85, 0.6, 0.22)),
    )
}

fn full(justify: JustifyContent, align: AlignItems) -> Node {
    Node {
        width: percent(100),
        height: percent(100),
        position_type: PositionType::Absolute,
        flex_direction: FlexDirection::Column,
        justify_content: justify,
        align_items: align,
        ..default()
    }
}

pub fn clock(ticks: u32) -> String {
    let s = ticks / TICK_HZ;
    format!("{}:{:02}", s / 60, s % 60)
}

// ---------------------------------------------------------------- экраны

#[allow(clippy::too_many_arguments)]
pub fn build(
    mut commands: Commands,
    mut ui: ResMut<Ui>,
    art: Res<Art>,
    save: Res<Save>,
    pack: Res<Pack>,
    game: Res<Game>,
    net: Res<Net>,
    old: Query<Entity, With<Root>>,
) {
    if !ui.dirty {
        return;
    }
    ui.dirty = false;
    for e in &old {
        commands.entity(e).despawn();
    }
    let kit = Kit { art: &art, n: Cell::new(0) };
    let k = &kit;
    let center = full(JustifyContent::Center, AlignItems::Center);
    match ui.screen {
        Screen::Menu => {
            let badger = save.badger_mode;
            let orange = Color::srgb(0.86, 0.42, 0.1);
            let teal = Color::srgb(0.12, 0.52, 0.55);
            let blue = Color::srgba(0.14, 0.22, 0.36, 0.94);
            let accent = if badger { orange } else { Color::srgb(0.10, 0.58, 0.34) };
            commands
                .spawn((Root, Node { padding: UiRect::left(px(64)), row_gap: px(9), ..full(JustifyContent::Center, AlignItems::Start) }))
                .with_children(|p| {
                    p.spawn((
                        Text::new(if badger { "Cooplex\nна двоих" } else { "WinPlex\nна двоих" }),
                        k.font(76.0, 1000),
                        LineHeightTight::get(),
                        TextColor(CREAM),
                        TextShadow { offset: Vec2::splat(5.0), color: Color::srgba(0.02, 0.03, 0.12, 0.75) },
                        Node { margin: UiRect::bottom(px(12)), ..default() },
                    ));
                    let own = !pack.collections.is_empty();
                    if own {
                        k.fancy(p, "Продолжить WinPlex", Go::LiveContinue, 330.0, if badger { orange } else { accent });
                    }
                    k.fancy(p, if own { "Уровни WinPlex" } else { "WinPlex" }, Go::To(Screen::Live), 330.0, blue);
                    let done = save.done();
                    let play = if done == 0 {
                        "Играть".into()
                    } else if done == LEVELS {
                        "Играть ещё".into()
                    } else {
                        format!("Продолжить  ·  {done} из {LEVELS}")
                    };
                    let campaign_label = if badger {
                        format!("Барсуки:  {}", play.to_lowercase())
                    } else if done == 0 {
                        format!("Новые уровни  ·  0 из {LEVELS}")
                    } else {
                        format!("Новые уровни  ·  {done} из {LEVELS}")
                    };
                    k.fancy(p, &campaign_label, Go::Continue, 330.0, if own { blue } else { orange });
                    k.row(p, 10.0, |p| {
                        k.fancy(p, if badger { "Все уровни" } else { "Все 50 уровней" }, Go::To(Screen::Levels), 160.0, blue);
                        k.fancy(p, if save.daily_day == save::today() { "День пройден" } else { "Уровень дня" }, Go::Daily, 160.0, blue);
                    });
                    k.fancy(p, "Играть вдвоём", Go::To(Screen::Coop), 330.0, teal);
                    k.row(p, 10.0, |p| {
                        k.fancy(p, "Свои уровни", Go::To(Screen::Custom), 160.0, blue);
                        k.fancy(p, "Письмо", Go::To(Screen::Letter), 160.0, blue);
                    });
                    k.row(p, 10.0, |p| {
                        k.fancy(p, "Настройки", Go::To(Screen::Settings), 160.0, blue);
                        k.fancy(p, "Как играть", Go::To(Screen::Help), 160.0, blue);
                    });
                    k.fancy(p, "Выход", Go::Quit, 330.0, blue);
                    if net.role == Role::Host {
                        k.text(p, net.status.clone(), 18.0, MUTED);
                    }
                });
            // Пасхалка «Режим барсука» — аккуратная кнопка в правом нижнем углу меню.
            let n = k.n.get();
            k.n.set(n + 1);
            let pill_color = Color::srgba(0.06, 0.09, 0.17, 0.78);
            commands
                .spawn((
                    Root,
                    Node {
                        position_type: PositionType::Absolute,
                        right: px(22),
                        bottom: px(18),
                        height: px(44),
                        padding: UiRect::axes(px(14), px(4)),
                        column_gap: px(8),
                        align_items: AlignItems::Center,
                        border: UiRect::all(px(2)),
                        border_radius: BorderRadius::all(px(22)),
                        ..default()
                    },
                    BackgroundColor(pill_color),
                    BorderColor::all(Color::NONE),
                    Skin(pill_color),
                    Order(n),
                    Hovered::default(),
                    Go::BadgerMode,
                ))
                .with_children(|p| {
                    if badger {
                        k.wp_icon(p, "p1_idle", 28.0);
                    } else {
                        p.spawn((
                            ImageNode::new(art.atlas.clone()).with_rect(Art::rect(art.ids.mum)),
                            Node { width: px(32), height: px(32), flex_shrink: 0.0, ..default() },
                            Pickable::IGNORE,
                        ));
                    }
                    p.spawn((
                        Text::new(if badger { "Вернуть WinPlex" } else { "Режим барсука" }),
                        k.font(17.0, 800),
                        TextColor(MUTED),
                        TextLayout::no_wrap(),
                        Pickable::IGNORE,
                    ));
                });
        }
        Screen::Levels => {
            let badger = save.badger_mode;
            commands.spawn((Root, center)).with_children(|p| {
                p.spawn(panel(1120.0)).with_children(|p| {
                    k.row(p, 8.0, |p| {
                        for (i, c) in CHAPTERS.iter().enumerate() {
                            let color = if i == ui.chapter { Color::srgb(0.86, 0.42, 0.1) } else { Color::srgba(0.15, 0.2, 0.38, 0.94) };
                            k.fancy(p, if badger { c.name } else { c.wp_name }, Go::Chapter(i), 205.0, color);
                        }
                    });
                    k.text(p, if badger { CHAPTERS[ui.chapter].about } else { CHAPTERS[ui.chapter].wp_about }, 22.0, MUTED);
                    for r in 0..2 {
                        k.row(p, 14.0, |p| {
                            for i in 0..5 {
                                card(k, p, ui.chapter * 10 + r * 5 + i, &save);
                            }
                        });
                    }
                    k.text(
                        p,
                        if badger {
                            "Звёзды: уровень пройден, собраны все мандарины, найден подарок"
                        } else {
                            "Звёзды: уровень пройден, собраны все инфотроны, найден золотой бонус"
                        },
                        18.0,
                        MUTED,
                    );
                    k.button(p, "Назад", Go::To(Screen::Menu), 240.0);
                });
            });
        }
        Screen::Live => {
            commands.spawn((Root, center)).with_children(|p| {
                p.spawn(panel(1120.0)).with_children(|p| {
                    let Some(c) = pack.collections.get(ui.set) else {
                        k.title(p, "WinPlex");
                        k.text(p, "Уровни, картинки и звуки игра берёт из вашей копии WinPlex.\nНажмите кнопку ниже: откроется папка. Положите в неё файлы WinPlex\n(папки Levels, media, Wav и программу) и запустите игру заново.", 22.0, MUTED);
                        k.row(p, 12.0, |p| {
                            k.button(p, "Открыть папку", Go::LiveFolder, 260.0);
                            k.button(p, "Назад", Go::To(Screen::Menu), 200.0);
                        });
                        return;
                    };
                    let done = save.live.get(&c.file);
                    let pages = c.levels.len().div_ceil(PAGE).max(1);
                    let middle = |p: &mut Kids, width: f32, s: String, size: f32| {
                        p.spawn(Node { width: px(width), justify_content: JustifyContent::Center, ..default() }).with_children(|p| k.text(p, s, size, CREAM));
                    };
                    k.row(p, 14.0, |p| {
                        k.button(p, "‹", Go::LiveSet(-1), 64.0);
                        middle(p, 640.0, format!("{}  ·  пройдено {} из {}", c.title, done.map_or(0, |d| d.len()), c.levels.len()), 27.0);
                        k.button(p, "›", Go::LiveSet(1), 64.0);
                    });
                    for r in 0..PAGE / 3 {
                        k.row(p, 10.0, |p| {
                            for i in 0..3 {
                                // Номера идут сверху вниз, как в списке.
                                let n = ui.page * PAGE + i * (PAGE / 3) + r;
                                let Some(l) = c.levels.get(n) else {
                                    p.spawn(Node { width: px(346), height: px(52), ..default() });
                                    continue;
                                };
                                let ok = done.is_some_and(|d| d.contains_key(&n));
                                let color = if ok { Color::srgba(0.16, 0.36, 0.36, 0.95) } else { Color::srgba(0.15, 0.2, 0.38, 0.94) };
                                k.fancy(p, &format!("{:03}  {}", n + 1, l.title), Go::LivePlay(n), 346.0, color);
                            }
                        });
                    }
                    k.row(p, 14.0, |p| {
                        k.button(p, "‹", Go::LivePage(-1), 64.0);
                        middle(p, 260.0, format!("страница {} из {pages}", ui.page + 1), 22.0);
                        k.button(p, "›", Go::LivePage(1), 64.0);
                        k.button(p, "Назад", Go::To(Screen::Menu), 200.0);
                    });
                    k.text(p, "Пробел + стрелка — взять, не сходя с места. Подержать пробел — заложить красную дискету.", 18.0, MUTED);
                });
            });
        }
        Screen::Coop => {
            let badger = save.badger_mode;
            commands.spawn((Root, center)).with_children(|p| {
                p.spawn(panel(1080.0)).with_children(|p| {
                    k.title(p, "Играть вдвоём");
                    p.spawn(Node { column_gap: px(20), align_items: AlignItems::Stretch, ..default() }).with_children(|p| {
                        p.spawn(half()).with_children(|p| {
                            if badger { k.icon(p, art.ids.mum, 110.0); } else { k.wp_icon(p, "p1_idle", 96.0); }
                            k.text(p, "Позвать гостя к себе", 26.0, CREAM);
                            let open = net.role == Role::Host;
                            k.fancy(p, if open { "Закрыть дверь" } else { "Открыть дверь гостю" }, Go::Door, 380.0,
                                if open { Color::srgb(0.18, 0.5, 0.36) } else { Color::srgb(0.86, 0.42, 0.1) });
                            k.button(p, "Скопировать мой код", Go::CopyCode, 380.0);
                            k.text(p, "Код отправьте гостю один раз — он не меняется.\nИграйте как обычно: гость появится прямо\nна уровне. Дверь запомнится и в следующий\nраз откроется сама.", 18.0, MUTED);
                        });
                        p.spawn(half()).with_children(|p| {
                            if badger { k.icon(p, art.ids.son, 110.0); } else { k.wp_icon(p, "p2_idle", 96.0); }
                            k.text(p, "Пойти в гости", 26.0, CREAM);
                            k.fancy(p, "Постучаться", Go::Visit, 380.0, Color::srgb(0.12, 0.52, 0.55));
                            k.button(p, "Вставить код из буфера", Go::PasteCode, 380.0);
                            let code = if save.friend.is_empty() { "кода пока нет".into() } else { format!("код: {}…", &save.friend[..8.min(save.friend.len())]) };
                            k.text(p, code, 18.0, CREAM);
                            k.text(p, "В гостях: стрелки и пробел — как обычно,\nF — снежок (замораживает врагов),\n1–5 — эмоции и салют, мышка — «смотри сюда».", 18.0, MUTED);
                        });
                    });
                    k.text(p, if net.status.is_empty() { " ".to_string() } else { net.status.clone() }, 21.0, ORANGE);
                    k.text(p, "За одним компьютером: нажмите F2 прямо на уровне. Второй игрок — W A S D или геймпад.", 18.0, MUTED);
                    k.button(p, "Назад", Go::To(Screen::Menu), 240.0);
                });
            });
        }
        Screen::Custom => {
            commands.spawn((Root, center)).with_children(|p| {
                p.spawn(panel(900.0)).with_children(|p| {
                    k.title(p, "Свои уровни");
                    if game.custom.is_empty() {
                        k.text(p, "Уровень — это обычный текстовый файл. Нажмите кнопку ниже:\nоткроется папка с примером и списком значков.", 21.0, MUTED);
                    }
                    for (i, (file, level)) in game.custom.iter().enumerate().take(8) {
                        match level {
                            Ok(l) => k.button(p, &l.name, Go::Custom(i), 640.0),
                            Err(e) => k.text(p, format!("{file}: {e}"), 18.0, Color::srgb(1.0, 0.6, 0.55)),
                        }
                    }
                    k.row(p, 12.0, |p| {
                        k.button(p, "Открыть папку", Go::Folder, 260.0);
                        k.button(p, "Назад", Go::To(Screen::Menu), 200.0);
                    });
                });
            });
        }
        Screen::Settings => {
            commands.spawn((Root, center)).with_children(|p| {
                p.spawn(panel(760.0)).with_children(|p| {
                    k.title(p, "Настройки");
                    let mut line = |name: &str, value: String, f: fn(i32) -> Go| {
                        k.row(p, 14.0, |p| {
                            p.spawn(Node { width: px(290), ..default() }).with_children(|p| k.text(p, name, 23.0, CREAM));
                            k.button(p, "−", f(-1), 64.0);
                            p.spawn(Node { width: px(150), justify_content: JustifyContent::Center, ..default() })
                                .with_children(|p| k.text(p, value, 23.0, ORANGE));
                            k.button(p, "+", f(1), 64.0);
                        });
                    };
                    line("Скорость игры", format!("{}%", save.speed), Go::Speed);
                    line("Размер картинки", format!("{}%", 1100 / save.zoom), Go::Zoom);
                    line("Музыка", format!("{}%", save.music), Go::Music);
                    line("Звуки", format!("{}%", save.sound), Go::Sound);
                    k.button(p, if save.fullscreen { "Во весь экран: да" } else { "Во весь экран: нет" }, Go::Fullscreen, 460.0);
                    k.button(
                        p,
                        if save.badger_mode { "Стиль: Режим барсука (пасхалка)" } else { "Стиль: Классический WinPlex HD" },
                        Go::BadgerMode,
                        460.0,
                    );
                    k.button(p, "Назад", Go::To(Screen::Menu), 240.0);
                });
            });
        }
        Screen::Help => {
            let badger = save.badger_mode;
            commands.spawn((Root, center)).with_children(|p| {
                p.spawn(panel(1180.0)).with_children(|p| {
                    k.title(p, "Как играть");
                    p.spawn(Node { column_gap: px(36), align_items: AlignItems::Start, ..default() }).with_children(|p| {
                        let column = || Node { flex_direction: FlexDirection::Column, row_gap: px(7), width: px(540), ..default() };
                        p.spawn(column()).with_children(|p| {
                            for (key, what) in [
                                ("Стрелки", if badger { "ходить и копать" } else { "ходить и есть зелёнку" }),
                                ("Пробел + стрелка", "взять / съесть клетку, не сходя с места"),
                                (if badger { "X" } else { "Пробел / X" }, if badger { "поджечь хлопушку перед собой" } else { "заложить красную дискету (подержать Пробел в WinPlex)" }),
                                ("Tab", "карта уровня (игра не останавливается)"),
                                ("Backspace", "отмотать на 3 секунды назад"),
                                ("R", "начать уровень заново"),
                                ("H", "показать подсказку"),
                                ("Esc", "пауза"),
                                ("F2", "второй игрок рядом (W A S D)"),
                                ("F", "бросить снежок (когда вас двое)"),
                                ("1 2 3 4 5", "эмоции, конфетти и салют"),
                                ("F11", "окно или весь экран"),
                            ] {
                                k.row(p, 10.0, |p| {
                                    p.spawn(Node { width: px(200), flex_shrink: 0.0, ..default() }).with_children(|p| k.text(p, key, 20.0, ORANGE));
                                    k.text(p, what, 19.0, CREAM);
                                });
                            }
                        });
                        p.spawn(column()).with_children(|p| {
                            if badger {
                                let i = &art.ids;
                                for (id, what) in [
                                    (i.mandarin, "Собери, сколько просят, — дверь откроется"),
                                    (i.rock, "Падает и катится. Толкается вбок"),
                                    (i.ice, "Скользкий: с него всё съезжает"),
                                    (i.log, "Бревно: берёт только хлопушка"),
                                    (i.thorn, "Колючка: не трогать! Боится валунов"),
                                    (i.spark, "Огонёк: под валуном станет мандаринами"),
                                    (i.balloon, "Шарик: летит вверх, можно толкать"),
                                    (i.hole, "Лаз: выведет к лазу того же цвета"),
                                    (i.plate, "Плита: держит решётку открытой"),
                                    (i.gift, "Подарок: найди — и он ляжет под ёлку"),
                                ] {
                                    k.row(p, 12.0, |p| {
                                        k.icon(p, id, 42.0);
                                        k.text(p, what, 19.0, CREAM);
                                    });
                                }
                            } else {
                                for (name, what) in [
                                    ("pom6", "Инфотрон: собери нужное число — откроется выход"),
                                    ("pom4", "Шар (Зонк): падает и скатывается, толкается вбок"),
                                    ("pom5", "База (зелёнка): проедается колобком"),
                                    ("pom3", "Выход: засветится глобусом, когда инфотроны собраны"),
                                    ("pomy", "Красная дискета: взрывает всё вокруг 3×3"),
                                    ("poma", "Сник-Снак: опасный враг! Боится падающих шаров"),
                                    ("pomj", "Электрон: при взрыве даёт 9 инфотронов"),
                                    ("pomg", "Порты: пропускают только в сторону синей стрелки"),
                                    ("pom7", "Микросхема RAM: скользкая опора, шары съезжают"),
                                    ("pomh", "Жёлтый блок / двери: ломается взрывом или ключом"),
                                ] {
                                    k.row(p, 12.0, |p| {
                                        k.wp_icon(p, name, 40.0);
                                        k.text(p, what, 19.0, CREAM);
                                    });
                                }
                            }
                        });
                    });
                    k.button(p, "Понятно", Go::To(Screen::Menu), 240.0);
                });
            });
        }
        Screen::Letter => {
            let badger = save.badger_mode;
            commands.spawn((Root, center)).with_children(|p| {
                p.spawn((
                    Node {
                        width: px(860),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: px(20),
                        padding: UiRect::axes(px(64), px(44)),
                        border_radius: BorderRadius::all(px(14)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.99, 0.95, 0.86)),
                    BoxShadow::new(Color::srgba(0.0, 0.0, 0.05, 0.6), px(0), px(12), px(2), px(40)),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new(ui.letter.clone()),
                        TextFont { font: art.hand.clone().into(), font_size: FontSize::Px(37.0), weight: FontWeight(600), ..default() },
                        TextColor(Color::srgb(0.25, 0.17, 0.2)),
                    ));
                    k.row(p, 16.0, |p| {
                        if badger {
                            for id in [art.ids.mum, art.ids.heart, art.ids.son] {
                                k.icon(p, id, if id == art.ids.heart { 60.0 } else { 100.0 });
                            }
                        } else {
                            k.wp_icon(p, "p1_idle", 84.0);
                            k.icon(p, art.ids.heart, 56.0);
                            k.wp_icon(p, "p2_idle", 84.0);
                        }
                    });
                    k.fancy(p, "Играть!", Go::To(Screen::Menu), 240.0, Color::srgb(0.86, 0.42, 0.1));
                });
            });
        }
        Screen::Game => hud(&mut commands, k, &game, &save),
    }

    if ui.screen == Screen::Game && ui.overlay != Overlay::None {
        let badger = save.badger_mode;
        commands
            .spawn((Root, GlobalZIndex(10), full(JustifyContent::Center, AlignItems::Center), BackgroundColor(Color::srgba(0.02, 0.03, 0.08, 0.45))))
            .with_children(|p| {
                p.spawn(panel(560.0)).with_children(|p| match ui.overlay {
                    Overlay::Pause => {
                        k.title(p, if game.is_guest() { "В гостях" } else if badger { "Передышка" } else { "Пауза" });
                        k.fancy(p, "Играть дальше", Go::Resume, 400.0, Color::srgb(0.86, 0.42, 0.1));
                        if game.is_guest() {
                            k.button(p, "Уйти домой", Go::Leave, 400.0);
                        } else {
                            k.button(p, "Отмотать на 3 секунды", Go::Rewind, 400.0);
                            k.button(p, "Начать заново", Go::Restart, 400.0);
                            k.button(p, "К уровням", Go::Leave, 400.0);
                        }
                    }
                    Overlay::Lost => {
                        k.title(p, if badger { "Ой, макушка!" } else { "Неудача!" });
                        k.text(
                            p,
                            if badger && game.live.is_none() {
                                "Ничего страшного, барсуки крепкие."
                            } else {
                                "Ничего страшного, попробуем ещё раз."
                            },
                            22.0,
                            MUTED,
                        );
                        k.fancy(p, "Отмотать на 3 секунды", Go::Rewind, 400.0, Color::srgb(0.86, 0.42, 0.1));
                        k.button(p, "Начать заново", Go::Restart, 400.0);
                        k.button(p, "К уровням", Go::Leave, 400.0);
                    }
                    _ => {
                        let r = game.reward.as_ref();
                        k.title(p, if badger { "Дома!" } else { "Уровень пройден!" });
                        let live = matches!(game.id, LevelId::Live(..));
                        k.row(p, 6.0, |p| {
                            for bit in if live { &[DONE][..] } else { &[DONE, ALL, GIFT] } {
                                let on = r.is_some_and(|r| r.stars & bit != 0);
                                k.icon(p, if on { art.ids.star } else { art.ids.staroff }, 92.0);
                            }
                        });
                        if let Some(r) = r {
                            let best = if r.record { "  ·  новый рекорд!" } else { "" };
                            k.text(p, format!("Время {}{best}", clock(r.ticks)), 23.0, CREAM);
                            let miss = if live {
                                "Отлично сыграно!"
                            } else if r.stars & GIFT == 0 {
                                if badger { "Где-то на уровне остался подарок" } else { "Где-то на уровне остался золотой бонус" }
                            } else if r.stars & ALL == 0 {
                                if badger { "Ещё одна звезда — за все мандарины" } else { "Ещё одна звезда — за все инфотроны" }
                            } else if badger {
                                "Собрано всё до последнего мандарина!"
                            } else {
                                "Собрано всё до последнего инфотрона!"
                            };
                            k.text(p, miss, 20.0, MUTED);
                        }
                        if live {
                            k.fancy(p, "Следующий уровень", Go::Next, 400.0, Color::srgb(0.86, 0.42, 0.1));
                        }
                        if let LevelId::Campaign(n) = game.id {
                            if n + 1 < LEVELS {
                                k.fancy(p, "Следующий уровень", Go::Next, 400.0, Color::srgb(0.86, 0.42, 0.1));
                            } else {
                                k.fancy(p, "Прочитать письмо", Go::To(Screen::Letter), 400.0, Color::srgb(0.86, 0.42, 0.1));
                            }
                        }
                        k.button(p, "Ещё раз", Go::Restart, 400.0);
                        k.button(p, "К уровням", Go::Leave, 400.0);
                    }
                });
            });
    }
}

/// Плотные строки для заголовка меню.
struct LineHeightTight;
impl LineHeightTight {
    fn get() -> bevy::text::LineHeight {
        bevy::text::LineHeight::RelativeToFont(0.92)
    }
}

fn half() -> impl Bundle {
    (
        Node {
            width: px(495),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(12),
            padding: UiRect::all(px(22)),
            border_radius: BorderRadius::all(px(22)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.12, 0.16, 0.31, 0.7)),
    )
}

fn card(k: &Kit, p: &mut Kids, n: usize, save: &Save) {
    let open = save.unlocked(n);
    let order = k.n.get();
    k.n.set(order + 1);
    let color = if !open {
        Color::srgba(0.09, 0.11, 0.2, 0.9)
    } else if save.stars[n] & DONE != 0 {
        Color::srgba(0.16, 0.36, 0.36, 0.95)
    } else {
        Color::srgba(0.2, 0.26, 0.48, 0.95)
    };
    p.spawn((
        Node {
            width: px(198),
            height: px(150),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            padding: UiRect::axes(px(8), px(8)),
            border: UiRect::all(px(3)),
            border_radius: BorderRadius::all(px(20)),
            ..default()
        },
        BackgroundColor(color),
        BorderColor::all(Color::NONE),
        Skin(color),
        Order(order),
        Hovered::default(),
        if open { Go::Play(n) } else { Go::Locked },
    ))
    .with_children(|p| {
        let c = if open { CREAM } else { Color::srgb(0.4, 0.45, 0.6) };
        p.spawn((Text::new(format!("{}", n + 1)), k.font(34.0, 900), TextColor(c), Pickable::IGNORE));
        p.spawn((
            Text::new(campaign::adapt_text(&campaign::level(n).name, save.badger_mode)),
            k.font(17.0, 700),
            TextColor(c),
            TextLayout::justify(Justify::Center),
            Pickable::IGNORE,
        ));
        p.spawn((Node { column_gap: px(2), ..default() }, Pickable::IGNORE)).with_children(|p| {
            for bit in [DONE, ALL, GIFT] {
                let id = if save.stars[n] & bit != 0 { k.art.ids.star } else { k.art.ids.staroff };
                p.spawn((
                    ImageNode::new(k.art.atlas.clone()).with_rect(Art::rect(id)),
                    Node { width: px(32), height: px(32), ..default() },
                    Pickable::IGNORE,
                ));
            }
        });
    });
}

// ------------------------------------------------------- полоска со счётом

#[derive(Component, Clone, Copy, PartialEq)]
pub enum Hud {
    Mandarins,
    Crackers,
    Red,
    Blue,
    Gift,
    Time,
    Name,
    Hint,
}

fn hud(commands: &mut Commands, k: &Kit, game: &Game, save: &Save) {
    let ids = &k.art.ids;
    let wp = &k.art.winplex;
    let badger = save.badger_mode;
    let own = RefCell::new(None);
    let chip = |p: &mut Kids, id: usize, h: Hud| {
        p.spawn((
            h,
            Node { align_items: AlignItems::Center, column_gap: px(6), ..default() },
        ))
        .with_children(|p| {
            match own.take() {
                Some((image, rect)) => {
                    p.spawn((ImageNode::new(image).with_rect(rect), Node { width: px(38), height: px(38), flex_shrink: 0.0, ..default() }));
                }
                None => k.icon(p, id, 46.0),
            }
            p.spawn((h, Text::new(""), k.font(26.0, 900), TextColor(CREAM)));
        });
    };
    commands
        .spawn((
            Root,
            Node {
                position_type: PositionType::Absolute,
                top: px(8),
                left: px(12),
                right: px(12),
                height: px(54),
                padding: UiRect::axes(px(18), px(0)),
                column_gap: px(22),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(20)),
                ..default()
            },
            GlobalZIndex(5),
            BackgroundColor(PANEL),
        ))
        .with_children(|p| {
            let pick = |name: &str| (!badger).then(|| wp.icon(name)).flatten();
            own.replace(pick("pom6"));
            chip(p, ids.mandarin, Hud::Mandarins);
            own.replace(pick("gift"));
            chip(p, ids.gift, Hud::Gift);
            own.replace(pick("pomy"));
            chip(p, ids.cracker, Hud::Crackers);
            own.replace(pick("key0"));
            chip(p, ids.key, Hud::Red);
            own.replace(pick("key1"));
            chip(p, ids.key + 2, Hud::Blue);
            p.spawn(Node { flex_grow: 1.0, ..default() });
            p.spawn((Hud::Name, Text::new(game.name.clone()), k.font(22.0, 800), TextColor(MUTED)));
            p.spawn((Hud::Time, Text::new("0:00"), k.font(24.0, 900), TextColor(CREAM)));
        });
    commands
        .spawn((
            Root,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(26),
                left: px(0),
                right: px(0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(5),
        ))
        .with_children(|p| {
            p.spawn((
                Hud::Hint,
                Node { padding: UiRect::axes(px(26), px(14)), border_radius: BorderRadius::all(px(22)), max_width: px(980), ..default() },
                BackgroundColor(PANEL),
            ))
            .with_children(|p| {
                p.spawn((Hud::Hint, Text::new(""), k.font(24.0, 800), TextColor(CREAM), TextLayout::justify(Justify::Center)));
            });
        });
}

pub fn update_hud(
    game: Res<Game>,
    ui: Res<Ui>,
    save: Res<Save>,
    mut texts: Query<(&Hud, &mut Text, &mut TextColor)>,
    mut boxes: Query<(&Hud, &mut Node), Without<Text>>,
) {
    if ui.screen != Screen::Game {
        return;
    }
    let hint = match (&game.world, &game.level) {
        _ if game.lobby => "Мама сейчас выбирает уровень — подождём…".to_string(),
        _ if game.host_paused && game.is_guest() => "Мама поставила паузу".to_string(),
        (Some(w), Some(l)) if w.status == Status::Playing && game.hint_time < HINT_SECS => campaign::adapt_text(&l.hint, save.badger_mode),
        _ => String::new(),
    };
    let Some(w) = game.score() else {
        for (h, mut n) in &mut boxes {
            n.display = if *h == Hud::Hint { Display::Flex } else { Display::None };
        }
        for (h, mut t, _) in &mut texts {
            t.set_if_neq(Text::new(if *h == Hud::Hint { hint.clone() } else { String::new() }));
        }
        return;
    };
    for (h, mut n) in &mut boxes {
        let show = match h {
            Hud::Crackers => w.crackers > 0,
            Hud::Red => w.keys[0] > 0,
            Hud::Blue => w.keys[1] > 0,
            Hud::Gift => w.gift,
            Hud::Hint => !hint.is_empty(),
            _ => true,
        };
        let d = if show { Display::Flex } else { Display::None };
        if n.display != d {
            n.display = d;
        }
    }
    for (h, mut t, mut c) in &mut texts {
        let s = match h {
            Hud::Mandarins => format!("{} / {}", w.got, w.need),
            Hud::Crackers => w.crackers.to_string(),
            Hud::Red => w.keys[0].to_string(),
            Hud::Blue => w.keys[1].to_string(),
            Hud::Gift => String::new(),
            Hud::Time => clock(game.reward.as_ref().map_or(w.ticks, |r| r.ticks)),
            Hud::Name => if game.live.is_some() { game.name.clone() } else { campaign::adapt_text(&game.name, save.badger_mode) },
            Hud::Hint => hint.clone(),
        };
        if t.0 != s {
            t.0 = s;
        }
        if *h == Hud::Mandarins {
            c.set_if_neq(TextColor(if w.open { Color::srgb(0.55, 0.95, 0.6) } else { CREAM }));
        }
    }
}

// ---------------------------------------------------------- всплывашка

#[derive(Component)]
pub struct ToastBox;
#[derive(Component)]
pub struct ToastText;

pub fn spawn_toast(mut commands: Commands, art: Res<Art>) {
    commands
        .spawn((
            ToastBox,
            Node { position_type: PositionType::Absolute, top: px(84), left: px(0), right: px(0), justify_content: JustifyContent::Center, ..default() },
            GlobalZIndex(20),
            Visibility::Hidden,
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((
                Node { padding: UiRect::axes(px(28), px(14)), border_radius: BorderRadius::all(px(24)), ..default() },
                BackgroundColor(Color::srgba(0.82, 0.38, 0.08, 0.96)),
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                p.spawn((
                    ToastText,
                    Text::new(""),
                    TextFont { font: art.font.clone().into(), font_size: FontSize::Px(25.0), weight: FontWeight(800), ..default() },
                    TextColor(CREAM),
                    Pickable::IGNORE,
                ));
            });
        });
}

pub fn toast(
    time: Res<Time>,
    mut ui: ResMut<Ui>,
    mut fx: ResMut<Fx>,
    mut sounds: ResMut<Sounds>,
    mut boxes: Query<&mut Visibility, With<ToastBox>>,
    mut texts: Query<&mut Text, With<ToastText>>,
) {
    // Ровно в полночь 1 января — поздравление, где бы мама ни была в игре.
    if !ui.greeted {
        let (year, month, day, hour, minute, _) = save::local_time();
        if (month, day, hour) == (1, 1, 0) && minute < 5 {
            ui.greeted = true;
            ui.toast = Some((format!("С Новым {year} годом, мама!"), 25.0));
            fx.fireworks = 40.0;
            sounds.play(Snd::Win);
        }
    }
    let dt = time.delta_secs();
    let show = if let Some((s, left)) = &mut ui.bypass_change_detection().toast {
        *left -= dt;
        for mut t in &mut texts {
            if t.0 != *s {
                t.0 = s.clone();
            }
        }
        *left > 0.0
    } else {
        false
    };
    for mut v in &mut boxes {
        v.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
}

// ------------------------------------------------------- мышь и клавиши

pub fn on_click(ev: On<PointerClick>, buttons: Query<&Go>, mut ui: ResMut<Ui>) {
    if let Ok(go) = buttons.get(ev.entity) {
        ui.clicks.push(*go);
    }
}

pub fn navigate(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut moved: MessageReader<CursorMoved>,
    pads: Query<&Gamepad>,
    mut ui: ResMut<Ui>,
    mut sounds: ResMut<Sounds>,
    mut buttons: Query<(&Order, &Go, &Hovered, &Skin, &UiGlobalTransform, &mut BackgroundColor, &mut BorderColor)>,
) {
    let pad = |b: GamepadButton| pads.iter().any(|g| g.just_pressed(b));
    // Мышь выбирает кнопку, только когда ею двигают: просто лежащая посреди экрана не мешает клавиатуре.
    if moved.read().count() > 0 {
        for (o, _, h, ..) in &buttons {
            if h.get() && ui.focus != o.0 {
                ui.focus = o.0;
            }
        }
    }
    let menu = ui.screen != Screen::Game || ui.overlay != Overlay::None;
    if menu {
        let dirs = [
            (KeyCode::ArrowUp, GamepadButton::DPadUp, Vec2::NEG_Y),
            (KeyCode::ArrowDown, GamepadButton::DPadDown, Vec2::Y),
            (KeyCode::ArrowLeft, GamepadButton::DPadLeft, Vec2::NEG_X),
            (KeyCode::ArrowRight, GamepadButton::DPadRight, Vec2::X),
        ];
        for (k, b, d) in dirs {
            if !keys.just_pressed(k) && !pad(b) {
                continue;
            }
            let from = buttons.iter().find(|q| q.0 .0 == ui.focus).map(|q| q.4.translation);
            let Some(from) = from else { continue };
            // Ближайшая кнопка в ту сторону, куда нажали.
            let next = buttons
                .iter()
                .filter_map(|q| {
                    let v = q.4.translation - from;
                    let along = v.dot(d);
                    (along > 4.0).then(|| (along + 2.5 * (v - d * along).length(), q.0 .0))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, n)) = next {
                ui.focus = n;
                sounds.play_at(Snd::Click, 0.5, 1.3);
            }
        }
        let enter = keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]);
        if (enter && !keys.pressed(KeyCode::AltLeft)) || pad(GamepadButton::South) {
            let go = buttons.iter().find(|q| q.0 .0 == ui.focus).map(|q| *q.1);
            ui.clicks.extend(go);
        }
        if keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::East) {
            match (ui.screen, ui.overlay) {
                (Screen::Game, Overlay::Pause) => ui.clicks.push(Go::Resume),
                (Screen::Game, _) => ui.clicks.push(Go::Leave),
                (Screen::Menu, _) => {}
                _ => ui.clicks.push(Go::To(Screen::Menu)),
            }
        }
        if ui.screen == Screen::Game && ui.overlay == Overlay::Lost {
            if keys.just_pressed(KeyCode::Backspace) {
                ui.clicks.push(Go::Rewind);
            }
            if keys.just_pressed(KeyCode::KeyR) {
                ui.clicks.push(Go::Restart);
            }
        }
        // Нажатие уже сработало в меню: игра под ним не должна принять его ещё раз.
        for k in [KeyCode::Escape, KeyCode::Backspace, KeyCode::KeyR] {
            keys.clear_just_pressed(k);
        }
    }
    for (o, _, h, skin, _, mut bg, mut border) in &mut buttons {
        let on = o.0 == ui.focus;
        let c = if h.get() || on { skin.0.mix(&Color::WHITE, 0.14) } else { skin.0 };
        bg.set_if_neq(BackgroundColor(c));
        border.set_if_neq(BorderColor::all(if on { Color::srgb(1.0, 0.86, 0.55) } else { Color::NONE }));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn act(
    mut ui: ResMut<Ui>,
    mut game: ResMut<Game>,
    mut save: ResMut<Save>,
    pack: Res<Pack>,
    mut net: ResMut<Net>,
    mut sounds: ResMut<Sounds>,
    fx: Res<Fx>,
    mut clipboard: ResMut<Clipboard>,
    mut window: Single<&mut Window>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut exit: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::F11) || (keys.pressed(KeyCode::AltLeft) && keys.just_pressed(KeyCode::Enter)) {
        ui.clicks.clear();
        ui.clicks.push(Go::Fullscreen);
    }
    if ui.screen == Screen::Coop && keys.pressed(KeyCode::ControlLeft) && keys.just_pressed(KeyCode::KeyV) {
        ui.clicks.push(Go::PasteCode);
    }
    // Щелчок мышью по полю вдвоём — метка «смотри сюда».
    if ui.screen == Screen::Game && ui.overlay == Overlay::None && net.connected && !game.map && mouse.just_pressed(MouseButton::Left) {
        if let Some(c) = window.cursor_position() {
            let p = fx.screen_to_cell(c, Vec2::new(window.width(), window.height())).floor();
            if game.inside(p.x as i32, p.y as i32) {
                net.send(&Msg::Ping { x: p.x as u8, y: p.y as u8 });
                let me = game.me();
                game.pings.push((p + 0.5, 0.0, me));
                sounds.play(Snd::Emote);
            }
        }
    }
    for go in std::mem::take(&mut ui.clicks) {
        if go != Go::Locked {
            sounds.play(Snd::Click);
        }
        match go {
            Go::To(s) => {
                if ui.screen == Screen::Game {
                    game.leave(&net);
                }
                if ui.screen == Screen::Letter {
                    save.letter_seen = true;
                }
                let next = (0..LEVELS).find(|n| save.stars[*n] & DONE == 0).unwrap_or(0);
                if s == Screen::Levels {
                    ui.chapter = next / 10;
                }
                if s == Screen::Custom {
                    game.scan_custom();
                }
                ui.go(s);
                if let (Screen::Live, Some((set, n))) = (s, live_next(&pack, &save)) {
                    show_live(&mut ui, set, n);
                }
                if s == Screen::Levels {
                    // Пять вкладок, потом карточки: сразу стоим на первом непройденном.
                    ui.focus = 5 + next % 10;
                }
            }
            Go::Continue => {
                let n = (0..LEVELS).find(|n| save.stars[*n] & DONE == 0).unwrap_or(0);
                game.start(LevelId::Campaign(n), campaign::level(n), &net);
                ui.go(Screen::Game);
            }
            Go::LiveContinue => {
                if let Some((set, n)) = live_next(&pack, &save) {
                    live_start(&mut game, &mut ui, &mut save, &net, &pack, set, n);
                    if !save.badger_mode {
                        sounds.named("scenemov", Snd::Click, 0.9);
                    }
                }
            }
            Go::LivePlay(n) => {
                let set = ui.set;
                live_start(&mut game, &mut ui, &mut save, &net, &pack, set, n);
                if !save.badger_mode {
                    sounds.named("scenemov", Snd::Click, 0.9);
                }
            }
            Go::LiveSet(d) => {
                let sets = pack.collections.len().max(1) as i32;
                ui.set = (ui.set as i32 + d).rem_euclid(sets) as usize;
                ui.page = 0;
                ui.dirty = true;
            }
            Go::LivePage(d) => {
                let pages = pack.collections.get(ui.set).map_or(1, |c| c.levels.len().div_ceil(PAGE).max(1)) as i32;
                ui.page = (ui.page as i32 + d).rem_euclid(pages) as usize;
                ui.dirty = true;
            }
            Go::LiveFolder => {
                let dir = classic::folder();
                let _ = std::fs::create_dir_all(&dir);
                #[cfg(windows)]
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
            Go::Chapter(c) => {
                ui.chapter = c;
                ui.dirty = true;
                ui.focus = c;
            }
            Go::Play(n) => {
                game.start(LevelId::Campaign(n), campaign::level(n), &net);
                ui.go(Screen::Game);
            }
            Go::Locked => {
                sounds.play(Snd::Nope);
                ui.toast("Сначала пройдите уровни поближе: открыты четыре следующих");
            }
            Go::Custom(i) => {
                if let Some((_, Ok(l))) = game.custom.get(i) {
                    let l = l.clone();
                    game.start(LevelId::Custom(i), l, &net);
                    ui.go(Screen::Game);
                }
            }
            Go::Daily => {
                if !game.drawing_daily() {
                    game.request_daily();
                    ui.toast("Барсуки копают свежий уровень…");
                }
            }
            Go::Quit => {
                exit.write(AppExit::Success);
            }
            Go::Resume => {
                game.paused = false;
                net.send(&Msg::Pause(false));
                ui.show(Overlay::None);
            }
            Go::Restart => {
                game.restart(&net);
                ui.show(Overlay::None);
            }
            Go::Rewind => {
                if game.rewind(&net) {
                    sounds.play(Snd::Rewind);
                }
                game.paused = false;
                ui.show(Overlay::None);
            }
            Go::Next if matches!(game.id, LevelId::Live(..)) => {
                if let (LevelId::Live(set, n), Some(c)) = (game.id, pack.collections.get(ui.set)) {
                    let next = (n + 1) % c.levels.len().max(1);
                    live_start(&mut game, &mut ui, &mut save, &net, &pack, set, next);
                }
            }
            Go::Next => {
                if let LevelId::Campaign(n) = game.id {
                    let n = (n + 1).min(LEVELS - 1);
                    game.start(LevelId::Campaign(n), campaign::level(n), &net);
                    ui.go(Screen::Game);
                }
            }
            Go::Leave => {
                let id = game.id;
                game.leave(&net);
                match id {
                    LevelId::Campaign(n) => {
                        ui.go(Screen::Levels);
                        ui.chapter = n / 10;
                        ui.focus = 5 + n % 10;
                    }
                    LevelId::Live(set, n) => {
                        ui.go(Screen::Live);
                        show_live(&mut ui, set, n);
                    }
                    LevelId::Custom(_) => ui.go(Screen::Custom),
                    LevelId::Daily(_) => ui.go(Screen::Menu),
                    LevelId::Visit => {
                        net.stop();
                        game.id = LevelId::Campaign(0);
                        ui.go(Screen::Coop);
                    }
                }
            }
            Go::Speed(d) => save.speed = (save.speed as i32 + d * 10).clamp(60, 140) as u32,
            // Крупнее картинка — меньше рядов на экране.
            Go::Zoom(d) => save.zoom = (save.zoom as i32 - d).clamp(7, 20) as u32,
            Go::Music(d) => save.music = (save.music as i32 + d * 10).clamp(0, 100) as u32,
            Go::Sound(d) => save.sound = (save.sound as i32 + d * 10).clamp(0, 100) as u32,
            Go::Fullscreen => {
                save.fullscreen = !save.fullscreen;
                window.mode = window_mode(save.fullscreen);
            }
            Go::BadgerMode => {
                save.badger_mode = !save.badger_mode;
                window.title = if save.badger_mode { "Cooplex на двоих".into() } else { "WinPlex HD — на двоих".into() };
                ui.toast(if save.badger_mode {
                    "Пасхалка: включён режим барсука!"
                } else {
                    "Возвращён классический WinPlex HD!"
                });
                let keep = ui.focus;
                ui.dirty = true;
                ui.focus = keep;
            }
            Go::Door => {
                save.door_open = net.role != Role::Host;
                if save.door_open { net.host() } else { net.stop() }
            }
            Go::CopyCode => {
                let ok = clipboard.set_text(net.code.clone()).is_ok();
                ui.toast(if ok { "Код скопирован. Отправьте его гостю" } else { "Буфер обмена занят, попробуйте ещё раз" });
            }
            Go::PasteCode => {
                let text = clipboard.fetch_text().poll_result().and_then(|r| r.ok()).unwrap_or_default();
                match clean_code(&text) {
                    Some(c) if c == net.code => ui.toast("Это ваш собственный код. Нужен код того, к кому идёте"),
                    Some(c) => {
                        save.friend = c;
                        ui.toast("Код запомнили. Теперь — «Постучаться»");
                    }
                    None => ui.toast("В буфере нет кода. Скопируйте его из сообщения целиком"),
                }
            }
            Go::Visit => {
                if save.friend.is_empty() {
                    ui.toast("Сначала вставьте код, который прислал хозяин");
                } else {
                    save.door_open = false;
                    net.join(&save.friend);
                }
            }
            Go::Folder => open_folder(),
        }
        if matches!(ui.screen, Screen::Settings | Screen::Coop | Screen::Custom) {
            let keep = ui.focus;
            ui.dirty = true;
            ui.focus = keep;
        }
    }
    let live = ui.screen == Screen::Game && game.live.is_some() && !pack.tunes.is_empty() && !save.badger_mode;
    sounds.hush = live;
    sounds.midi.set(live && save.music > 0, &pack.tunes);
    sounds.music(if ui.screen == Screen::Game { 1 + game.theme % 3 } else { 0 });
}

/// Открыть список на странице с уровнем `n` и встать на него.
fn show_live(ui: &mut Ui, set: usize, n: usize) {
    (ui.set, ui.page) = (set, n / PAGE);
    // Две стрелки набора, потом кнопки построчно: по три в ряд, а номера идут столбцами.
    let (rows, at) = (PAGE / 3, n % PAGE);
    ui.focus = 2 + at % rows * 3 + at / rows;
}

pub fn window_mode(fullscreen: bool) -> WindowMode {
    if fullscreen { WindowMode::BorderlessFullscreen(MonitorSelection::Current) } else { WindowMode::Windowed }
}

fn open_folder() {
    let dir = custom_dir();
    let _ = std::fs::create_dir_all(&dir);
    let sample = dir.join("Пример.txt");
    if !sample.exists() {
        let _ = std::fs::write(&sample, include_str!("../assets/пример.txt"));
    }
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
}

/// Во время игры стрелка мыши прячется, пока мышь не тронут.
pub fn cursor(
    ui: Res<Ui>,
    time: Res<Time>,
    mut moved: MessageReader<CursorMoved>,
    mut still: Local<f32>,
    mut cursor: Single<&mut CursorOptions>,
) {
    *still = if moved.read().count() > 0 { 0.0 } else { *still + time.delta_secs() };
    let show = ui.screen != Screen::Game || ui.overlay != Overlay::None || *still < 2.0;
    if cursor.visible != show {
        cursor.visible = show;
    }
}

/// Интерфейс одинаково крупный на любом экране.
pub fn scale(window: Single<&Window>, mut s: ResMut<UiScale>) {
    let k = (window.height() / 900.0).min(window.width() / 1240.0).max(0.4);
    if (s.0 - k).abs() > 0.001 {
        s.0 = k;
    }
}
