//! One task of an agent, on its own thread: its conversation goes on (or opens with a brief), its
//! answer is posted to the main agent, and the task is recorded in its session.

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use agent::agent::{Agent, Rules, Run, Status};
use agent::conversation::Conversation;
use agent::observer::Observer as _;
use contracts::chat::{Chat, ChatError, Completion, Message, Request};
use contracts::history::Turn;

use super::inbox::{AgentInbox, Letters};
use super::kit::{Kit, Tools, own_call};
use super::part::{Does, Own};
use super::watch::{Labeled, Watch};
use super::{Assigned, Registry};
use crate::brake::{Halt, Limits, Wanted};
use crate::mode;
use crate::output::Written;
use crate::sync::lock;
use protocol::{End, Event};

/// The chat model, stopped when this agent is.
pub(super) struct Stoppable<'a> {
    pub(super) inner: &'a dyn Chat,
    pub(super) stop: &'a (dyn Fn() -> bool + Sync),
}

impl Chat for Stoppable<'_> {
    fn complete(&self, request: Request) -> Result<Completion, ChatError> {
        if (self.stop)() {
            return Err(ChatError::Unavailable("the agent was stopped".into()));
        }
        let words = Wanted::new(request.words, self.stop);
        self.inner.complete(Request {
            words: &words,
            ..request
        })
    }
}

/// An agent at work, until its work ends, however it ends: one whose thread panics is waited for
/// no more than one that answered.
struct Working<'a> {
    registry: &'a Registry,
    id: &'a str,
}

impl Drop for Working<'_> {
    fn drop(&mut self) {
        let mut state = self.registry.lock();
        if let Some(child) = (state.children.iter_mut()).find(|c| c.session.id == self.id) {
            child.working = false;
        }
        drop(state);
        self.registry.changed.notify_all();
    }
}

/// What an agent takes along as it begins a task.
struct Taken {
    name: String,
    conversation: Option<Conversation>,
    brief: Option<String>,
    part: Option<Assigned>,
    told: mode::Mode,
    stop: Arc<AtomicBool>,
    letters: Arc<Letters>,
}

fn taken(registry: &Registry, id: &str) -> Option<Taken> {
    let mut state = registry.lock();
    let child = state.children.iter_mut().find(|c| c.session.id == id)?;
    Some(Taken {
        name: child.session.name.clone(),
        conversation: child.conversation.take(),
        brief: child.brief.take(),
        part: child.part.clone(),
        told: child.told.clone(),
        stop: Arc::clone(&child.stop),
        letters: Arc::clone(&child.letters),
    })
}

/// Give the agent with session `id` the task `message`, and post its answer.
pub(super) fn work(kit: &Kit, registry: &Registry, id: &str, message: &str) {
    // Over once the answer is posted: a wait that sees no agent working finds it.
    let _working = Working { registry, id };
    let Some(Taken {
        name,
        conversation,
        brief,
        part,
        told,
        stop: flag,
        letters,
    }) = taken(registry, id)
    else {
        return;
    };
    let stop = || (kit.stopped)() || flag.load(Ordering::SeqCst);
    let gate = Labeled {
        inner: kit.gate,
        label: name.clone(),
    };
    let tools = Tools::new(kit, &gate, &stop);
    let watch = Watch {
        output: kit.output,
        id,
        name: &name,
        written: Written::default(),
        patches: AtomicUsize::new(0),
    };
    // A command the split named for this part, run as a call of the agent's own.
    let run = |command: &str, limit: u64| {
        let call = own_call(command, limit);
        watch.call(&call);
        let outcome = tools.hooked(kit.hooks, &call);
        watch.result(&call, &outcome);
        outcome.map_or_else(|error| error.to_string(), |output| output.report)
    };
    let does = Does {
        run: &run,
        patches: &|| watch.patches.load(Ordering::SeqCst),
    };
    // One given its part again goes on where it was: it has its files, and is told the rest.
    let own = part.map(|given| match brief {
        Some(_) => Own::new(given.part, read(conversation.as_ref()), kit.workspace, does),
        None => Own::again(given.part, kit.workspace, does),
    });
    let inbox = AgentInbox {
        letters: &letters,
        watch: &watch,
        part: own.as_ref(),
    };
    let chat = Stoppable {
        inner: kit.chat,
        stop: &stop,
    };
    let now = kit.mode.get();
    watch.show(Event::TaskStarted(message.to_string()));
    let started = Instant::now();
    let model = lock(kit.model).clone();
    let run = tools.as_main(|tools| {
        let agent = Agent {
            chat: &chat,
            tools,
            rules: Rules::Full,
            context: kit.context,
            max_turns: kit.max_turns,
            window: model.context,
            price: model.price,
            model: model.id,
            strategy: kit.strategy,
            observer: &watch,
            schema: None,
            inbox: Some(&inbox),
            hooks: kit.hooks,
        };
        // The brief first, and the mode when it is not the one the context states.
        let mut said: Vec<String> = brief.into_iter().collect();
        if now != told {
            said.push(mode::notice(&now, kit.terminal, false));
        }
        let conversation = match said.is_empty() {
            true => conversation,
            false => Some(agent.tell(conversation, &said.join("\n\n"))),
        };
        agent.run(conversation, message, &[])
    });
    let halt = stop().then_some(Halt::Interrupted);
    // An agent's task has no limits of its own.
    let status = crate::commands::run::Ended::of(&run.status, None, halt, Limits::default()).status;
    let millis = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    // Said as the agent began to wait, and nothing came: its view has the words already.
    if !run.shown {
        watch.show(Event::Answer(run.answer.clone()));
    }
    watch.show(Event::TaskEnded(End {
        status: status.to_string(),
        millis,
        turns: run.spend.calls,
        speed: run.spend.writing.per_second(),
        cost: run.spend.cost,
    }));
    let owes = own.as_ref().is_some_and(Own::owes);
    keep(kit, registry, id, message, run, (status, halt), (now, owes));
}

/// What `conversation` has read: what its calls gave.
fn read(conversation: Option<&Conversation>) -> String {
    let messages = conversation.map(Conversation::messages).unwrap_or_default();
    let given = messages.iter().filter_map(|message| match message {
        Message::ToolResult { content, .. } => Some(content.as_str()),
        Message::System(_)
        | Message::User(_)
        | Message::Assistant { .. }
        | Message::Image { .. } => None,
    });
    given.collect::<Vec<_>>().join("\n")
}

/// Put the agent's conversation back, record its task, count its spend and post its answer: the
/// task ended as `status` says, and `halt` says whether it was stopped. The registry is locked
/// to change it only: the session is saved and the answer posted after (R6).
fn keep(
    kit: &Kit,
    registry: &Registry,
    id: &str,
    message: &str,
    run: Run,
    (status, halt): (&str, Option<Halt>),
    (told, owes): (mode::Mode, bool),
) {
    let turn = Turn {
        goal: message.to_string(),
        answer: run.answer.clone(),
        status: status.to_string(),
        at: crate::clock::now(),
        steps: vec![],
    };
    let recorded = {
        let mut state = registry.lock();
        state.spent.absorb(&run.spend);
        (state.children.iter_mut().find(|c| c.session.id == id)).map(|child| {
            child.told = told;
            child.status = status.to_string();
            let heard = child.open;
            if let Some(assigned) = &mut child.part {
                assigned.owes = owes;
                child.open &= !assigned.leaves;
            }
            if child.open {
                child.conversation = Some(run.conversation);
            }
            child.session.record(turn.clone());
            // Kept for the work done after the lock, with what the main agent sent after the
            // agent's last look at its letters.
            let unread = child.letters.take();
            // What to do with one that stopped is the split's to say.
            let stays = child.open && child.part.is_none();
            (child.session.clone(), unread, heard, stays)
        })
    };
    let Some((session, unread, heard, stays)) = recorded else {
        return;
    };
    // Its writer held for this write alone (K8): only its parent drives an agent, and its session
    // is listed nowhere a person would open it.
    let saved = (kit.history.hold(&session)).and_then(|record| record.turn(&turn));
    let mut answer = account(&run.status, run.answer.trim(), halt);
    if stays && answer != run.answer.trim() {
        answer.push_str(" Its conversation is kept: `send` to go on with it, or leave it.");
    }
    if !unread.is_empty() {
        let _ = write!(
            answer,
            "\n\n(it ended before reading: {}; `send` again to have it act on them)",
            unread.join(" | ")
        );
    }
    if let Err(error) = saved {
        let _ = write!(answer, "\n\n(its session was not saved: {error})");
    }
    if heard {
        let came = crate::arrivals::report(&session.name, id, status, &answer);
        registry.queue.post(came);
    }
}

/// What the main agent reads of a task that ended as `status` says, with `answer`, stopped by the
/// person or by a limit where `halt` says so.
fn account(status: &Status, answer: &str, halt: Option<Halt>) -> String {
    match (status, halt) {
        (Status::Exhausted, _) => "It ran out of turns before an answer.".into(),
        (Status::Error(why), None) => format!("It stopped: {why}."),
        (Status::Done | Status::Error(_), Some(_)) if answer.is_empty() => {
            "It was stopped before it answered.".into()
        }
        (Status::Done | Status::Error(_), _) => answer.into(),
    }
}
