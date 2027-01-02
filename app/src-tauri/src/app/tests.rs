#![allow(clippy::unwrap_used)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use loosetype_testkit::{
    FakeAudio, FakeDesktop, FakeHotkeys, FakeIdentifier, FakeOverlay, FakePacks, FakeReporter,
    FakeSounds, FakeStartup, FakeText, FakeTranscriber, LogCapture, MARKER, MemoryStore, WavCodec,
    assert_unmarked, example_manifest, installed, samples,
};

use super::updates::{RELEASES_PAGE, Release};
use std::path::Path;

use super::*;

const SOON: Duration = Duration::from_secs(5);

#[derive(Default)]
struct FakeShell {
    opened: Mutex<Vec<Screen>>,
    menus: Mutex<Vec<Menu>>,
    addresses: Mutex<Vec<String>>,
    restarts: Mutex<usize>,
    guide: Mutex<Vec<bool>>,
    came_forward: Mutex<usize>,
    opened_window: AtomicBool,
    /// What the user was told of failed updates, and whether they want the page.
    told: Mutex<usize>,
    wants_page: bool,
}

impl Shell for FakeShell {
    fn open(&self, screen: Screen) {
        lock(&self.opened).push(screen);
    }

    fn show_bar_menu(&self, menu: Menu) -> Result<()> {
        lock(&self.menus).push(menu);
        Ok(())
    }

    fn pick_file(&self) -> Option<PathBuf> {
        None
    }

    fn open_address(&self, address: &str) -> Result<()> {
        lock(&self.addresses).push(address.to_owned());
        Ok(())
    }

    fn quit(&self) {}

    fn restart(&self) {
        *lock(&self.restarts) += 1;
    }

    fn show_guide(&self, show: bool) {
        lock(&self.guide).push(show);
    }

    fn come_forward(&self) {
        *lock(&self.came_forward) += 1;
    }

    fn window_was_opened(&self) -> bool {
        self.opened_window.load(Ordering::Relaxed)
    }

    fn update_failed(&self, _: &Texts) -> bool {
        *lock(&self.told) += 1;
        self.wants_page
    }
}

struct Rig {
    app: App,
    events: Receiver<AppEvent>,
    keys: FakeHotkeys,
    audio: FakeAudio,
    desktop: FakeDesktop,
    overlay: FakeOverlay,
    startup: FakeStartup,
    shell: Arc<FakeShell>,
    identifier: FakeIdentifier,
    _folder: Option<tempfile::TempDir>,
}

fn tag(text: &str) -> LanguageTag {
    LanguageTag::parse(text).unwrap()
}

fn rig(change: impl FnOnce(&mut Settings)) -> Rig {
    rig_with(FakeHotkeys::default(), change)
}

fn rig_with(keys: FakeHotkeys, change: impl FnOnce(&mut Settings)) -> Rig {
    rig_of(keys, Start::default(), change)
}

/// What differs between two starts of the app, for the updates.
#[derive(Default)]
struct Start {
    releases: Option<Arc<dyn Releases>>,
    /// Where failed installs are noted. A new folder without one.
    folder: Option<PathBuf>,
    at_login: bool,
    version: Option<&'static str>,
    wants_page: bool,
}

fn rig_of(keys: FakeHotkeys, start: Start, change: impl FnOnce(&mut Settings)) -> Rig {
    let temporary = start.folder.is_none().then(|| tempfile::tempdir().unwrap());
    let folder = start
        .folder
        .clone()
        .unwrap_or_else(|| temporary.as_ref().unwrap().path().to_owned());
    let store = Arc::new(MemoryStore::default());
    let mut settings = Settings {
        setup_done: true,
        start_at_login: false,
        dictation_languages: vec![tag("en"), tag("uk")],
        ..Settings::default()
    };
    change(&mut settings);
    store.save_settings(&settings).unwrap();
    for pack in example_manifest().packs {
        store.save_installed_pack(&installed(pack)).unwrap();
    }

    let (audio, desktop) = (FakeAudio::default(), FakeDesktop::default());
    desktop.focus(FakeDesktop::window(1));
    let (overlay, startup) = (FakeOverlay::default(), FakeStartup::default());
    let shell = Arc::new(FakeShell {
        wants_page: start.wants_page,
        ..FakeShell::default()
    });
    let name = |text| CodeName::parse(text).unwrap();
    let microphone = audio.clone();
    let identifier = FakeIdentifier::default();
    let app = App::start(Parts {
        computer: Computer {
            about: faults::Computer {
                app_version: name(start.version.unwrap_or("1.2.3")),
                system_version: name("10.0.1"),
                architecture: name("x86_64"),
            },
            memory_mb: 8_192,
            languages: vec!["de-DE".into()],
            language_name: |tag| tag.to_string().to_uppercase(),
        },
        clock: Arc::new(SystemClock::default()),
        store,
        codec: Arc::new(WavCodec),
        hotkeys: Box::new(keys.clone()),
        microphone: Box::new(move || Box::new(microphone.clone())),
        probe: Arc::new(desktop.clone()),
        context: Arc::new(desktop.clone()),
        delivery: Arc::new(desktop.clone()),
        permissions: Arc::new(desktop.clone()),
        engine: Arc::new(FakeTranscriber::answering(MARKER)),
        identifier: Arc::new(identifier.clone()),
        packs: Arc::new(packs_with_detector()),
        pack_loaded: Box::new(|_, _| Ok(())),
        text: Arc::new(FakeText),
        sounds: Arc::new(FakeSounds::default()),
        startup: Arc::new(startup.clone()),
        reporter: Arc::new(FakeReporter::default()),
        overlay: Arc::new(overlay.clone()),
        shell: Arc::clone(&shell) as Arc<dyn Shell>,
        releases: start.releases,
        update_record: folder.join("tried.json"),
        at_login: start.at_login,
    })
    .unwrap();
    Rig {
        events: app.subscribe(),
        app,
        keys,
        audio,
        desktop,
        overlay,
        startup,
        shell,
        identifier,
        _folder: temporary,
    }
}

fn packs_with_detector() -> FakePacks {
    let mut catalog = example_manifest().packs;
    let mut detector = catalog[0].clone();
    detector.id = DETECTOR_PACK.into();
    catalog.push(detector);
    FakePacks::new(catalog)
        .with_installed("example-vad")
        .with_installed("example-en-uk")
}

impl Rig {
    fn bar(&self, wanted: impl Fn(&BarState) -> bool) -> BarState {
        let end = Instant::now() + SOON;
        loop {
            match self.events.recv_deadline(end) {
                Ok(AppEvent::Bar { state }) if wanted(&state) => return state,
                Ok(_) => {}
                Err(_) => panic!("the bar never said it"),
            }
        }
    }

    /// Holds the key and says one thing.
    fn talk(&self) {
        self.keys.press(BindingId::Dictate, 0);
        let end = Instant::now() + SOON;
        while !self.audio.is_open() {
            assert!(Instant::now() < end, "the microphone never opened");
            thread::sleep(Duration::from_millis(5));
        }
        self.audio.play(&samples::speech_like(1_500));
        self.bar(|state| matches!(state, BarState::Listening { .. }));
    }

    /// The id of a whole dictation.
    fn dictate(&self) -> DictationId {
        self.talk();
        self.keys.release(BindingId::Dictate, 0);
        match self.bar(|state| matches!(state, BarState::Typed { .. })) {
            BarState::Typed { id, .. } => id,
            _ => unreachable!(),
        }
    }

    fn clipboard(&self) -> String {
        self.desktop.clipboard().unwrap().into_inner()
    }
}

#[test]
fn the_last_text_can_be_copied_even_when_nothing_is_kept() {
    let rig = rig(|settings| settings.retention_days = 0);
    let id = rig.dictate();
    assert!(rig.app.dictation(id.clone()).is_err());

    rig.app.copy_last().unwrap();
    let copied = BarState::Copied {
        id: id.clone(),
        reason: CopyReason::Requested,
    };
    assert_eq!(rig.app.bar_state().unwrap(), copied);
    assert!(rig.clipboard().contains(MARKER));
    rig.app.use_original(id).unwrap();
    assert_eq!(rig.clipboard(), MARKER);

    rig.app.delete_history().unwrap();
    assert_eq!(rig.app.copy_last().unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_shortcut_that_is_taken_changes_nothing() {
    let rig = rig(|_| {});
    let taken = Shortcut::new([], "F9");
    rig.keys.take(taken.clone());
    let before = rig.app.settings().unwrap();
    let error = rig
        .app
        .change_setting(SettingChange::Shortcut(taken))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ShortcutTaken);
    assert_eq!(rig.app.settings().unwrap(), before);
    rig.dictate();
}

#[test]
fn a_shortcut_taken_at_start_is_told_until_it_works() {
    let wanted = Shortcut::new([], "F9");
    let keys = FakeHotkeys::default();
    keys.take(wanted.clone());
    let rig = rig_with(keys, |settings| settings.shortcut = wanted.clone());
    let problem = || rig.app.shortcut_problem().unwrap();
    let told = || {
        let mut events = rig.events.try_iter();
        events.any(|event| matches!(event, AppEvent::Settings { .. }))
    };
    assert_eq!(problem(), Some(ErrorCode::ShortcutTaken));

    // Another one that is taken too changes nothing.
    let other = Shortcut::new([], "F8");
    rig.keys.take(other.clone());
    let change = SettingChange::Shortcut(other);
    rig.app.change_setting(change).unwrap_err();
    assert_eq!(problem(), Some(ErrorCode::ShortcutTaken));

    rig.app.look_around();
    assert!(problem().is_some());
    told();
    rig.keys.give_back(&wanted);
    rig.app.look_around();
    assert_eq!(problem(), None);
    assert!(told());
    rig.dictate();
}

#[test]
fn another_shortcut_ends_the_problem() {
    let wanted = Shortcut::new([], "F9");
    let keys = FakeHotkeys::default();
    keys.take(wanted.clone());
    let rig = rig_with(keys, |settings| settings.shortcut = wanted);
    let change = SettingChange::Shortcut(Shortcut::new([], "F8"));
    rig.app.change_setting(change).unwrap();
    assert_eq!(rig.app.shortcut_problem().unwrap(), None);
    rig.dictate();
}

#[test]
fn a_pause_of_the_shortcut_ends_by_itself_or_with_a_new_one() {
    let rig = rig(|_| {});
    let bound = || {
        rig.keys
            .bound(BindingId::Dictate)
            .map(|shortcut| shortcut.key)
    };
    rig.app.pause_shortcuts(true).unwrap();
    assert_eq!(bound(), None);
    rig.app.pause_shortcuts(false).unwrap();
    assert!(bound().is_some());

    rig.app.pause_shortcuts(true).unwrap();
    let end = Instant::now() + SOON;
    while bound().is_none() {
        assert!(Instant::now() < end, "the pause never ended");
        thread::sleep(Duration::from_millis(50));
    }

    rig.app.pause_shortcuts(true).unwrap();
    let new = Shortcut::new([], "F9");
    rig.app
        .change_setting(SettingChange::Shortcut(new))
        .unwrap();
    assert_eq!(bound().as_deref(), Some("F9"));
}

#[test]
fn the_bar_waits_for_the_end_of_setup_and_dictation_does_not() {
    let rig = rig(|settings| {
        settings.setup_done = false;
        settings.start_at_login = true;
    });
    let placement = BarPlacement {
        spot: BarSpot::default(),
        width: 40,
        height: 30,
    };
    rig.app.place_bar(placement).unwrap();
    assert_eq!(rig.overlay.shown(), None);
    rig.dictate();

    assert!(!rig.startup.is_set().unwrap());
    rig.app
        .change_setting(SettingChange::SetupDone(true))
        .unwrap();
    assert_eq!(rig.overlay.shown(), Some(placement));
    assert!(rig.startup.is_set().unwrap());
}

#[test]
fn the_place_where_a_dragged_bar_is_dropped_is_saved() {
    let rig = rig(|_| {});
    let spot = || rig.app.settings().unwrap().bar_spot;

    // Put back: nothing changes.
    rig.app.drag_bar().unwrap();
    assert_eq!(spot(), BarSpot::BottomCenter);

    rig.overlay.drop_at(BarSpot::MiddleRight);
    rig.app.drag_bar().unwrap();
    assert_eq!(spot(), BarSpot::MiddleRight);
}

#[test]
fn the_system_has_the_last_word_about_starting_at_login() {
    let rig = rig(|_| {});
    let on = || rig.app.settings().unwrap().start_at_login;
    assert!(!rig.app.login_blocked().unwrap());
    rig.startup.switch_in_system(false);
    let change = SettingChange::StartAtLogin(true);
    assert!(!rig.app.change_setting(change).unwrap().start_at_login);
    assert!(!on() && rig.app.login_blocked().unwrap());

    // Another setting does not forget what the user asked for.
    rig.app
        .change_setting(SettingChange::Sounds(false))
        .unwrap();
    assert!(rig.app.login_blocked().unwrap());
    rig.startup.switch_in_system(true);
    assert!(on() && !rig.app.login_blocked().unwrap());
}

#[test]
fn the_menu_moves_a_language_to_the_front_and_opens_screens() {
    let rig = rig(|_| {});
    rig.app.open_bar_menu().unwrap();
    let menu = lock(&rig.shell.menus).pop().unwrap();
    let languages = menu.iter().find_map(|entry| match entry {
        menu::Entry::Group { label, entries } if label == "Sprache" => Some(entries),
        _ => None,
    });
    let Some(menu::Entry::Item { label, action, .. }) = languages.and_then(|l| l.last()) else {
        panic!("no languages in the menu");
    };
    assert_eq!(label, "UK");
    rig.app.choose(action.clone());
    let settings = rig.app.settings().unwrap();
    assert_eq!(settings.dictation_languages, [tag("uk"), tag("en")]);

    let tray = rig.app.tray_menu().unwrap();
    assert!(matches!(
        tray.last(),
        Some(menu::Entry::Item {
            action: Action::Quit,
            ..
        })
    ));
    rig.app.choose(Action::Open(Screen::Settings));
    assert_eq!(*lock(&rig.shell.opened), [Screen::Settings]);
}

fn waits_for(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + SOON;
    while !done() {
        assert!(Instant::now() < end, "never: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn detector_status(rig: &Rig) -> PackStatus {
    let id = DETECTOR_PACK.into();
    rig.app.0.services.packs.status(&id).unwrap()
}

#[test]
fn the_detector_is_downloaded_once_a_second_language_is_added() {
    let rig = rig(|settings| settings.dictation_languages = vec![tag("en")]);
    rig.app.look_around();
    assert_eq!(detector_status(&rig), PackStatus::Available);
    let languages = vec![tag("en"), tag("uk")];
    rig.app
        .change_setting(SettingChange::DictationLanguages(languages))
        .unwrap();
    assert!(matches!(
        detector_status(&rig),
        PackStatus::Installed { .. }
    ));
    let mut events = rig.events.try_iter();
    assert!(!events.any(|event| matches!(
        event,
        AppEvent::Pack { progress } if progress.id.0 == DETECTOR_PACK
    )));
}

#[test]
fn a_language_heard_goes_first_and_the_next_dictation_is_still_listened_to() {
    let rig = rig(|_| {});
    let languages = || rig.app.settings().unwrap().dictation_languages;
    waits_for("the detector", || {
        matches!(detector_status(&rig), PackStatus::Installed { .. })
    });
    rig.identifier.hears("uk", 1_000);
    rig.dictate();
    waits_for("the language kept", || {
        languages() == [tag("uk"), tag("en")]
    });
    rig.identifier.hears("en", 1_000);
    rig.dictate();
    waits_for("the other one", || languages() == [tag("en"), tag("uk")]);
}

#[test]
fn a_language_chosen_on_the_menu_holds_for_the_next_dictation() {
    let rig = rig(|_| {});
    waits_for("the detector", || {
        matches!(detector_status(&rig), PackStatus::Installed { .. })
    });
    rig.identifier.hears("uk", 1_000);
    // the one that is first already
    rig.app.choose(Action::Language(tag("en")));
    rig.dictate();
    assert!(rig.identifier.asked().is_empty());
    rig.app
        .change_setting(SettingChange::DictationLanguages(vec![
            tag("uk"),
            tag("en"),
        ]))
        .unwrap();
    rig.dictate();
    assert!(rig.identifier.asked().is_empty());
}

#[test]
fn a_download_for_a_missing_language_shows_on_the_bar() {
    let rig = rig(|_| {});
    let id = PackId::from("example-en-uk");
    rig.app.remove_pack(id.clone()).unwrap();
    rig.app.start_dictation(true).unwrap();
    rig.bar(|state| matches!(state, BarState::LanguageMissing { .. }));
    rig.app.download_pack(id).unwrap();
    rig.bar(|state| matches!(state, BarState::Downloading { .. }));
    rig.bar(|state| *state == BarState::Idle);
}

#[test]
fn a_pack_without_a_language_of_the_user_goes_unless_it_was_chosen() {
    let id = PackId::from("example-en-uk");
    let german = |settings: &mut Settings| settings.dictation_languages = vec![tag("de")];
    let removed = |rig: &Rig| {
        rig.app.0.remove_unused_packs().unwrap();
        rig.app.packs().unwrap()[0].status == PackStatus::Available
    };
    assert!(!removed(&rig(|_| {})));
    assert!(removed(&rig(german)));
    assert!(!removed(&rig(|settings| {
        german(settings);
        settings.model = ModelChoice::Pack { id };
    })));
}

#[test]
fn quitting_keeps_what_was_said_and_refuses_more() {
    let rig = rig(|_| {});
    rig.talk();
    rig.keys.release(BindingId::Dictate, 0);
    rig.bar(|state| matches!(state, BarState::Working | BarState::Typed { .. }));
    rig.app.shut_down(Ending::Quit);
    assert!(!rig.audio.is_open());
    assert!(rig.app.start_dictation(true).is_err());
}

#[test]
fn a_changed_permission_is_noticed_once() {
    let rig = rig(|_| {});
    rig.app.look_around();
    let noticed = || {
        let mut events = rig.events.try_iter();
        events.any(|event| event == AppEvent::PermissionsChanged)
    };
    assert!(noticed());
    rig.app.look_around();
    assert!(!noticed());
    rig.desktop.set_grant(Capability::Microphone, Grant::Denied);
    rig.app.look_around();
    assert!(noticed());
}

#[test]
fn access_given_in_the_settings_closes_the_guide_and_brings_the_app_back() {
    let rig = rig(|_| {});
    rig.desktop.set_grant(Capability::SendPaste, Grant::Denied);
    rig.app.watch_access(true);
    assert_eq!(*lock(&rig.shell.guide), [true]);
    rig.desktop.set_grant(Capability::SendPaste, Grant::Granted);
    waits_for("the app in front", || *lock(&rig.shell.came_forward) == 1);
    assert_eq!(*lock(&rig.shell.guide), [true, false]);
    let mut events = rig.events.try_iter();
    assert!(events.any(|event| event == AppEvent::PermissionsChanged));
}

#[test]
fn leaving_the_page_ends_the_wait() {
    let rig = rig(|_| {});
    rig.desktop.set_grant(Capability::SendPaste, Grant::Unknown);
    rig.app.watch_access(true);
    rig.app.watch_access(false);
    rig.desktop.set_grant(Capability::SendPaste, Grant::Granted);
    thread::sleep(Duration::from_millis(1_500));
    assert_eq!(*lock(&rig.shell.came_forward), 0);
    assert_eq!(*lock(&rig.shell.guide), [true, false]);
}

#[test]
fn a_problem_report_says_the_versions_and_nothing_else() {
    let rig = rig(|_| {});
    rig.app.report_problem().unwrap();
    let address = lock(&rig.shell.addresses).pop().unwrap();
    let system = match Platform::current() {
        Platform::Windows => "Windows",
        Platform::Mac => "macOS",
        Platform::Linux => "Linux",
    };
    let end = format!("&version=1.2.3&system={system}%2010.0.1");
    assert!(address.ends_with(&end), "{address}");
}

#[test]
fn no_text_of_the_user_is_logged_or_sent_to_the_windows() {
    let log = LogCapture::start();
    let rig = rig(|_| {});
    let id = rig.dictate();
    rig.app.copy_last().unwrap();
    rig.app.use_original(id.clone()).unwrap();
    rig.app.delete_dictation(id).unwrap();
    for event in rig.events.try_iter() {
        assert_unmarked(serde_json::to_string(&event).unwrap().as_bytes());
    }
    for message in rig.overlay.announced() {
        assert_unmarked(message.as_bytes());
    }
    assert_unmarked(&log.bytes());
}

/// A release list that answers `found`, whose download ends in `downloaded`.
#[derive(Clone)]
struct FakeReleases {
    found: Result<Option<&'static str>>,
    downloaded: Result<()>,
    install_result: Result<()>,
    /// The next look has no connection.
    offline_once: Arc<AtomicBool>,
    installed: Arc<Mutex<Vec<bool>>>,
}

impl FakeReleases {
    fn new(found: Result<Option<&'static str>>) -> Self {
        Self {
            found,
            downloaded: Ok(()),
            install_result: Ok(()),
            offline_once: Arc::default(),
            installed: Arc::default(),
        }
    }

    fn rig(&self, auto_update: bool) -> Rig {
        self.start(auto_update, Start::default())
    }

    fn start(&self, auto_update: bool, start: Start) -> Rig {
        let releases = Some(Arc::new(self.clone()) as Arc<dyn Releases>);
        let start = Start { releases, ..start };
        rig_of(FakeHotkeys::default(), start, |settings| {
            settings.auto_update = auto_update;
        })
    }
}

impl Releases for FakeReleases {
    fn check(&self) -> Result<Option<Box<dyn Release>>> {
        if self.offline_once.swap(false, Ordering::Relaxed) {
            return Err(ErrorCode::Offline.into());
        }
        let found = self.found.clone()?;
        Ok(found.map(|version| {
            let release = FakeRelease(version, self.clone());
            Box::new(release) as Box<dyn Release>
        }))
    }
}

struct FakeRelease(&'static str, FakeReleases);

impl Release for FakeRelease {
    fn version(&self) -> &str {
        self.0
    }

    fn download(&mut self, percent: &mut dyn FnMut(u8)) -> Result<()> {
        percent(50);
        self.1.downloaded.clone()
    }

    fn install(&self, relaunch: bool) -> Result<()> {
        lock(&self.1.installed).push(relaunch);
        self.1.install_result.clone()
    }
}

impl Rig {
    fn update(&self, wanted: impl Fn(&UpdateState) -> bool) {
        let end = Instant::now() + SOON;
        while !wanted(&self.app.update_state().unwrap()) {
            assert!(Instant::now() < end, "the update never got there");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn tray_offers_the_update(&self) -> bool {
        let menu = self.app.tray_menu().unwrap();
        format!("{menu:?}").contains("Update")
    }
}

fn ready(state: &UpdateState) -> bool {
    matches!(state, UpdateState::Ready { version } if version == "2.0.0")
}

#[test]
fn an_update_is_fetched_by_itself_and_installed_when_the_app_closes() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.rig(true);
    rig.update(ready);
    assert!(rig.tray_offers_the_update());
    assert!(lock(&releases.installed).is_empty());
    rig.app.shut_down(Ending::Quit);
    assert_eq!(*lock(&releases.installed), [false]);
}

#[test]
fn a_plain_restart_installs_nothing_and_waits_for_the_dictation() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.rig(true);
    rig.update(ready);
    rig.talk();
    assert_eq!(rig.app.restart().unwrap_err().code, ErrorCode::Busy);
    rig.app.cancel_dictation().unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while rig.app.restart().is_err() {
        assert!(Instant::now() < end, "the app never came to rest");
        thread::sleep(Duration::from_millis(50));
    }
    rig.app.shut_down(Ending::Quit);
    assert!(lock(&releases.installed).is_empty());
}

#[test]
fn restarting_to_update_waits_for_the_dictation() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.rig(true);
    rig.update(ready);
    rig.talk();
    assert_eq!(
        rig.app.restart_to_update().unwrap_err().code,
        ErrorCode::Busy
    );
    rig.app.cancel_dictation().unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while rig.app.restart_to_update().is_err() {
        assert!(Instant::now() < end, "the app never came to rest");
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(*lock(&rig.shell.restarts), 1);
    rig.app.shut_down(Ending::Quit);
    assert_eq!(*lock(&releases.installed), [true]);
}

#[test]
fn nothing_is_installed_when_the_app_closes_during_a_dictation() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.rig(true);
    rig.update(ready);
    rig.talk();
    rig.app.shut_down(Ending::Quit);
    assert!(lock(&releases.installed).is_empty());
}

#[test]
fn with_the_setting_off_only_a_check_by_hand_looks() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.rig(false);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.app.update_state().unwrap(), UpdateState::None);
    rig.app.check_for_update().unwrap();
    rig.update(ready);
}

#[test]
fn only_a_download_asked_for_says_that_it_failed() {
    let mut releases = FakeReleases::new(Ok(Some("2.0.0")));
    releases.downloaded = Err(ErrorCode::DownloadFailed.into());
    let rig = releases.rig(false);
    rig.app.check_for_update().unwrap();
    rig.update(|state| matches!(state, UpdateState::Failed { .. }));
    assert_eq!(
        rig.app.restart_to_update().unwrap_err().code,
        ErrorCode::NotFound
    );

    let rig = releases.rig(true);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.app.update_state().unwrap(), UpdateState::None);
}

#[test]
fn nothing_is_installed_while_the_system_ends_the_session() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.rig(true);
    rig.update(ready);
    rig.app.shut_down(Ending::BySystem);
    assert!(lock(&releases.installed).is_empty());
}

fn at_login() -> Start {
    Start {
        at_login: true,
        ..Start::default()
    }
}

#[test]
fn after_a_start_at_login_the_update_is_installed_at_once() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.start(true, at_login());
    rig.update(ready);
    rig.app.0.install_at_login();
    assert_eq!(*lock(&rig.shell.restarts), 1);
    rig.app.shut_down(Ending::Quit);
    assert_eq!(*lock(&releases.installed), [true]);
}

#[test]
fn no_install_by_itself_once_the_user_is_there() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));

    let started_by_hand = releases.rig(true);
    let opened = releases.start(true, at_login());
    opened.shell.opened_window.store(true, Ordering::Relaxed);
    let talking = releases.start(true, at_login());
    for rig in [&started_by_hand, &opened, &talking] {
        rig.update(ready);
    }
    talking.talk();
    for rig in [&started_by_hand, &opened, &talking] {
        rig.app.0.install_at_login();
        assert_eq!(*lock(&rig.shell.restarts), 0);
    }
}

/// One start that fetches 2.0.0, quits and has the installer run, in `folder`.
fn install_once(releases: &FakeReleases, folder: &Path) {
    let rig = releases.start(
        true,
        Start {
            folder: Some(folder.to_owned()),
            ..Start::default()
        },
    );
    rig.update(ready);
    rig.app.shut_down(Ending::Quit);
}

#[test]
fn a_failed_install_is_told_once_and_not_tried_for_ever() {
    let mut releases = FakeReleases::new(Ok(Some("2.0.0")));
    releases.install_result = Err(ErrorCode::Internal.into());
    let folder = tempfile::tempdir().unwrap();
    let again = || Start {
        folder: Some(folder.path().to_owned()),
        wants_page: true,
        ..Start::default()
    };
    install_once(&releases, folder.path());

    let rig = releases.start(true, again());
    waits_for("the page", || !lock(&rig.shell.addresses).is_empty());
    assert_eq!(*lock(&rig.shell.addresses), [RELEASES_PAGE]);
    rig.update(ready);
    rig.app.shut_down(Ending::Quit);
    assert_eq!(lock(&releases.installed).len(), 2);

    // Two tries: it is not fetched by itself any more, but the user may still ask.
    let rig = releases.start(true, again());
    waits_for("the second telling", || *lock(&rig.shell.told) == 1);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.app.update_state().unwrap(), UpdateState::None);
    rig.app.shut_down(Ending::Quit);
    assert_eq!(lock(&releases.installed).len(), 2);

    let rig = releases.start(true, again());
    thread::sleep(Duration::from_millis(200));
    assert_eq!(*lock(&rig.shell.told), 0);
    rig.app.check_for_update().unwrap();
    rig.update(ready);
    rig.app.shut_down(Ending::Quit);
    assert_eq!(lock(&releases.installed).len(), 3);
}

#[test]
fn a_newer_version_running_means_the_install_worked() {
    let releases = FakeReleases::new(Ok(None));
    let folder = tempfile::tempdir().unwrap();
    install_once(&FakeReleases::new(Ok(Some("2.0.0"))), folder.path());
    let rig = releases.start(
        true,
        Start {
            folder: Some(folder.path().to_owned()),
            version: Some("2.0.0"),
            ..Start::default()
        },
    );
    thread::sleep(Duration::from_millis(200));
    assert_eq!(*lock(&rig.shell.told), 0);
}

#[test]
fn nothing_installs_by_itself_when_the_try_cannot_be_noted() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("not-a-folder");
    std::fs::write(&file, "").unwrap();
    let rig = releases.start(
        true,
        Start {
            folder: Some(file),
            ..Start::default()
        },
    );
    rig.update(ready);
    rig.app.shut_down(Ending::Quit);
    assert!(lock(&releases.installed).is_empty());
}

#[test]
fn switching_updates_off_drops_one_that_nobody_asked_for() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.rig(true);
    rig.update(ready);
    rig.app
        .change_setting(SettingChange::AutoUpdate(false))
        .unwrap();
    assert_eq!(rig.app.update_state().unwrap(), UpdateState::None);
    rig.app.shut_down(Ending::Quit);
    assert!(lock(&releases.installed).is_empty());
}

#[test]
fn switching_updates_off_keeps_one_that_was_asked_for() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    let rig = releases.rig(true);
    rig.update(ready);
    rig.app.check_for_update().unwrap();
    rig.app
        .change_setting(SettingChange::AutoUpdate(false))
        .unwrap();
    assert!(ready(&rig.app.update_state().unwrap()));
    rig.app.shut_down(Ending::Quit);
    assert_eq!(*lock(&releases.installed), [false]);
}

#[test]
fn a_look_by_hand_that_got_nothing_asks_for_no_later_update() {
    let releases = FakeReleases::new(Ok(Some("2.0.0")));
    releases.offline_once.store(true, Ordering::Relaxed);
    let rig = releases.rig(false);
    assert!(rig.app.check_for_update().is_err());
    // A look of its own, as the loop makes; the setting went off while it ran.
    rig.app.0.check_for_update(false).unwrap();
    rig.update(|state| *state == UpdateState::None);
    rig.app.shut_down(Ending::Quit);
    assert!(lock(&releases.installed).is_empty());
}

#[test]
fn a_look_that_failed_is_repeated_soon_with_growing_pauses() {
    let releases = FakeReleases::new(Err(ErrorCode::Offline.into()));
    let rig = releases.rig(false);
    let minute = 60 * 1000;
    let now = || rig.app.0.services.clock.mono_ms();
    let due = |after: u64| rig.app.0.look_is_due(now() + after);
    assert!(due(0));
    for pause in [1, 2, 4] {
        assert!(rig.app.check_for_update().is_err());
        assert!(!due(pause * minute - 1_000));
        assert!(due(pause * minute));
    }
    for _ in 0..20 {
        assert!(rig.app.check_for_update().is_err());
    }
    assert!(!due(6 * 60 * minute - 1_000));
    assert!(due(6 * 60 * minute));
}

#[test]
fn a_download_that_failed_is_repeated_soon() {
    let mut releases = FakeReleases::new(Ok(Some("2.0.0")));
    releases.downloaded = Err(ErrorCode::Offline.into());
    let rig = releases.rig(false);
    rig.app.check_for_update().unwrap();
    rig.update(|state| matches!(state, UpdateState::Failed { .. }));
    let now = rig.app.0.services.clock.mono_ms();
    assert!(rig.app.0.look_is_due(now + 60 * 1000));
}

#[test]
fn without_a_public_key_there_is_never_an_update() {
    let rig = rig(|_| {});
    assert_eq!(rig.app.check_for_update().unwrap(), UpdateState::None);
    assert!(!rig.tray_offers_the_update());
}

#[test]
fn the_words_of_a_deleted_one_cannot_be_copied_back() {
    let (cleaner, _asked) = Cleaner::new();
    let store = RememberingStore::new(Arc::new(MemoryStore::default()), cleaner);
    let new = NewDictation {
        id: "a".into(),
        started_at: 1,
        app_id: None,
        app_name: None,
        error: None,
    };
    let audio = WavCodec.encode(&samples::speech_like(500)).unwrap();
    store.save_recording(&new, &audio, 14).unwrap();
    // Deleted in history while the engine works on it; then the engine answers.
    store.delete(&new.id, 2).unwrap();
    let transcript = Transcript {
        text: "secret".into(),
        language: tag("en"),
        took_ms: 1,
    };
    let pack = installed(example_manifest().packs.remove(1));
    assert!(
        store
            .save_transcript(&new.id, &transcript, None, &pack)
            .is_err()
    );
    assert!(store.last().is_none());
}

#[test]
fn an_old_recording_turned_into_text_does_not_become_the_last_one() {
    let (cleaner, _asked) = Cleaner::new();
    let store = RememberingStore::new(Arc::new(MemoryStore::default()), cleaner);
    let audio = WavCodec.encode(&samples::speech_like(500)).unwrap();
    let pack = installed(example_manifest().packs.remove(1));
    for (id, started_at) in [("new", 2), ("old", 1)] {
        let new = NewDictation {
            id: id.into(),
            started_at,
            app_id: None,
            app_name: None,
            error: None,
        };
        store.save_recording(&new, &audio, 14).unwrap();
        let transcript = Transcript {
            text: id.into(),
            language: tag("en"),
            took_ms: 1,
        };
        store
            .save_transcript(&new.id, &transcript, None, &pack)
            .unwrap();
    }
    assert_eq!(store.last().unwrap().id, "new".into());
}
