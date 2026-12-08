use jzon::{array, object, JsonValue};
use actix_web::{web, HttpRequest, Responder};
use rand::RngExt;
use lazy_static::lazy_static;

use crate::router::{arcade, databases, global, items, userdata, Login, Session, Api};
use crate::router::clear_rate::live_completed;
use crate::router::tools::guest;

pub fn routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/live")
            .route("/guest", web::post().to(guest))
            .route("/mission", web::post().to(mission))
            .route("/ranking", web::post().to(crate::router::clear_rate::ranking))
            .route("/clearRate", web::get().to(crate::router::clear_rate::clearrate))
            .route("/start", web::post().to(start))
            .route("/end", web::post().to(end))
            .route("/skip", web::post().to(skip))
            .route("/retire", web::post().to(retire))
            .route("/continue", web::post().to(continuee))
            .route("/reward", web::post().to(reward))
    );
}


async fn retire(Session { key, body }: Session) -> impl Responder {
    // An arcade song whose life gauge emptied is played out and reported here,
    // not at /live/end: there is no cleared flag on the end wire and live_end_ex
    // records a clear unconditionally. So this is the only place the cabinet's
    // ledger can learn about a failed song, and it has to look before live_retire
    // sweeps the start record that proves the song was a cabinet's. Nothing about
    // an ordinary retire changes: an unflagged start answers None here.
    let arcade_user = arcade::arcade_retire_user(&key, &body);
    live_retire(&key, &body);
    if let Some(user_id) = arcade_user {
        arcade::record_play(user_id, &body, false);
    }
    if body["live_score"]["play_time"].as_i64().unwrap_or(0) > 5 {
        // Body-derived, so defaulted rather than unwrapped: a retire is not worth a
        // panicked worker either (live_completed ignores an unknown id/level).
        live_completed(body["master_live_id"].as_i64().unwrap_or(0), body["level"].as_i32().unwrap_or(0), true, 0, 0);
    }
    Api(Some(object!{
        "stamina": {},
        "item_list": [],
        "event_point_list": []
    }))
}

async fn reward(Session { key, body }: Session) -> impl Responder {
    let user = userdata::get_acc(&key);
    let live_id = body["master_live_id"].as_i64().unwrap();
    let cleared = get_clear_count(live_id, &user) > 0;

    let mut ensured_list = array![];
    let mut random_list = array![];
    for data in databases::CLEAR_REWARD.members() {
        if data["masterLiveId"].as_i64().unwrap() != live_id {
            continue;
        }
        if data["getableCount"].as_i64().unwrap() == 0 {
            continue;
        }
        let entry = object!{
            master_live_clear_reward_id: data["id"].clone(),
            type: data["type"].clone(),
            value: data["value"].clone(),
            amount: data["amount"].clone(),
            getable_count: data["getableCount"].clone(),
            received_count: if data["type"] == 1 && cleared { 1 } else { 0 }
        };
        if data["type"] == 1 {
            ensured_list.push(entry).unwrap();
        } else {
            random_list.push(entry).unwrap();
        }
    }

    Api(Some(object!{
        "ensured_list": ensured_list,
        "random_list": random_list
    }))
}

fn random_number(lowest: usize, highest: usize) -> usize {
    if lowest == highest {
        return lowest;
    }
    assert!(lowest < highest);
    
    rand::rng().random_range(lowest..highest + 1)
}

async fn guest(req: HttpRequest, Login(key): Login) -> impl Responder {
    let protocol = crate::router::global::client_protocol_version(&req);
    let user_id = userdata::get_acc(&key)["user"]["id"].as_i64().unwrap();
    let friends = userdata::get_acc_friends(&key);
    let user = userdata::get_acc(&key);
    
    let mut guest_list = array![];
    if user["tutorial_step"].as_i32().unwrap() != 130 {
        guest_list.push(object!{
            "user": {
                "name": "A VERY Nice Guest",
                "comment": "Enjoy your first live show!",
                "exp": 900,
                "main_deck_slot": 1,
                "favorite_master_card_id": 10010013,
                "favorite_card_evolve": 0,
                "guest_smile_master_card_id": 10010013,
                "guest_cool_master_card_id": 10010013,
                "guest_pure_master_card_id": 10010013,
                "friend_request_disabled": 1,
                "master_title_ids": [3000001,0],
                "profile_settings": [1,2,3,4,5,6,7],
                "last_login_time": 1708699449
            },
            "favorite_card": {
                "id": 0,
                "master_card_id": 10010013,
                "exp": 1025,
                "skill_exp": 0,
                "evolve": []
            },
            "guest_smile_card": {
                "id": 0,
                "master_card_id": 10010013,
                "exp": 1025,
                "skill_exp": 0,
                "evolve": []
            },
            "guest_cool_card": {
                "id": 0,
                "master_card_id": 10010013,
                "exp": 1025,
                "skill_exp": 0,
                "evolve": []
            },
            "guest_pure_card": {
                "id": 0,
                "master_card_id": 10010013,
                "exp": 1025,
                "skill_exp": 0,
                "evolve": []
            },
            "status":0
        }).unwrap();
    } else {
        if !friends["friend_user_id_list"].is_empty() {
            guest_list.push(guest::get_user(friends["friend_user_id_list"][random_number(0, friends["friend_user_id_list"].len() - 1)].as_i64().unwrap(), &friends, guest::UserView::Card, protocol)).unwrap();
        }
        let expected: usize = 5;
        if guest_list.len() < expected {
            let mut random = userdata::get_random_uids((expected-guest_list.len()) as i32);
            let index = random.members().position(|r| *r.to_string() == user_id.to_string());
            if index.is_some() {
                random.array_remove(index.unwrap());
            }
            
            for uid in random.members() {
                let guest = guest::get_user(uid.as_i64().unwrap(), &friends, guest::UserView::Card, protocol);
                if guest["user"]["friend_request_disabled"] == 1 || guest.is_empty() {
                    continue;
                }
                guest_list.push(guest).unwrap();
            }
        }
        if guest_list.is_empty() {
            guest_list.push(object!{
                "user": {
                    "name": "A sad Guest",
                    "comment": "Cant believe you're the only person on this server!",
                    "exp": 900,
                    "main_deck_slot": 1,
                    "favorite_master_card_id": 10010013,
                    "favorite_card_evolve": 0,
                    "guest_smile_master_card_id": 10010013,
                    "guest_cool_master_card_id": 10010013,
                    "guest_pure_master_card_id": 10010013,
                    "friend_request_disabled": 1,
                    "master_title_ids": [3000001,0],
                    "profile_settings": [1,2,3,4,5,6,7],
                    "last_login_time": 1708699449
                },
                "favorite_card": {
                    "id": 0,
                    "master_card_id": 10010013,
                    "exp": 1025,
                    "skill_exp": 0,
                    "evolve": []
                },
                "guest_smile_card": {
                    "id": 0,
                    "master_card_id": 10010013,
                    "exp": 1025,
                    "skill_exp": 0,
                    "evolve": []
                },
                "guest_cool_card": {
                    "id": 0,
                    "master_card_id": 10010013,
                    "exp": 1025,
                    "skill_exp": 0,
                    "evolve": []
                },
                "guest_pure_card": {
                    "id": 0,
                    "master_card_id": 10010013,
                    "exp": 1025,
                    "skill_exp": 0,
                    "evolve": []
                },
                "status":0
            }).unwrap();
        }
    }
    
    Api(Some(object!{
        "guest_list": guest_list
    }))
}

async fn mission() -> impl Responder {
    //todo
    Api(Some(object!{
        "score_ranking": "",
        "combo_ranking": "",
        "clear_count_ranking": ""
    }))
}

fn check_for_stale_data(server_data: &mut JsonValue, live_id: i64) {
    let mut expired = array![];
    let curr_time = global::timestamp();
    for (i, live) in server_data["last_live_started"].members().enumerate() {
        // A record with no readable expiry is treated as expired rather than panicking:
        // start_live always writes one, so this is a corrupt/hand-edited row.
        let stale = live["expire_date_time"].as_u64().unwrap_or(0) < curr_time;
        if stale || live["master_live_id"] == live_id {
            expired.push(i).unwrap();
        }
        if stale {
            // User closed game after losing. Count this as a fail.
            live_completed(live["master_live_id"].as_i64().unwrap_or(0), live["level"].as_i32().unwrap_or(0), true, 0, 0);
        }
    }
    for i in expired.members() {
        server_data["last_live_started"].array_remove(i.as_usize().unwrap());
    }
}

fn get_end_live_deck_id(login_token: &str, body: &JsonValue) -> Option<i32> {
    let mut server_data = userdata::get_server_data(login_token);
    if server_data["last_live_started"].is_null() {
        server_data["last_live_started"] = array![];
    }
    let index = server_data["last_live_started"].members().position(|r| r["master_live_id"] == body["master_live_id"])?;
    let rv = server_data["last_live_started"][index]["deck_slot"].as_i32()?;

    check_for_stale_data(&mut server_data, body["master_live_id"].as_i64().unwrap_or(0));
    userdata::save_server_data(login_token, server_data);
    Some(rv)
}

// The whole payload the client POSTed to */start for this live, as recorded by
// start_live. /multi_live/end needs the boost and deck slot out of it, and its
// own request body carries neither.
pub fn get_started_live(login_token: &str, body: &JsonValue) -> Option<JsonValue> {
    let server_data = userdata::get_server_data(login_token);
    if server_data["last_live_started"].is_null() {
        return None;
    }
    let index = server_data["last_live_started"].members().position(|r| r["master_live_id"] == body["master_live_id"])?;
    Some(server_data["last_live_started"][index].clone())
}

// Claims the record start_live left behind: it is returned AND removed in one atomic
// step, so of N ends arriving together for one live exactly one gets Some and every other
// gets None. /multi_live/end awards off that Some and answers a None from current state,
// which is what makes its duplicate protection deliberate rather than a side effect of
// get_end_live_deck_id's shape (that one only consumed when the record carried a numeric
// deck_slot, and only long after the awarding decision had been taken).
//
// The stale sweep check_for_stale_data does is folded in unchanged: records past their
// hour count as a fail and go, so live_end_ex's own later sweep finds nothing left to
// count twice. live_completed is called after the transaction commits - it writes to a
// different database and has no business running inside this one's write lock.
//
// Solo /live/end is deliberately NOT routed through here: it still consumes its record
// inside live_end_ex exactly as it always did.
pub fn take_started_live(login_token: &str, body: &JsonValue) -> Option<JsonValue> {
    let live_id = body["master_live_id"].clone();
    let curr_time = global::timestamp();
    let mut failed: Vec<(i64, i32)> = Vec::new();

    let taken = userdata::modify_server_data(login_token, |server_data| {
        if server_data["last_live_started"].is_null() {
            server_data["last_live_started"] = array![];
        }
        let mut taken: Option<JsonValue> = None;
        let mut kept = array![];
        for live in server_data["last_live_started"].members() {
            let stale = live["expire_date_time"].as_u64().unwrap_or(0) < curr_time;
            let mine = live["master_live_id"] == live_id;
            if stale {
                // User closed game after losing. Count this as a fail.
                failed.push((
                    live["master_live_id"].as_i64().unwrap_or(0),
                    live["level"].as_i32().unwrap_or(0)
                ));
            }
            if mine && taken.is_none() {
                taken = Some(live.clone());
            } else if !stale && !mine {
                kept.push(live.clone()).unwrap();
            }
        }
        server_data["last_live_started"] = kept;
        taken
    });

    for (id, level) in failed {
        live_completed(id, level, true, 0, 0);
    }
    taken
}

pub fn get_end_live_event_id(login_token: &str, body: &JsonValue) -> Option<u32> {
    get_started_live(login_token, body)?["master_event_id"].as_u32()
}

pub fn live_retire(login_token: &str, body: &JsonValue) {
    let mut server_data = userdata::get_server_data(login_token);
    // A body with no master_live_id matches nothing (0 is not a live id); the stale sweep
    // still runs, which is all a retire with a malformed body can honestly do.
    check_for_stale_data(&mut server_data, body["master_live_id"].as_i64().unwrap_or(0));
    userdata::save_server_data(login_token, server_data);
}

pub fn start_live(login_token: &str, body: &JsonValue) {
    let mut server_data = userdata::get_server_data(login_token);
    if server_data["last_live_started"].is_null() {
        server_data["last_live_started"] = array![];
    }
    // Body-derived: /multi_live/start forwards a body this server never validated, and a
    // start with no live id must record a useless record rather than panic a worker.
    check_for_stale_data(&mut server_data, body["master_live_id"].as_i64().unwrap_or(0));
    let mut to_save = body.clone();
    // The user has 1 hour to complete a live
    to_save["expire_date_time"] = (global::timestamp() + (1 * 60 * 60)).into();
    server_data["last_live_started"].push(to_save).unwrap();

    userdata::save_server_data(login_token, server_data);
}

async fn start(Session { key, body }: Session) -> impl Responder {
    // A live starting on an arcade cabinet is a sighting for that cabinet: its
    // last_seen is what the TTL sweeper measures, and a machine in daily use
    // must never age out from under its own players.
    arcade::live_started(&key, &body);
    start_live(&key, &body);
    Api(Some(array![]))
}

pub async fn event_start(Session { key, body }: Session) -> impl Responder {
    start_live(&key, &body);
    Api(Some(array![]))
}

async fn continuee(Login(key): Login) -> impl Responder {
    let mut user = userdata::get_acc(&key);
    
    items::remove_gems(&mut user, 100);
    
    userdata::save_acc(&key, user.clone());
    
    Api(Some(object!{
        gem: user["gem"].clone()
    }))
}

fn get_clear_count(id: i64, user: &JsonValue) -> i64 {
    let mut rv = 0;
    for current in user["live_list"].members() {
        if current["master_live_id"] == id {
            rv += current["clear_count"].as_i64().unwrap();
        }
    }
    rv
}

// `record_high_score=false` plays this live for the clear count and the max combo but
// leaves the stored high score alone: it enters the keep-best comparison below as 0, so
// the existing record always wins and is what gets reported back. That is the official
// treatment of a public multi live ("本イベントでは HIGH SCOREは更新されません"), which
// /multi_live/end asks for — see the score-board note in live_end_ex.
pub fn update_live_data(user: &mut JsonValue, data: &JsonValue, add: bool, record_high_score: bool) -> JsonValue {
    if user["tutorial_step"].as_i32().unwrap() < 130 {
        return JsonValue::Null;
    }

    // Every field here comes off the request body, so a malformed end must not panic a
    // worker: a missing id/level/score reads as 0, which is what an empty live record
    // would have held anyway.
    let mut rv = object!{
        "master_live_id": data["master_live_id"].as_i64().unwrap_or(0),
        "level": data["level"].as_i64().unwrap_or(0),
        "clear_count": 1,
        "high_score": if record_high_score { data["live_score"]["score"].as_i64().unwrap_or(0) } else { 0 },
        "max_combo": data["live_score"]["max_combo"].as_i64().unwrap_or(0),
        "auto_enable": 1, //whats this?
        "updated_time": global::timestamp()
    };
    
    let mut has = false;
    for current in user["live_list"].members_mut() {
        if current["master_live_id"] == rv["master_live_id"] && (current["level"] == rv["level"] || data["level"].as_i32().unwrap_or(0) == 0) {
            has = true;
            if add {
                rv["clear_count"] = (current["clear_count"].as_i64().unwrap() + 1).into();
            }
            current["clear_count"] = rv["clear_count"].clone();
            
            if rv["high_score"].as_i64().unwrap() > current["high_score"].as_i64().unwrap() {
                current["high_score"] = rv["high_score"].clone();
            } else {
                rv["high_score"] = current["high_score"].clone();
            }
            
            if rv["max_combo"].as_i64().unwrap() > current["max_combo"].as_i64().unwrap() {
                current["max_combo"] = rv["max_combo"].clone();
            } else {
                rv["max_combo"] = current["max_combo"].clone();
            }
            current["updated_time"] = rv["updated_time"].clone();
            rv["level"] = current["level"].clone();
            if data["level"].as_i32().unwrap_or(0) != 0 {
                break;
            }
        }
    }
    if !has {
        user["live_list"].push(rv.clone()).unwrap()
    }
    rv
}
pub fn update_live_mission_data(user: &mut JsonValue, data: &JsonValue) {
    if user["tutorial_step"].as_i32().unwrap() < 130 {
        return;
    }
    
    let rv = object!{
        "master_live_id": data["master_live_id"].as_i64().unwrap(),
        "clear_master_live_mission_ids": data["clear_master_live_mission_ids"].clone()
    };
    
    for current in user["live_mission_list"].members_mut() {
        if current["master_live_id"] == rv["master_live_id"] {
            for id in data["clear_master_live_mission_ids"].members() {
                if !current["clear_master_live_mission_ids"].contains(id.as_i32().unwrap()) {
                    current["clear_master_live_mission_ids"].push(id.as_i32().unwrap()).unwrap();
                }
            }
            return;
        }
    }
    user["live_mission_list"].push(rv.clone()).unwrap();
}

// Folds another account's song records into this one: per song and level the
// better high score and max combo, the clear counts added together, and every
// live mission either account cleared.
pub fn merge_live_records(user: &mut JsonValue, from: &JsonValue) {
    if !user["live_list"].is_array() {
        user["live_list"] = array![];
    }
    for record in from["live_list"].members() {
        let existing = user["live_list"].members_mut().find(|current|
            current["master_live_id"] == record["master_live_id"] && current["level"] == record["level"]
        );
        let Some(current) = existing else {
            user["live_list"].push(record.clone()).unwrap();
            continue;
        };
        for key in ["high_score", "max_combo", "updated_time"] {
            if record[key].as_i64().unwrap_or(0) > current[key].as_i64().unwrap_or(0) {
                current[key] = record[key].clone();
            }
        }
        current["clear_count"] = (current["clear_count"].as_i64().unwrap_or(0) + record["clear_count"].as_i64().unwrap_or(0)).into();
    }
    for record in from["live_mission_list"].members() {
        update_live_mission_data(user, record);
    }
}

fn get_live_mission_completed_ids(user: &JsonValue, live_id: i64, score: i64, combo: i64, clear_count: i64, level: i64, full_combo: bool, all_perfect: bool) -> Option<JsonValue> {
    let live_info = &databases::LIVE_LIST[live_id.to_string()];
    let mut out = array![];
    let combo_info = &databases::MISSION_COMBO_DATA[live_info["masterMusicId"].to_string()];
    
    for data in databases::MISSION_DATA.members() {
        match data["type"].as_i32()? {
            1 => {
                if live_info[&format!("score{}", data["value"])].as_i64()? <= score {
                    out.push(data["id"].as_i32()?).ok()?;
                }
            },
            2 => {
                if combo_info["valueList"][data["value"].to_string().parse::<usize>().ok()?].as_i64()? <= combo {
                    out.push(data["id"].as_i32()?).ok()?;
                }
            },
            3 => {
                if full_combo && data["level"].as_i64()? == level {
                    out.push(data["id"].as_i32()?).ok()?;
                }
            },
            4 => {
                if clear_count >= data["value"].to_string().parse::<i64>().ok()? {
                    out.push(data["id"].as_i32()?).ok()?;
                }
            },
            5 => {
                if full_combo && all_perfect && data["level"].as_i64()? == level {
                    out.push(data["id"].as_i32()?).ok()?;
                }
            },
            _ => {}
        }
    }
    let mut rv = array![];
    for current in user["live_mission_list"].members() {
        if current["master_live_id"] == live_id {
            for id in out.members() {
                if !current["clear_master_live_mission_ids"].contains(id.as_i32().unwrap()) {
                    rv.push(id.as_i32().unwrap()).unwrap();
                }
            }
            return Some(rv);
        }
    }
    Some(out)
}

fn mission_reward_reason(mission_type: i64, jp: bool) -> &'static str {
    match mission_type {
        1 => if jp { "楽曲のスコアランク達成報酬です。" } else { "Song Score Rank reward." },
        2 => if jp { "楽曲のコンボ達成報酬です。" } else { "Song Combo reward." },
        3 => if jp { "楽曲のフルコンボ達成報酬です。" } else { "Song Full Combo reward." },
        _ => if jp { "楽曲のクリア回数達成報酬です。" } else { "Song Clear Count reward." },
    }
}

fn give_mission_rewards(user: &mut JsonValue, home: &mut JsonValue, missions: &JsonValue, user_missions: &mut JsonValue, cleared_missions: &mut JsonValue, chats: &mut JsonValue, multiplier: i64, jp: bool) -> JsonValue {
    let mut rv = array![];
    for data in databases::MISSION_DATA.members() {
        if !missions.contains(data["id"].as_i32().unwrap()) {
            continue;
        }
        if data["masterLiveMissionRewardId"].as_i64().unwrap() == 0 {
            continue;
        }
        let reward = databases::MISSION_REWARD_DATA[data["masterLiveMissionRewardId"].to_string()].clone();
        let reason = mission_reward_reason(data["type"].as_i64().unwrap_or(0), jp);
        items::gift_item_basic(reward["value"].as_i32().unwrap(), reward["amount"].as_i64().unwrap(), reward["type"].as_i32().unwrap(), reason, home);
    }
    if items::give_gift_basic(3, 16005001, 5 * multiplier, user, user_missions, cleared_missions, chats) {
        rv.push(object!{"type":3,"value":16005001,"level":0,"amount":5 * multiplier}).unwrap();
    }
    if items::give_gift_basic(3, 17001001, 1, user, user_missions, cleared_missions, chats) {
        rv.push(object!{"type":3,"value":17001001,"level":0,"amount":1}).unwrap();
    }
    rv
}
// [requiredBond, missionId] pairs for a character's bond missions, lowest first.
pub fn bond_missions(character: i64) -> &'static JsonValue {
    &databases::CHARACTER_BOND_MISSIONS[character.to_string()]
}

const MAX_BOND: i64 = 500000;

lazy_static! {
    static ref BOND_WEIGHT: JsonValue = {
        array![1, 1, 2, 2, 5, 2, 2, 1, 1]
    };
    static ref CHATS: JsonValue = {
        array![1, 1000, 2000, 3500, 5000, 6000, 7000, 8000, 9000, 10000, 11000, 12500, 13000, 13500, 15000]
    };
}

fn character_bond(character_list: &JsonValue, character: i64) -> i64 {
    for c in character_list.members() {
        if c["master_character_id"].as_i64() == Some(character) {
            return c["exp"].as_i64().unwrap_or(0);
        }
    }
    0
}

fn set_character_bond(character_list: &mut JsonValue, character: i64, exp: i64) {
    for c in character_list.members_mut() {
        if c["master_character_id"].as_i64() == Some(character) {
            c["exp"] = exp.into();
            return;
        }
    }
    character_list.push(object!{
        master_character_id: character,
        exp: exp
    }).unwrap();
}

fn get_live_character_list(lp_used: i32, deck_id: i32, user: &mut JsonValue, missions: &mut JsonValue, completed_missions: &mut JsonValue, chats: &mut JsonValue) -> JsonValue {
    let card_list = user["card_list"].clone();
    let deck = user["deck_list"][(deck_id - 1) as usize]["main_card_ids"].clone();
    let tutorial_step = user["tutorial_step"].as_i32().unwrap();
    let mut character_list = user["character_list"].clone();

    // [1,1,2,2,5,2,2,1,1]
    let mut chars: Vec<i64> = vec![];
    let mut gains: Vec<i64> = vec![];
    for data in card_list.members() {
        let id = data["id"].as_i64().unwrap_or(0);
        let mcid = data["master_card_id"].as_i64().unwrap_or(0);
        let index = match deck.members().position(|r| r.as_i64() == Some(id) || r.as_i64() == Some(mcid)) {
            Some(x) => x,
            None => continue
        };
        // card_info falls through to the custom-card db, so a runtime card in
        // the deck still earns its character's bond
        let character = match crate::router::custom_card::card_info(mcid)["masterCharacterId"].as_i64() {
            Some(c) => c,
            None => continue
        };
        // Tutorial lives award no bond.
        let weight = if tutorial_step >= 130 {
            BOND_WEIGHT[index].as_i64().unwrap_or(0) * (lp_used as i64 / 10)
        } else {
            0
        };
        if let Some(p) = chars.iter().position(|c| *c == character) {
            gains[p] += weight;
        } else {
            chars.push(character);
            gains.push(weight);
        }
    }

    let mut rv = array![];
    for (idx, &character) in chars.iter().enumerate() {
        let before = character_bond(&character_list, character);
        let after = (before + gains[idx]).min(MAX_BOND);
        set_character_bond(&mut character_list, character, after);

        let tiers = bond_missions(character);
        if gains[idx] > 0 && !tiers.is_empty() {
            let mut tier = 0;
            let mut status = items::get_mission_status(tiers[0][1].as_i64().unwrap(), missions);
            if status.is_empty() && tiers.len() > 1 {
                tier = 1;
                status = items::get_mission_status(tiers[1][1].as_i64().unwrap(), missions);
            }
            if status["status"].as_i32().unwrap_or(0) <= 1 {
                let completed = after >= tiers[tier][0].as_i64().unwrap();
                if let Some(m) = items::update_mission_status(tiers[tier][1].as_i64().unwrap(), 0, completed, false, gains[idx], missions) {
                    completed_missions.push(m).unwrap();
                }
            }
        }

        rv.push(object!{
            master_character_id: character,
            exp: after,
            before_exp: before
        }).unwrap();
    }

    if tutorial_step >= 130 {
        for data in rv.members() {
            let character = data["master_character_id"].as_i64().unwrap();
            let chat_missions = &databases::CHARACTER_CHAT_MISSIONS[character.to_string()];
            for (step, chat) in CHATS.members().enumerate() {
                if chat.as_i64().unwrap() > data["exp"].as_i64().unwrap() {
                    break;
                }
                if crate::router::chat::add_chat(character, 1, chats) {
                    if let Some(mission_id) = chat_missions[step][1].as_i64() {
                        items::update_mission_status(mission_id, 0, true, true, 1, missions);
                        completed_missions.push(mission_id).unwrap();
                    }
                }
            }
        }
    }

    user["character_list"] = character_list;
    rv
}

pub fn live_end(req: &HttpRequest, key: &str, body: &JsonValue, skipped: bool) -> JsonValue {
    live_end_ex(req, key, body, skipped, true, true)
}

// consume_lp=false is for lives whose stamina was already taken up front
// (/multi_live/start does that, because its response reports consumed_stamina).
// Everything else still scales off lp_used, so the caller injects use_lp.
//
// update_score_board=false plays the live without recording a score anywhere: neither the
// account's own high score for the song nor the per-song board /live/ranking serves. Only
// /multi_live/end passes false, and only for a PUBLIC (random matchmaking) room — see the
// privacy note there. Everything else about the live is untouched: the clear count, the
// max combo, the clear-rate counters, missions and every reward are computed off this
// play's own score exactly as they always were.
pub fn live_end_ex(req: &HttpRequest, key: &str, body: &JsonValue, skipped: bool, consume_lp: bool, update_score_board: bool) -> JsonValue {
    let mut user2 = userdata::get_acc_home(&key);
    let mut user = userdata::get_acc(&key);
    let mut user_missions = userdata::get_acc_missions(&key);
    let mut chats = userdata::get_acc_chats(&key);

    // Read once, off the request, with a default each: a client (or a replayed/forged
    // POST) that omits a field must get a wrong-but-harmless result, not a panicked
    // worker. /multi_live/end is the reachable path — it forwards a body this handler
    // never validated — but the solo path gets the same treatment, and for a well-formed
    // body every one of these is exactly what the old unwrap produced.
    let live_id = body["master_live_id"].as_i64().unwrap_or(0);
    let level = body["level"].as_i64().unwrap_or(0);
    let score = body["live_score"]["score"].as_i64().unwrap_or(0);
    let max_combo = body["live_score"]["max_combo"].as_i64().unwrap_or(0);

    let jp = items::get_region(req.headers());
    let first_clear = !skipped
        && user["tutorial_step"].as_i32().unwrap() >= 130
        && get_clear_count(live_id, &user) == 0;

    let live = if skipped {
        items::use_item(&object!{
            value: 21000001,
            amount: 1,
            consumeType: 4
        }, body["live_boost"].as_i64().unwrap_or(0), &mut user);
        update_live_data(&mut user, &object!{
            master_live_id: body["master_live_id"].clone(),
            level: 0,
            live_score: {
                score: 1,
                max_combo: 1
            }
        }, false, update_score_board)
    } else {
        update_live_data(&mut user, &body, true, update_score_board)
    };
    
    //1273009, 1273010, 1273011, 1273012
    let mut cleared_missions = items::advance_variable_mission(1105001, 1105017, 1, &mut user_missions);
    for id in super::beginner_mission::advance(5, None, 1, &mut user_missions).members() {
        cleared_missions.push(id.clone()).unwrap();
    }
    if !skipped {
        let started = get_started_live(key, body).unwrap_or(JsonValue::Null);
        if started["is_omakase"] == 1 {
            for id in super::beginner_mission::advance(62, None, 1, &mut user_missions).members() { cleared_missions.push(id.clone()).unwrap(); }
        }
        let boost = started["live_boost"].as_i64().or(body["live_boost"].as_i64()).unwrap_or(0);
        for id in super::beginner_mission::advance(6, Some(boost), 1, &mut user_missions).members() { cleared_missions.push(id.clone()).unwrap(); }
    }
    if body["master_live_id"].to_string().len() > 1 {
        let id = body["master_live_id"].to_string().split("").collect::<Vec<_>>()[2].parse::<i64>().unwrap_or(0);
        if (1..=4).contains(&id) {
            let to_push = items::completed_daily_mission(1273009 + id - 1, &mut user_missions);
            for data in to_push.members() {
                cleared_missions.push(data.as_i32().unwrap()).unwrap();
            }
        }
    }
    
    // The account the per-song board is keyed by, or 0 to leave the board alone —
    // clear_rate::update_live_score's own "no user, no board entry" guard, which is how
    // /live/retire already counts a play it must not rank. The clear-rate counters still
    // get the play either way: a public multi live really was played. A cabinet's
    // guest credit is kept off the board too.
    let uid = user["user"]["id"].as_i64().unwrap();
    let board_uid = if update_score_board && !arcade::is_guest_account(uid) { uid } else { 0 };

    let missions;
    if skipped {
        live_completed(live_id, live["level"].as_i32().unwrap_or(0), false, live["high_score"].as_i64().unwrap_or(0), board_uid);
        let clear_count = get_clear_count(live_id, &user);

        missions = get_live_mission_completed_ids(&user, live_id, live["high_score"].as_i64().unwrap_or(0), live["max_combo"].as_i64().unwrap_or(0), clear_count, live["level"].as_i64().unwrap_or(0), false, false).unwrap_or(array![]);
    } else {
        live_completed(live_id, level as i32, false, score, board_uid);
        let clear_count = get_clear_count(live_id, &user);

        let is_full_combo = (body["live_score"]["good"].as_i32().unwrap_or(1) + body["live_score"]["bad"].as_i32().unwrap_or(1) + body["live_score"]["miss"].as_i32().unwrap_or(1)) == 0;

        let is_perfect = is_full_combo && body["live_score"]["great"].as_i32().unwrap_or(1) == 0;

        missions = get_live_mission_completed_ids(&user, live_id, score, max_combo, clear_count, level, is_full_combo, is_perfect).unwrap_or(array![]);
    
        if is_full_combo {
            if items::advance_mission(1176001, 1, 1, &mut user_missions).is_some() {
                cleared_missions.push(1176001).unwrap();
            }
            if items::advance_mission(1176002, 1, 100, &mut user_missions).is_some() {
                cleared_missions.push(1176002).unwrap();
            }
            if items::advance_mission(1176003, 1, 200, &mut user_missions).is_some() {
                cleared_missions.push(1176003).unwrap();
            }
            if items::advance_mission(1176004, 1, 300, &mut user_missions).is_some() {
                cleared_missions.push(1176004).unwrap();
            }
            if items::advance_mission(1176005, 1, 400, &mut user_missions).is_some() {
                cleared_missions.push(1176005).unwrap();
            }
            if items::advance_mission(1176006, 1, 500, &mut user_missions).is_some() {
                cleared_missions.push(1176006).unwrap();
            }
        }
        if is_perfect && items::advance_mission(1177001, 1, 1, &mut user_missions).is_some() {
            cleared_missions.push(1177001).unwrap();
        }
        if is_perfect && level == 4 && items::advance_mission(1177002, 1, 1, &mut user_missions).is_some() {
            cleared_missions.push(1177002).unwrap();
        }
    }
    
    update_live_mission_data(&mut user, &object!{
        master_live_id: live_id,
        clear_master_live_mission_ids: missions.clone()
    });
    
    let lp_used: i32 = body["use_lp"].as_i32().unwrap_or(10 * body["live_boost"].as_i32().unwrap_or(0));

    let mut reward_list = give_mission_rewards(&mut user, &mut user2, &missions, &mut user_missions, &mut cleared_missions, &mut chats, (lp_used / 10) as i64, jp);

    if consume_lp {
        items::lp_modification(&mut user, lp_used as u64, true);
    }

    items::give_exp(lp_used, &mut user, &mut user_missions, &mut cleared_missions);

    items::give_points(1, 75 * lp_used as i64, &mut user, &mut user_missions, &mut cleared_missions);

    if first_clear {
        items::give_primogems(60, &mut user);
        user["gem"]["total"] = (user["gem"]["charge"].as_i64().unwrap() + user["gem"]["free"].as_i64().unwrap()).into();
        reward_list.push(object!{
            type: 1,
            value: 1,
            level: 0,
            amount: 60,
            drop_info: {
                first_reward: 1,
                getable_count: 1,
                remaining_getable_count: 0
            }
        }).unwrap();
    }

    let deck_slot = get_end_live_deck_id(&key, &body).unwrap_or(body["deck_slot"].as_i32().unwrap_or(user["user"]["main_deck_slot"].as_i32().unwrap()));
    let characters = get_live_character_list(lp_used, deck_slot, &mut user, &mut user_missions, &mut cleared_missions, &mut chats);
    for id in super::beginner_mission::refresh(&user, &mut user_missions).members() { cleared_missions.push(id.clone()).unwrap(); }
    super::story::refresh(&user, &mut user_missions);

    userdata::save_acc(&key, user.clone());
    userdata::save_acc_home(&key, user2.clone());
    userdata::save_acc_missions(&key, user_missions);
    userdata::save_acc_chats(&key, chats);

    let mut rv = object!{
        "item_list": user["item_list"].clone(),
        "point_list": user["point_list"].clone(),
        "live": live.clone(),
        "clear_master_live_mission_ids": missions,
        "user": user["user"].clone(),
        "stamina": user["stamina"].clone(),
        "character_list": characters,
        "reward_list": reward_list,
        "gift_list": user2["home"]["gift_list"].clone(),
        "clear_mission_ids": cleared_missions,
        "event_point_reward_list": [],
        "ranking_change": [],
        "event_member": [],
        "event_ranking_data": []
    };
    if first_clear {
        rv["gem"] = user["gem"].clone();
    }
    if skipped {
        rv["high_score"] = live["high_score"].clone();
    }
    rv
}

async fn end(req: HttpRequest, Session { key, body }: Session) -> impl Responder {
    // "arcade": true - a credit in the cabinet already paid for this play, so LP
    // is neither read nor decremented. The seam is the one /multi_live/end uses
    // (live_end_ex's consume_lp), with use_lp injected as one normal 1x play, so
    // every reward, the EXP, the bonds, the high score and the clear all record
    // exactly as they do for a phone player. The flag is only honoured for an
    // account that really belongs to a cabinet - see arcade::arcade_play_user.
    if let Some(user_id) = arcade::arcade_play_user(&key, &body) {
        let body = arcade::live_end_body(&body);
        let rv = live_end_ex(&req, &key, &body, false, false, true);
        arcade::record_play(user_id, &body, true);
        return Api(Some(rv));
    }
    Api(Some(live_end(&req, &key, &body, false)))
}

async fn skip(req: HttpRequest, Session { key, body }: Session) -> impl Responder {
    Api(Some(live_end(&req, &key, &body, true)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::test::TestRequest;

    const STOCK_LIVE_ID: i64 = 1100101;

    fn register_account(token: &str) {
        let mut user = userdata::get_acc(token);
        user["tutorial_step"] = 130.into();
        userdata::save_acc(token, user);
    }

    fn record_clear(token: &str, live_id: i64, level: i64, score: i64, combo: i64) {
        let mut user = userdata::get_acc(token);
        update_live_data(&mut user, &object!{
            master_live_id: live_id,
            level: level,
            live_score: { score: score, max_combo: combo }
        }, true, true);
        userdata::save_acc(token, user);
    }

    fn pulled_clear_count(token: &str, live_id: i64) -> i64 {
        get_clear_count(live_id, &userdata::get_acc(token))
    }

    // The same clear with the score board switched off, which is what live_end_ex does for
    // a multi live played in a PUBLIC room. Returns the `live` record the client is
    // answered with.
    fn record_unscored_clear(token: &str, live_id: i64, level: i64, score: i64, combo: i64) -> JsonValue {
        let mut user = userdata::get_acc(token);
        let live = update_live_data(&mut user, &object!{
            master_live_id: live_id,
            level: level,
            live_score: { score: score, max_combo: combo }
        }, true, false);
        userdata::save_acc(token, user);
        live
    }

    fn stored_live(token: &str, live_id: i64) -> JsonValue {
        userdata::get_acc(token)["live_list"]
            .members()
            .find(|l| l["master_live_id"] == live_id)
            .cloned()
            .unwrap_or(JsonValue::Null)
    }

    // /multi_live/end's score-board branch, at the write it actually gates. live_end_ex
    // itself cannot be driven from a test (items::get_region reaches the clap parser, which
    // rejects the harness's own arguments), so the two halves of the gate are pinned where
    // they live: the account's own high score here, and the per-song board next door in
    // clear_rate.
    //
    // A PRIVATE room is the unchanged path: it records exactly like a solo live, keep-best.
    #[test]
    fn a_private_multi_live_records_its_score_keep_best() {
        let _lock = crate::runtime::lock_test_data_path();
        let token = "sb_private_room";
        register_account(token);

        record_clear(token, STOCK_LIVE_ID, 4, 500000, 320);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["high_score"], 500000);

        // A better score wins...
        record_clear(token, STOCK_LIVE_ID, 4, 600000, 340);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["high_score"], 600000);

        // ...and a worse one never overwrites it.
        record_clear(token, STOCK_LIVE_ID, 4, 100000, 20);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["high_score"], 600000);
        assert_eq!(pulled_clear_count(token, STOCK_LIVE_ID), 3);
    }

    // A PUBLIC room is the official behaviour: the play counts, the score does not.
    #[test]
    fn a_public_multi_live_leaves_the_high_score_alone() {
        let _lock = crate::runtime::lock_test_data_path();
        let token = "sb_public_room";
        register_account(token);

        record_clear(token, STOCK_LIVE_ID, 4, 500000, 320);

        // A score that would beat the stored one is not recorded, and the answer the client
        // gets back reports the record that still stands rather than this play's score.
        let live = record_unscored_clear(token, STOCK_LIVE_ID, 4, 900000, 400);
        assert_eq!(live["high_score"], 500000);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["high_score"], 500000);

        // Everything else about the live still lands: the clear counts and the combo is a
        // real one (the client only ever said HIGH SCORE was not updated).
        assert_eq!(pulled_clear_count(token, STOCK_LIVE_ID), 2);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["max_combo"], 400);
    }

    // The solo path is untouched by the multi branch: live_end — the only entry /live/end
    // and /live/skip have — calls live_end_ex with update_score_board hardcoded true, so a
    // solo live writes exactly what it always did.
    #[test]
    fn the_solo_live_path_still_records_its_score() {
        let _lock = crate::runtime::lock_test_data_path();
        let token = "sb_solo_path";
        register_account(token);

        record_clear(token, STOCK_LIVE_ID, 4, 450000, 300);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["high_score"], 450000);

        // /live/skip's shape: level 0 matches whatever level is stored, its stand-in score
        // of 1 can never beat the record, and the record is what it answers with.
        let mut user = userdata::get_acc(token);
        let live = update_live_data(&mut user, &object!{
            master_live_id: STOCK_LIVE_ID,
            level: 0,
            live_score: { score: 1, max_combo: 1 }
        }, false, true);
        userdata::save_acc(token, user);
        assert_eq!(live["high_score"], 450000);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["high_score"], 450000);
    }

    #[test]
    fn a_public_multi_live_on_a_new_song_records_no_score_at_all() {
        let _lock = crate::runtime::lock_test_data_path();
        let token = "sb_public_first_play";
        register_account(token);

        // The first ever play of the song is a public multi: the song gets a live record
        // so the clear counts, but there is no high score to show for it.
        let live = record_unscored_clear(token, STOCK_LIVE_ID, 4, 900000, 400);
        assert_eq!(live["high_score"], 0);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["high_score"], 0);
        assert_eq!(pulled_clear_count(token, STOCK_LIVE_ID), 1);

        // A later solo play sets it for real.
        record_clear(token, STOCK_LIVE_ID, 4, 300000, 100);
        assert_eq!(stored_live(token, STOCK_LIVE_ID)["high_score"], 300000);
    }

    #[test]
    fn clear_count_persists_with_custom_songs_disabled() {
        let _lock = crate::runtime::lock_test_data_path();
        crate::runtime::set_enable_custom_songs(false);

        let token = "cc_control_disabled";
        register_account(token);

        record_clear(token, STOCK_LIVE_ID, 4, 500000, 320);
        assert_eq!(pulled_clear_count(token, STOCK_LIVE_ID), 1);

        record_clear(token, STOCK_LIVE_ID, 4, 480000, 300);
        assert_eq!(pulled_clear_count(token, STOCK_LIVE_ID), 2);

        let user = userdata::get_acc(token);
        let live = user["live_list"].members().find(|l| l["master_live_id"] == STOCK_LIVE_ID).unwrap();
        assert_eq!(live["clear_count"], 2);
        assert_eq!(live["high_score"], 500000);
    }

    #[test]
    fn clear_count_survives_custom_songs_enabled() {
        let _lock = crate::runtime::lock_test_data_path();
        crate::runtime::set_enable_custom_songs(true);

        let token = "cc_custom_enabled";
        register_account(token);

        record_clear(token, STOCK_LIVE_ID, 4, 500000, 320);
        assert_eq!(pulled_clear_count(token, STOCK_LIVE_ID), 1);
    }

    #[test]
    fn custom_song_cleanup_keeps_stock_lives() {
        let _lock = crate::runtime::lock_test_data_path();
        crate::runtime::set_enable_custom_songs(true);

        let token = "cc_mixed_ids";
        register_account(token);

        record_clear(token, STOCK_LIVE_ID, 4, 500000, 320);
        record_clear(token, crate::database::custom_song::FIRST_MUSIC_ID, 1, 100, 10);

        let user = userdata::get_acc(token);
        assert_eq!(get_clear_count(STOCK_LIVE_ID, &user), 1);
    }

    fn asset_gate(version: &str, platform: &str, hash: &str) -> Option<i32> {
        let mut rb = TestRequest::default()
            .insert_header(("aoharu-asset-version", version.to_string()))
            .insert_header(("aoharu-platform", platform.to_string()));
        if !hash.is_empty() {
            rb = rb.insert_header(("aoharu-asset-hash", hash.to_string()));
        }
        let req = rb.to_http_request();
        global::check_asset_headers(req.headers(), true).map(|code| code as i32)
    }

    #[test]
    fn asset_gate_is_platform_conditional() {
        let _lock = crate::runtime::lock_test_data_path();
        let current = "ced44f266b4e4c8eb05fe417fd5f3d1b";
        let stock = "4c921d2443335e574a82e04ec9ea243c";

        assert_eq!(asset_gate(current, "Windows", ""), None);
        assert_eq!(asset_gate(current, "android", ""), None);
        assert_eq!(asset_gate(current, "ios", ""), Some(crate::router::errors::ResultCode::ErrorGameVersionUpdated as i32));

        assert_eq!(asset_gate(stock, "android", ""), None);
        assert_eq!(asset_gate(stock, "ios", ""), None);
        assert_eq!(asset_gate(stock, "Windows", ""), None);
    }

    fn bond_ids(character: i64) -> Vec<i64> {
        bond_missions(character).members().map(|m| m[1].as_i64().unwrap()).collect()
    }

    #[test]
    fn bond_missions_match_masterdata() {
        assert_eq!(bond_ids(1001), vec![1158001, 1158040]);
        // Not contiguous with character order, and previously derived from the
        // id's last digit: 3010/3011/3012 and 4010/4011 all resolved to another
        // character's mission.
        assert_eq!(bond_ids(3010), vec![1158028, 1158067]);
        assert_eq!(bond_ids(3012), vec![1158030, 1158069]);
        assert_eq!(bond_ids(4010), vec![1158079, 1158081]);
        assert_eq!(bond_ids(4011), vec![1158080, 1158082]);

        // Bands with no bond missions must map to nothing rather than collide
        // with a mu's character: 6xxx is official, 5xxx is the SIF1 card import.
        assert!(bond_missions(6001).is_empty());
        assert!(bond_missions(5001).is_empty());
        assert!(bond_missions(5172).is_empty());
    }

    #[test]
    fn chat_missions_align_with_bond_steps() {
        let chats = &databases::CHARACTER_CHAT_MISSIONS["1001"];
        assert_eq!(chats.len(), CHATS.len());
        for (step, threshold) in CHATS.members().enumerate() {
            assert_eq!(chats[step][0].as_i64(), threshold.as_i64());
            assert_eq!(chats[step][1].as_i64(), Some(1958001 + step as i64));
        }
        assert!(databases::CHARACTER_CHAT_MISSIONS["5001"].is_empty());
    }
}
