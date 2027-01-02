//! Plays cues one after another on a thread of its own, so that no caller waits
//! for a sound device.

use std::sync::mpsc::{self, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use loosetype_contracts::{Cue, Sounds};

/// A cue that has waited longer than this no longer says what the microphone does.
const LATE: Duration = Duration::from_millis(500);

pub trait Output: Send + 'static {
    /// `None` when there is no output or the system does not say.
    fn is_bluetooth(&mut self) -> Option<bool>;
    /// Returns when the cue has been heard.
    fn play(&mut self, cue: Cue) -> Result<(), String>;
}

pub struct Player {
    cues: SyncSender<(Cue, Instant)>,
}

impl Player {
    pub fn new(mut output: impl Output) -> Self {
        let (cues, queue) = mpsc::sync_channel::<(Cue, Instant)>(2);
        let started = thread::Builder::new().name("sounds".into()).spawn(move || {
            for (cue, asked) in queue {
                // Asked every time: the output changes while the app runs.
                if asked.elapsed() > LATE || output.is_bluetooth() != Some(false) {
                    continue;
                }
                if let Err(error) = output.play(cue) {
                    tracing::debug!(%error, "cannot play a sound");
                }
            }
        });
        if let Err(error) = started {
            tracing::warn!(%error, "no sounds: cannot start their thread");
        }
        Self { cues }
    }
}

impl Sounds for Player {
    fn play(&self, cue: Cue) {
        // A full queue means the device is stuck, and the cue is skipped.
        let _ = self.cues.try_send((cue, Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender};

    use super::*;

    const SOON: Duration = Duration::from_secs(5);

    /// Answers the Bluetooth question from a script and holds each cue until released.
    struct Scripted {
        bluetooth: Vec<Option<bool>>,
        played: Sender<Cue>,
        release: Receiver<Result<(), String>>,
    }

    impl Output for Scripted {
        fn is_bluetooth(&mut self) -> Option<bool> {
            self.bluetooth.remove(0)
        }

        fn play(&mut self, cue: Cue) -> Result<(), String> {
            self.played.send(cue).map_err(|e| e.to_string())?;
            self.release.recv().map_err(|e| e.to_string())?
        }
    }

    fn player(bluetooth: &[Option<bool>]) -> (Player, Receiver<Cue>, Sender<Result<(), String>>) {
        let (played, heard) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let output = Scripted {
            bluetooth: bluetooth.to_vec(),
            played,
            release: held,
        };
        (Player::new(output), heard, release)
    }

    #[test]
    fn plays_only_when_the_output_is_surely_not_bluetooth() {
        let (player, heard, release) = player(&[Some(true), None, Some(false)]);
        release.send(Ok(())).ok();
        player.play(Cue::Started);
        player.play(Cue::Started);
        thread::sleep(Duration::from_millis(50));
        player.play(Cue::Stopped);
        assert_eq!(heard.recv_timeout(SOON), Ok(Cue::Stopped));
        assert!(heard.try_recv().is_err());
    }

    #[test]
    fn a_stuck_device_never_holds_up_the_caller_and_late_cues_are_dropped() {
        let (player, heard, release) = player(&[Some(false); 2]);
        player.play(Cue::Started);
        assert_eq!(heard.recv_timeout(SOON), Ok(Cue::Started));
        let asked = Instant::now();
        for _ in 0..100 {
            player.play(Cue::Stopped);
        }
        assert!(asked.elapsed() < LATE);
        thread::sleep(LATE + Duration::from_millis(100));
        release.send(Ok(())).ok();
        assert!(heard.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_failed_cue_does_not_stop_the_next_one() {
        let (player, heard, release) = player(&[Some(false); 2]);
        release.send(Err("unplugged".into())).ok();
        release.send(Ok(())).ok();
        player.play(Cue::Started);
        player.play(Cue::Stopped);
        assert_eq!(heard.recv_timeout(SOON), Ok(Cue::Started));
        assert_eq!(heard.recv_timeout(SOON), Ok(Cue::Stopped));
    }
}
