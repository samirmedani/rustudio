//! Windows connected to the agent. Only the person's own programs can reach it.

use rustudio_core::protocol::{Event, MAX_LINE, Numbered};
use rustudio_system::pipe::{Listener, Pipe};
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Instant;

/// Messages a window may be late by. Beyond that, it is stuck.
const QUEUE: usize = 256;

pub enum Talk {
    Open(Client),
    Says(Numbered),
    Gone,
}

pub struct Client {
    pipe: Arc<Pipe>,
    out: SyncSender<Arc<str>>,
    /// It has introduced itself: everything new is for it too.
    pub ready: bool,
    /// Number of its last request.
    pub after: u64,
    /// It shows levels until then.
    pub watching: Option<Instant>,
}

impl Client {
    pub fn send(&self, event: &Event) {
        if let Ok(line) = serde_json::to_string(event) {
            self.send_line(line.into());
        }
    }

    pub fn send_line(&self, line: Arc<str>) {
        if self.out.try_send(line).is_err() {
            self.pipe.close();
        }
    }
}

/// Permissions of the pipe: Windows itself, for the service, and the person, under whose name the
/// agent also adds a place for each new window.
pub fn access() -> std::io::Result<String> {
    Ok(format!("D:P(A;;GA;;;SY)(A;;GRGW;;;{})", rustudio_system::security::user_sid()?))
}

/// Accepts windows for as long as the program lives. `tell` receives the number of the connection.
pub fn listen(mut listener: Listener, tell: impl Fn(u64, Talk) + Clone + Send + 'static) {
    std::thread::spawn(move || {
        let mut number = 0;
        loop {
            match listener.accept(None) {
                Ok(Some(pipe)) => {
                    serve(pipe, number, tell.clone());
                    number += 1;
                }
                Ok(None) => {}
                Err(e) => {
                    rustudio_system::log!("windows: {e}");
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
        }
    });
}

fn serve(pipe: Pipe, number: u64, tell: impl Fn(u64, Talk) + Send + 'static) {
    let pipe = Arc::new(pipe);
    let (out, lines) = sync_channel::<Arc<str>>(QUEUE);
    tell(number, Talk::Open(Client { pipe: pipe.clone(), out, ready: false, after: 0, watching: None }));
    std::thread::spawn({
        let pipe = pipe.clone();
        move || {
            for line in lines {
                if pipe.send(&line).is_err() {
                    pipe.close();
                    break;
                }
            }
        }
    });
    std::thread::spawn(move || {
        for line in pipe.lines(MAX_LINE) {
            // A message that cannot be read comes from another version: the rest would not help.
            let Ok(message) = serde_json::from_str(&line) else { break };
            tell(number, Talk::Says(message));
        }
        pipe.close();
        tell(number, Talk::Gone);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn several_windows_can_come_one_after_the_other() {
        let name = format!("rustudio-test-agent-{}", std::process::id());
        let (out, inbox) = std::sync::mpsc::channel();
        listen(Listener::bind(&name, &access().unwrap()).unwrap(), move |id, talk| {
            let _ = out.send((id, matches!(talk, Talk::Open(_))));
        });
        for id in 0..3 {
            let window = Pipe::connect(&name, Duration::from_secs(2)).unwrap();
            assert_eq!(inbox.recv_timeout(Duration::from_secs(2)), Ok((id, true)));
            drop(window);
            assert_eq!(inbox.recv_timeout(Duration::from_secs(2)), Ok((id, false)));
        }
    }
}
