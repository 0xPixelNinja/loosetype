use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

use loosetype_contracts::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::microphone::WavMicrophone;
use super::watch::{self, Log};

const ADDRESS: &str = "127.0.0.1:47800";

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Order {
    Say { wav: String },
    Log,
    State,
    Front,
    Settings,
    Change { change: SettingChange },
    History,
    Packs,
    Download { id: PackId },
    Retry { id: DictationId },
    UndoCancel { id: DictationId },
    UseOriginal { id: DictationId },
    CopyLast,
    Delete { id: DictationId },
    Open { screen: Screen },
    Permissions,
    Microphones,
}

pub fn serve(app: Arc<dyn AppService>, microphone: WavMicrophone) {
    let log = Log::start();
    if let Ok(wav) = std::env::var("LOOSETYPE_WAV")
        && let Err(error) = microphone.load(&wav)
    {
        tracing::error!(code = %error.code, "the WAV file was not read");
    }
    let (events, noted) = (app.subscribe(), log.clone());
    thread::spawn(move || {
        for event in events {
            if !matches!(event, AppEvent::Level { .. }) {
                noted.note(&serde_json::to_string(&event).unwrap_or_default());
            }
        }
    });
    thread::spawn(move || {
        let listener = match TcpListener::bind(ADDRESS) {
            Ok(listener) => listener,
            Err(error) => {
                tracing::error!(%error, "no control");
                return;
            }
        };
        for stream in listener.incoming().flatten() {
            let (app, microphone, log) = (Arc::clone(&app), microphone.clone(), log.clone());
            thread::spawn(move || answer_all(&stream, app.as_ref(), &microphone, &log));
        }
    });
}

fn answer_all(stream: &TcpStream, app: &dyn AppService, microphone: &WavMicrophone, log: &Log) {
    for line in BufReader::new(stream).lines().map_while(|line| line.ok()) {
        let answer = match serde_json::from_str::<Order>(&line) {
            Ok(order) => obey(order, app, microphone, log),
            Err(error) => json!({ "wrong": error.to_string() }),
        };
        let mut stream = stream;
        if writeln!(stream, "{answer}").is_err() {
            return;
        }
    }
}

fn obey(order: Order, app: &dyn AppService, microphone: &WavMicrophone, log: &Log) -> Value {
    match order {
        Order::Say { wav } => tell(microphone.load(&wav)),
        Order::Log => json!(log.take()),
        Order::State => tell(app.bar_state()),
        Order::Front => json!(watch::in_front()),
        Order::Settings => tell(app.settings()),
        Order::Change { change } => tell(app.change_setting(change)),
        Order::History => tell(app.history(HistoryQuery::default())),
        Order::Packs => tell(app.packs()),
        Order::Download { id } => tell(app.download_pack(id)),
        Order::Retry { id } => tell(app.retry_dictation(id, None)),
        Order::UndoCancel { id } => tell(app.undo_cancel(id)),
        Order::UseOriginal { id } => tell(app.use_original(id)),
        Order::CopyLast => tell(app.copy_last()),
        Order::Delete { id } => tell(app.delete_dictation(id)),
        Order::Open { screen } => tell(app.open_screen(screen)),
        Order::Permissions => tell(app.permissions()),
        Order::Microphones => tell(app.microphones()),
    }
}

fn tell<T: Serialize>(result: Result<T>) -> Value {
    match result {
        Ok(value) => json!({ "ok": value }),
        Err(error) => json!({ "error": error.code }),
    }
}
