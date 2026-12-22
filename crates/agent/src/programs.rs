//! Programs that play sound: their volume and their output follow the mixer, and what a person
//! changes in Windows comes back into the mixer.

use rustudio_audio::device::id_of;
use rustudio_audio::policy::Routes;
use rustudio_audio::session::Sessions;
use rustudio_audio::{Device, Devices, Flow, GUID, Level};
use rustudio_core::protocol::App;
use rustudio_core::settings::Fader;
use rustudio_core::{Group, Settings, apps, t};
use rustudio_system::process;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

/// Many programs set their own volume when they start. After that, a change comes from a person.
const SETTLING: Duration = Duration::from_secs(5);

/// Shows web pages on behalf of other programs, which are the ones people know.
const WEB_VIEW: &str = "msedgewebview2.exe";

struct Program {
    key: String,
    title: String,
    path: String,
}

impl Program {
    /// Finds out which program a process belongs to. Nothing when Windows does not tell, or when it
    /// is Rustudio itself.
    fn of(process: u32) -> Option<Self> {
        if process == 0 {
            let title = t("Windows sounds").to_owned();
            return Some(Self { key: apps::SYSTEM.to_owned(), title, path: String::new() });
        }
        let mut path = process::path_of(process)?;
        if apps::key(&path.to_string_lossy()) == WEB_VIEW {
            let host = process::parents(process).into_iter().filter_map(process::path_of);
            path = host.into_iter().find(|p| apps::key(&p.to_string_lossy()) != WEB_VIEW).unwrap_or(path);
        }
        let ours = |me: &Path| Some(process::same(me.parent()?, path.parent()?));
        if std::env::current_exe().ok().and_then(|me| ours(&me)) == Some(true) {
            return None;
        }
        let text = path.to_string_lossy().into_owned();
        let title = apps::title(&text, process::description(Path::new(&text)).as_deref());
        Some(Self { key: apps::key(&text), title, path: text })
    }

    fn group(&self, settings: &Settings) -> Group {
        settings.group_of(&self.key, &self.path)
    }
}

pub struct Programs {
    sessions: Sessions,
    /// By process.
    known: HashMap<u32, Option<Rc<Program>>>,
    routes: Option<Routes>,
    /// Output given to each process.
    routed: HashMap<u32, Option<String>>,
}

impl Programs {
    pub fn new(source: GUID, notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            sessions: Sessions::new(source, notify),
            known: HashMap::new(),
            routes: Routes::new().inspect_err(|e| rustudio_system::log!("outputs of programs: {e}")).ok(),
            routed: HashMap::new(),
        }
    }

    /// Looks at the programs again. True when the settings had to follow them.
    pub fn refresh(&mut self, devices: &Devices, outputs: &[Device], settings: &mut Settings) -> bool {
        self.sessions.refresh(devices, outputs);
        let alive: Vec<u32> = self.sessions.iter().map(|s| s.process).collect();
        self.known.retain(|process, _| alive.contains(process));
        self.routed.retain(|process, _| alive.contains(process));
        for process in alive {
            self.known.entry(process).or_insert_with(|| Program::of(process).map(Rc::new));
        }

        let mut changed = false;
        for session in self.sessions.iter() {
            let Some(Some(program)) = self.known.get(&session.process) else { continue };
            changed |= settings.meet(&program.key, session.level.volume, session.level.muted);
            if session.has_moved() && session.since.elapsed() > SETTLING {
                changed |= follow(settings, program, session.wanted.is_some_and(|w| w.muted), session.level);
            }
        }
        changed
    }

    /// Opens everything again at the next [`Programs::refresh`].
    pub fn forget(&mut self) {
        self.sessions.forget();
        self.routed.clear();
    }

    /// Gives every program the volume and the output the mixer wants. True when the settings have
    /// something to remember.
    pub fn apply(&mut self, settings: &mut Settings) -> bool {
        let mut changed = false;
        for session in self.sessions.iter_mut() {
            let Some(Some(program)) = self.known.get(&session.process) else { continue };
            let group = program.group(settings);
            let mixer = &settings.profile().mixer;
            let (volume, muted) = mixer.level(&program.key, group);
            // A program that has just gone answers with an error: nothing to do.
            let _ = session.set(Level { volume, muted });

            let wanted = mixer.output(&program.key, group);
            if session.process == 0 || self.routed.get(&session.process) == Some(&wanted) {
                continue;
            }
            // An output chosen in Windows, and not here, is none of our business.
            if wanted.is_some() || settings.routed.contains(&program.key) {
                let id = wanted.as_deref().map(|guid| id_of(Flow::Output, guid));
                if let Some(Err(e)) =
                    self.routes.as_ref().map(|r| r.set(session.process, Flow::Output, id.as_deref()))
                {
                    rustudio_system::log!("output of {}: {e}", program.key);
                }
                changed |= if wanted.is_some() {
                    settings.routed.insert(program.key.clone())
                } else {
                    settings.routed.remove(&program.key)
                };
            }
            self.routed.insert(session.process, wanted);
        }
        changed
    }

    /// Programs as the window shows them: one line for each, whatever its number of sounds.
    pub fn describe(&self, settings: &Settings) -> Vec<App> {
        let mut found: Vec<App> = Vec::new();
        for session in self.sessions.iter() {
            let Some(Some(program)) = self.known.get(&session.process) else { continue };
            match found.iter_mut().find(|a| a.key == program.key) {
                Some(app) if session.active && !app.active => {
                    (app.active, app.output) = (true, session.output.clone());
                }
                Some(_) => {}
                None => found.push(App {
                    key: program.key.clone(),
                    name: program.title.clone(),
                    path: program.path.clone(),
                    group: program.group(settings),
                    active: session.active,
                    output: session.output.clone(),
                }),
            }
        }
        found.sort_by_cached_key(|a| (a.key == apps::SYSTEM, a.name.to_lowercase()));
        found
    }

    /// Highest peak of each program that plays, once its volume is applied: what one hears of it.
    pub fn peaks(&self) -> Vec<(String, f32)> {
        let mut found: Vec<(String, f32)> = Vec::new();
        for session in self.sessions.iter().filter(|s| s.active) {
            let Some(Some(program)) = self.known.get(&session.process) else { continue };
            let level = session.level;
            let peak = if level.muted { 0. } else { session.peak() * level.volume };
            match found.iter_mut().find(|(key, _)| *key == program.key) {
                Some((_, highest)) => *highest = highest.max(peak),
                None => found.push((program.key.clone(), peak)),
            }
        }
        found
    }
}

/// Somebody has changed a program in the volume mixer of Windows, or in the program itself.
fn follow(settings: &mut Settings, program: &Program, was_muted: bool, now: Level) -> bool {
    let group = program.group(settings);
    let mixer = &mut settings.profile_mut().mixer;
    let mut changed = mixer.moved(&program.key, group, now.volume);
    if now.muted != was_muted {
        let own = mixer.app(&program.key);
        mixer.set_app(&program.key, Fader { muted: now.muted, ..own });
        if !now.muted {
            // Hearing this program again means opening its group too.
            let whole = mixer.group(group);
            mixer.groups.insert(group, Fader { muted: false, ..whole });
        }
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(key: &str) -> Program {
        Program { key: key.into(), title: key.into(), path: key.into() }
    }

    #[test]
    fn a_change_made_in_windows_comes_back_into_the_mixer() {
        let mut s = Settings::default();
        let spotify = program("spotify.exe");
        assert!(follow(&mut s, &spotify, false, Level { volume: 0.5, muted: false }));
        assert_eq!(s.profile().mixer.app("spotify.exe").volume, 0.5);
        assert!(follow(&mut s, &spotify, false, Level { volume: 0.5, muted: true }));
        assert!(s.profile().mixer.app("spotify.exe").muted);

        s.profile_mut().mixer.groups.insert(Group::Media, Fader { muted: true, ..Fader::default() });
        assert!(follow(&mut s, &spotify, true, Level { volume: 0.5, muted: false }));
        assert_eq!(s.profile().mixer.level("spotify.exe", Group::Media), (0.5, false), "heard again");
        assert!(!follow(&mut s, &spotify, false, Level { volume: 0.5, muted: false }));
    }

    #[test]
    fn rustudio_does_not_appear_in_its_own_mixer() {
        assert!(Program::of(std::process::id()).is_none());
        assert_eq!(Program::of(0).unwrap().key, apps::SYSTEM);
    }
}
