//! One engine process and the threads on its pipes. No pipe is read or written by the caller, so
//! a worker that stops reading or talks too much can never block it.

use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::thread;

use loosetype_contracts::protocol::*;
use loosetype_contracts::*;
use process_wrap::std::{ChildWrapper, CommandWrap};

use crate::actor::Event;

pub(crate) struct Worker {
    child: Box<dyn ChildWrapper>,
    input: Sender<Vec<u8>>,
}

impl Worker {
    /// Messages from the worker arrive in `events`, marked with `generation`. The last one is
    /// always an error.
    pub fn spawn(mut command: Command, events: Sender<Event>, generation: u64) -> Result<Self> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = contained(command).spawn().map_err(|error| {
            let code = match error.kind() {
                io::ErrorKind::NotFound => ErrorCode::EngineMissing,
                _ => ErrorCode::EngineStartFailed,
            };
            Error::with_detail(code, error)
        })?;
        let pipes = (
            child.stdin().take(),
            child.stdout().take(),
            child.stderr().take(),
        );
        let (input, frames) = channel::<Vec<u8>>();
        let worker = Self { child, input };
        let (Some(mut stdin), Some(mut stdout), Some(mut stderr)) = pipes else {
            return Err(ErrorCode::Internal.into());
        };
        thread::spawn(move || {
            for frame in frames {
                // A failed write means the worker is gone, which the reader reports.
                if stdin
                    .write_all(&frame)
                    .and_then(|()| stdin.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        thread::spawn(move || {
            loop {
                let read = match read_frame::<WorkerMessage>(&mut stdout) {
                    Ok(Some(frame)) => Ok(frame.message),
                    Ok(None) => Err(ErrorCode::EngineCrashed.into()),
                    Err(error) => Err(error),
                };
                let last = read.is_err();
                if events.send(Event::Worker(generation, read)).is_err() || last {
                    break;
                }
            }
        });
        // Engine output is thrown away unseen: it could quote user text.
        thread::spawn(move || io::copy(&mut stderr, &mut io::sink()));
        Ok(worker)
    }

    /// Queues a message and returns at once.
    pub fn send(&self, message: &HostMessage, payload: &[u8]) -> Result<()> {
        let mut frame = Vec::new();
        write_frame(&mut frame, message, payload)?;
        // Fails only after a failed write, which the reader reports.
        let _ = self.input.send(frame);
        Ok(())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Errors mean it has already ended.
        let _ = self.child.start_kill();
        let _ = self.child.wait();
    }
}

/// Puts the process and everything it starts in one group, so all of it can be ended.
#[cfg(unix)]
fn contained(command: Command) -> CommandWrap {
    let mut wrap = CommandWrap::from(command);
    wrap.wrap(process_wrap::std::ProcessGroup::leader());
    wrap
}

#[cfg(windows)]
fn contained(command: Command) -> CommandWrap {
    let mut wrap = CommandWrap::from(command);
    // The order matters, see `NoWindow`.
    wrap.wrap(process_wrap::std::JobObject).wrap(NoWindow);
    wrap
}

/// Starts the engine without a console window. The job object replaces the creation flags, so
/// this has to run after it, and has to keep the process suspended for it.
#[cfg(windows)]
#[derive(Debug)]
struct NoWindow;

#[cfg(windows)]
impl process_wrap::std::CommandWrapper for NoWindow {
    fn pre_spawn(&mut self, command: &mut Command, _: &CommandWrap) -> io::Result<()> {
        use std::os::windows::process::CommandExt;

        const CREATE_SUSPENDED: u32 = 0x4;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        Ok(())
    }
}
