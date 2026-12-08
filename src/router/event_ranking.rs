use jzon::{array, object, JsonValue};
use rusqlite::params;
use std::sync::Mutex;
use lazy_static::lazy_static;

use crate::sql::SQLite;
use crate::router::global;
use crate::router::tools::guest;

lazy_static! {
    static ref DATABASE: SQLite = SQLite::new("event_ranking.db", setup_tables);
    static ref CACHED_DATA: Mutex<Option<JsonValue>> = Mutex::new(None);
}

fn setup_tables(conn: &rusqlite::Connection) {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS scores (
        event_id     INT NOT NULL PRIMARY KEY,
        score_data   TEXT NOT NULL
    );").unwrap();
}

pub fn live_completed(event_id: u32, uid: i64, score: i64, star_level: i64) {
    if uid == 0 || score == 0 {
        return;
    }

    let info = DATABASE.lock_and_select("SELECT score_data FROM scores WHERE event_id=?1", params!(event_id)).unwrap_or(String::from("[]"));
    let scores = jzon::parse(&info).unwrap();

    let mut result = array![];
    let mut current = 0;
    let mut added = false;
    for i in 0..10000 {
        if current >= 10000 {
            break;
        }
        if scores[i].is_empty() && !added {
            added = true;
            result.push(object!{user: uid, score: score, star_level: star_level}).unwrap();
        }
        if scores[i].is_empty() {
            break;
        }
        if scores[i]["score"].as_i64().unwrap() < score && !added {
            added = true;
            result.push(object!{user: uid, score: score, star_level: star_level}).unwrap();
            current += 1;
            if current >= 10000 {
                break;
            }
        }
        if scores[i]["user"].as_i64().unwrap() == uid && !added {
            return;
        }
        if scores[i]["user"].as_i64().unwrap() == uid {
            continue;
        }
        result.push(scores[i].clone()).unwrap();
        current += 1;
    }

    if added {
        if DATABASE.lock_and_select("SELECT score_data FROM scores WHERE event_id=?1", params!(event_id)).is_ok() {
            DATABASE.lock_and_exec("UPDATE scores SET score_data=?1 WHERE event_id=?2", params!(jzon::stringify(result), event_id));
        } else {
            DATABASE.lock_and_exec("INSERT INTO scores (score_data, event_id) VALUES (?1, ?2)", params!(jzon::stringify(result), event_id));
        }
    }
}

// Takes every row matching `gone` off every event's board, the same as
// clear_rate::remove_board_entries does for the song boards
pub fn remove_board_entries(gone: impl Fn(i64) -> bool) {
    let events = DATABASE.lock_and_select_all("SELECT event_id FROM scores", params!()).unwrap_or(array![]);
    for event in events.members() {
        let event_id = event.as_i64().unwrap_or(0);
        let scores = get_raw_info(event_id as u32);
        let mut kept = array![];
        for entry in scores.members().filter(|entry| !gone(entry["user"].as_i64().unwrap_or(0))) {
            kept.push(entry.clone()).unwrap();
        }
        if kept.len() != scores.len() {
            DATABASE.lock_and_exec("UPDATE scores SET score_data=?1 WHERE event_id=?2", params!(jzon::stringify(kept), event_id));
        }
    }
    crate::lock_onto_mutex!(CACHED_DATA).take();
}

pub fn get_raw_info(event: u32) -> JsonValue {
    let info = DATABASE.lock_and_select("SELECT score_data FROM scores WHERE event_id=?1", params!(event)).unwrap_or(String::from("[]"));
    jzon::parse(&info).unwrap()
}

fn get_json() -> JsonValue {
    let events = DATABASE.lock_and_select_all("SELECT event_id FROM scores", params!()).unwrap();
    let mut rv = object!{};
    for event in events.members() {
        rv[event.to_string()] = array![];
        let scores = jzon::parse(&DATABASE.lock_and_select("SELECT score_data FROM scores WHERE event_id=?1", params!(event.as_i64().unwrap())).unwrap()).unwrap();

        let mut i = 1;
        for score in scores.members() {
            // The cached ranking json keeps every card unproxied; event.rs
            // re-proxies per requesting client's protocol version
            let user = guest::get_user(score["user"].as_i64().unwrap(), &object![], guest::UserView::Ranking, u32::MAX);
            rv[event.to_string()].push(object!{
                "rank": i,
                "user_detail": user,
                "score": score["score"].as_i64().unwrap(),
                "star_level": score["star_level"].as_i64().unwrap()
            }).unwrap();
            i += 1;
        }
    }
    object!{
        "cache": rv,
        "last_updated": global::timestamp()
    }
}

pub async fn get_scores_json() -> JsonValue {
    let cache = {
        let mut result = crate::lock_onto_mutex!(CACHED_DATA);
        if result.is_none() {
            result.replace(get_json());
        }
        result.as_ref().unwrap().clone()
    };
    let rv = cache["cache"].clone();
    if cache["last_updated"].as_u64().unwrap() + (60 * 60) < global::timestamp() {
        let mut result = crate::lock_onto_mutex!(CACHED_DATA);
        let new = get_json();
        result.replace(new.clone());
    }
    rv
}
