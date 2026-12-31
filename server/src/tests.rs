use dogfight_rules::flight::Flight;
use dogfight_rules::message::Sky;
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
    let cycle = Sky::ALL.len() - 1;
    for sky in Sky::ALL.iter().skip(1) {
        assert_eq!((0..cycle).filter(|&i| Sky::Varied.in_round(i) == *sky).count(), 1);
    }
    assert_eq!(Sky::Varied.in_round(cycle), Sky::Day);
    let mut game = duel();
    let winter = Settings { sky: Sky::Winter, ..game.settings };
    say(&mut game, 1, &ToServer::Set(winter));
    assert_eq!(game.settings, winter);
    let now = run(&mut game, 1000, 1);
    assert!(heard().iter().any(|m| matches!(m, ToClient::Roster { sky: Sky::Winter, .. })));
    game.stage = Stage::Fight { until_ms: game.now };
    run(&mut game, now, 16);
    assert!(game.fighting());
    assert!(heard().iter().any(|m| matches!(m, ToClient::Roster { sky: Sky::Winter, .. })));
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
    assert_eq!(skies.next_back(), Some(Sky::Sunset), "the weather changes with the round");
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
