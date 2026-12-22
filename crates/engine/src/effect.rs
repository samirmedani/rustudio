//! Puts the effect on a device: shared file, registry, then a check with a real stream.

use crate::live;
use crate::payload::{self, Effect};
use crate::registry::{self, Slot};
use rustudio_audio::policy::Policy;
use rustudio_audio::stream::{Options, Player, Recorder};
use rustudio_audio::{Devices, Flow};
use rustudio_core::protocol::{Attached, Failure};
use rustudio_link::Link;
use rustudio_system::log;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

fn full_id(flow: Flow, guid: &str) -> String {
    let prefix = if flow == Flow::Output { "{0.0.0.00000000}." } else { "{0.0.1.00000000}." };
    format!("{prefix}{guid}")
}

/// Places to try. The one of the device covers every stream, but some drivers ignore it. A
/// microphone is then handled stream by stream: its mix is not always processed.
fn order(flow: Flow) -> [Slot; 3] {
    match flow {
        Flow::Output => [Slot::Endpoint, Slot::Mode, Slot::Stream],
        Flow::Input => [Slot::Endpoint, Slot::Stream, Slot::Mode],
    }
}

/// Makes Windows read the effects of a device again, without restarting its audio service. Open
/// streams recover as they do when a device is unplugged for an instant.
fn reload(devices: &Devices, id: &str) -> io::Result<()> {
    let policy = Policy::new()?;
    policy.set_visible(id, false)?;
    let shown = policy.set_visible(id, true);
    let limit = Instant::now() + Duration::from_secs(3);
    while !devices.is_active(id) && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(10));
    }
    shown.map_err(Into::into)
}

/// Opens a stream. A device that has just come back refuses the first ones: it says that somebody
/// else uses it. This may also be true, and then lasts.
fn patiently<T>(open: impl Fn() -> rustudio_audio::Result<T>) -> Option<T> {
    let limit = Instant::now() + Duration::from_secs(3);
    loop {
        match open() {
            Ok(stream) => return Some(stream),
            Err(e) if Instant::now() > limit => {
                log!("no stream: {e}");
                return None;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Plays a little silence, or listens for an instant without keeping anything, and looks whether
/// the effect was called. `None` when no sound could flow.
fn works(devices: &Devices, flow: Flow, id: &str, link: &Link) -> Option<bool> {
    let before = link.status().callbacks;
    // Moves a little sound, and says whether there was some.
    let moves: Box<dyn Fn() -> rustudio_audio::Result<bool>> = match flow {
        Flow::Output => {
            let silence = |player: &Player| {
                let room = player.room()?;
                player.write(room, |buffer| buffer.fill(0.))?;
                Ok(room > 0)
            };
            let player = patiently(|| {
                let player = Player::open(devices, Some(id), Options::default())?;
                silence(&player)?;
                player.start().map(|()| player)
            })?;
            Box::new(move || {
                player.wait(50);
                silence(&player)
            })
        }
        Flow::Input => {
            let recorder = patiently(|| {
                let recorder = Recorder::open(devices, Some(id), Options::default())?;
                recorder.start().map(|()| recorder)
            })?;
            Box::new(move || {
                recorder.wait(50);
                recorder.read(|_, _| {}).map(|read| read > 0)
            })
        }
    };
    // Windows has loaded the effect while it opened the stream, which takes seconds when an
    // antivirus examines it. What follows only depends on the sound.
    let limit = Instant::now() + Duration::from_secs(3);
    let mut since: Option<Instant> = None;
    while Instant::now() < limit {
        link.watch(1_000, false);
        let moved = moves().ok()?;
        if link.status().callbacks != before {
            return Some(true);
        }
        if moved && since.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(350) {
            return Some(false);
        }
    }
    None
}

/// True when Windows is about to load this version of the effect for a device.
fn is_in_place(flow: Flow, guid: &str, effect: &Effect) -> bool {
    registry::slot(flow, guid).is_some()
        && !registry::disabled(flow, guid)
        && registry::class(guid).as_ref() == Some(&effect.class)
}

/// Installs the effect on a device and checks that it really processes its sound.
pub fn attach(devices: &Devices, folder: &Path, flow: Flow, guid: &str) -> Result<(), Failure> {
    let id = full_id(flow, guid);
    if !rustudio_link::is_guid(guid) || !devices.is_active(&id) {
        return Err(Failure::Unplugged);
    }
    let link = live::prepare(guid, flow)?;
    let effect = payload::effect(folder)?;
    if is_in_place(flow, guid, &effect) && registry::confirmed(guid) {
        return Ok(());
    }
    for slot in order(flow) {
        let start = Instant::now();
        registry::attach(flow, guid, slot, &effect).inspect_err(|e| log!("{guid}: {slot:?}: {e}"))?;
        reload(devices, &id)?;
        let works = works(devices, flow, &id, &link);
        log!("{guid}: {slot:?} {works:?} after {} ms", start.elapsed().as_millis());
        match works {
            Some(true) => return Ok(registry::confirm(guid)?),
            // A program keeps the device for itself. The next repair will know more.
            None => return Ok(()),
            Some(false) => {}
        }
    }
    detach(devices, flow, guid)?;
    Err(Failure::NotLoaded)
}

/// Gives a device back to Windows, with the effects it had before.
pub fn detach(devices: &Devices, flow: Flow, guid: &str) -> io::Result<()> {
    if !rustudio_link::is_guid(guid) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    registry::detach(flow, guid)?;
    let id = full_id(flow, guid);
    if devices.is_active(&id) {
        reload(devices, &id)?;
    }
    live::forget(guid);
    Ok(())
}

/// Gives every device back to Windows, for an uninstallation.
pub fn detach_all(devices: &Devices) -> io::Result<()> {
    let all = registry::managed()?;
    registry::detach_all()?;
    for (flow, guid) in all {
        let id = full_id(flow, &guid);
        if devices.is_active(&id) {
            let _ = reload(devices, &id);
        }
        live::forget(&guid);
    }
    Ok(())
}

/// Removes the microphone effect of Rustudio 6, which this version replaces.
pub fn detach_old(devices: &Devices) -> io::Result<()> {
    for guid in registry::detach_old()? {
        let id = full_id(Flow::Input, &guid);
        if devices.is_active(&id) {
            let _ = reload(devices, &id);
        }
    }
    Ok(())
}

/// Every device Rustudio has put its effect on. `repaired` lists those just put back.
pub fn state(folder: &Path, repaired: &[String]) -> io::Result<Vec<Attached>> {
    let effect = payload::effect(folder)?;
    let all = registry::managed()?.into_iter();
    Ok(all
        .map(|(flow, guid)| Attached {
            present: is_in_place(flow, &guid, &effect),
            repaired: repaired.contains(&guid),
            guid,
        })
        .collect())
}

/// Puts back what an update of Windows, of a driver or of Rustudio has changed. Returns the
/// devices concerned. One that fails does not keep the others waiting.
pub fn repair(devices: &Devices, folder: &Path) -> io::Result<Vec<String>> {
    let effect = payload::effect(folder)?;
    let mut done = Vec::new();
    for (flow, guid) in registry::managed()? {
        let id = full_id(flow, &guid);
        let repaired = (|| -> Result<bool, Failure> {
            let link = live::prepare(&guid, flow)?;
            match registry::slot(flow, &guid).filter(|_| !registry::disabled(flow, &guid)) {
                // New version at the same place: the next streams will use it.
                Some(slot) if registry::class(&guid).as_ref() != Some(&effect.class) => {
                    registry::attach(flow, &guid, slot, &effect)?;
                    if devices.is_active(&id) {
                        reload(devices, &id)?;
                    }
                    Ok(true)
                }
                _ if !devices.is_active(&id) => Ok(false),
                Some(_) if registry::confirmed(&guid) => Ok(false),
                // Never seen at work: look again, without disturbing the device.
                Some(_) if works(devices, flow, &id, &link) != Some(false) => Ok(false),
                _ => attach(devices, folder, flow, &guid).map(|()| true),
            }
        })();
        match repaired {
            Ok(true) => done.push(guid),
            Ok(false) => {}
            Err(e) => log!("{guid} could not be repaired: {}", e.message()),
        }
    }
    Ok(done)
}
