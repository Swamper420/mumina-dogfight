use dogfight_rules::flight::Flight;
use dogfight_rules::message::WeatherKind;
use mumina_arcade_sdk::testing::{self, ServerCall};

use super::*;

fn player(id: u32) -> Player {
    Player { id, account: [id as u8; 32], name: format!("P{id}"), admin: false }
}

fn say(game: &mut Dogfight, from: u32, message: &ToServer) {
    game.event(ServerEvent::Message { from, data: pack(message).into() });
}

fn heard() -> Vec<ToClient> {
    let calls = testing::take_server_calls().into_iter();
    calls
        .filter_map(|call| match call {
            ServerCall::Send { data, .. } => Some(unpack(&data).expect("a message")),
            _ => None,
        })
        .collect()
}

fn run(game: &mut Dogfight, from: u64, seconds: u64) -> u64 {
    let mut now = from;
    while now < from + seconds * 1000 {
        now += 33;
        game.event(ServerEvent::Tick { now_ms: now });
    }
    now
}

fn duel() -> Dogfight {
    let mut game = Dogfight::start(None);
    game.settings.planes = 0;
    game.event(ServerEvent::Join(player(1)));
    game.event(ServerEvent::Join(player(2)));
    run(&mut game, 0, 1);
    say(&mut game, 1, &ToServer::Fly { plane: 0 });
    say(&mut game, 2, &ToServer::Fly { plane: 5 });
    assert!(game.seats.iter().all(|s| s.alive));
    assert_ne!(game.seats[0].team, game.seats[1].team);
    game.seats[0].flight = Flight::new(vec3(0., 3000., 0.), Vec3::X, 200.);
    game.seats[1].flight = Flight::new(vec3(500., 3000., 0.), Vec3::X, 200.);
    heard();
    game
}

#[test]
fn bots_fight_a_whole_round_without_flying_into_the_ground() {
    for map in dogfight_rules::land::Map::ALL {
        bot_round(map);
    }
}

fn bot_round(map: dogfight_rules::land::Map) {
    let mut game = Dogfight::start(None);
    game.settings.map = map;
    game.land = map.coarse();
    game.settings.planes = 12;
    game.event(ServerEvent::Join(player(1)));
    assert_eq!(game.seats.len(), 12);
    let (mut shot, mut crashed, mut up) = (0, 0, 0);
    let mut now = 0;
    for _ in 0..240 {
        now = run(&mut game, now, 1);
        for message in heard() {
            match message {
                ToClient::Down { by: None, .. } => crashed += 1,
                ToClient::Down { by: Some(_), .. } => shot += 1,
                ToClient::Up { .. } => up += 1,
                _ => {}
            }
        }
    }
    println!("{shot} shot down, {crashed} crashed, {up} took off");
    assert!(shot >= 12, "{shot} shot down");
    assert!(crashed * 4 <= shot, "{crashed} crashed and {shot} shot down");
}

#[test]
fn hits_count_only_when_they_can_be_true() {
    let mut game = duel();
    let hit = ToServer::Hit { who: 1, rounds: 10 };
    say(&mut game, 1, &hit);
    let left = game.seats[1].health;
    assert!(left < HEALTH && left > 50.);
    // More than the gun fires.
    for _ in 0..50 {
        say(&mut game, 1, &hit);
    }
    assert!(game.seats[1].alive);
    // From behind its back.
    let before = game.seats[0].health;
    say(&mut game, 2, &ToServer::Hit { who: 0, rounds: 10 });
    assert_eq!(game.seats[0].health, before);
}

#[test]
fn a_missile_downs_a_hurt_plane_and_flares_save_one() {
    let mut game = duel();
    game.seats[1].health = 40.;
    say(&mut game, 1, &ToServer::Missile { at: Some(1) });
    assert_eq!(game.shots.len(), 1);
    // They don't send anything, so they fly on for a moment and then hang in the air.
    run(&mut game, 1000, 3);
    assert!(!game.seats[1].alive);
    assert_eq!((game.seats[0].kills, game.seats[1].deaths), (1, 1));
    assert!(heard().iter().any(|m| matches!(m, ToClient::Down { by: Some(0), weapon: Weapon::Missile, .. })));

    let mut game = duel();
    say(&mut game, 1, &ToServer::Missile { at: Some(1) });
    for _ in 0..3 {
        game.now += 500;
        say(&mut game, 2, &ToServer::Flare);
    }
    assert_eq!(game.shots[0].to, None);
}

#[test]
fn teleporting_and_nonsense_are_ignored() {
    let mut game = duel();
    let at = game.seats[0].flight.at;
    for bad in [vec3(f32::NAN, 0., 0.), vec3(9000., 3000., 0.)] {
        let pose = Pose::new(bad, glam::Quat::IDENTITY, Vec3::X * 200.);
        say(&mut game, 1, &ToServer::Here { pose, doing: 0, throttle: 0 });
    }
    assert_eq!(game.seats[0].flight.at, at);
    game.event(ServerEvent::Message { from: 1, data: vec![255; 40].into() });
    say(&mut game, 2, &ToServer::Set(Settings { planes: 16, ..Settings::default() }));
    assert_eq!(game.settings.planes, 0, "only the host sets things");
}

#[test]
fn winter_rotates_and_can_be_selected_for_every_round() {
    for weather in WeatherKind::ALL.iter().skip(1) {
        assert!((0..4).any(|i| WeatherKind::Varied.in_round(i) == *weather));
    }
    let mut game = duel();
    let winter = Settings { temp_c: Some(-12), ..game.settings };
    say(&mut game, 1, &ToServer::Set(winter));
    assert_eq!(game.settings, winter);
    let now = run(&mut game, 1000, 1);
    assert!(heard().iter().any(|m| matches!(m, ToClient::Roster { sky, .. } if sky.snow())));
    game.stage = Stage::Fight { until_ms: game.now };
    run(&mut game, now, 16);
    assert!(game.fighting());
    assert!(heard().iter().any(|m| matches!(m, ToClient::Roster { sky, .. } if sky.snow())));
}

#[test]
fn rounds_end_and_aces_are_remembered() {
    let mut game = duel();
    game.seats[0].kills = 3;
    game.stage = Stage::Fight { until_ms: game.now };
    let now = run(&mut game, 1000, 1);
    assert!(matches!(game.stage, Stage::Over { winner: Winner::Team(t), .. } if t == game.seats[0].team));
    let mut aces = heard().into_iter().filter_map(|m| match m {
        ToClient::Aces(aces) => Some(aces),
        _ => None,
    });
    let best = aces.next_back().unwrap();
    assert_eq!((best[0].name.as_str(), best[0].kills, best[0].wins), ("P1", 3, 1));
    run(&mut game, now, 15);
    assert!(game.fighting());
    let mut skies = heard().into_iter().filter_map(|m| match m {
        ToClient::Roster { sky, .. } => Some(sky),
        _ => None,
    });
    assert_eq!(skies.next_back().map(|s| s.hour), Some(22), "the time changes with the round");
    assert_eq!(game.seats[0].kills, 0);
}

#[test]
#[ignore = "prints how the bots do"]
fn bots_in_numbers() {
    for skill in 0..3 {
        let mut game = Dogfight::start(None);
        game.settings.planes = 12;
        game.settings.skill = skill;
        game.event(ServerEvent::Join(player(1)));
        let (mut n, mut fire, mut close, mut speed, mut high, mut angle) = (0., 0., 0., 0., 0., [0_u32; 6]);
        let (mut shots, mut guns, mut rockets, mut crashed) = (0, 0, 0, 0);
        let mut now = 0;
        for _ in 0..7200 {
            now += 33;
            game.event(ServerEvent::Tick { now_ms: now });
            for s in game.seats.iter().filter(|s| s.alive) {
                n += 1.;
                speed += s.flight.speed();
                high += s.flight.at.y;
                fire += f32::from(s.doing & doing::FIRE != 0);
                let foes = game.seats.iter().filter(|o| o.alive && o.team != s.team);
                if let Some(o) =
                    foes.min_by(|a, b| a.flight.at.distance(s.flight.at).total_cmp(&b.flight.at.distance(s.flight.at)))
                {
                    let apart = o.flight.at - s.flight.at;
                    close += apart.length();
                    angle[(s.flight.forward().angle_between(apart) / 0.53) as usize] += 1;
                }
            }
            for m in heard() {
                if let ToClient::Down { by, weapon, .. } = m {
                    match (by, weapon) {
                        (None, _) => crashed += 1,
                        (_, Weapon::Gun) => guns += 1,
                        (_, Weapon::Missile) => rockets += 1,
                        _ => crashed += 1,
                    }
                }
            }
            shots = game.next_shot;
        }
        println!(
            "skill {skill}: guns {guns} missiles {rockets} of {shots} crashed {crashed} | firing {:.3} nearest {:.0} speed {:.0} high {:.0} angles {angle:?}",
            fire / n,
            close / n,
            speed / n,
            high / n
        );
    }
}

#[test]
fn only_the_host_can_move_the_battle_and_late_joiners_get_the_map() {
    use dogfight_rules::land::Map;

    let mut game = duel();
    let valley = Settings { map: Map::Aavasaksa, ..game.settings };
    say(&mut game, 2, &ToServer::Set(valley));
    assert_eq!(game.land.map, Map::Island);
    say(&mut game, 1, &ToServer::Missile { at: Some(1) });
    assert_eq!(game.shots.len(), 1);
    game.seats[0].kills = 3;
    say(&mut game, 1, &ToServer::Set(valley));
    assert_eq!(game.land.map, Map::Aavasaksa);
    assert!(game.shots.is_empty());
    assert!(game.seats.iter().all(|s| !s.alive && s.kills == 0));
    let announced = || heard().iter().any(|m| matches!(m, ToClient::Roster { settings, .. } if *settings == valley));
    assert!(announced());
    say(&mut game, 1, &ToServer::Fly { plane: 0 });
    let seat = &game.seats[0];
    assert!(seat.alive);
    let at = seat.flight.at;
    assert!(at.y >= game.land.surface(at) + 500.);
    assert!(at.z > 4000.);
    game.event(ServerEvent::Join(player(3)));
    assert!(announced());
    let inland = Settings { map: Map::Toholampi, ..valley };
    say(&mut game, 1, &ToServer::Set(inland));
    assert_eq!(game.land.map, Map::Toholampi);
    assert!(heard().iter().any(|m| matches!(m, ToClient::Roster { settings, .. } if *settings == inland)));
    say(&mut game, 1, &ToServer::Set(Settings { map: Map::Island, ..valley }));
    assert_eq!(game.land.map, Map::Island);
}

fn strike_duel() -> Dogfight {
    let mut game = Dogfight::start(None);
    game.settings.planes = 0;
    game.settings.mode = Mode::Strike;
    game.event(ServerEvent::Join(player(1)));
    game.event(ServerEvent::Join(player(2)));
    say(&mut game, 1, &ToServer::Fly { plane: 0 });
    let now = run(&mut game, 0, 7);
    assert_eq!(game.stage, Stage::Ready { launch_ms: None });
    say(&mut game, 2, &ToServer::Fly { plane: 1 });
    run(&mut game, now, 6);
    assert_eq!(game.stage, Stage::Strike);
    assert!(game.seats.iter().all(|s| s.alive));
    heard();
    game
}

#[test]
fn strike_is_untimed_swaps_sides_and_stops_at_three_wins() {
    let mut game = strike_duel();
    game.now += 60 * 60_000;
    game.change_stage();
    assert_eq!(game.stage, Stage::Strike);
    let mut wins = [0, 0];
    for (n, team) in [0_u8, 1, 1, 0, 0].into_iter().enumerate() {
        let strike = game.strike.unwrap();
        assert_eq!(strike.attackers, (n % 2) as u8);
        assert_eq!(strike.remaining, 4);
        assert_eq!(strike.sams, [2, 2]);
        assert_eq!(strike.wins, wins);
        assert_eq!(game.stage, Stage::Strike);
        say(&mut game, u32::from(2 - team), &ToServer::Crash);
        game.change_stage();
        wins[usize::from(team)] += 1;
        assert_eq!(game.strike.unwrap().wins, wins);
        assert_eq!(game.strike.unwrap().finished(), n == 4);
        let Stage::Over { until_ms, winner } = game.stage else { panic!("no result") };
        assert_eq!(winner, Winner::Team(team));
        assert_eq!(game.seats[0].won, n == 4);
        game.now = until_ms;
        game.change_stage();
        assert!(game.seats.iter().all(|s| s.alive));
    }
    assert_eq!(game.strike.unwrap().wins, [0, 0]);
}

#[test]
fn strike_reserves_late_and_eliminated_pilots_for_the_next_launch() {
    let mut game = strike_duel();
    game.event(ServerEvent::Join(player(3)));
    say(&mut game, 3, &ToServer::Fly { plane: 2 });
    assert!(!game.seats[2].alive);
    game.event(ServerEvent::Leave(2));
    game.change_stage();
    assert!(matches!(game.stage, Stage::Over { winner: Winner::Team(0), .. }));
    game.event(ServerEvent::Join(player(4)));
    say(&mut game, 4, &ToServer::Fly { plane: 4 });
    let start = u64::from(game.now);
    let now = run(&mut game, start, 9);
    assert!(game.seats.iter().all(|s| s.alive));
    say(&mut game, 1, &ToServer::Crash);
    run(&mut game, now, 6);
    say(&mut game, 1, &ToServer::Fly { plane: 6 });
    assert!(!game.seats[0].alive);
    assert_eq!(game.stage, Stage::Strike);
    say(&mut game, 4, &ToServer::Crash);
    game.change_stage();
    let Stage::Over { until_ms, .. } = game.stage else { panic!("no result") };
    game.now = until_ms;
    game.change_stage();
    assert_eq!(game.seats[0].plane, 6);
    assert!(game.seats.iter().all(|s| s.alive));
}

#[test]
fn only_attacker_missile_impacts_destroy_the_site() {
    use dogfight_rules::message::{RADAR_SITE, SAM_A, SAM_B};
    let mut game = strike_duel();
    let layout = game.settings.map.layout();
    let site = layout.radar();
    let sams = layout.sam_sites();
    let delta = vec3(0., 350., 1600.);
    let launch_radar = ToServer::Missile { at: Some(RADAR_SITE) };
    say(&mut game, 1, &launch_radar);
    assert!(game.shots.is_empty(), "too far");

    // While SAM batteries are alive, Main Radar is shielded!
    for seat in &mut game.seats {
        seat.flight = Flight::new(site + delta, -delta, 240.);
        seat.heard_at = game.now;
    }
    say(&mut game, 2, &launch_radar);
    assert!(game.shots.is_empty(), "defenders cannot target the site");
    say(&mut game, 1, &launch_radar);
    assert!(game.shots.is_empty(), "radar is shielded until both SAM batteries are destroyed");

    // Phase 1 (SEAD): knock out both flanking SAM batteries (2 hits each).
    let mut now = u64::from(game.now);
    for (sam_slot, sam_at) in [(SAM_A, sams[0]), (SAM_B, sams[1])] {
        game.seats[0].flight = Flight::new(sam_at + delta, -delta, 240.);
        game.seats[0].heard_at = game.now;
        game.seats[0].missiles = 6.;
        for _ in 0..2 {
            say(&mut game, 1, &ToServer::Missile { at: Some(sam_slot) });
            now = run(&mut game, now, 1);
        }
        now = run(&mut game, now, 4);
    }
    assert!(!game.strike.unwrap().shield_up(), "both SAM batteries should be destroyed");

    // Phase 2 (Core Strike): Main Command Radar is now vulnerable (4 hits).
    game.seats[0].flight = Flight::new(site + delta, -delta, 240.);
    game.seats[0].heard_at = game.now;
    game.seats[0].missiles = 6.;
    for _ in 0..4 {
        say(&mut game, 1, &launch_radar);
        now = run(&mut game, now, 1);
    }
    run(&mut game, now, 5);
    assert_eq!(game.strike.unwrap().remaining, 0);
    assert!(matches!(game.stage, Stage::Over { winner: Winner::Team(0), .. }));
}

#[test]
fn strike_bots_can_destroy_the_radar_on_every_map() {
    for map in dogfight_rules::land::Map::ALL {
        let mut game = Dogfight::start(None);
        game.settings.map = map;
        game.land = map.coarse();
        game.settings.mode = Mode::Strike;
        game.settings.planes = 4;
        game.event(ServerEvent::Join(player(1)));
        game.strike.as_mut().unwrap().attackers = 1;
        say(&mut game, 1, &ToServer::Fly { plane: 0 });
        let mut now = 0;
        for _ in 0..200 {
            now = run(&mut game, now, 1);
            heard();
            if matches!(game.stage, Stage::Over { .. }) {
                break;
            }
        }
        assert!(matches!(game.stage, Stage::Over { .. }), "{map:?} should finish a strike round");
    }
}

#[test]
fn strike_launch_paths_clear_the_terrain() {
    let mut game = Dogfight::start(None);
    for map in dogfight_rules::land::Map::ALL {
        let land = map.detailed();
        game.settings.map = map;
        let site = map.layout().radar();
        assert!((site.y - land.surface(site) - 54.).abs() < 5.);
        for attack in [true, false] {
            for x in [-1300., 0., 1300.] {
                for z in [-1300., 0., 1300.] {
                    let (at, to) = game.strike_spawn(attack, vec3(x, -325., z));
                    let direction = (to - at).with_y(0.).normalize();
                    for i in 0..50 {
                        let p = at + direction * (i as f32 * 100.);
                        assert!(p.y > land.surface(p) + 300., "{map:?} {p}");
                        assert!(!Dogfight::outside(p), "{map:?} {p}");
                    }
                }
            }
        }
    }
}

#[test]
fn full_strike_roster_keeps_bots_in_place_and_never_relaunches_them() {
    let mut game = Dogfight::start(None);
    game.settings.planes = MOST_PLANES as u8;
    game.settings.mode = Mode::Strike;
    game.event(ServerEvent::Join(player(1)));
    say(&mut game, 1, &ToServer::Fly { plane: 0 });
    run(&mut game, 0, 6);
    let roster = |game: &Dogfight| game.seats.iter().filter(|s| s.alive).map(|s| (s.slot, s.team)).collect::<Vec<_>>();
    let original = roster(&game);
    assert_eq!(original.len(), MOST_PLANES);
    game.event(ServerEvent::Join(player(2)));
    say(&mut game, 2, &ToServer::Fly { plane: 0 });
    assert_eq!(roster(&game), original);
    game.crash(1);
    game.now += 6000;
    game.fly_bots(0.033);
    assert!(!game.seats[1].alive);
    assert_eq!(roster(&game).len(), MOST_PLANES - 1);
    for i in 0..game.seats.len() {
        if game.seats[i].alive && game.seats[i].team == 1 {
            game.crash(i);
        }
    }
    game.change_stage();
    game.now += OVER_MS;
    game.change_stage();
    assert_eq!(roster(&game).len(), MOST_PLANES);
    assert!(game.seats.iter().any(|s| s.player == Some(2) && s.alive));
}

#[test]
fn strike_host_can_cancel_launch_and_return_to_timed_play() {
    let mut game = Dogfight::start(None);
    game.event(ServerEvent::Join(player(1)));
    let settings = Settings { mode: Mode::Strike, ..game.settings };
    say(&mut game, 1, &ToServer::Set(settings));
    say(&mut game, 1, &ToServer::Fly { plane: 0 });
    let now = run(&mut game, 0, 2);
    assert!(matches!(game.stage, Stage::Ready { launch_ms: Some(_) }));
    say(&mut game, 1, &ToServer::StandDown);
    let now = run(&mut game, now, 6);
    assert_eq!(game.stage, Stage::Ready { launch_ms: None });
    assert!(game.seats.iter().all(|s| !s.alive));
    say(&mut game, 1, &ToServer::Fly { plane: 0 });
    let now = run(&mut game, now, 6);
    assert_eq!(game.stage, Stage::Strike);
    say(&mut game, 1, &ToServer::Set(Settings::default()));
    run(&mut game, now, 1);
    assert!(matches!(game.stage, Stage::Fight { .. }));
    assert_eq!(game.strike, None);
    say(&mut game, 1, &ToServer::Fly { plane: 0 });
    assert!(game.seats.iter().all(|s| s.alive));
}

#[test]
fn match_report_prices_each_plane_and_counts_only_accepted_launches() {
    use dogfight_rules::message::{MatchStats, WRITE_OFF};
    let mut game = duel();
    let mut start = u64::from(game.now);
    for plane in [0, 8] {
        assert_eq!(game.seats[0].plane, plane);
        for _ in 0..3 {
            say(&mut game, 1, &ToServer::Missile { at: None });
            say(&mut game, 1, &ToServer::Flare);
        }
        say(&mut game, 1, &ToServer::Crash);
        start = run(&mut game, start, 4);
        say(&mut game, 1, &ToServer::Fly { plane: 8 });
    }
    game.stage = Stage::Fight { until_ms: game.now };
    game.change_stage();
    game.tell_roster();
    let pilot = heard()
        .into_iter()
        .rev()
        .find_map(|m| match m {
            ToClient::Roster { pilots, stage: Stage::Over { .. }, .. } => pilots.into_iter().find(|p| p.slot == 0),
            _ => None,
        })
        .unwrap();
    assert_eq!(pilot.stats.deaths, 2);
    assert_eq!(pilot.stats.crashes, 2);
    assert_eq!(pilot.stats.claims, WRITE_OFF[0] + WRITE_OFF[8]);
    assert_eq!(pilot.stats.missiles, 2);
    assert_eq!(pilot.stats.flares, 2);
    game.restart();
    assert_eq!(game.seats[0].stats, MatchStats::default());
}

#[test]
fn strike_report_survives_side_changes_and_resets_after_the_match() {
    let mut game = strike_duel();
    for round in 1..=3 {
        game.down(1, Some(0), Weapon::Gun);
        game.change_stage();
        assert_eq!(game.seats[0].stats.kills, round);
        assert_eq!(game.seats[1].stats.deaths, round);
        assert_eq!(game.seats[1].stats.claims, round * dogfight_rules::message::WRITE_OFF[1]);
        game.now += OVER_MS;
        game.change_stage();
    }
    assert!(game.seats.iter().all(|s| s.stats == Default::default()));
}

#[test]
fn battle_modifiers_are_host_only_and_do_not_restart_the_round() {
    let mut game = strike_duel();
    let before = game.settings;
    let new = Settings { no_hud: true, disco: false, miku: true, ..before };
    say(&mut game, 2, &ToServer::Set(new));
    assert_eq!(game.settings, before);
    say(&mut game, 1, &ToServer::Set(new));
    assert_eq!(game.settings, new);
    assert_eq!(game.stage, Stage::Strike);
    assert!(game.seats.iter().all(|s| s.alive));
}

#[test]
fn scraps_hurt_whoever_flies_through_them_and_nobody_else() {
    let chase = |aside: f32, luck: u64| {
        let mut game = duel();
        game.dice = dogfight_rules::Random(0x9E37_79B9_7F4A_7C15 ^ (luck << 17));
        let from = game.seats[1].flight.at + Vec3::Y * 1000.;
        game.seats[1].flight = Flight::new(from, Vec3::X, 250.);
        game.seats[1].heard_at = game.now;
        game.down(1, Some(0), Weapon::Gun);
        assert_eq!(game.wrecks.len(), 1);
        for step in 0..110 {
            // Right behind it all the way.
            let at = from + Vec3::X * (step as f32 * 250. / 30. - 50.) + Vec3::Z * aside;
            game.seats[0].flight = Flight::new(at, Vec3::X, 250.);
            game.seats[0].heard_at = game.now;
            game.move_wrecks(1. / 30.);
        }
        assert!(game.wrecks.is_empty());
        (game.seats[0].health, heard())
    };
    let runs: Vec<_> = (1..=40).map(|luck| chase(0., luck)).collect();
    let hurt = runs.iter().map(|(health, _)| 100. - health).sum::<f32>() / runs.len() as f32;
    assert!((14. ..45.).contains(&hurt), "{hurt}");
    let told = runs.iter().flat_map(|(_, told)| told);
    assert!(told.clone().any(|m| matches!(m, ToClient::Hurt { by: None, weapon: Weapon::Debris, .. })));
    assert_eq!(chase(200., 1).0, 100.);
}

#[test]
fn a_kill_by_debris_counts_for_who_made_it_but_not_against_friends() {
    for (enemy, kills) in [(true, 1), (false, 0)] {
        let mut game = duel();
        // The wreck is the work of seat 1, or of seat 0 itself.
        let by = if enemy { 1 } else { 0 };
        let flight = &game.seats[0].flight;
        game.wrecks.push(crate::debris::Wreck::new(9, Some(by), flight.at, -flight.velocity));
        game.seats[0].health = 1.;
        for _ in 0..3 {
            game.move_wrecks(1. / 30.);
        }
        assert!(!game.seats[0].alive);
        assert_eq!(game.seats[1].kills, kills);
        assert_eq!((game.seats[0].kills, game.seats[0].stats.crashes), (0, 0));
    }
}

#[test]
fn rwr_lock_warning_and_tactical_bonuses_work() {
    let mut game = duel();
    say(&mut game, 1, &ToServer::Lock { at: Some(1) });
    run(&mut game, 1000, 1);
    let worlds: Vec<_> = heard()
        .into_iter()
        .filter_map(|m| match m {
            ToClient::World(w) => Some(w),
            _ => None,
        })
        .collect();
    assert!(worlds.iter().any(|w| w.planes.iter().any(|p| p.slot == 1 && p.doing & doing::LOCKED != 0)));
    // First blood + gun kill bonus.
    game.seats[1].health = 1.;
    say(&mut game, 1, &ToServer::Hit { who: 1, rounds: 1 });
    assert_eq!(game.seats[0].kills, 1);
    assert!(game.seats[0].score >= 175, "expected base 100 + FirstBlood 50 + GunKill 25, got {}", game.seats[0].score);
    assert!(heard().iter().any(|m| matches!(m, ToClient::Bonus { kind: Bonus::FirstBlood, points: 50 })));
}

#[test]
fn damage_bits_sync_on_hits_and_evading_missiles_awards_bonus() {
    let mut game = duel();
    // Missile hits victim -> breaks structural surfaces and syncs damage bits.
    game.hurt(1, 0, 65., Weapon::Missile, Some(vec3(500., 3000., 50.)));
    assert_ne!(game.seats[1].damage.bits, 0);
    let msgs = heard();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, ToClient::Hurt { damage, newly_broken, .. } if *damage != 0 && *newly_broken != 0))
    );
    game.tell_world();
    assert!(
        heard()
            .iter()
            .any(|m| matches!(m, ToClient::World(w) if w.planes.iter().any(|p| p.slot == 1 && p.damage != 0)))
    );

    // Decoying a close missile with flares awards Evaded bonus.
    let mut game = duel();
    say(&mut game, 1, &ToServer::Missile { at: Some(1) });
    for _ in 0..4 {
        game.now += 500;
        say(&mut game, 2, &ToServer::Flare);
    }
    assert!(heard().iter().any(|m| matches!(m, ToClient::Bonus { kind: Bonus::Evaded, points: 30 })));
}

#[test]
fn portals_open_warp_leave_working_portal_behind_and_limit_to_one_use_per_round() {
    let mut game = duel();
    let origin = game.seats[0].flight.at;
    let ground_spot = vec3(1200., 0., -800.);
    // 1st press: open ground portal.
    say(&mut game, 1, &ToServer::PortalGround { at: ground_spot, dir: Vec3::NEG_Z });
    assert_eq!(game.portals.len(), 1);
    assert!(game.portals[0].air_at.is_none());
    assert!(!game.seats[0].portal_used);

    // 2nd press: warp out of ground portal and leave air portal at origin.
    say(&mut game, 1, &ToServer::PortalJump);
    assert!(game.seats[0].portal_used);
    let air_at = game.portals[0].air_at.expect("air portal left behind");
    assert!(air_at.distance(origin) < 10.);
    assert!(game.seats[0].flight.at.distance(game.portals[0].ground_at) < 80.);
    assert!(heard().iter().any(|m| matches!(m, ToClient::Warp { slot: 0, .. })));

    // 1 use per plane per round: trying to open another portal in the same round is ignored.
    say(&mut game, 1, &ToServer::PortalGround { at: vec3(-500., 0., 500.), dir: Vec3::X });
    assert_eq!(game.portals.len(), 1);

    // Left-behind air portal works as a live portal for planes flying into it!
    game.now += 2_500;
    game.seats[1].flight.at = air_at;
    game.seats[1].heard_at = game.now;
    game.step_portals();
    assert!(game.seats[1].flight.at.distance(game.portals[0].ground_at) < 80.);
    assert!(heard().iter().any(|m| matches!(m, ToClient::Warp { slot: 1, .. })));
}

#[test]
fn miku_grape_bomb_drops_respects_cooldown_and_broadcasts() {
    let mut game = duel();
    say(&mut game, 1, &ToServer::GrapeBomb);
    assert_eq!(game.grapes.len(), 1);
    assert!(heard().iter().any(|m| matches!(m, ToClient::GrapeBomb { owner: 0, .. })));

    // Immediate second press is blocked by cooldown.
    say(&mut game, 1, &ToServer::GrapeBomb);
    assert_eq!(game.grapes.len(), 1);

    // Stepping clears the cluster once all Miku bomblets impact.
    for _ in 0..400 {
        game.step_grapes(1. / 30.);
    }
    assert!(game.grapes.is_empty());
}
