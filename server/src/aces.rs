//! What pilots did on this server, over all rounds.

use dogfight_rules::message::{Ace, pack, unpack};
use mumina_arcade_sdk::server;

use crate::seat::Seat;

const SHOWN: usize = 8;

fn key(seat: &Seat) -> String {
    let hex: String = seat.account.iter().map(|b| format!("{b:02x}")).collect();
    format!("ace/{hex}")
}

/// Add the round to what they did before, once.
pub fn save(seat: &Seat) {
    if seat.player.is_none() || (seat.kills, seat.deaths, seat.won) == (0, 0, false) {
        return;
    }
    let key = key(seat);
    let before: Ace = server::load_bytes(&key).and_then(|b| unpack(&b)).unwrap_or_default();
    let ace = Ace {
        name: seat.name.clone(),
        kills: before.kills + u32::from(seat.kills),
        deaths: before.deaths + u32::from(seat.deaths),
        wins: before.wins + u32::from(seat.won),
    };
    if let Err(e) = server::save_bytes(&key, pack(&ace)) {
        eprintln!("the score of a pilot is lost: {e}");
    }
}

pub fn best() -> Vec<Ace> {
    let keys = server::keys("ace/");
    let all = keys.iter().filter_map(|key| unpack::<Ace>(&server::load_bytes(key)?));
    let mut all: Vec<Ace> = all.collect();
    all.sort_by_key(|ace| std::cmp::Reverse((ace.kills, ace.wins)));
    all.truncate(SHOWN);
    all
}
