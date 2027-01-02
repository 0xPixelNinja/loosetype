//! The app on a system where it can dictate.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, process, thread};

use loosetype_audio::{FlacCodec, MicrophoneSource};
use loosetype_contracts::{
    AppService, AudioCodec, AudioSource, Clock, CodeName, EngineId, Reporter, Store, SystemClock,
};
use loosetype_engine_host::{Deadlines, EngineHost};
use loosetype_packs::Packs;
use loosetype_report::{CrashReporter, install_panic_hook};
use loosetype_sounds::SystemSounds;
use loosetype_startup::{HIDDEN_ARGUMENT, SystemStartup};
use loosetype_textproc::Processor;
use tauri::{AppHandle, Builder, Manager, RunEvent, WindowEvent, Wry};

use crate::app::texts::Texts;
use crate::app::{App, Computer, Ending, Parts, faults};
use crate::frame::MAIN;
use crate::shell::DesktopShell;
use crate::{Service, releases, store, system};

/// Where crash reports go. Only our releases are built with it; without it nothing is ever sent.
const CRASH_ADDRESS: Option<&str> = option_env!("LOOSETYPE_CRASH_ADDRESS");

/// What a test program may put in place of the real thing.
pub struct Replace {
    /// Called twice, see `Parts::microphone`.
    pub microphone: Box<dyn Fn() -> Box<dyn AudioSource> + Send>,
    /// Called when everything runs.
    pub started: Box<dyn FnOnce(Arc<dyn AppService>) + Send>,
}

impl Default for Replace {
    fn default() -> Self {
        Self {
            microphone: Box::new(|| Box::new(MicrophoneSource::new())),
            started: Box::new(|_| {}),
        }
    }
}

/// Everything one running copy holds on to.
struct Running {
    app: App,
    shell: Arc<DesktopShell>,
    /// The app is ending because it asked to. Windows ends it without asking.
    leaving: AtomicBool,
}

/// The guide's commands, on a Mac.
#[cfg(target_os = "macos")]
struct AccessWait {
    app: App,
    shell: Arc<DesktopShell>,
}

#[cfg(target_os = "macos")]
impl crate::guide::AccessGuide for AccessWait {
    fn view(&self) -> crate::guide::GuideView {
        system::guide_view(self.shell.shown_guide())
    }

    fn watch(&self, on: bool) {
        self.app.watch_access(on);
    }

    fn close(&self) {
        if let Some(guide) = self.shell.shown_guide() {
            guide.hide();
        }
    }

    fn resize(&self, width: u16, height: u16) {
        // Its page may speak before the guide is put away here; this waits for that.
        match self.shell.guide() {
            Ok(guide) => guide.resize(width, height),
            Err(error) => tracing::warn!(%error, "the guide was not made"),
        }
    }
}

/// A second start only shows the window of the first.
pub fn one_copy(builder: Builder<Wry>) -> Builder<Wry> {
    builder.plugin(tauri_plugin_single_instance::init(
        |handle, arguments, _| {
            if arguments.iter().any(|argument| argument == HIDDEN_ARGUMENT) {
                return;
            }
            if let Some(running) = handle.try_state::<Running>() {
                let shell = Arc::clone(&running.shell);
                thread::spawn(move || shell.open_window(None));
            }
        },
    ))
}

pub fn start(
    handle: &AppHandle,
    replace: Replace,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    // The error ends the app, which would otherwise vanish without a word.
    launch(handle, replace).inspect_err(|_| {
        let languages: Vec<_> = sys_locale::get_locales().collect();
        store::give_up("no_start", Texts::pick(None, &languages));
    })
}

fn launch(
    handle: &AppHandle,
    replace: Replace,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = handle.path().app_local_data_dir()?;
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::default());
    let codec: Arc<dyn AudioCodec> = Arc::new(FlacCodec);
    let (system_version, memory_mb, language_name) = system::computer();
    let computer = Computer {
        about: faults::Computer {
            app_version: name(&handle.package_info().version.to_string()),
            system_version,
            architecture: name(env::consts::ARCH),
        },
        memory_mb,
        languages: sys_locale::get_locales().collect(),
        language_name,
    };
    let texts = Texts::pick(None, &computer.languages);
    // Before the crash reports, whose folder is inside: the store makes it private.
    let Some(store) = store::open(&dir, &codec, texts) else {
        process::exit(1);
    };
    let reporter = Arc::new(CrashReporter::new(
        &dir.join("reports"),
        CRASH_ADDRESS.filter(|address| !address.is_empty()),
        Arc::clone(&clock),
    )?);
    install_panic_hook(
        Arc::clone(&reporter),
        faults::blank(&computer.about, texts.language()),
    );

    let packs = Arc::new(Packs::bundled(&dir.join("packs"), memory_mb.into())?);
    let parts = system::parts(handle, Arc::clone(&clock))?;
    let shell = DesktopShell::new(handle.clone(), dir.join("window.json"));
    let loaded = Arc::clone(&packs);
    let hidden = env::args().any(|argument| argument == HIDDEN_ARGUMENT);
    // Read here, as setup runs while the app is still finishing its launch.
    #[cfg(target_os = "macos")]
    let hidden = hidden || loosetype_startup::launched_at_login();
    let app = App::start(Parts {
        computer,
        clock,
        store: Arc::new(store) as Arc<dyn Store>,
        codec,
        hotkeys: parts.hotkeys,
        microphone: replace.microphone,
        probe: parts.probe,
        context: parts.context,
        delivery: parts.delivery,
        permissions: parts.permissions,
        engine: Arc::new(EngineHost::new(engine_program, Deadlines::default())),
        identifier: Arc::new(EngineHost::new(engine_program, Deadlines::default())),
        packs,
        pack_loaded: Box::new(move |pack, worked| loaded.report_load(pack, worked)),
        text: Arc::new(Processor),
        sounds: Arc::new(SystemSounds::new()),
        startup: Arc::new(SystemStartup::new()),
        reporter: reporter as Arc<dyn Reporter>,
        overlay: system::overlay(handle)?,
        shell: Arc::clone(&shell) as Arc<dyn crate::app::Shell>,
        releases: releases::configured(handle, &dir.join("update")),
        update_record: dir.join("update").join("tried.json"),
        // A Mac installs in a moment when the app quits, also at logout.
        at_login: cfg!(windows) && hidden,
    })?;
    shell.connect(&app)?;
    let service: Arc<dyn AppService> = Arc::new(app.clone());
    handle.manage(Service {
        app: Arc::clone(&service),
        is_fake: false,
    });
    crate::forward_events(handle, service.as_ref());
    #[cfg(target_os = "macos")]
    handle.manage::<crate::guide::Managed>(Arc::new(AccessWait {
        app: app.clone(),
        shell: Arc::clone(&shell),
    }));
    handle.manage(Running {
        app,
        shell: Arc::clone(&shell),
        leaving: AtomicBool::new(false),
    });
    if !hidden {
        thread::spawn(move || shell.open_window(None));
    }
    (replace.started)(service);
    Ok(())
}

pub fn handle_event(handle: &AppHandle, event: &RunEvent) {
    let Some(running) = handle.try_state::<Running>() else {
        return;
    };
    match event {
        // The app stays in the tray without a window, and the bar's window is made anew at times.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::ExitRequested { .. } => running.leaving.store(true, Ordering::Relaxed),
        RunEvent::WindowEvent {
            event: WindowEvent::Focused(true),
            label,
            ..
        } if label == MAIN => look_around(handle),
        RunEvent::WindowEvent {
            event: WindowEvent::Moved(_) | WindowEvent::Resized(_),
            label,
            ..
        } if label == MAIN => running.shell.note_place(),
        RunEvent::WindowEvent {
            event: WindowEvent::Destroyed,
            label,
            ..
        } if label == MAIN => {
            running.shell.save_place();
            // Without its page nobody waits for the permission.
            #[cfg(target_os = "macos")]
            running.app.watch_access(false);
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            let shell = Arc::clone(&running.shell);
            thread::spawn(move || shell.open_window(None));
        }
        RunEvent::Exit => {
            running.shell.save_place();
            #[cfg(target_os = "macos")]
            system::about_to_quit(handle);
            // On Windows an end nobody asked for is the session ending, which the window library
            // answers by exiting at once. A Mac swaps the app in one step, so it always may.
            let asked = cfg!(target_os = "macos") || running.leaving.load(Ordering::Relaxed);
            running.app.shut_down(if asked {
                Ending::Quit
            } else {
                Ending::BySystem
            });
        }
        _ => {}
    }
}

/// On a thread of its own, as it asks the system and may wait.
pub fn look_around(handle: &AppHandle) {
    if let Some(running) = handle.try_state::<Running>() {
        let app = running.app.clone();
        thread::spawn(move || app.look_around());
    }
}

fn name(text: &str) -> CodeName {
    CodeName::parse(text).unwrap_or_else(|_| system::unknown())
}

/// The engine programs are installed beside the app.
fn engine_program(engine: &EngineId) -> Option<process::Command> {
    let program = match engine.0.as_str() {
        "tinyasr" => "loosetype-worker-tinyasr",
        "sherpa" => "loosetype-worker-sherpa",
        _ => return None,
    };
    let folder = env::current_exe().ok()?.parent()?.to_owned();
    let path = folder
        .join(program)
        .with_extension(env::consts::EXE_EXTENSION);
    Some(process::Command::new(path))
}
