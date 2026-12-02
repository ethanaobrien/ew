// Arcade mode: what a NESiCA card carries from one credit to the next - the name
// it shows, its cabinet record, and whether its last credit ended properly.

use jzon::{object, JsonValue};
use actix_web::Responder;

use crate::router::{arcade, global, userdata, Api, Body};
use crate::router::userdata::user::migration;
use crate::database::arcade as arcade_database;
use crate::database::arcade_profile as database;

// SIFAC's longest player name, in characters (EntranceProcessSetupName kMaxNameLength)
const MAX_NAME_LEN: usize = 10;

fn profile(user_id: i64) -> JsonValue {
    let (plays, clears, s_ranks) = database::play_totals(user_id);
    let user = userdata::get_name_and_rank(user_id);
    object!{
        "name": user["user_name"].clone(),
        "level": user["user_rank"].clone(),
        "plays": plays,
        "clears": clears,
        "s_ranks": s_ranks
    }
}

// A card's credit has begun: the answer to /arcade/session learns who the card
// is and how its last credit ended. `songs` is what this credit was sold; a
// session asked for without it (Test Mode binding a resident card) is not a credit
// and leaves the record alone.
pub fn open_credit(answer: &mut JsonValue, card: &str, user_id: i64, songs: i64) {
    let abnormal_end = songs > 0 && database::begin_credit(card, songs) > 0;
    answer["abnormal_end"] = abnormal_end.into();
    answer["needs_name"] = (migration::card_own_account(card) == Some(user_id) && !database::is_named(card)).into();
    answer["profile"] = profile(user_id);
}

// A song of a card's credit reached the ledger
pub fn song_played(user_id: i64) {
    let now = global::timestamp() as i64;
    if let Some((card, _)) = arcade_database::live_card_session(&migration::cards_of_account(user_id), now) {
        database::song_booked(&card);
    }
}

fn clean_name(name: &str) -> String {
    userdata::starter::clean_name(name, "").chars().take(MAX_NAME_LEN).collect::<String>().trim().to_string()
}

// The name entry of a card's first credit. An empty name keeps the one the
// account was made with; either way the card is not asked again.
fn set_name(machine_id: &str, card: &str, name: &str) -> Option<String> {
    let user_id = migration::card_own_account(card)?;
    let now = global::timestamp() as i64;
    let at_this_machine = arcade_database::last_machine_of_cards(&[card.to_string()]).as_deref() == Some(machine_id);
    if !at_this_machine || arcade_database::live_card_session(&[card.to_string()], now).is_none() || database::is_named(card) {
        return None;
    }
    let token = userdata::get_login_token(user_id);
    let mut user = userdata::get_acc(&token);
    let name = clean_name(name);
    if !name.is_empty() {
        user["user"]["name"] = name.into();
        userdata::save_acc(&token, user.clone());
    }
    database::set_named(card);
    user["user"]["name"].as_str().map(str::to_string)
}

// The card's credit reached the closing screen: it ended as a credit ends, with
// or without all its songs played
fn end_credit(machine_id: &str, card: &str) -> bool {
    if arcade_database::last_machine_of_cards(&[card.to_string()]).as_deref() != Some(machine_id) {
        return false;
    }
    database::end_credit(card);
    true
}

pub async fn end(Body(body): Body) -> impl Responder {
    if arcade::disabled() {
        return Api(None);
    }
    let machine_id = body["machine_id"].as_str().unwrap_or("");
    let Some(card) = migration::valid_card_id(body["card_id"].as_str().unwrap_or("")) else {
        return Api(None);
    };
    if !end_credit(machine_id, &card) {
        println!("arcade: machine {} ended a credit card {} did not have there", machine_id, card);
        return Api(None);
    }
    Api(Some(object!{}))
}

pub async fn name(Body(body): Body) -> impl Responder {
    if arcade::disabled() {
        return Api(None);
    }
    let machine_id = body["machine_id"].as_str().unwrap_or("");
    let Some(card) = migration::valid_card_id(body["card_id"].as_str().unwrap_or("")) else {
        return Api(None);
    };
    match set_name(machine_id, &card, body["name"].as_str().unwrap_or("")) {
        Some(name) => Api(Some(object!{ "name": name })),
        None => {
            println!("arcade: machine {} named card {} out of turn", machine_id, card);
            Api(None)
        }
    }
}


// Rest of file is tests

#[cfg(test)]
mod tests {
    use super::*;

    // Names are cut to SIFAC's ten characters and lose what a name cannot hold
    #[test]
    fn names_are_cut_to_ten_characters() {
        assert_eq!(clean_name("  ほのか  "), "ほのか");
        assert_eq!(clean_name("ABCDEFGHIJKLMN"), "ABCDEFGHIJ");
        assert_eq!(clean_name("A\u{7}B"), "AB");
        assert_eq!(clean_name("   "), "");
    }

    // A card's own account is asked for a name once, at the cabinet its credit
    // is open on; the default stands when nothing was typed. A credit dropped
    // before its songs were played is reported to the next one, and only once.
    #[test]
    fn a_new_card_is_named_once_and_its_dropped_credit_reported_once() {
        let _lock = crate::runtime::lock_test_data_path();

        let (machine_account, _) = userdata::starter::create("Cabinet Name").unwrap();
        let (guest_account, _) = userdata::starter::create("GUEST").unwrap();
        let machine_id = arcade_database::generate_machine_id();
        arcade_database::insert_machine(&machine_id, "Cabinet Name", machine_account, guest_account);

        let card = "7020392000000061";
        let (own, _) = userdata::starter::create("PLAYER").unwrap();
        assert!(migration::claim_card_for_own_account(card, own));
        let now = global::timestamp() as i64;
        arcade_database::open_card_session(card, &machine_id, now + 600);

        let mut answer = object!{};
        open_credit(&mut answer, card, own, 2);
        assert_eq!(answer["needs_name"].as_bool(), Some(true));
        assert_eq!(answer["abnormal_end"].as_bool(), Some(false));
        assert_eq!(answer["profile"]["name"].as_str(), Some("PLAYER"));
        assert_eq!(answer["profile"]["plays"].as_i64(), Some(0));

        // Not this cabinet's card
        assert!(set_name("0000000000000000", card, "Honoka").is_none());
        assert_eq!(set_name(&machine_id, card, "Honoka Kousaka").as_deref(), Some("Honoka Kou"));
        assert_eq!(userdata::get_name_and_rank(own)["user_name"].as_str(), Some("Honoka Kou"));
        assert!(set_name(&machine_id, card, "Again").is_none(), "a named card was renamed");

        // One of the two songs reached the ledger, then the cabinet went down
        arcade_database::insert_play(&machine_id, own, 1100101, 4, 360_000, 4, true);
        song_played(own);
        let mut answer = object!{};
        open_credit(&mut answer, card, own, 2);
        assert_eq!(answer["abnormal_end"].as_bool(), Some(true));
        assert_eq!(answer["needs_name"].as_bool(), Some(false));
        assert_eq!(answer["profile"]["plays"].as_i64(), Some(1));
        assert_eq!(answer["profile"]["clears"].as_i64(), Some(1));
        assert_eq!(answer["profile"]["s_ranks"].as_i64(), Some(1));

        // That credit played both its songs
        for _ in 0..2 {
            song_played(own);
        }
        let mut answer = object!{};
        open_credit(&mut answer, card, own, 2);
        assert_eq!(answer["abnormal_end"].as_bool(), Some(false));

        // A credit the select cut short still reached the closing screen
        open_credit(&mut object!{}, card, own, 2);
        song_played(own);
        assert!(!end_credit("0000000000000000", card), "another cabinet ended this card's credit");
        assert!(end_credit(&machine_id, card));
        let mut answer = object!{};
        open_credit(&mut answer, card, own, 2);
        assert_eq!(answer["abnormal_end"].as_bool(), Some(false), "a credit that reached its closing was reported dropped");
        for _ in 0..2 {
            song_played(own);
        }

        // Test Mode binding a card is not a credit, and reports nothing
        let mut answer = object!{};
        open_credit(&mut answer, card, own, 0);
        assert_eq!(answer["abnormal_end"].as_bool(), Some(false));

        // A card that plays as a phone's account has a name already
        let (phone, _) = userdata::starter::create("Phone").unwrap();
        let linked = "7020392000000062";
        migration::set_card(linked, phone);
        let mut answer = object!{};
        open_credit(&mut answer, linked, phone, 2);
        assert_eq!(answer["needs_name"].as_bool(), Some(false));

        migration::remove_card(card);
        migration::remove_card(linked);
        arcade_database::delete_machine(&machine_id);
        for id in [own, phone, machine_account, guest_account] {
            userdata::delete_account(id);
        }
    }
}
