# Architecture

Loosetype is one Tauri app with a Rust core, two windows and a separate program for each speech engine. There is no server.

```
  key, microphone, window in front          bar window       main window
              |                                  ^                ^
              v                                  |  commands, one event
   hotkeys  audio  deliver  context  permissions |                |
   (one crate per system)        overlay --------+--- app/src-tauri (wiring only)
              |                                                   |
              +--------------------> session <--------------------+
                                        |
            +-------------+-------------+-------------+-------------+
            v             v             v             v             v
       engine-host      packs         store       textproc       report
            |             |             |                           |
     stdin, stdout    downloads    SQLite, audio              crash reports,
            v                         files                    only if agreed
   workers/tinyasr, workers/sherpa
```

Every crate depends on `crates/contracts` and on no other part. The engine programs also share `crates/worker`, the engine side of the protocol. Only `app/src-tauri` knows them all. Tests use the fakes in `crates/testkit`.

## One dictation
`Phase` in `contracts` is the state machine:

`Idle → Arming → Listening → Finishing → Transcribing → Cleaning → Delivering → Idle`

1. **Arming.** The key goes down. The microphone opens, the field is checked, text near the cursor is read and the engine starts to load, all at once. In a password field everything is dropped and the bar says so.
2. **Listening.** Starts only when real samples arrive. From here on the samples are spooled to disk about once a second, so a crash does not lose the recording.
3. **Finishing.** Records 250 ms more, then saves the audio. Recognition never starts before the audio is safe on disk.
4. **Transcribing.** A user with several languages gets the language told first, see PARTS.md. A dead or stuck engine is restarted and tried once more. After that the recording stays in history with a retry button.
5. **Cleaning.** Fillers, spacing, dictionary. The original is kept.
6. **Delivering.** `delivery_mode` decides. If the window changed, or that is unclear, the text is copied and not pasted. "Typed" is shown only with evidence (`Delivery::is_typed`).

Any active phase can end in `Cancelled` or `Failed`.

A recording that was saved and never turned into text, as when the app is closed while the user talks, gets one try after the next start. It goes into history and is not typed or copied, and any new dictation goes first. With nothing kept, it only waits in history for a retry.

- **Cancel.** A recording of one second or more is saved and deleted at once, so the bar can offer an undo. A shorter one is dropped. Another key soon after a lone modifier cancels without a message and keeps nothing.
- **Overlap.** A new recording may start while earlier ones are processed. Each has its own phase, and results are delivered in the order they were spoken. When three wait, the next press is refused and the bar says so.

## Updates
`app/src-tauri` asks Tauri's updater for the list of the newest release, downloads a newer version and installs it when the app closes, never during a dictation. Windows may stop an installer while it ends the session, so nothing is installed then; instead the app restarts by itself to install soon after a start at login, before its window was opened. A version that failed twice is installed only when the user asks. Only files signed with our key are taken. `tools/installer/README.md` says how releases are signed.

## Privacy
- User text travels as `Private<T>`. Its debug output is `[private]` and it has no display output.
- Errors carry a code. The detail stays private, because system messages can quote user text.
- Crash reports are built from the fields of `CrashReport` and nothing else.
- Engines get no network access and print no user text.
- Events to the windows never carry dictated text. A window asks for what it shows.

## Versions
| What | Where its version is |
|---|---|
| Settings file | `Versioned::VERSION`, in a small envelope |
| Database | `PRAGMA user_version`, `contracts::schema` |
| Pack manifest | `schema_version` in the file |
| Engine protocol | the first message |
| Commands and events | `APP_API_VERSION` |
