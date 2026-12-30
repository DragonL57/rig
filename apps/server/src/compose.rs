//! The composition root: the one place that builds the packages and hands them to the agent
//! through its ports. [`lane()`] builds the chat model; [`assemble`] builds the rest around any
//! model: the brake, the workspace, the mode's gate, the person, and the tools: `bash`,
//! `apply_patch`, `mcp` while there are MCP servers, `ask` in a session, `agents`, `jobs`. What it
//! starts (threads, monitors) is closed when `assemble` returns, before `main` exits (which would
//! skip their `Drop`).

mod lane;
mod offer;
mod rig;
mod setup;

#[cfg(any(test, feature = "testing"))]
pub(crate) use lane::lane_with;
pub(crate) use lane::{Models, lane};
#[cfg(test)]
pub(crate) use offer::Calls;
pub(crate) use rig::Rig;
pub(crate) use setup::{Seat, Shared};

use std::path::Path;
use std::sync::{Arc, Mutex};

use agent::history::{Desk, Shelf};
use contracts::chat::ToolCall;
use contracts::gate::Gate;
use contracts::hooks::Hooks;
use contracts::person::{Person, Question, Reply};
use protocol::WorksOn;
use tools::ask::AskTool;

use crate::agents::Registry;
use crate::agents::inbox::MainInbox;
use crate::agents::kit::{Kit, Tools};
use crate::agents::spec::Splits;
use crate::brake::Brake;
use crate::control::Control;
use crate::gate::{Asker, Stoppable, TerminalGate, Tty};
use crate::interrupt::Interrupt;
use crate::jobs::{self, Jobs};
use crate::live::LiveChat;
use crate::mode::{ModeCell, ModeGate};
use crate::output::Output;
use crate::printable::one_line;
use crate::server::Ui;
use crate::server::asking::{UiGate, UiPerson};
use crate::server::label::{label, works_on};
use crate::sync::lock;

/// Build a lane's agent from `seat` over `shared`, around `models`, reporting on `output` and
/// stopped by `interrupt`, and run `work` with it: here the brake, the mode's gate and the
/// person; [`equip`] the rest.
pub(crate) fn assemble(
    shared: &Shared,
    seat: Seat,
    models: Models,
    output: &Output,
    interrupt: &Interrupt,
    work: impl FnOnce(&mut Rig) -> i32,
) -> i32 {
    let closed = || output.closed();
    let stopped = || interrupt.stopped();
    let brake = Brake::new(models.chat, &closed, &stopped);
    // The tools' stop: the person's, or the time limit's, so a command running past it is killed
    // as a stop kills it. The gate and the person keep `stopped`: waiting on them is not the
    // task's time (`waited`).
    let limited = || stopped() || brake.due();
    // The connection's cell when it holds one (ACP), else the lane's own.
    let held =
        (seat.mode.clone()).unwrap_or_else(|| Arc::new(ModeCell::new(shared.started.clone())));
    let mode: &ModeCell = &held;
    let waited = |took| brake.extend(took);
    let asker: Option<Box<dyn Asker>> = match &seat.ui {
        Some(ui) => Some(Box::new(UiGate {
            ui: ui.clone(),
            stopped: &stopped,
            asking: &shared.asking,
        })),
        None => (shared.terminal).then(|| {
            let at_terminal = TerminalGate {
                prompter: Tty,
                asking: &shared.asking,
            };
            Box::new(at_terminal) as Box<dyn Asker>
        }),
    };
    let approver = ModeGate::new(mode, asker, &waited);
    let gate = Stoppable {
        inner: &approver,
        stopped: &stopped,
    };
    let person: Box<dyn Person> = match &seat.ui {
        Some(ui) => Box::new(UiPerson {
            ui: ui.clone(),
            stopped: &stopped,
            waited: &waited,
            asking: &shared.asking,
        }),
        None => Box::new(Nobody),
    };
    let ask = AskTool {
        person: person.as_ref(),
    };
    let base = Base {
        shared,
        output,
        interrupt,
        brake: &brake,
        mode,
        gate: &gate,
        ask: &ask,
        stopped: &limited,
        live: models.live,
        namer: models.namer,
        control: shared
            .options
            .control
            .then(|| Arc::new(Control::new(crate::control::is_check))),
        plan: Mutex::new(shared.options.plan.then(crate::plan::Driver::default)),
    };
    equip(&base, seat, work)
}

/// The tools around `base`, the agents and the jobs, the lane's queue and its inbox; then the
/// rig is built and `work` run with it ([`rig::drive`]).
fn equip(base: &Base, seat: Seat, work: impl FnOnce(&mut Rig) -> i32) -> i32 {
    let (shared, output) = (base.shared, base.output);
    let Shared {
        options,
        workspace,
        history,
        fresh,
        terminal,
        asks,
        ..
    } = shared;
    // What commands and MCP programs never see: the active provider's key variables and
    // EXA_API_KEY (hiding is no barrier anyway).
    let mut hidden = shared.choice.provider.hidden();
    hidden.push("EXA_API_KEY".to_owned());
    let hidden_names = Mutex::new(hidden);
    let hidden = || lock(&hidden_names).clone();
    // The lane's queue: what reaches its run from outside its calls.
    let idle_ui = output.ui().filter(|ui| ui.opens_idle_work());
    let lane_queue = Arc::new(crate::arrivals::queue(idle_ui.cloned()));
    let model = Mutex::new(shared.choice.selection.model().clone());
    let sight = || lock(&model).sight;
    // Each participant keeps its own conversation; one pipeline prepares them all, keeping the
    // instruction files read as long as it can and letting old turns' reasoning go first, as its
    // provider says it may; the size it is kept under and the way are the person's.
    let compacting = shared.compacting.clone();
    let strategy = agent::history::Pipeline::shedding(
        Box::new(crate::instructions::reads_one),
        Box::new(crate::providers::shed),
    )
    .choosing(Box::new(move || compacting.now()))
    .at(Desk {
        shelve: Box::new(shelved),
        changes: Box::new(changed),
        titles: Box::new(titled),
    });
    // The plugins' hooks around an agent's calls, in the session's name; no `Stop` (§7.3.8).
    let agents_hooks = crate::plugins::Hooked {
        plugins: shared.plugins,
        session: seat.session.id.clone(),
        cwd: workspace.root().to_path_buf(),
        who: crate::plugins::Who::Agent,
        interrupt: base.interrupt,
        say: Box::new(|said| output.note(said)),
    };
    // Agents build tools of their own from these, on a gate that names them; `agents` (one
    // level), `ask` (nobody answers an agent) and `jobs` are offered to them but refused.
    let kit = Kit {
        chat: base.brake,
        workspace,
        gate: base.gate,
        hidden: &hidden,
        stopped: base.stopped,
        context: fresh.get(),
        max_turns: options.max_turns.unwrap_or(usize::MAX),
        model: &model,
        sight: &sight,
        strategy: &strategy,
        output,
        history,
        mode: base.mode,
        started: shared.started.clone(),
        terminal: *terminal,
        main: Mutex::default(),
        forks: crate::agents::fork::Forks::default(),
        hooks: shared.plugins.any().then_some(&agents_hooks as &dyn Hooks),
        splits: Splits::chosen(crate::settings::now().get("split")),
    };
    // The main session's tools are an agent's, on the session's own gate and stop.
    let main_tools = Tools::new(&kit, base.gate, base.stopped);
    let registry = Registry::new(Arc::clone(&lane_queue));
    let jobs_kit = jobs::Kit {
        workspace,
        gate: base.gate,
        hidden: &hidden,
        output,
        session: *asks && output.ui().is_none_or(Ui::opens_idle_work),
        queue: &lane_queue,
    };
    let jobs = Jobs::new(&seat.session.id, jobs_kit);
    let inbox = MainInbox {
        registry: &registry,
        jobs: &jobs,
        output,
        stopped: base.stopped,
        plugins: shared.plugins,
        session: seat.session.id.clone(),
        cwd: workspace.root().display().to_string(),
        splits: kit.splits,
        offered: &kit.main,
        gate: base.gate,
    };
    let lane = Lane {
        kit: &kit,
        tools: &main_tools,
        registry: &registry,
        jobs: &jobs,
        inbox: &inbox,
        hidden: &hidden_names,
    };
    rig::drive(base, &lane, seat, work)
}

/// `text`, which goes out of a conversation, put after what went before it, for the model to read
/// again.
fn shelved(shelf: Option<&Shelf>, text: &str) -> Option<Shelf> {
    let file = tools::shelf::put(shelf.map(|shelf| Path::new(&shelf.file)), text)?;
    Some(Shelf {
        file: tools::workspace::written(&file),
        lines: shelf.map_or(0, |shelf| shelf.lines) + text.matches('\n').count(),
    })
}

/// The files `call` changes: a patch names them.
fn changed(call: &ToolCall) -> Vec<String> {
    match works_on(&call.name, &call.arguments) {
        WorksOn::Files(files) => files,
        WorksOn::Command { .. } | WorksOn::Other => vec![],
    }
}

/// What `call` was, in a line: its command, or what the person is told of it.
fn titled(call: &ToolCall) -> String {
    match works_on(&call.name, &call.arguments) {
        WorksOn::Command { command, .. } => one_line(&command),
        WorksOn::Files(_) | WorksOn::Other => {
            let label = label(&call.name, &call.arguments);
            format!("{} {}", label.done, label.subject)
        }
    }
}

/// What [`assemble`] made, for the rest of the lane to borrow.
struct Base<'a> {
    shared: &'a Shared,
    output: &'a Output,
    interrupt: &'a Interrupt,
    brake: &'a Brake<'a>,
    mode: &'a ModeCell,
    gate: &'a dyn Gate,
    ask: &'a AskTool<'a>,
    stopped: &'a (dyn Fn() -> bool + Sync),
    live: Option<&'a LiveChat>,
    namer: Option<&'a crate::meta::title::Namer>,
    control: Option<Arc<Control>>,
    /// The plan's state, when `--plan` asked for one; moved into `Rig` by `equip`.
    plan: Mutex<Option<crate::plan::Driver>>,
}

/// What [`equip`] made around the base: the tools, the agents, the jobs and the inbox.
struct Lane<'a> {
    kit: &'a Kit<'a>,
    tools: &'a Tools<'a>,
    registry: &'a Registry,
    jobs: &'a Jobs<'a>,
    inbox: &'a MainInbox<'a>,
    hidden: &'a Mutex<Vec<String>>,
}

/// Who answers with no interface (`exec`, where `ask` is not offered anyway): nobody.
struct Nobody;

impl Person for Nobody {
    fn ask(&self, _: &[Question]) -> Reply {
        Reply::Nobody("nobody is at a terminal to answer".into())
    }
}

#[cfg(test)]
#[path = "compose_tests.rs"]
mod tests;
