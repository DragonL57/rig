//! One named, joined worker per active ACP session. The native lane owns its run and task store.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{self, JoinHandle};

use super::commands::{self, Run};
use super::prompt::Work;
use super::transport::{Input, Mail};
use crate::choice::Choice;
use crate::compose::{Rig, Seat, Shared};
use crate::error::Failure;
use protocol::{End, Event};

/// Room for a prompt and the settings changed while a task runs.
const JOBS: usize = 16;

/// What the worker does next, in order.
enum Job {
    Prompt(Work),
    /// Think with this choice from the next task on (and save it, as `/model` does).
    Choose(Choice),
}

pub(super) struct Worker {
    send: Option<SyncSender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub(super) fn start(shared: Shared, seat: Seat, mail: Mail) -> std::io::Result<Self> {
        let id = seat.session.id.clone();
        let (send, jobs) = sync_channel::<Job>(JOBS);
        let thread = thread::Builder::new()
            .name(format!("rig-acp-{id}"))
            .spawn(move || {
                let _ = crate::error::guarded(std::panic::AssertUnwindSafe(|| {
                    crate::compose::lane(&shared, seat, |rig| {
                        for job in jobs {
                            match job {
                                Job::Prompt(work) => prompt(rig, work),
                                Job::Choose(choice) => {
                                    crate::commands::model::adopted(rig, choice);
                                }
                            }
                        }
                        crate::exit::OK
                    })
                }));
                mail.post(Input::LaneEnded(id));
            })?;
        Ok(Self {
            send: Some(send),
            thread: Some(thread),
        })
    }

    pub(super) fn run(&self, work: Work) -> Result<(), Failure> {
        self.send(Job::Prompt(work))
    }

    pub(super) fn choose(&self, choice: Choice) -> Result<(), Failure> {
        self.send(Job::Choose(choice))
    }

    fn send(&self, job: Job) -> Result<(), Failure> {
        let send = self.send.as_ref().ok_or(Failure::Closed)?;
        send.try_send(job)
            .map_err(|why| Failure::Environment(format!("could not dispatch ACP work: {why}")))
    }

    pub(super) fn stop(&mut self) {
        self.send.take();
    }
}

/// Run one prompt: a command rig carries out is answered and ended as a task is, so the turn
/// ends the same way; anything else is a task for the model.
fn prompt(rig: &mut Rig, work: Work) {
    match commands::run(rig, &work.text) {
        Run::Task(goal) => {
            rig.task_with(&goal, work.images, || {
                work.cancelled.load(Ordering::Acquire)
            });
        }
        Run::Said(text) => {
            if let Some(ui) = rig.output.ui() {
                ui.send(Event::Answer(text));
                ui.send(Event::TaskEnded(End {
                    status: "done".into(),
                    millis: 0,
                    turns: 0,
                    speed: None,
                    cost: 0.0,
                }));
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
