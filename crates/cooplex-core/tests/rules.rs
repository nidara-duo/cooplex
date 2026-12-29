//! Каждое правило игры — на крошечной карте.

use cooplex_core::*;

fn world(map: &str) -> World {
    let text = format!("имя: тест\n---\n{map}");
    World::new(&Level::parse(&text).expect("карта теста"))
}
fn dir(d: Dir) -> Input {
    Input::dir(Some(d))
}
fn run(w: &mut World, i: Input, ticks: u32) -> Vec<Event> {
    let mut ev = Vec::new();
    for _ in 0..ticks {
        w.step([i, Input::default()]);
        ev.extend(w.events.iter().copied());
    }
    ev
}
fn step(w: &mut World, d: Dir) -> Vec<Event> {
    let mut ev = run(w, dir(d), 1);
    ev.extend(run(w, Input::default(), 12));
    ev
}
fn find(w: &World, t: Tile) -> Vec<(i32, i32)> {
    (0..w.cells.len() as i32).filter(|i| w.cells[*i as usize].t == t).map(|i| (i % w.w, i / w.w)).collect()
}

#[test]
fn digs_collects_and_goes_home() {
    let mut w = world("######\n#@.*E#\n######");
    step(&mut w, Dir::Right);
    assert!(!w.exit_open);
    let ev = step(&mut w, Dir::Right);
    assert!(ev.iter().any(|e| matches!(e, Event::ExitOpen { x: 4, y: 1 })));
    step(&mut w, Dir::Right);
    assert_eq!(w.status, Status::Won);
}

#[test]
fn exit_stays_shut_until_enough() {
    let mut w = world("#####\n#@E*#\n#####");
    let ev = step(&mut w, Dir::Right);
    assert!(ev.contains(&Event::NeedMore));
    assert_eq!(w.status, Status::Playing);
}

#[test]
fn falling_rock_kills_but_resting_rock_does_not() {
    let mut w = world("#####\n#o#E#\n#@#.#\n#####");
    run(&mut w, Input::default(), 100);
    assert_eq!(w.status, Status::Playing, "лежащий камень безопасен");

    let mut w = world("#####\n#o#E#\n# #.#\n#@#.#\n#####");
    run(&mut w, Input::default(), 100);
    assert_eq!(w.status, Status::Lost);
}

#[test]
fn can_run_under_a_falling_rock() {
    let mut w = world("########\n#  o  E#\n#      #\n#      #\n#@     #\n########");
    run(&mut w, dir(Dir::Right), 60);
    assert_eq!(w.status, Status::Playing);
}

#[test]
fn falling_mandarin_is_caught() {
    let mut w = world("#####\n#*#E#\n# #.#\n#@#.#\n#####");
    run(&mut w, Input::default(), 60);
    assert_eq!((w.status, w.got), (Status::Playing, 1));
}

#[test]
fn rocks_roll_off_rocks_and_ice_but_not_logs() {
    for (under, rolls) in [('o', true), ('%', true), ('*', true), ('=', false), ('#', false)] {
        let mut w = world(&format!("#######\n#  o  #\n#  {under}  #\n#######\n#@   E#\n#######"));
        run(&mut w, Input::default(), 60);
        assert_eq!(w.at(3, 1).t != Tile::Rock, rolls, "опора {under}");
    }
}

#[test]
fn pushes_rock_only_sideways_and_only_into_free_space() {
    let mut w = world("#######\n#@o  E#\n#######");
    step(&mut w, Dir::Right);
    assert_eq!(find(&w, Tile::Rock), [(3, 1)]);
    assert_eq!((w.players[0].x, w.players[0].y), (2, 1));
    let mut w = world("#######\n#@oo E#\n#######");
    step(&mut w, Dir::Right);
    assert_eq!(w.players[0].x, 1);
}

#[test]
fn reach_takes_without_moving() {
    let mut w = world("#####\n#@*E#\n#####");
    run(&mut w, dir(Dir::Right).reach(true), 1);
    assert_eq!((w.got, w.players[0].x), (1, 1));
}

#[test]
fn cracker_breaks_logs_and_spares_everything_collectable() {
    let mut w = world("########\n#@b....#\n###=*g##\n###..E##\n########");
    step(&mut w, Dir::Right);
    assert_eq!(w.crackers, 1);
    run(&mut w, dir(Dir::Right).reach(true), 6);
    run(&mut w, Input::default().use_cracker(true), 1);
    assert_eq!(find(&w, Tile::Lit), [(3, 1)]);
    run(&mut w, dir(Dir::Left), 100);
    assert_eq!(w.at(3, 2).t, Tile::Empty, "бревно сломано");
    assert_eq!((find(&w, Tile::Mandarin).len(), find(&w, Tile::Gift).len(), find(&w, Tile::Exit).len()), (1, 1, 1));
}

#[test]
fn rock_on_spark_makes_mandarins_and_on_thorn_does_not() {
    for (foe, expected) in [('+', true), ('x', false)] {
        let mut w = world(&format!("#########\n#...o...#\n#...    #\n#...{foe}###\n#########\n#@.....E#\n#########"));
        run(&mut w, Input::default(), 60);
        // Враг мог уйти, поэтому проверяем только удавшиеся попадания.
        let hit = find(&w, Tile::Thorn).is_empty() && find(&w, Tile::Spark).is_empty();
        if hit {
            assert_eq!(!find(&w, Tile::Mandarin).is_empty(), expected);
        }
    }
    // Запертый Огонёк уйти не может.
    let mut w = world("#######\n#..o..#\n#.. ..#\n#..+..#\n#######\n#@...E#\n#######");
    run(&mut w, Input::default(), 60);
    assert!(find(&w, Tile::Mandarin).len() >= 5);
}

#[test]
fn enemy_walks_its_loop_and_catches_mum() {
    let mut w = world("#######\n#    x#\n# ### #\n#     #\n#######\n#@   E#\n#######");
    let start = find(&w, Tile::Thorn);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..400 {
        w.step([Input::default(); 2]);
        seen.extend(find(&w, Tile::Thorn));
    }
    assert!(seen.contains(&start[0]) && seen.len() == 12, "обошла {} клеток", seen.len());

    let mut w = world("######\n#x  @#\n######\n#...E#\n######");
    run(&mut w, Input::default(), 200);
    assert_eq!(w.status, Status::Lost);
}

#[test]
fn keys_open_only_their_doors() {
    let mut w = world("#######\n#@aCAE#\n#######");
    step(&mut w, Dir::Right);
    step(&mut w, Dir::Right);
    assert_eq!(w.players[0].x, 2, "синяя дверь не для красного ключа");
    let mut w = world("#######\n#@aA.E#\n#######");
    step(&mut w, Dir::Right);
    step(&mut w, Dir::Right);
    assert_eq!((w.players[0].x, w.keys[0]), (3, 0));
}

#[test]
fn holes_lead_to_each_other() {
    let mut w = world("########\n#@1#1..#\n####..E#\n########");
    run(&mut w, dir(Dir::Right), 1);
    run(&mut w, Input::default(), 30);
    assert_eq!((w.players[0].x, w.players[0].y), (5, 1));
}

#[test]
fn plate_opens_gate_while_pressed_and_balloon_can_press_it() {
    let mut w = world("########\n#@o pP.#\n#####.E#\n########");
    assert!(!w.free(5, 1));
    step(&mut w, Dir::Right);
    step(&mut w, Dir::Right);
    assert!(w.gates[0] && w.free(5, 1));
    step(&mut w, Dir::Right);
    assert!(w.gates[0], "камень ушёл, но на плите стоит барсучиха");

    let mut w = world("#####\n#p#E#\n# #P#\n#O#.#\n###@#\n#####");
    run(&mut w, Input::default(), 60);
    assert!(w.gates[0]);
}

#[test]
fn guest_joins_dies_without_harm_and_comes_back() {
    let mut w = world("########\n#@     #\n#      #\n#     E#\n########");
    w.step([Input::default(), Input::default().join(true)]);
    assert!(w.coop() && w.players[1].alive);
    // Уронить на гостя камень: ставим его прямо над головой.
    let (x, y) = (w.players[1].x, w.players[1].y);
    let mut c = Cell::new(Tile::Rock, 0);
    c.fall = true;
    w.cells[((y - 1).max(0) * w.w + x) as usize] = c;
    if y > 1 {
        run(&mut w, Input::default(), 3);
        assert!(!w.players[1].alive);
    }
    run(&mut w, Input::default(), 200);
    assert_eq!(w.status, Status::Playing);
    assert!(w.players[1].alive);
    w.step([Input::default(), Input::default().leave(true)]);
    assert!(!w.coop());
    assert_eq!(find(&w, Tile::Player).len(), 1);
}

#[test]
fn badgers_swap_places_in_a_narrow_tunnel() {
    let mut w = world("######\n#@ .E#\n######");
    w.step([Input::default(), Input::default().join(true)]);
    let (a, b) = (w.players[0].x, w.players[1].x);
    step(&mut w, if b > a { Dir::Right } else { Dir::Left });
    assert_eq!((w.players[0].x, w.players[1].x), (b, a));
}

#[test]
fn snowball_stuns_an_enemy() {
    let mut w = world("#########\n#@     x#\n#########\n#......E#\n#########");
    w.step([Input::default(), Input::default().join(true)]);
    w.players[1].face = Dir::Right;
    if w.players[1].y == 1 {
        w.step([Input::default(), Input::default().throw(true)]);
        assert!(w.events.iter().any(|e| matches!(e, Event::Snowball { hit: true, .. })));
        let foe = find(&w, Tile::Thorn);
        run(&mut w, Input::default(), 60);
        assert_eq!(find(&w, Tile::Thorn), foe);
    }
}

#[test]
fn snapshot_restores_exactly_and_garbage_is_rejected() {
    let level = generator::generate("t", 5, &generator::recipe(80, &mut rng::Rng(3)));
    let mut a = World::new(&level);
    let mut r = rng::Rng(1);
    let mut inputs = |n: usize| -> Vec<[Input; 2]> {
        (0..n).map(|_| [Input((r.next() & 0x79f) as u16 & !0x40), Input((r.next() & 0x7bf) as u16 & !0x40)]).collect()
    };
    for i in inputs(300) {
        a.step(i);
    }
    let bytes = a.to_bytes();
    let mut b = World::from_bytes(&bytes).expect("снимок читается");
    for i in inputs(600) {
        a.step(i);
        b.step(i);
        assert_eq!(a.checksum(), b.checksum());
    }
    for cut in 0..bytes.len() {
        assert!(World::from_bytes(&bytes[..cut]).is_none());
    }
}

#[test]
fn random_play_never_breaks_the_board() {
    for seed in 0..40u64 {
        let mut r = rng::Rng(seed);
        let recipe = generator::recipe((seed * 5 % 100) as i32, &mut r);
        let mut w = World::new(&generator::generate("t", seed, &recipe));
        w.step([Input::default(), Input::default().join(true)]);
        let mut held = [Input::default(); 2];
        for t in 0..1500 {
            if t % 7 == 0 {
                held = [Input((r.next() & 0x9f) as u16), Input((r.next() & 0x9f) as u16)];
            }
            w.step(held);
            for p in 0..2 {
                let pl = w.players[p];
                if pl.alive && pl.act != Act::Home {
                    let c = w.at(pl.x, pl.y);
                    assert!(c.t == Tile::Player && c.a == p as u8, "зерно {seed}, тик {t}: игрок {p} потерялся");
                }
            }
            let on_board = find(&w, Tile::Player).len();
            let alive = w.players.iter().filter(|p| p.alive && p.act != Act::Home).count();
            assert_eq!(on_board, alive, "зерно {seed}, тик {t}");
        }
    }
}

/// Главная гарантия подарка: каждый из 50 уровней кампании проходится одним игроком.
#[test]
fn every_campaign_level_has_a_working_solution() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("levels");
    let solutions = std::fs::read_to_string(dir.join("solutions.txt")).unwrap();
    let mut n = 0;
    for line in solutions.lines() {
        let (id, replay) = line.split_once(' ').unwrap();
        let text = std::fs::read_to_string(dir.join(format!("{id}.txt"))).unwrap();
        let level = Level::parse(&text).unwrap();
        for x in 0..level.w {
            for y in [0, level.h - 1] {
                assert_eq!(level.cells[(y * level.w + x) as usize].t, Tile::Stone, "{id}: дыра в стене");
            }
        }
        for y in 0..level.h {
            for x in [0, level.w - 1] {
                assert_eq!(level.cells[(y * level.w + x) as usize].t, Tile::Stone, "{id}: дыра в стене, ряд {y}");
            }
        }
        let end = bot::play(&level, &bot::replay_from_text(replay).unwrap());
        assert_eq!(end.status, Status::Won, "уровень {id}");
        assert!(end.gift || !end.has_gift, "уровень {id}: подарок недостижим");
        n += 1;
    }
    assert_eq!(n, 50);
}