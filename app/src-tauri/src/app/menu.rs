//! The entries of the bar's menu and the tray's menu.

use loosetype_contracts::{Device, DeviceId, LanguageTag, Screen, UpdateState};

use super::texts::Texts;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Microphone(Option<DeviceId>),
    Language(LanguageTag),
    CopyLast,
    Open(Screen),
    Update,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Item {
        label: String,
        checked: bool,
        action: Action,
    },
    Group {
        label: String,
        entries: Vec<Entry>,
    },
    Separator,
}

pub type Menu = Vec<Entry>;

pub struct View<'a> {
    pub texts: &'a Texts,
    pub microphones: &'a [Device],
    pub microphone: Option<&'a DeviceId>,
    pub languages: &'a [LanguageTag],
    pub language_name: &'a dyn Fn(&LanguageTag) -> String,
    pub update: &'a UpdateState,
}

impl Entry {
    fn item(label: impl Into<String>, action: Action) -> Self {
        Self::Item {
            label: label.into(),
            checked: false,
            action,
        }
    }

    fn choice(label: impl Into<String>, checked: bool, action: Action) -> Self {
        Self::Item {
            label: label.into(),
            checked,
            action,
        }
    }
}

impl View<'_> {
    pub fn for_bar(&self) -> Menu {
        let text = |key| self.texts.get(key);
        let mut entries = vec![Entry::Group {
            label: text("microphone").into(),
            entries: self.microphones(),
        }];
        if !self.languages.is_empty() {
            entries.push(Entry::Group {
                label: text("language").into(),
                entries: self.languages(),
            });
        }
        entries.extend([
            Entry::item(text("copy_last"), Action::CopyLast),
            Entry::Separator,
            Entry::item(text("history"), Action::Open(Screen::History)),
            Entry::item(text("settings"), Action::Open(Screen::Settings)),
        ]);
        entries
    }

    pub fn for_tray(&self) -> Menu {
        let mut menu = self.for_bar();
        menu.push(Entry::Separator);
        if let UpdateState::Ready { .. } = self.update {
            let label = self.texts.get("update");
            menu.push(Entry::item(label, Action::Update));
        }
        let quit = Entry::item(self.texts.get("quit"), Action::Quit);
        menu.push(quit);
        menu
    }

    fn microphones(&self) -> Vec<Entry> {
        let automatic = Entry::choice(
            self.texts.get("automatic"),
            self.microphone.is_none(),
            Action::Microphone(None),
        );
        let devices = self.microphones.iter().map(|device| {
            Entry::choice(
                device.name.expose(),
                self.microphone == Some(&device.id),
                Action::Microphone(Some(device.id.clone())),
            )
        });
        std::iter::once(automatic).chain(devices).collect()
    }

    fn languages(&self) -> Vec<Entry> {
        self.languages
            .iter()
            .enumerate()
            .map(|(place, language)| {
                Entry::choice(
                    (self.language_name)(language),
                    place == 0,
                    Action::Language(language.clone()),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(menu: &Menu) -> Vec<&str> {
        menu.iter()
            .filter_map(|entry| match entry {
                Entry::Item { label, .. } | Entry::Group { label, .. } => Some(label.as_str()),
                Entry::Separator => None,
            })
            .collect()
    }

    #[test]
    fn the_tray_adds_quit_and_an_update_only_when_one_is_ready() {
        let german = LanguageTag::parse("de").unwrap();
        let mut update = UpdateState::None;
        for ready in [false, true] {
            if ready {
                update = UpdateState::Ready {
                    version: "2".into(),
                };
            }
            let view = View {
                texts: Texts::pick(Some(&german), &[]),
                microphones: &[],
                microphone: None,
                languages: std::slice::from_ref(&german),
                language_name: &|tag| tag.to_string(),
                update: &update,
            };
            let bar = [
                "Mikrofon",
                "Sprache",
                "Letztes kopieren",
                "Verlauf",
                "Einstellungen",
            ];
            assert_eq!(labels(&view.for_bar()), bar);
            let more: &[&str] = if ready {
                &["Aktualisieren", "Beenden"]
            } else {
                &["Beenden"]
            };
            assert_eq!(labels(&view.for_tray()), [&bar, more].concat());
        }
    }
}
