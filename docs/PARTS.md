# Notes on each part

Windows programs and tests are built on Windows with `x86_64-pc-windows-msvc`. A `windows-gnu` program built on Linux crashes at start on real Windows, even if it runs under Wine. From Linux, only type-check.

Facts that are easy to get wrong. Limits named here are in `contracts::limits`.

## Shortcuts
- The system's shortcut service (`global-hotkey`) handles a normal key with modifiers. A modifier held alone needs a key listener (`Shortcut::needs_listener`).
- Windows: default is Ctrl+Win, watched and never registered, so Windows keeps Ctrl+Win+D and the like. Many laptops have no right Ctrl. Windows drops a slow keyboard hook without telling us, so give it a thread that does nothing else, and poll the key state. Tried on Windows Server 2022 and on one Windows 11 laptop: the shortcut F9 and a dictation worked there. AltGr sends a false left Ctrl. No keys arrive while an administrator window has focus. Re-arm after sleep and unlock.
- Windows: the administrator prompt and a locked screen look the same to `OpenInputDesktop`. Report both as `InputDesktopUnavailable` and never say "locked".
- Mac: default is Option+Space, which needs no permission. A modifier alone and a side mouse button use an event tap of our own. In secure input, key events stop but modifier changes still arrive.
- Mac: an active event tap whose permission is taken away can freeze the input it asked for. Never put the keyboard or the left and right buttons in one.
- While a shortcut of modifiers only (one alone or two) is held, report the first other key as `OtherKey`, without saying which. It usually means the user wanted Ctrl+C.
- Both modes report the release. With "press on, press off" it ends nothing, but after a long hold the bar says that it still listens. Such hints are decided in `crates/session/src/hint.rs`.
- Never change bindings while a key is down. A release must be seen within 300 ms or reported as `Lost`.
- Windows: a mouse button press that the hook keeps from other programs never shows in the key state, so a lost release is only noticed at the next press. The mouse hook is there only while needed, and stays until a kept press has had its release.

## Paste
- Windows: delayed rendering with read receipts, a byte-for-byte restore, and copying instead of pasting when the window changed or belongs to an administrator. Pasting was tried on Windows Server 2022 and on one Windows 11 laptop.
- `GetForegroundWindow` is the truth about the window in front.
- Publish the text as a promise (Windows delayed rendering, Mac pasteboard provider). Only a read by the target app itself, after our paste keys, gives `Delivery::Read`. A clipboard manager reading it proves nothing.
- Save every clipboard format as raw bytes. Put it back after 200 ms of quiet, 8 s at most, only if nobody else changed the clipboard, and never when `Delivery::leaves_text_on_clipboard`.
- Wait until the user's own modifiers are up. Remove trailing line breaks. In a terminal a line break can run a command.
- Windows: `SendInput` cannot reach an administrator window and reports no error, so check first. Mark the text with `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` = 0 and `CanUploadToCloudClipboard` = 0.
- Mac: post Cmd+V at the session event tap, not the HID tap. Add `org.nspasteboard.TransientType` and `ConcealedType`. With access to chosen apps only, `AXIsProcessTrusted()` can say yes while keys are dropped.
- Mac: when the old content is too large or too slow to save, type and check the field, and leave the clipboard alone. If the field cannot be checked, the text is only in history.
- Mac: an app too busy to name its focused window is told by the numbers of its front windows, which need no permission. With neither, copy.
- Remote desktops copy the clipboard late. Wait longer and do not put the old one back.
- Enter after a spoken "press enter" can send a message or run a command. Press it only after `Delivery::is_typed`, with the same window and the same `Target::field` still in focus and no modifier down. Said alone there is no paste to prove anything, so the field must surely take text. A try again from history never presses it.

## Text near the cursor
- Check for a password field before reading anything. Read 500 characters on each side, in 150 ms altogether. No window titles, addresses or screenshots.
- Windows: UI Automation waits up to 20 s by default. Set about 100 ms, and never call it on the window thread. If a call hangs, leave that thread and start another.
- Mac: set `AXUIElementSetMessagingTimeout`. "No text" is a normal answer.
- Skip terminals and password managers.
- `Target::multiline` is `No` only when the system says the field has one line. Otherwise leave it `Unknown`.

## Bar window
- It must never take focus. Test that with `GetForegroundWindow`: after the first click Tauri sends one `Focused(true)` although the other app keeps the focus and every key. Do not act on that event. Keep the window as small as what is drawn. Nothing moves while idle.
- Windows: use `HWND_TOPMOST` with `SWP_NOACTIVATE` and physical pixels. Make the window again after a display change or sleep: a transparent one can turn black.
- Mac: a non-activating panel on all spaces. Tauri's `focusable: false` alone still takes focus on a click.
- The bar is dragged natively (`OverlayHost::drag`), following the system's pointer: its window is too small for the page to do it.
- A screen reader cannot find the bar, so send each state through `OverlayHost::announce`.

## Main window
- It has no title bar of the system. The strip at the top is the page's own (`kit/strip.tsx`). On Windows `app-region: drag` makes the browser answer for it, so dragging, the double click and the window menu are native.
- Windows shows its window layouts only where `WM_NCHITTEST` answers `HTMAXBUTTON`. The page is in a window of the browser, so a clear child window lies over the maximise button, takes its clicks and tells the page when the pointer is there.
- While Windows tells of a new size, Tauri's `is_maximized` still has the old answer. Ask `IsZoomed`. With the focus in the page, `is_focused` says no; ask `GetForegroundWindow`.
- Its place and size are kept in `window.json`. Show a window before it is maximised, or Windows forgets its other size.
- Mac: Apple's buttons lie over the side menu, in line with the logo (`trafficLightPosition`).

## Guide to the Mac settings
- A panel of its own beside System Settings, only while that app is in front. `CGWindowList` gives a window's owner and bounds without a permission; its name would need one.
- Match the settings by process and bundle id: the owner's name is translated.
- It never stands over the trailing end of the window, where the switches are.
- From 27.3 the page is "System & App Protection Override" and `permissions-mac` answers `Unknown`, so setup offers "I turned it on" instead of going on by itself.

## Microphone
- Open it before anything else. Close it when the dictation ends (`KEEP_WARM_MS` is 0), because we tell people it is only on while they dictate. If it fails after `start` returned, send `AudioEvent::Failed`. Record 250 ms after the key is up.
- With a Bluetooth default and a built-in microphone, use the built-in one. Opening a headset microphone lowers its sound quality.
- If the device goes away, keep what was captured. Never change microphones silently. A speech check never removes audio from the recording.
- `flacenc` uses `heapless` 0.8, which has open notices. They do not affect how it is used; the reasons are in `.cargo/audit.toml`.

## Sounds
- `Sounds::play` returns at once and has no error. Look up the output each time: through Bluetooth, play nothing.
- The session plays `Started` when real samples arrive and `Stopped` when the recording ends, if the setting is on. A password field and a cancel are silent.

## Start at login
- The system's own switch wins. Windows keeps it apart from the app's entry, so read both. Never switch it on again after the user switched it off there. `StartAtLogin` says when the app may call `set`.

## Updates
- Automatic checks follow the `auto_update` setting. A check by the user always works.
- Install on quit, by `restart_to_update` or soon after a start at login, never during a dictation, while results wait or while Windows ends the session.

## Engine host and engines
- `contracts::protocol` has the rules, `crates/contracts/fixtures/protocol` has byte examples and `testkit::EngineFault` every failure.
- Keep the audio until the result is saved. Read stderr all the time, or a talkative engine blocks. Do not store it.
- TinyASR: use the Rust interface. Add 0.5 s of silence at both ends, since speech at the first sample can give empty text. One language for each recognition.
- sherpa: the pinned Windows library uses the static C runtime, so that program needs `-C target-feature=+crt-static`. Only Linux x64, Windows x64 and Mac arm64 are pinned.

## Language detection
- Only with two or more dictation languages that have an installed pack. With one, nothing is downloaded, loaded or asked.
- The detector is tinylid (`third_party/tinyasr`) in a second TinyASR engine process, whatever engine turns speech into text. It hears the speech alone, at most 10 s of it.
- It picks among the user's languages. Below `limits::SURE_PERMILLE` it is not sure, and the language used last is kept. Hindi and Urdu are never told apart for a user of both.
- The language used last is the first of `Settings::dictation_languages`: a sure answer for a new dictation moves it there. A choice by hand (bar, tray, Languages page) holds for the next dictation.
- A dictation waits at most `limits::DETECT_DEADLINE_MS`. After `limits::DETECT_MISSES` misses in a row it is left alone until the app starts again.
- The 0.95 limit was measured on read speech only (FLEURS). Check it on real recordings.

## Packs
- Download to `*.part` and resume with `Range`. Check size and hash, unpack with a size limit, check again, then rename. A server may ignore `Range` and send everything.
- Check free space for both packed and unpacked files. Stop after 60 s without progress. Keep the old pack until the new one has loaded once.
- A download that the connection cut off is tried again after longer and longer pauses, also after the app was closed: `downloads/<id>/wanted` notes that it is still wanted. A stop by the user, a full disk and a wrong file end it for good.

## Storage
- `rusqlite` stays at 0.43 because `rusqlite_migration` 2.9.0 needs it. Move to 0.44 when that library does.
- Spools are raw files beside the recordings, each with its `NewDictation`. At open, one without a row becomes a recorded dictation; one with a row is erased. Erase a spool only after its row is safe.
- Retention 0 erases a dictation when it is delivered. `expires_at` has the rule for everything else.
- One writer thread, WAL, `foreign_keys = ON`, `secure_delete = ON`, and a truncating checkpoint after each clean-up. Use the local folder, not the roaming one.
- Search is `LIKE` on `search_text`, with `%`, `_` and the escape character escaped. SQLite's full-text search misses two-character Chinese and Japanese words.
- Back up the database before a migration.

## Cleanup
- Without `before`, the text starts a sentence. With it, add a space in front unless the script, a line start, an opening bracket or an existing space says otherwise.
- In the middle of a sentence do not force a capital. Lower the first letter only for a word that is surely not a name, from a list of common short words for each language.
- If `after` goes on in the same sentence, drop a single last full stop. Add a space behind when needed.
- With cleanup off, only the spaces are added. Capitals, the full stop and the words stay as heard.
- Spoken "new line" and "new paragraph" make breaks. With `single_line` they become a space and the result has no break.
- "Press enter" counts only as the very last words, set off in the same way, and not after a colon. A language gets a list only when its wording is certain.

## Crash reports
- Build a new event from `CrashReport`. Do not clean an existing one. No messages, breadcrumbs, paths, names or memory dumps.
- Only our releases know where to send them: the address comes from `LOOSETYPE_CRASH_ADDRESS` when the app is built. Any other build sends nothing.

## Screens
- The Mac permission step uses Apple's own words. Declining is a normal choice: text is copied and the user presses Cmd+V.
- Neither answer about crash reports is selected in advance.
- The text font covers Latin, Vietnamese and Cyrillic; the display font only Latin. Arabic, Persian and Hindi have their own fonts. Greek, Chinese, Japanese, Korean and the rest use the system's font.
