//! What a session is built from: what its lanes share ([`Shared`]), and what one lane is built
//! from beside it ([`Seat`]).

use contracts::history::{History, HistoryError, Record, Session};
use session::Sessions;
use tools::workspace::Workspace;

use crate::choice::Choice;
use crate::cli::RunOptions;
use crate::context::late::Late;
use crate::mode::Mode;
use crate::modes::Modes;
use crate::output::Drawing;
use crate::plugins::Plugins;
use crate::server::Ui;

/// What every lane of a session shares: the options, the workspace, the session store, and the
/// fresh context, the same bytes for each lane so the prompt cache is shared too. All of it is
/// decided before any lane starts, so a bad argument fails fast.
pub(crate) struct Shared {
    pub options: RunOptions,
    pub workspace: Workspace,
    pub history: Sessions,
    /// The context with no earlier session: what a new lane starts with, and `/new` again.
    pub fresh: Late,
    /// The mode a new lane starts in.
    pub started: Mode,
    /// Every mode a session can switch to, the command line's rules joined to each.
    pub modes: Modes,
    /// The provider, model and reasoning level a new lane thinks with.
    pub choice: Choice,
    /// How a conversation is kept to its size, asked at each request (C10).
    pub compacting: crate::autocompact::Compacting,
    /// Whether someone can approve: at a terminal, or in the editor a lane's `ui` asks.
    pub terminal: bool,
    /// Whether `ask` is offered: in a session, not in `exec`, where one task runs unattended.
    pub asks: bool,
    /// The person the run has, asked one question at a time (`gate::one_question`, K3), at the
    /// terminal or through the interface.
    pub asking: std::sync::Mutex<()>,
    /// How each lane's trace on stderr is drawn: the binary's (none in a test).
    pub drawing: Option<Drawing>,
    /// The plugins the run loaded (G1-G7).
    pub plugins: &'static Plugins,
    /// How the lanes' MCP servers over HTTP are reached: one client, its connections kept.
    pub web: std::sync::Arc<dyn contracts::web::Web>,
}

/// What one lane is built from beside what it shares: it starts in the shared mode and choice.
pub(crate) struct Seat {
    /// The agent's context block: the environment, the instructions, an earlier session;
    /// gathered where the agent is built (`context::late`).
    pub context: Late,
    /// The session the tasks are recorded in: new, or resumed.
    pub session: Session,
    /// The session's writer, the lane's while it lasts (K8).
    pub record: Box<dyn Record>,
    /// The interface the lane is shown in: none in `exec`.
    pub ui: Option<Ui>,
    pub schema: Option<crate::shape::Checked>,
    /// An ACP lane's MCP servers, never the desk's: the editor's, local or over HTTP, with the
    /// plugins' already beside them. None: the plugins' alone.
    pub mcp: Option<std::sync::Arc<tools::mcp::Pool>>,
    /// The mode the lane works in, held by its ACP connection too, so a mode the client picks
    /// takes effect at the next question, even in the task running; none: the lane's own.
    pub mode: Option<std::sync::Arc<crate::mode::ModeCell>>,
}

impl Shared {
    /// The seat of a new lane, recorded in `session`, which it holds (K8): the fresh context, as
    /// the session began. A session held elsewhere is not opened.
    pub(crate) fn seat(&self, mut session: Session, ui: Option<Ui>) -> Result<Seat, HistoryError> {
        if session.workspace.is_empty() {
            session.workspace = self.workspace.root().display().to_string();
        }
        let record = self.history.hold(&session)?;
        Ok(Seat {
            context: self.fresh.clone(),
            session,
            record,
            ui,
            schema: None,
            mcp: None,
            mode: None,
        })
    }
}
