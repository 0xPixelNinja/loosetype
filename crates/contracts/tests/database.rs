use loosetype_contracts::schema;
use rusqlite::Connection;

#[test]
fn schema_v1_works_and_deleting_a_dictation_deletes_its_parts() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    db.execute_batch(schema::V1).unwrap();
    db.execute_batch(
        "INSERT INTO dictation (id, started_at, duration_ms, state, retention_days, expires_at)
             VALUES ('a', 0, 1, 'recorded', 14, 1);
         INSERT INTO audio VALUES ('a', 'a.flac', 'flac', 1, '00');
         INSERT INTO context_read VALUES ('a', '{}');
         DELETE FROM dictation;",
    )
    .unwrap();
    for table in ["audio", "context_read"] {
        let count: i64 = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "{table}");
    }
}
