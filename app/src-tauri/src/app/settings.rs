//! Changing a setting, with everything that follows from it.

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

    pub fn change(&self, change: SettingChange) -> Result<Settings> {
        let _one = lock(&self.changing);
        let old = self.store.settings()?;
        let mut new = old.clone();
        let login_asked = matches!(change, SettingChange::StartAtLogin(_));
        new.apply(change);

        if new.shortcut != old.shortcut
            && let Err(error) = self.bind(&new)
        {
            self.bind_again(&old);
            return Err(error);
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

    /// Cancel comes first, so that Escape cannot become the dictation key.
    pub fn bind(&self, settings: &Settings) -> Result<()> {
        *lock(&self.paused) = None;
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

    fn bind_again(&self, settings: &Settings) {
        if let Err(error) = self.bind(settings) {
            tracing::warn!(code = %error.code, "the old shortcut is gone");
        }
    }

    pub fn use_first(&self, language: LanguageTag) -> Result<()> {
        let mut languages = self.store.settings()?.dictation_languages;
        languages.retain(|other| *other != language);
        languages.insert(0, language);
        self.change(SettingChange::DictationLanguages(languages))
            .map(drop)
    }
}
