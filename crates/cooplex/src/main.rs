//! «Cooplex на двоих» — новогодняя игра про маму-барсучиху и сына-барсука.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod art;
mod audio;
mod campaign;
mod classic;
mod demo;
mod game;
mod midi;
mod net;
mod save;
mod ui;
mod view;

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, WindowMode, WindowResolution};

fn main() {
    let mut save = save::Save::load();
    if save.key == [0; 32] {
        save.key = net::new_key();
        save.store();
    }
    let demo = demo::from_env();
    let mut net = net::Net::new(save.key);
    if save.door_open && demo.is_none() {
        net.host();
    }
    let mut ui = ui::Ui::default();
    let _ = &mut ui;
    let windowed = demo.is_some() || std::env::var_os("COOPLEX_WINDOW").is_some();
    let (_, month, day, ..) = save::local_time();
    let holidays = (month == 12 && day == 31) || (month == 1 && day <= 8);
    let title = if save.badger_mode { "Cooplex на двоих" } else { "WinPlex HD — на двоих" };

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: title.into(),
            resolution: WindowResolution::new(1280, 720),
            // Окна ещё нет, поэтому «текущий монитор» неизвестен: начинаем на главном.
            mode: if save.fullscreen && !windowed { WindowMode::BorderlessFullscreen(MonitorSelection::Primary) } else { WindowMode::Windowed },
            present_mode: PresentMode::AutoVsync,
            // Самопроверка идёт в невидимом окне и никому не мешает.
            visible: demo.is_none(),
            ..default()
        }),
        ..default()
    }))
    .insert_resource(ClearColor(Color::srgb(0.045, 0.055, 0.11)))
    .insert_resource(save)
    .insert_resource(net)
    .insert_resource(ui)
    .init_resource::<game::Game>()
    .insert_resource(view::Fx::with_fireworks(if holidays { 30.0 } else { 0.0 }))
    .add_observer(ui::on_click)
    .add_systems(Startup, (art::load, audio::load, ApplyDeferred, classic::load, camera, ApplyDeferred, ui::spawn_toast).chain())
    .add_systems(
        Update,
        (
            ui::scale,
            ui::cursor,
            ui::navigate,
            ui::act,
            game::controls,
            game::network,
            game::simulate,
            ui::build,
            ui::update_hud,
            ui::toast,
            view::animate,
            view::render,
            audio::run,
            save::autosave,
        )
            .chain(),
    );
    if let Some(d) = demo {
        app.insert_resource(d).add_systems(Update, demo::run.before(ui::scale));
    }
    app.add_systems(Last, goodbye);
    app.run();
}

fn goodbye(mut exit: MessageReader<AppExit>, mut net: ResMut<net::Net>) {
    if exit.read().next().is_some() {
        net.close();
    }
}

fn camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}
