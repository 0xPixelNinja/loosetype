//! Dictations: their rows, their recordings and when they go.

use std::collections::HashSet;

use loosetype_contracts::*;
use rusqlite::{Connection, OptionalExtension, Row, params};
use sha2::{Digest, Sha256};

use crate::db::{Db, json, sql};
use crate::search;

const DAY_MS: i64 = 86_400_000;
/// SQLite refuses a longer `LIKE` pattern.
const MAX_PATTERN_BYTES: usize = 50_000;

const COLUMNS: &str = "id, started_at, duration_ms, state, language, engine_id, pack_id, \
     original, cleaned, app_id, app_name, delivery, error_code, expires_at, \
     EXISTS (SELECT 1 FROM audio WHERE dictation_id = dictation.id)";

impl Db {
    pub fn save_recording(
        &mut self,
        new: &NewDictation,
        audio: &EncodedAudio,
        retention_days: u16,
    ) -> Result<()> {
        let name = file_name(&new.id, audio.codec)?;
        let taken = self
            .conn
            .query_row("SELECT 1 FROM dictation WHERE id = ?1", [&new.id.0], |_| {
                Ok(())
            })
            .optional()
            .map_err(sql)?;
        if taken.is_some() {
            return Err(ErrorCode::InvalidInput.into());
        }
        self.recordings.write_part(&name, audio.bytes.expose())?;
        self.recordings.publish(&name)?;
        if let Err(failed) = self.insert_recording(new, audio, &name, retention_days) {
            if let Err(code) = self.recordings.remove_all([&name]) {
                tracing::warn!(%code, "a recording without a row stayed behind");
            }
            return Err(failed);
        }
        // The new recording is safe by now, so making room cannot fail the save.
        if let Err(code) = self.trim_audio(&new.id) {
            tracing::warn!(%code, "old recordings could not be removed");
        }
        Ok(())
    }

    pub fn insert_recording(
        &mut self,
        new: &NewDictation,
        audio: &EncodedAudio,
        name: &str,
        retention_days: u16,
    ) -> Result<()> {
        let bytes = audio.bytes.expose();
        let tx = self.conn.transaction().map_err(sql)?;
        tx.execute(
            "INSERT INTO dictation
                 (id, started_at, duration_ms, state, app_id, app_name, error_code, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                new.id.0,
                new.started_at,
                audio.duration_ms,
                state_name(DictationState::Recorded),
                new.app_id.as_ref().map(Private::expose),
                new.app_name.as_ref().map(Private::expose),
                new.error.map(ErrorCode::as_str),
                expiry(new.started_at, retention_days),
            ],
        )
        .map_err(sql)?;
        tx.execute(
            "INSERT INTO audio (dictation_id, file, codec, bytes, sha256)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                new.id.0,
                name,
                extension(audio.codec),
                bytes.len() as i64,
                digest(bytes),
            ],
        )
        .map_err(sql)?;
        tx.commit().map_err(sql)
    }

    /// Removes the oldest recordings, never their text, until the rest fit the limit.
    fn trim_audio(&mut self, keep: &DictationId) -> Result<()> {
        let total: i64 = self
            .conn
            .query_row("SELECT COALESCE(SUM(bytes), 0) FROM audio", [], |row| {
                row.get(0)
            })
            .map_err(sql)?;
        let mut over = (total as u64).saturating_sub(self.audio_limit);
        if over == 0 {
            return Ok(());
        }
        let mut oldest = Vec::new();
        {
            let mut statement = self
                .conn
                .prepare(
                    "SELECT dictation_id, file, bytes FROM audio
                     JOIN dictation ON id = dictation_id
                     WHERE id <> ?1 ORDER BY started_at, id",
                )
                .map_err(sql)?;
            let mut rows = statement.query([&keep.0]).map_err(sql)?;
            while over > 0
                && let Some(row) = rows.next().map_err(sql)?
            {
                let id: String = row.get(0).map_err(sql)?;
                let file: String = row.get(1).map_err(sql)?;
                let bytes: i64 = row.get(2).map_err(sql)?;
                over = over.saturating_sub(bytes as u64);
                oldest.push((id, file));
            }
        }
        let tx = self.conn.transaction().map_err(sql)?;
        for (id, _) in &oldest {
            forget_audio(&tx, id)?;
        }
        tx.commit().map_err(sql)?;
        self.recordings
            .remove_all(oldest.iter().map(|(_, file)| file))
    }

    /// Brings rows and files back in step after a crash or an outside change.
    pub fn repair(&mut self) -> Result<()> {
        let names = self.recordings.names()?;
        let lost: Vec<String> = self
            .audio_files()?
            .into_iter()
            .filter(|(_, file)| !names.contains(file))
            .map(|(id, _)| id)
            .collect();
        if !lost.is_empty() {
            tracing::warn!(count = lost.len(), "recordings were missing");
            let tx = self.conn.transaction().map_err(sql)?;
            for id in &lost {
                forget_audio(&tx, id)?;
            }
            tx.commit().map_err(sql)?;
        }
        if let Err(code) = self.sweep() {
            tracing::warn!(%code, "unused recordings could not be removed");
        }
        Ok(())
    }

    /// Removes every file that no row names.
    fn sweep(&self) -> Result<()> {
        let used: HashSet<String> = self
            .audio_files()?
            .into_iter()
            .map(|(_, file)| file)
            .collect();
        let names = self.recordings.names()?;
        self.recordings.remove_all(names.difference(&used))
    }

    pub fn audio_files(&self) -> Result<Vec<(String, String)>> {
        let mut statement = self
            .conn
            .prepare("SELECT dictation_id, file FROM audio")
            .map_err(sql)?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn save_transcript(
        &self,
        id: &DictationId,
        transcript: &Transcript,
        cleaned: Option<&Private<String>>,
        engine: &EngineId,
        pack: &PackId,
    ) -> Result<()> {
        let original = transcript.text.expose();
        let cleaned = cleaned.map(Private::expose).filter(|c| *c != original);
        self.change(
            "UPDATE dictation SET state = ?2, language = ?3, original = ?4, cleaned = ?5,
                 search_text = ?6, engine_id = ?7, pack_id = ?8
             WHERE id = ?1 AND deleted_at IS NULL",
            params![
                id.0,
                state_name(DictationState::Transcribed),
                transcript.language.as_str(),
                original,
                cleaned,
                search::fold(cleaned.unwrap_or(original)),
                engine.0,
                pack.0,
            ],
        )
    }

    pub fn save_delivery(&self, id: &DictationId, delivery: Delivery) -> Result<()> {
        self.change(
            "UPDATE dictation SET state = ?2, delivery = ?3 WHERE id = ?1 AND deleted_at IS NULL",
            params![
                id.0,
                state_name(DictationState::Delivered),
                serde_json::to_string(&delivery).map_err(json)?,
            ],
        )
    }

    pub fn save_failure(&self, id: &DictationId, code: ErrorCode) -> Result<()> {
        self.change(
            "UPDATE dictation SET state = ?2, error_code = ?3
             WHERE id = ?1 AND deleted_at IS NULL",
            params![id.0, state_name(DictationState::Failed), code.as_str()],
        )
    }

    pub fn save_context(&self, id: &DictationId, context: &ContextResult) -> Result<()> {
        self.change(
            "INSERT OR REPLACE INTO context_read (dictation_id, result)
             SELECT id, ?2 FROM dictation WHERE id = ?1 AND deleted_at IS NULL",
            params![id.0, serde_json::to_string(context).map_err(json)?],
        )
    }

    /// For a statement that must touch one dictation.
    fn change(&self, statement: &str, values: impl rusqlite::Params) -> Result<()> {
        match self.conn.execute(statement, values).map_err(sql)? {
            0 => Err(ErrorCode::NotFound.into()),
            _ => Ok(()),
        }
    }

    pub fn dictation(&self, id: &DictationId) -> Result<Dictation> {
        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM dictation WHERE id = ?1 AND deleted_at IS NULL"
            ))
            .map_err(sql)?;
        let mut rows = statement.query([&id.0]).map_err(sql)?;
        match rows.next().map_err(sql)? {
            Some(row) => read_dictation(row),
            None => Err(ErrorCode::NotFound.into()),
        }
    }

    pub fn history(&self, query: &HistoryQuery) -> Result<HistoryPage> {
        let typed = query.search.expose();
        let pattern = (!typed.is_empty()).then(|| search::pattern(typed));
        if pattern
            .as_ref()
            .is_some_and(|p| p.len() > MAX_PATTERN_BYTES)
        {
            return Err(ErrorCode::InvalidInput.into());
        }
        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM dictation
                 WHERE deleted_at IS NULL AND (?1 IS NULL OR id < ?1)
                     AND (?2 IS NULL OR search_text LIKE ?2 ESCAPE '\\')
                 ORDER BY id DESC LIMIT ?3"
            ))
            .map_err(sql)?;
        let before = query.before.as_ref().map(|id| &id.0);
        let mut rows = statement
            .query(params![before, pattern, u32::from(query.limit) + 1])
            .map_err(sql)?;
        let mut items = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            items.push(read_dictation(row)?);
        }
        let has_more = items.len() > usize::from(query.limit);
        items.truncate(query.limit.into());
        Ok(HistoryPage { items, has_more })
    }

    pub fn audio(&self, id: &DictationId) -> Result<EncodedAudio> {
        let found = self
            .conn
            .query_row(
                "SELECT file, codec, sha256, duration_ms FROM audio
                 JOIN dictation ON id = dictation_id
                 WHERE id = ?1 AND deleted_at IS NULL",
                [&id.0],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get(3)?,
                    ))
                },
            )
            .optional()
            .map_err(sql)?;
        let (file, codec, sha256, duration_ms) = found.ok_or(ErrorCode::NotFound)?;
        let codec = [Codec::Flac, Codec::Wav]
            .into_iter()
            .find(|c| extension(*c) == codec)
            .ok_or(ErrorCode::StorageFailed)?;
        let bytes = self.recordings.read(&file)?;
        if digest(&bytes) != sha256 {
            return Err(ErrorCode::StorageFailed.into());
        }
        Ok(EncodedAudio {
            codec,
            duration_ms,
            bytes: Private::new(bytes),
        })
    }

    pub fn context(&self, id: &DictationId) -> Result<Option<ContextResult>> {
        let found: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT result FROM dictation LEFT JOIN context_read ON dictation_id = id
                 WHERE id = ?1 AND deleted_at IS NULL",
                [&id.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)?;
        found
            .ok_or(ErrorCode::NotFound)?
            .map(|text| serde_json::from_str(&text).map_err(json))
            .transpose()
    }

    pub fn unfinished(&self) -> Result<Vec<DictationId>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT id FROM dictation WHERE state = ?1 AND deleted_at IS NULL
                 ORDER BY started_at, id",
            )
            .map_err(sql)?;
        let rows = statement
            .query_map([state_name(DictationState::Recorded)], |row| {
                row.get(0).map(DictationId)
            })
            .map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn delete(&self, id: &DictationId, now: i64) -> Result<()> {
        self.change(
            "UPDATE dictation SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
            params![id.0, now],
        )
    }

    pub fn undo_delete(&self, id: &DictationId) -> Result<()> {
        self.change(
            "UPDATE dictation SET deleted_at = NULL WHERE id = ?1",
            params![id.0],
        )
    }

    pub fn delete_all(&self) -> Result<()> {
        self.remove_backups()?;
        self.remove_set_aside()?;
        self.conn
            .execute("DELETE FROM dictation", [])
            .map_err(sql)?;
        self.clean_up()
    }

    pub fn set_retention(&self, days: u16) -> Result<()> {
        self.conn
            .execute(
                "UPDATE dictation SET expires_at = started_at + ?1",
                [i64::from(days) * DAY_MS],
            )
            .map_err(sql)?;
        Ok(())
    }

    pub fn count_expired(&self, days: u16, now: i64) -> Result<u32> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM dictation
                 WHERE deleted_at IS NULL AND started_at + ?1 <= ?2",
                [i64::from(days) * DAY_MS, now],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    pub fn purge(&self, now: i64) -> Result<u32> {
        let erased = self.erase_expired(now)?;
        self.clean_up()?;
        self.expire_set_aside(now)?;
        Ok(erased)
    }

    pub fn erase_expired(&self, now: i64) -> Result<u32> {
        let due = "expires_at <= ?1 OR deleted_at <= ?2";
        let times = [now, now.saturating_sub(i64::from(limits::UNDO_DELETE_MS))];
        let any: bool = self
            .conn
            .query_row(
                &format!("SELECT EXISTS (SELECT 1 FROM dictation WHERE {due})"),
                times,
                |row| row.get(0),
            )
            .map_err(sql)?;
        if !any {
            return Ok(0);
        }
        self.remove_backups()?;
        let erased = self
            .conn
            .execute(&format!("DELETE FROM dictation WHERE {due}"), times)
            .map_err(sql)?;
        Ok(erased as u32)
    }

    /// Takes what was erased out of the files too.
    fn clean_up(&self) -> Result<()> {
        let swept = self.sweep();
        self.checkpoint()?;
        swept
    }
}

/// The recording is gone and the text stays. One that was never transcribed cannot be any more.
fn forget_audio(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM audio WHERE dictation_id = ?1", [id])
        .map_err(sql)?;
    conn.execute(
        "UPDATE dictation SET state = ?2, error_code = ?3 WHERE id = ?1 AND state = ?4",
        params![
            id,
            state_name(DictationState::Failed),
            ErrorCode::StorageFailed.as_str(),
            state_name(DictationState::Recorded),
        ],
    )
    .map_err(sql)?;
    Ok(())
}

fn read_dictation(row: &Row<'_>) -> Result<Dictation> {
    let text = |index| row.get::<_, Option<String>>(index).map_err(sql);
    let private = |index| text(index).map(|t| t.map(Private::new));
    let state: String = row.get(3).map_err(sql)?;
    Ok(Dictation {
        id: DictationId(row.get(0).map_err(sql)?),
        started_at: row.get(1).map_err(sql)?,
        duration_ms: row.get(2).map_err(sql)?,
        state: [
            DictationState::Recorded,
            DictationState::Transcribed,
            DictationState::Delivered,
            DictationState::Failed,
        ]
        .into_iter()
        .find(|s| state_name(*s) == state)
        .ok_or(ErrorCode::StorageFailed)?,
        language: text(4)?.map(|t| LanguageTag::parse(&t)).transpose()?,
        engine: text(5)?.map(EngineId),
        pack: text(6)?.map(PackId),
        original: private(7)?,
        cleaned: private(8)?,
        app_id: private(9)?,
        app_name: private(10)?,
        delivery: text(11)?
            .map(|t| serde_json::from_str(&t).map_err(json))
            .transpose()?,
        error: text(12)?
            .map(|t| {
                ErrorCode::ALL
                    .iter()
                    .copied()
                    .find(|c| c.as_str() == t)
                    .ok_or(ErrorCode::StorageFailed)
            })
            .transpose()?,
        expires_at: row.get(13).map_err(sql)?,
        has_audio: row.get(14).map_err(sql)?,
    })
}

fn state_name(state: DictationState) -> &'static str {
    match state {
        DictationState::Recorded => "recorded",
        DictationState::Transcribed => "transcribed",
        DictationState::Delivered => "delivered",
        DictationState::Failed => "failed",
    }
}

pub(crate) fn extension(codec: Codec) -> &'static str {
    match codec {
        Codec::Flac => "flac",
        Codec::Wav => "wav",
    }
}

/// The id names the file, so it must be safe on every system, including ones that ignore case.
pub(crate) fn file_name(id: &DictationId, codec: Codec) -> Result<String> {
    let safe = (1..=64).contains(&id.0.len())
        && id
            .0
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'));
    if !safe {
        return Err(ErrorCode::InvalidInput.into());
    }
    Ok(format!("{}.{}", id.0, extension(codec)))
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn expiry(started_at: i64, days: u16) -> i64 {
    started_at.saturating_add(i64::from(days) * DAY_MS)
}
