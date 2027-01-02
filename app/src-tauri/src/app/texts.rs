//! The words shown outside the web pages: native menus, start-up dialogs and the screen reader.

use std::collections::HashMap;
use std::sync::LazyLock;

use loosetype_contracts::{BarState, CopyReason, ErrorCode, Hint, LanguageTag, ListeningHint};

type Words = HashMap<String, String>;

pub struct Texts {
    tag: &'static str,
    own: Words,
    bar: Words,
}

macro_rules! texts {
    ($($tag:literal),+) => {
        /// English first.
        static ALL: LazyLock<Vec<Texts>> = LazyLock::new(|| vec![$(Texts {
            tag: $tag,
            own: read(include_str!(concat!("../../locales/", $tag, ".json"))),
            bar: read(include_str!(concat!("../../../ui/bar/locales/", $tag, ".json"))),
        }),+]);
    };
}

texts!("en", "ar", "de");

fn read(json: &str) -> Words {
    serde_json::from_str(json).unwrap_or_default()
}

impl Texts {
    /// The user's choice, or else the first system language that has a translation. The screens
    /// choose theirs in the same way.
    pub fn pick(chosen: Option<&LanguageTag>, system: &[String]) -> &'static Self {
        let chosen = chosen.map(LanguageTag::as_str);
        chosen
            .into_iter()
            .chain(system.iter().map(String::as_str))
            .find_map(|wanted| {
                let primary = wanted.split(['-', '_']).next();
                ALL.iter().find(|texts| Some(texts.tag) == primary)
            })
            .unwrap_or(&ALL[0])
    }

    pub fn language(&self) -> LanguageTag {
        match LanguageTag::parse(self.tag) {
            Ok(tag) => tag,
            Err(_) => unreachable!("our own languages have valid tags"),
        }
    }

    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.own.get(key).map_or(key, String::as_str)
    }

    /// What a screen reader says about the bar. Empty when nothing is worth a word.
    pub fn spoken(&self, state: &BarState, name: impl Fn(&LanguageTag) -> String) -> String {
        let (key, language) = match state {
            BarState::Idle => return String::new(),
            BarState::Hint { hint }
            | BarState::Listening {
                hint: Some(ListeningHint::Help { hint }),
                ..
            } => (hint_key(*hint), None),
            BarState::Listening { .. } => ("listening", None),
            BarState::Working => ("working", None),
            BarState::Typed { .. } => ("typed", None),
            BarState::EnterNotPressed => ("enter_not_pressed", None),
            BarState::Copied { reason, .. } => (copied(*reason), None),
            BarState::Cancelled { .. } => ("cancelled", None),
            BarState::Busy => ("busy", None),
            BarState::NoMicrophone => ("no_microphone", None),
            BarState::LanguageMissing { language } => ("language_missing", Some(language)),
            BarState::Downloading { language, .. } => ("downloading", Some(language)),
            BarState::Offline => ("offline", None),
            BarState::PasswordField => ("password_field", None),
            BarState::MicrophoneStarting => ("microphone_starting", None),
            BarState::Failed { id: Some(_), .. } => ("failed", None),
            BarState::Failed {
                id: None,
                code: ErrorCode::MicrophoneDenied,
            } => ("microphone_denied", None),
            BarState::Failed { id: None, .. } => ("failed_nothing", None),
        };
        let text = self.bar.get(key).cloned().unwrap_or_default();
        match language {
            Some(language) => text.replace("{{language}}", &name(language)),
            None => text,
        }
    }
}

fn hint_key(hint: Hint) -> &'static str {
    match hint {
        Hint::HoldToTalk => "hold_to_talk",
        Hint::StillListening => "still_listening",
        Hint::NowPress => "now_press",
        Hint::NowHold => "now_hold",
    }
}

fn copied(reason: CopyReason) -> &'static str {
    match reason {
        CopyReason::WindowChanged => "window_changed",
        CopyReason::PasswordField => "in_password_field",
        CopyReason::AdministratorWindow => "administrator_window",
        CopyReason::NoTextField => "no_text_field",
        CopyReason::NoAccess | CopyReason::Unconfirmed | CopyReason::Requested => "copied",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_choice_then_the_system_then_english() {
        let german = LanguageTag::parse("de").unwrap();
        let system = ["fr-FR".to_owned(), "ar-EG".to_owned()];
        assert_eq!(Texts::pick(Some(&german), &system).tag, "de");
        assert_eq!(Texts::pick(None, &system).tag, "ar");
        assert_eq!(Texts::pick(None, &system[..1]).tag, "en");
    }

    #[test]
    fn every_language_has_every_word() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/bar/locales");
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), ALL.len());
        for texts in ALL.iter() {
            assert!(!texts.own.is_empty());
            for key in ALL[0].own.keys() {
                assert!(texts.own.contains_key(key), "{} {key}", texts.tag);
            }
        }
    }

    #[test]
    fn every_state_of_the_bar_is_spoken() {
        let language = LanguageTag::parse("pt").unwrap();
        let id = loosetype_contracts::DictationId::generate();
        let code = ErrorCode::Internal;
        let mut states = vec![
            BarState::Listening {
                language: language.clone(),
                press_to_stop: false,
                hint: None,
            },
            BarState::Working,
            BarState::Typed {
                id: id.clone(),
                can_use_original: false,
            },
            BarState::EnterNotPressed,
            BarState::Cancelled { id: id.clone() },
            BarState::Busy,
            BarState::NoMicrophone,
            BarState::LanguageMissing {
                language: language.clone(),
            },
            BarState::Downloading {
                language,
                percent: 3,
            },
            BarState::Offline,
            BarState::PasswordField,
            BarState::MicrophoneStarting,
            BarState::Failed {
                id: Some(id.clone()),
                code,
            },
            BarState::Failed { id: None, code },
            BarState::Failed {
                id: None,
                code: ErrorCode::MicrophoneDenied,
            },
        ];
        let reasons = [
            CopyReason::WindowChanged,
            CopyReason::NoAccess,
            CopyReason::PasswordField,
            CopyReason::AdministratorWindow,
            CopyReason::NoTextField,
            CopyReason::Unconfirmed,
            CopyReason::Requested,
        ];
        states.extend(reasons.map(|reason| BarState::Copied {
            id: id.clone(),
            reason,
        }));
        let hints = [
            Hint::HoldToTalk,
            Hint::StillListening,
            Hint::NowPress,
            Hint::NowHold,
        ];
        states.extend(hints.map(|hint| BarState::Hint { hint }));
        for texts in ALL.iter() {
            for state in &states {
                let text = texts.spoken(state, |_| "Português".into());
                assert!(
                    !text.is_empty() && !text.contains("{{"),
                    "{} {state:?}",
                    texts.tag
                );
            }
        }
    }
}
