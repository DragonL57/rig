//! The binary's side of a run (ARCHITECTURE.md D7), the one place that knows both the server and
//! the interface: the interface at this terminal, attached to the server in this process, and
//! each lane's trace as the interface draws it. The server takes it as its `Front`.

#[cfg(test)]
mod test_support;

use std::any::Any;
use std::io::IsTerminal;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use protocol::{Offer, ToClient, ToServer};

use rig::commands::run::{Front, Unready};
use rig::interrupt;
use rig::output::{Answer, Drawing, Drawn};

/// This process at its terminal.
pub(crate) struct Here;

/// Notes written before the interface has the terminal, shown once it draws.
static NOTES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn notes() -> &'static Mutex<Vec<String>> {
    NOTES.get_or_init(|| Mutex::new(vec![]))
}

impl Front for Here {
    fn note(&self, text: &str) {
        if !std::io::stdout().is_terminal() {
            rig::error::note(text);
            return;
        }
        match notes().lock() {
            Ok(mut notes) => notes.push(text.to_string()),
            Err(poisoned) => poisoned.into_inner().push(text.to_string()),
        }
    }

    fn attach(
        &self,
        root: &Path,
        to_server: Sender<ToServer>,
        from_server: Receiver<ToClient>,
        offer: Offer,
    ) -> Result<Box<dyn Any>, Unready> {
        // A signal that quits at the prompt ends the process on the quitting thread: the
        // terminal is given back there.
        interrupt::on_quit(tui::restore);
        let stashed = match notes().lock() {
            Ok(mut notes) => std::mem::take(&mut *notes),
            Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
        };
        let running = tui::start(tui::Start {
            to_server,
            from_server,
            offer,
            root,
            quit_now: interrupt::quit_now,
            notes: stashed.clone(),
        })
        .map_err(|error| {
            for text in stashed {
                rig::error::note(&text);
            }
            Unready(error.to_string())
        })?;
        Ok(Box::new(running))
    }

    fn quit(&self) {
        tui::restore();
        interrupt::quit_now();
    }

    fn drawing(&self) -> Drawing {
        drawn
    }
}

/// A lane's trace on stderr, drawn by the interface's code from the events the server tells it,
/// for the stderr and stdout the process has now.
fn drawn() -> Drawn {
    let mut trace = tui::Trace::here();
    let answer = (std::io::stdout().is_terminal()).then(|| Box::new(trace.answer()) as Answer);
    Drawn {
        trace: Box::new(move |event| trace.draw(event)),
        answer,
    }
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod tests;
