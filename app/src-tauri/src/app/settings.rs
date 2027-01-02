//! Changing a setting, with everything that follows from it.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use loosetype_contracts::*;

use super::{Inner, interface_language, lock};

/// The user may still hold the key they just recorded.
const KEY_UP_TRIES: u32 = 20;
const KEY_UP_WAIT: Duration = Duration::from_millis(50);

impl Inner {
    /// With the system's own answer about starting at login, which wins.
    pub fn settings(&self) -> Result<Settings> {
        Ok(self.as_it_is(self.store.settings()?))
    }

    fn as_it_is(&self, mut settings: Settings) -> Settings {
        if settings.setup_done {
            settings.start_at_login = self.starts_at_login(&settings);
        }
        settings
    }

    pub fn starts_at_login(&self, settings: &Settings) -> bool {
        self.startup.is_set().unwrap_or_else(|error| {
            tracing::warn!(code = %error.code, "start at login not read");
            settings.start_at_login
        })
    }

    pub fn change(self: &Arc<Self>, change: SettingChange) -> Result<Settings> {
        let one = lock(&self.changing);
        // Another language put first by hand, as on the Languages page.
        if let SettingChange::DictationLanguages(new) = &change {
            let old = self.store.settings()?.dictation_languages;
            if !old.is_empty() && old.first() != new.first() {
                self.session(|session| session.language_chosen())?;
            }
        }
        let new = self.changed(change)?;
        if new.dictation_languages.len() < 2 {
            self.services.identifier.close();
        }
        drop(one);
        self.get_detector();
        Ok(new)
    }

    /// The caller holds `changing`.
    fn changed(&self, change: SettingChange) -> Result<Settings> {
        let old = self.store.settings()?;
        let mut new = old.clone();
        let login_asked = matches!(change, SettingChange::StartAtLogin(_));
        new.apply(change);

        if new.shortcut != old.shortcut {
            self.telling(|| self.bind(&new).inspect_err(|_| self.bind_again(&old)))?;
        }
        if login_asked {
            self.startup.set(new.start_at_login)?;
        } else if new.setup_done
            && !old.setup_done
            && new.start_at_login
            && let Err(error) = self.startup.set(true)
        {
            tracing::warn!(code = %error.code, "start at login not set");
        }
        if new.crash_reports != old.crash_reports {
            self.reporter.set_consent(new.crash_reports)?;
        }
        if let Err(error) = self.store.save_settings(&new) {
            if new.shortcut != old.shortcut {
                self.bind_again(&old);
            }
            return Err(error);
        }
        if new.setup_done != old.setup_done {
            self.reveal_bar(new.setup_done);
        }
        if old.auto_update && !new.auto_update {
            self.drop_unasked_update();
        }
        if new.retention_days != old.retention_days {
            self.services.store.set_retention(new.retention_days)?;
        }
        if new.interface_language != old.interface_language {
            self.faults
                .set_language(interface_language(&new, &self.computer));
        }
        let new = self.as_it_is(new);
        self.session(|session| session.settings_changed(new.clone()))?;
        self.emit(AppEvent::Settings {
            settings: new.clone(),
        });
        Ok(new)
    }

    /// Binds the shortcut and remembers why it does not work.
    pub fn bind(&self, settings: &Settings) -> Result<()> {
        *lock(&self.paused) = None;
        let bound = self.bind_both(settings);
        match &bound {
            // A key is down, so what was bound before still is.
            Err(error) if error.code == ErrorCode::Busy => {}
            bound => *lock(&self.shortcut_problem) = bound.as_ref().err().map(|error| error.code),
        }
        bound
    }

    /// Another program may have let go of the key since.
    pub fn bind_if_broken(&self) {
        let _one = lock(&self.changing);
        if lock(&self.shortcut_problem).is_none() || lock(&self.paused).is_some() {
            return;
        }
        if let Ok(settings) = self.store.settings() {
            self.telling(|| self.bind_again(&settings));
        }
    }

    /// Tells the windows when the work starts or ends a problem with the shortcut.
    pub fn telling<T>(&self, work: impl FnOnce() -> T) -> T {
        let before = *lock(&self.shortcut_problem);
        let done = work();
        if *lock(&self.shortcut_problem) != before
            && let Ok(settings) = self.settings()
        {
            self.emit(AppEvent::Settings { settings });
        }
        done
    }

    /// Cancel comes first, so that Escape cannot become the dictation key.
    fn bind_both(&self, settings: &Settings) -> Result<()> {
        let bindings = [
            Binding {
                id: BindingId::Cancel,
                shortcut: Shortcut::new([], "Escape"),
            },
            Binding {
                id: BindingId::Dictate,
                shortcut: settings.shortcut.clone(),
            },
        ];
        let mut tries = 0;
        let outcomes = loop {
            match lock(&self.hotkeys).bind(&bindings) {
                Err(error) if error.code == ErrorCode::Busy && tries < KEY_UP_TRIES => tries += 1,
                outcomes => break outcomes?,
            }
            thread::sleep(KEY_UP_WAIT);
        };
        let failed = |wanted| {
            let outcome = outcomes.iter().find(|outcome| outcome.id == wanted);
            outcome.and_then(|outcome| outcome.error)
        };
        if let Some(code) = failed(BindingId::Cancel) {
            tracing::warn!(%code, "the cancel key does not work");
        }
        failed(BindingId::Dictate).map_or(Ok(()), |code| Err(code.into()))
    }

    /// Also at start, where there is nobody to answer to.
    pub fn bind_again(&self, settings: &Settings) {
        if let Err(error) = self.bind(settings) {
            tracing::warn!(code = %error.code, "the shortcut does not work");
        }
    }

    /// The choice on the bar's menu. It counts also when the language is the first already.
    pub fn use_first(self: &Arc<Self>, language: LanguageTag) -> Result<()> {
        let languages = self.store.settings()?.dictation_languages;
        self.session(|session| session.language_chosen())?;
        self.change(SettingChange::DictationLanguages(first(
            languages, language,
        )))
        .map(drop)
    }

    /// A dictation was heard in this language, which is the one to keep from now on: it goes
    /// first, where the menu shows it and an unsure dictation takes it from.
    pub fn keep_language(&self, language: &LanguageTag) {
        let _one = lock(&self.changing);
        let kept = self.store.settings().and_then(|settings| {
            let languages = settings.dictation_languages;
            if languages.first() == Some(language) || !languages.contains(language) {
                return Ok(());
            }
            let reordered = first(languages, language.clone());
            self.changed(SettingChange::DictationLanguages(reordered))
                .map(drop)
        });
        if let Err(error) = kept {
            tracing::warn!(code = %error.code, "language not kept");
        }
    }
}

/// `languages` with `language` before the others.
fn first(mut languages: Vec<LanguageTag>, language: LanguageTag) -> Vec<LanguageTag> {
    languages.retain(|other| *other != language);
    languages.insert(0, language);
    languages
}
