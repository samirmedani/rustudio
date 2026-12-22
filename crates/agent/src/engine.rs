//! Asks the service for what needs the rights of Windows: one thing at a time, in order.

use rustudio_core::protocol::{Attached, ENGINE_PIPE, EngineReply, EngineRequest, Failure, SERVICE};
use rustudio_dsp::Flow;
use rustudio_system::service;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Installing the effect waits for Windows to load it. Downloading only has to keep moving.
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Attach(Flow, String),
    Detach(Flow, String),
    Repair,
    RestartSound,
    Update(String),
}

pub enum News {
    /// The job is done: here is every device with the effect.
    Done(Job, Vec<Attached>),
    Failed(Job, Failure),
    Progress(f32),
    Installing,
}

pub struct Engine(Sender<Job>);

impl Engine {
    pub fn new(tell: impl Fn(News) + Send + 'static) -> Self {
        let (jobs, inbox) = channel();
        std::thread::spawn(move || work(&inbox, &tell));
        Self(jobs)
    }

    pub fn ask(&self, job: Job) {
        let _ = self.0.send(job);
    }

    pub fn is_there() -> bool {
        service::exists(SERVICE)
    }
}

fn work(inbox: &Receiver<Job>, tell: &dyn Fn(News)) {
    for job in inbox {
        let request = match job.clone() {
            Job::Attach(flow, guid) => EngineRequest::Attach { flow, guid },
            Job::Detach(flow, guid) => EngineRequest::Detach { flow, guid },
            Job::Repair => EngineRequest::Repair,
            Job::RestartSound => EngineRequest::RestartSound,
            Job::Update(version) => EngineRequest::Update { version },
        };
        let Ok(line) = serde_json::to_string(&request) else { continue };
        let mut news = None;
        let asked = service::ask(SERVICE, ENGINE_PIPE, &line, PATIENCE, |answer| {
            match serde_json::from_str(&answer) {
                Ok(EngineReply::Progress(part)) => {
                    tell(News::Progress(part));
                    return true;
                }
                Ok(EngineReply::Devices(all)) => news = Some(News::Done(job.clone(), all)),
                Ok(EngineReply::Installing) => news = Some(News::Installing),
                Ok(EngineReply::Failed(failure)) => news = Some(News::Failed(job.clone(), failure)),
                Ok(EngineReply::Hello { .. }) | Err(_) => {}
            }
            false
        });
        tell(match (news, asked) {
            (Some(news), _) => news,
            (None, Err(e)) if e.kind() == io::ErrorKind::PermissionDenied => {
                News::Failed(job, Failure::Denied)
            }
            (None, error) => {
                rustudio_system::log!("service: {job:?}: {error:?}");
                News::Failed(job, Failure::NoEngine)
            }
        });
    }
}
