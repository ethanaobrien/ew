// The attract loop's scoreboard: the top-10 boards of the songs cabinets have
// been playing lately.
//
// The boards themselves are the ordinary per-song ones (clear_rate's `scores`),
// row for row what /api/live/ranking answers, so a card player appears under
// their account's name and a guest play under the cabinet's name - the guest
// account is renamed to its machine at every credit. What this adds is the
// choice of songs: a cabinet cannot ask for every song's board one by one, so
// it is handed the boards of the songs most recently played on any cabinet,
// skipping the ones nobody has a score on yet.

use jzon::{array, object, JsonValue};
use actix_web::{HttpRequest, Responder};

use crate::router::{arcade, clear_rate, custom_song, global, userdata, Api, Session};
use crate::database::arcade as database;

const BOARD_COUNT: i64 = 10;

pub async fn ranking(req: HttpRequest, Session { key, .. }: Session) -> impl Responder {
    if arcade::disabled() {
        return Api(None);
    }
    let protocol = global::client_protocol_version(&req);
    let self_id = userdata::get_acc(&key)["user"]["id"].as_i64().unwrap();
    Api(Some(object!{
        "boards": boards(self_id, protocol)
    }))
}

fn boards(self_id: i64, protocol: u32) -> JsonValue {
    let hidden = custom_song::hidden_live_ids_for_user(self_id);
    let mut boards = array![];
    for live in database::recently_played_lives(BOARD_COUNT) {
        if hidden.contains(live) {
            continue;
        }
        let ranking_list = clear_rate::ranking_list(live, self_id, protocol);
        if ranking_list.is_empty() {
            continue;
        }
        boards.push(object!{
            master_live_id: live,
            ranking_list: ranking_list
        }).unwrap();
    }
    boards
}

// Rest of file is tests

#[cfg(test)]
mod tests {
    use super::*;

    // The newest-played song comes first, a song played without a score on its
    // board is left out, and every row names the account that set it - the guest
    // under the machine name it was given for the credit
    #[test]
    fn the_boards_follow_the_cabinets_latest_songs() {
        let _lock = crate::runtime::lock_test_data_path();

        let (machine_account, _) = userdata::starter::create("Ranking Cabinet").unwrap();
        let (guest_account, _) = userdata::starter::create("Ranking Cabinet").unwrap();
        let machine_id = database::generate_machine_id();
        database::insert_machine(&machine_id, "Ranking Cabinet", machine_account, guest_account);
        let (player, _) = userdata::starter::create("Ranked Player").unwrap();

        clear_rate::live_completed(1100201, 4, false, 310_000, player);
        database::insert_play(&machine_id, player, 1100201, 4, 310_000, 3, true);
        clear_rate::live_completed(1100202, 2, false, 120_000, guest_account);
        database::insert_play(&machine_id, guest_account, 1100202, 2, 120_000, 2, true);
        clear_rate::live_completed(1100202, 2, false, 90_000, player);
        database::insert_play(&machine_id, player, 1100202, 2, 90_000, 1, true);
        // Failed: in the ledger, never on a board
        database::insert_play(&machine_id, player, 1100203, 1, 4_000, 0, false);

        let boards = boards(machine_account, 0);
        let live_ids: Vec<i64> = boards.members().filter_map(|b| b["master_live_id"].as_i64()).collect();
        assert_eq!(&live_ids[..2], &[1100202, 1100201]);
        assert!(!live_ids.contains(&1100203), "a song nobody has a score on got a board");

        let latest = &boards[0]["ranking_list"];
        assert_eq!(latest[0]["rank"].as_i64(), Some(1));
        assert_eq!(latest[0]["score"].as_i64(), Some(120_000));
        assert_eq!(latest[0]["user"]["name"].as_str(), Some("Ranking Cabinet"));
        assert_eq!(latest[1]["score"].as_i64(), Some(90_000));
        assert_eq!(latest[1]["user"]["name"].as_str(), Some("Ranked Player"));

        for id in [machine_account, guest_account, player] {
            userdata::delete_account(id);
        }
    }
}
