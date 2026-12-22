//! The service: it starts when the agent needs it, answers one request at a time and ends by itself
//! a moment later.

use crate::{download, effect, legacy, payload};
use rustudio_audio::Devices;
use rustudio_audio::com::Com;
use rustudio_core::protocol::{ENGINE, ENGINE_PIPE, EngineReply, EngineRequest, Failure};
use rustudio_system::pipe::{Listener, Pipe};
use rustudio_system::service::{self, Stop};
use rustudio_system::{log, process};
use std::io;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Windows, administrators, and the person in front of the computer.
const ACCESS: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x12019b;;;IU)";
const IDLE: Duration = Duration::from_secs(30);

pub fn serve(stop: &Stop) {
    let folder = crate::folder();
    crate::open_log(&folder);
    if let Err(e) = listen(stop, &folder) {
        log!("service: {e}");
    }
}

fn listen(stop: &Stop, folder: &Path) -> io::Result<()> {
    let _com = Com::new();
    let mut listener = Listener::bind(ENGINE_PIPE, ACCESS)?;
    let mut last = Instant::now();
    while !stop.wanted() && last.elapsed() < IDLE {
        if let Some(pipe) = listener.accept(Some(Duration::from_millis(500)))? {
            answer(&pipe.within(Duration::from_secs(5)), folder);
            last = Instant::now();
        }
    }
    if !stop.wanted() {
        tidy(folder);
    }
    Ok(())
}

/// Removes the files of an update once it is over.
fn tidy(folder: &Path) {
    payload::clean(folder);
    for work in [folder.join("Update"), legacy::work()] {
        if process::running_from(&work.join("new")).is_empty() {
            let _ = std::fs::remove_dir_all(work);
        }
    }
}

fn answer(pipe: &Pipe, folder: &Path) {
    let Some(line) = pipe.lines(4_096).next() else { return };
    let Ok(request) = serde_json::from_str::<EngineRequest>(&line) else { return };
    let send = |reply: EngineReply| serde_json::to_string(&reply).is_ok_and(|line| pipe.send(&line).is_ok());
    if request != EngineRequest::Hello {
        log!("{request:?}");
    }
    let reply = work(request, folder, &|part| send(EngineReply::Progress(part)));
    send(reply.unwrap_or_else(|failure| {
        log!("failed: {failure:?}");
        EngineReply::Failed(failure)
    }));
}

fn work(
    request: EngineRequest,
    folder: &Path,
    progress: &dyn Fn(f32) -> bool,
) -> Result<EngineReply, Failure> {
    let devices = || Devices::new().map_err(io::Error::from);
    let mut repaired = Vec::new();
    match request {
        EngineRequest::Hello => {
            return Ok(EngineReply::Hello { version: env!("CARGO_PKG_VERSION").to_owned() });
        }
        EngineRequest::Attach { flow, guid } => effect::attach(&devices()?, folder, flow, &guid)?,
        EngineRequest::Detach { flow, guid } => effect::detach(&devices()?, flow, &guid)?,
        EngineRequest::Repair => repaired = effect::repair(&devices()?, folder)?,
        EngineRequest::RestartSound => service::restart("Audiosrv", Duration::from_secs(20))?,
        EngineRequest::Update { version } => {
            let mut told = -1.;
            let new = download::fetch(&version, &folder.join("Update"), &mut |part| {
                // A hundred messages are enough.
                if part - told < 0.01 {
                    return true;
                }
                told = part;
                progress(part)
            })?;
            Command::new(new.join(ENGINE))
                .arg("install")
                .arg(folder)
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()?;
            return Ok(EngineReply::Installing);
        }
    }
    Ok(EngineReply::Devices(effect::state(folder, &repaired)?))
}
