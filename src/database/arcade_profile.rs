use lazy_static::lazy_static;
use rusqlite::params;

use crate::sql::SQLite;

lazy_static! {
    static ref DATABASE: SQLite = SQLite::new("arcade.db", setup_tables);
}

// What a card's NEXT credit has to know about its last one, kept beside the
// cabinet ledger in arcade.db.
//
// `songs_owed` is the abnormal-end record (SIFAC's login.abnormalEnd): a credit
// sets it to the songs it was sold, every song the ledger books for the card
// takes one off, and a credit that is opened while the last one still owed songs
// is a credit the cabinet dropped - killed, powered off or reset mid-play. A
// credit that reaches the cabinet's closing screen is settled there whatever it
// played (end_credit), so one the select had to cut short is not a dropped one. It
// only ever reads the previous credit, so a card that never comes back leaves
// nothing to clean up.
//
// `named` is SIFAC's user flag 0xb5: the card's own account went through the
// name entry once, whether the player typed a name or let the default stand.
fn setup_tables(conn: &rusqlite::Connection) {
    conn.execute_batch("
CREATE TABLE IF NOT EXISTS card_credits (
    card_id     TEXT NOT NULL PRIMARY KEY,
    songs_owed  INT NOT NULL DEFAULT 0,
    named       INTEGER NOT NULL DEFAULT 0
);
    ").unwrap();
}

// The songs the card's last credit still owed, replaced by the new credit's
pub fn begin_credit(card_id: &str, songs: i64) -> i64 {
    let owed = DATABASE.lock_and_select_type("SELECT songs_owed FROM card_credits WHERE card_id=?1", params!(card_id)).unwrap_or(0);
    DATABASE.lock_and_exec(
        "INSERT INTO card_credits (card_id, songs_owed) VALUES (?1, ?2)
         ON CONFLICT(card_id) DO UPDATE SET songs_owed=?2",
        params!(card_id, songs)
    );
    owed
}

pub fn end_credit(card_id: &str) {
    DATABASE.lock_and_exec("UPDATE card_credits SET songs_owed=0 WHERE card_id=?1", params!(card_id));
}

pub fn song_booked(card_id: &str) {
    DATABASE.lock_and_exec("UPDATE card_credits SET songs_owed=songs_owed-1 WHERE card_id=?1 AND songs_owed>0", params!(card_id));
}

pub fn is_named(card_id: &str) -> bool {
    DATABASE.lock_and_select_type::<i64>("SELECT named FROM card_credits WHERE card_id=?1", params!(card_id)).unwrap_or(0) != 0
}

pub fn set_named(card_id: &str) {
    DATABASE.lock_and_exec(
        "INSERT INTO card_credits (card_id, named) VALUES (?1, 1)
         ON CONFLICT(card_id) DO UPDATE SET named=1",
        params!(card_id)
    );
}

// One account's arcade songs out of the ledger: (played, cleared, cleared at S)
pub fn play_totals(user_id: i64) -> (i64, i64, i64) {
    let Ok(conn) = rusqlite::Connection::open(crate::database::arcade::database_path()) else {
        return (0, 0, 0);
    };
    conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(cleared<>0), 0), COALESCE(SUM(cleared<>0 AND rank=4), 0) FROM plays WHERE user_id=?1",
        params!(user_id),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))
    ).unwrap_or((0, 0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A credit reports what the one before it still owed, and the ledger's songs
    // pay it down to zero and no further
    #[test]
    fn a_credit_reads_what_the_last_one_still_owed() {
        let _lock = crate::runtime::lock_test_data_path();
        let card = "5151515151515151";

        assert_eq!(begin_credit(card, 2), 0);
        song_booked(card);
        assert_eq!(begin_credit(card, 3), 1, "a dropped credit's missing song was not reported");
        for _ in 0..4 {
            song_booked(card);
        }
        assert_eq!(begin_credit(card, 2), 0, "a credit owed less than nothing");

        assert!(!is_named(card));
        set_named(card);
        assert!(is_named(card));
        assert_eq!(begin_credit(card, 2), 2);
        assert!(is_named(card), "a new credit forgot the name entry");
    }
}
