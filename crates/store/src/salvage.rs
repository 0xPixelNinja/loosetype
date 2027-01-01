//! What is still worth having from a database that was set aside: the settings, which hold choices
//! about privacy, and the words the user added. The history text stays where it is.

use std::collections::BTreeMap;

use loosetype_contracts::*;
use rusqlite::{Connection, OpenFlags, params};

use crate::db::{Db, sql};
use crate::library::{WORD_COLUMNS, read_word, stored_settings};
use crate::search;

impl Db {
    /// Takes what can be read from the copy that is waiting to be taken over, if there is one.
    /// Only a failure to write to the fresh database is an error.
    pub fn salvage(&self) -> Result<()> {
        let Some(copy) = self.copy_to_take_over()? else {
            return Ok(());
        };
        let old = match Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY) {
            Ok(old) => old,
            Err(error) => {
                let code = sql(error).code;
                tracing::warn!(%code, "nothing could be read from the damaged database");
                return Ok(());
            }
        };
        match stored_settings(&old) {
            Ok(Some(settings)) => self.save_settings(&settings)?,
            Ok(None) => {}
            Err(error) => tracing::warn!(code = %error.code, "the settings could not be read"),
        }
        for word in readable_words(&old).into_values() {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO dictionary
                         (term, term_key, sounds_like, language, source, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        word.term.expose(),
                        search::key(word.term.expose().trim()),
                        word.sounds_like.as_ref().map(Private::expose),
                        word.language.as_ref().map_or("", LanguageTag::as_str),
                        match word.source {
                            EntrySource::User => "user",
                            EntrySource::Suggested => "suggested",
                        },
                        word.created_at,
                    ],
                )
                .map_err(sql)?;
        }
        Ok(())
    }
}

/// By old id, so that they keep their order. A damaged page ends a scan, so the table is read
/// from both ends.
fn readable_words(old: &Connection) -> BTreeMap<i64, DictionaryEntry> {
    let mut words = BTreeMap::new();
    for order in ["ASC", "DESC"] {
        let query = format!("SELECT {WORD_COLUMNS} FROM dictionary ORDER BY id {order}");
        let Ok(mut statement) = old.prepare(&query) else {
            continue;
        };
        let Ok(mut rows) = statement.query([]) else {
            continue;
        };
        while let Ok(Some(row)) = rows.next() {
            match read_word(row) {
                Ok(word) if !word.term.expose().trim().is_empty() => {
                    words.insert(word.id, word);
                }
                _ => tracing::warn!("a word could not be read"),
            }
        }
    }
    words
}
