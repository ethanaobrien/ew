// Arcade mode: the live settings a card player picked on the cabinet, kept per
// account and handed back with the next /arcade/session

use jzon::{object, JsonValue};
use actix_web::Responder;
use lazy_static::lazy_static;
use rusqlite::params;

use crate::router::{arcade, userdata, Api, Session};
use crate::sql::SQLite;

lazy_static! {
    static ref DATABASE: SQLite = SQLite::new("arcade_options.db", setup_tables);
}

fn setup_tables(conn: &rusqlite::Connection) {
    conn.execute_batch("
CREATE TABLE IF NOT EXISTS play_options (
    user_id              BIGINT NOT NULL PRIMARY KEY,
    note_speed_level     INT NOT NULL,
    screen_filter_level  INT NOT NULL,
    top_screen_game      INT NOT NULL,
    note_size            INT NOT NULL,
    note_style           INT NOT NULL
);
    ").unwrap();
}

// The ranges the cabinet offers; anything else is put back inside them
fn clean(body: &JsonValue) -> (i64, i64, bool, i64, i64) {
    let top = &body["top_screen_game"];
    (
        body["note_speed_level"].as_i64().unwrap_or(0).clamp(-2, 2),
        body["screen_filter_level"].as_i64().unwrap_or(0).clamp(0, 3),
        top.as_bool().unwrap_or(false) || top.as_i64().unwrap_or(0) != 0,
        body["note_size"].as_i64().unwrap_or(80).clamp(75, 125),
        body["note_style"].as_i64().unwrap_or(1).max(1)
    )
}

// Null for an account that never saved any
pub fn get(user_id: i64) -> JsonValue {
    let conn = rusqlite::Connection::open(DATABASE.get_path()).unwrap();
    conn.query_row(
        "SELECT note_speed_level, screen_filter_level, top_screen_game, note_size, note_style FROM play_options WHERE user_id=?1",
        params!(user_id),
        |row| Ok(object!{
            "saved": true,
            "note_speed_level": row.get::<_, i64>(0)?,
            "screen_filter_level": row.get::<_, i64>(1)?,
            "top_screen_game": row.get::<_, i64>(2)? != 0,
            "note_size": row.get::<_, i64>(3)?,
            "note_style": row.get::<_, i64>(4)?
        })
    ).unwrap_or(JsonValue::Null)
}

fn set(user_id: i64, body: &JsonValue) {
    let (speed, filter, top, size, style) = clean(body);
    DATABASE.lock_and_exec("
        INSERT INTO play_options (user_id, note_speed_level, screen_filter_level, top_screen_game, note_size, note_style)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        ON CONFLICT(user_id) DO UPDATE SET note_speed_level=excluded.note_speed_level, screen_filter_level=excluded.screen_filter_level,
            top_screen_game=excluded.top_screen_game, note_size=excluded.note_size, note_style=excluded.note_style",
        params!(user_id, speed, filter, top as i64, size, style)
    );
}

// Saved as the player at the start of a live. The machine and its guest keep nothing
pub async fn save(Session { key, body }: Session) -> impl Responder {
    if arcade::disabled() {
        return Api(None);
    }
    let user_id = userdata::uid_from_login_token(&key);
    if user_id == 0 || arcade::is_cabinet_account(user_id) {
        return Api(None);
    }
    set(user_id, &body);
    Api(Some(object!{}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_put_back_inside_the_cabinets_ranges() {
        assert_eq!(clean(&object!{}), (0, 0, false, 80, 1));
        assert_eq!(clean(&object!{
            note_speed_level: 9, screen_filter_level: -1, top_screen_game: 1, note_size: 500, note_style: 0
        }), (2, 0, true, 125, 1));
        assert_eq!(clean(&object!{
            note_speed_level: -2, screen_filter_level: 3, top_screen_game: true, note_size: 90, note_style: 4
        }), (-2, 3, true, 90, 4));
    }

    // Nothing is answered until the account saves, and a save replaces the last one
    #[test]
    fn an_account_gets_back_what_it_saved_last() {
        let _lock = crate::runtime::lock_test_data_path();

        let (player, _) = userdata::starter::create("Options").unwrap();
        assert!(get(player).is_null());

        set(player, &object!{ note_speed_level: 1, screen_filter_level: 2, top_screen_game: true, note_size: 85, note_style: 3 });
        set(player, &object!{ note_speed_level: -1, screen_filter_level: 0, top_screen_game: false, note_size: 80, note_style: 2 });
        let saved = get(player);
        assert_eq!(saved["saved"].as_bool(), Some(true));
        assert_eq!(saved["note_speed_level"].as_i64(), Some(-1));
        assert_eq!(saved["screen_filter_level"].as_i64(), Some(0));
        assert_eq!(saved["top_screen_game"].as_bool(), Some(false));
        assert_eq!(saved["note_size"].as_i64(), Some(80));
        assert_eq!(saved["note_style"].as_i64(), Some(2));

        userdata::delete_account(player);
    }
}
