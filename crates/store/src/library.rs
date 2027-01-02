//! The dictionary, the settings and the list of installed packs.

use loosetype_contracts::*;
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::db::{Db, json, sql};
use crate::search;

const SETTINGS: &str = "settings";
pub(crate) const WORD_COLUMNS: &str = "id, term, sounds_like, language, source, created_at";

impl Db {
    pub fn dictionary(&self) -> Result<Vec<DictionaryEntry>> {
        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT {WORD_COLUMNS} FROM dictionary ORDER BY id"
            ))
            .map_err(sql)?;
        let mut rows = statement.query([]).map_err(sql)?;
        let mut words = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            words.push(read_word(row)?);
        }
        Ok(words)
    }

    fn word(&self, id: i64) -> Result<DictionaryEntry> {
        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT {WORD_COLUMNS} FROM dictionary WHERE id = ?1"
            ))
            .map_err(sql)?;
        let mut rows = statement.query([id]).map_err(sql)?;
        match rows.next().map_err(sql)? {
            Some(row) => read_word(row),
            None => Err(ErrorCode::NotFound.into()),
        }
    }

    pub fn add_word(&self, draft: &DictionaryDraft, now: i64) -> Result<DictionaryEntry> {
        let key = term_key(draft)?;
        self.conn
            .execute(
                "INSERT INTO dictionary
                     (term, term_key, sounds_like, language, source, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'user', ?5)",
                params![
                    draft.term.expose(),
                    key,
                    draft.sounds_like.as_ref().map(Private::expose),
                    language_name(draft),
                    now,
                ],
            )
            .map_err(word_error)?;
        self.word(self.conn.last_insert_rowid())
    }

    pub fn change_word(&self, id: i64, draft: &DictionaryDraft) -> Result<DictionaryEntry> {
        let key = term_key(draft)?;
        self.conn
            .execute(
                "UPDATE dictionary SET term = ?2, term_key = ?3, sounds_like = ?4, language = ?5
                 WHERE id = ?1",
                params![
                    id,
                    draft.term.expose(),
                    key,
                    draft.sounds_like.as_ref().map(Private::expose),
                    language_name(draft),
                ],
            )
            .map_err(word_error)?;
        self.word(id)
    }

    pub fn remove_word(&mut self, id: i64) -> Result<()> {
        let word = match self.word(id) {
            Err(error) if error.code == ErrorCode::NotFound => return Ok(()),
            word => word?,
        };
        self.remove_backups()?;
        self.conn
            .execute("DELETE FROM dictionary WHERE id = ?1", [id])
            .map_err(sql)?;
        self.removed_word = Some(word);
        self.checkpoint()
    }

    pub fn undo_remove_word(&mut self, id: i64) -> Result<()> {
        let word = self.removed_word.take_if(|word| word.id == id);
        let word = word.ok_or(ErrorCode::NotFound)?;
        let draft = DictionaryDraft {
            term: word.term,
            sounds_like: word.sounds_like,
            language: word.language,
        };
        let source = match word.source {
            EntrySource::User => "user",
            EntrySource::Suggested => "suggested",
        };
        // The list is in the order of the ids. A word added since may have taken this one.
        self.conn
            .execute(
                "INSERT INTO dictionary
                     (id, term, term_key, sounds_like, language, source, created_at)
                 VALUES (
                     (SELECT ?1 WHERE NOT EXISTS (SELECT 1 FROM dictionary WHERE id = ?1)),
                     ?2, ?3, ?4, ?5, ?6, ?7
                 )",
                params![
                    id,
                    draft.term.expose(),
                    term_key(&draft)?,
                    draft.sounds_like.as_ref().map(Private::expose),
                    language_name(&draft),
                    source,
                    word.created_at,
                ],
            )
            .map_err(word_error)?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings> {
        Ok(stored_settings(&self.conn)?.unwrap_or_default())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO setting (key, value) VALUES (?1, ?2)",
                [SETTINGS, &settings.to_json()?],
            )
            .map_err(sql)?;
        Ok(())
    }

    pub fn installed_packs(&self) -> Result<Vec<InstalledPack>> {
        let mut statement = self
            .conn
            .prepare("SELECT dir, manifest, verified_at FROM installed_pack ORDER BY rowid")
            .map_err(sql)?;
        let mut rows = statement.query([]).map_err(sql)?;
        let mut packs = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            let dir: String = row.get(0).map_err(sql)?;
            let manifest: String = row.get(1).map_err(sql)?;
            let (pack, files) = serde_json::from_str(&manifest).map_err(json)?;
            packs.push(InstalledPack {
                pack,
                dir: dir.into(),
                files,
                verified_at: row.get(2).map_err(sql)?,
            });
        }
        Ok(packs)
    }

    pub fn save_installed_pack(&self, pack: &InstalledPack) -> Result<()> {
        let dir = pack.dir.to_str().ok_or(ErrorCode::InvalidInput)?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO installed_pack (id, version, dir, manifest, verified_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    pack.pack.id.0,
                    pack.pack.version,
                    dir,
                    serde_json::to_string(&(&pack.pack, &pack.files)).map_err(json)?,
                    pack.verified_at,
                ],
            )
            .map_err(sql)?;
        Ok(())
    }

    pub fn remove_installed_pack(&self, id: &PackId, version: &str) -> Result<()> {
        self.conn
            .execute(
                "DELETE FROM installed_pack WHERE id = ?1 AND version = ?2",
                [&id.0, version],
            )
            .map_err(sql)?;
        Ok(())
    }
}

/// `None` when none were saved yet.
pub(crate) fn stored_settings(conn: &Connection) -> Result<Option<Settings>> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM setting WHERE key = ?1",
            [SETTINGS],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql)?;
    stored.map(|text| Settings::from_json(&text)).transpose()
}

fn term_key(draft: &DictionaryDraft) -> Result<String> {
    let key = search::key(draft.term.expose().trim());
    if key.is_empty() {
        return Err(ErrorCode::InvalidInput.into());
    }
    Ok(key)
}

/// Empty stands for every language.
fn language_name(draft: &DictionaryDraft) -> &str {
    draft.language.as_ref().map_or("", LanguageTag::as_str)
}

fn word_error(error: rusqlite::Error) -> Error {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::ConstraintViolation) => ErrorCode::InvalidInput.into(),
        _ => sql(error),
    }
}

pub(crate) fn read_word(row: &Row<'_>) -> Result<DictionaryEntry> {
    let sounds_like: Option<String> = row.get(2).map_err(sql)?;
    let language: String = row.get(3).map_err(sql)?;
    let source: String = row.get(4).map_err(sql)?;
    Ok(DictionaryEntry {
        id: row.get(0).map_err(sql)?,
        term: Private::new(row.get(1).map_err(sql)?),
        sounds_like: sounds_like.map(Private::new),
        language: (!language.is_empty())
            .then(|| LanguageTag::parse(&language))
            .transpose()?,
        source: match source.as_str() {
            "user" => EntrySource::User,
            "suggested" => EntrySource::Suggested,
            _ => return Err(ErrorCode::StorageFailed.into()),
        },
        created_at: row.get(5).map_err(sql)?,
    })
}
