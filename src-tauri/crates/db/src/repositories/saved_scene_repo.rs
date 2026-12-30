//! The scenes the user keeps from the matches of the experimental engine.
//!
//! The table is made by the first save that has something to put in it, not by a migration: while
//! the engine is an experiment, a career that has never kept a scene stays one that a version
//! without the engine opens. Make it a migration when the engine stops being one.

use std::collections::HashSet;
use std::sync::Arc;

use log::warn;
use ofm_core::scene_match::film::SavedScene;
use rusqlite::{Connection, OptionalExtension, params};

const LOAD_ERROR: &str = "be.error.gamePersistence.loadFailed";
const WRITE_ERROR: &str = "be.error.gamePersistence.writeFailed";

fn has_table(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'saved_scenes'",
        [],
        |_| Ok(()),
    )
    .optional()
    .map(|found| found.is_some())
}

/// Makes the stored scenes exactly `scenes`, in the caller's transaction. One already there is left
/// as it is: a scene never changes, and each is a few dozen kilobytes.
pub fn store_saved_scenes(conn: &Connection, scenes: &[Arc<SavedScene>]) -> Result<(), String> {
    let failed = |_| WRITE_ERROR.to_string();
    if !has_table(conn).map_err(failed)? {
        if scenes.is_empty() {
            return Ok(());
        }
        conn.execute_batch(
            "CREATE TABLE saved_scenes (
                 position INTEGER PRIMARY KEY AUTOINCREMENT,
                 scene_id TEXT NOT NULL UNIQUE,
                 record_json TEXT NOT NULL
             )",
        )
        .map_err(failed)?;
    }
    let wanted: HashSet<&str> = scenes.iter().map(|scene| scene.id.as_str()).collect();
    let stored = ids(conn).map_err(failed)?;
    for id in stored.iter().filter(|id| !wanted.contains(id.as_str())) {
        conn.execute("DELETE FROM saved_scenes WHERE scene_id = ?1", params![id])
            .map_err(failed)?;
    }
    for scene in scenes.iter().filter(|scene| !stored.contains(&scene.id)) {
        let record_json = serde_json::to_string(scene.as_ref()).map_err(|_| WRITE_ERROR)?;
        conn.execute(
            "INSERT INTO saved_scenes (scene_id, record_json) VALUES (?1, ?2)",
            params![scene.id, record_json],
        )
        .map_err(failed)?;
    }
    Ok(())
}

fn ids(conn: &Connection) -> rusqlite::Result<HashSet<String>> {
    conn.prepare("SELECT scene_id FROM saved_scenes")?
        .query_map([], |row| row.get(0))?
        .collect()
}

fn records(conn: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    conn.prepare("SELECT scene_id, record_json FROM saved_scenes ORDER BY position")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// The scenes kept, in the order they were. One that cannot be read is left out: a career is not
/// lost for a scene.
pub fn load_saved_scenes(conn: &Connection) -> Result<Vec<Arc<SavedScene>>, String> {
    let failed = |_| LOAD_ERROR.to_string();
    if !has_table(conn).map_err(failed)? {
        return Ok(Vec::new());
    }
    let read = |(id, json): (String, String)| match serde_json::from_str(&json) {
        Ok(scene) => Some(Arc::new(scene)),
        Err(error) => {
            warn!("[db] saved scene {id} cannot be read: {error}");
            None
        }
    };
    let records = records(conn).map_err(failed)?;
    Ok(records.into_iter().filter_map(read).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_database::GameDatabase;

    fn scene(id: &str) -> Arc<SavedScene> {
        let saved: SavedScene = serde_json::from_value(serde_json::json!({
            "id": id, "saved_on": "2026-09-01", "home_team_id": "bari", "away_team_id": "parma",
            "shirt_numbers": [["bruno", 9]],
            "clip": {
                "scene": {
                    "index": 4, "minute": 30, "at_home": true, "began": "counterAttack",
                    "outcome": "Goal", "home_goals": 1, "away_goals": 0, "detail": "Goals",
                    "sent_off": false, "hurt": false,
                    "tells": [{ "kind": "Goal", "player_id": "bruno" }]
                },
                "follows_on": false,
                "players": [{
                    "id": "bruno", "name": "Bruno", "at_home": true, "keeper": false,
                    "captain": true, "booked": false
                }],
                "frames": [{
                    "time": 0.2, "ball": [80.1, 30.0], "carrier": 0, "players": [[80.0, 30.0]]
                }],
                "moments": [{ "time": 0.2, "kind": "Goal", "player": 0 }]
            }
        }))
        .unwrap();
        Arc::new(saved)
    }

    /// Given three scenes kept, and then the middle one let go and another kept
    /// When the career is saved each time and read again
    /// Then it has those of the moment, whole and in the order they were kept.
    #[test]
    fn the_scenes_kept_are_there_again_after_saving_and_loading() {
        let db = GameDatabase::open_in_memory().unwrap();
        let conn = db.conn();
        store_saved_scenes(conn, &["a", "b", "c"].map(scene)).unwrap();
        assert_eq!(
            load_saved_scenes(conn).unwrap(),
            ["a", "b", "c"].map(scene).to_vec()
        );

        store_saved_scenes(conn, &["a", "c", "0"].map(scene)).unwrap();
        assert_eq!(
            load_saved_scenes(conn).unwrap(),
            ["a", "c", "0"].map(scene).to_vec()
        );
    }

    /// Given a career in which no scene was ever kept
    /// When it is saved and read
    /// Then there are none, and the save has no table for them.
    #[test]
    fn a_career_without_kept_scenes_is_saved_as_before() {
        let db = GameDatabase::open_in_memory().unwrap();
        store_saved_scenes(db.conn(), &[]).unwrap();
        assert!(!has_table(db.conn()).unwrap());
        assert!(load_saved_scenes(db.conn()).unwrap().is_empty());
    }

    /// Given a kept scene whose record is damaged
    /// When the career is read
    /// Then the others are there.
    #[test]
    fn a_damaged_scene_does_not_take_the_others_with_it() {
        let db = GameDatabase::open_in_memory().unwrap();
        store_saved_scenes(db.conn(), &["a", "b"].map(scene)).unwrap();
        db.conn()
            .execute(
                "UPDATE saved_scenes SET record_json = '{' WHERE scene_id = 'a'",
                [],
            )
            .unwrap();
        assert_eq!(load_saved_scenes(db.conn()).unwrap(), [scene("b")]);
    }
}
